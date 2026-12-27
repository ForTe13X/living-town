// Wave 17 P34 — Atelier Eteru-inspired 8-Layer Volumetric Ground-Mist Material Extension Shader.
//
// - 0 texture taps (pure bit-exact u32 PCG procedural wisp turbulence + direct zero-readback
//   GPU `mist_field` storage buffer -> G4 clean).
// - 0 unwrapped `globals.time` (`% 3600.0`) and 0 trigonometric float hashes (u32 PCG only).
// - Bilinearly samples live toroidal fluid density & swirling velocity vectors with per-layer
//   wind shear (`layer_t = in.uv.y` across 8 terrain-hugging slices from `0.12 m .. 2.35 m`).
// - Soft `DEPTH_PREPASS` Z-feathering (`@if(DEPTH_PREPASS)`) fading smoothly near terrain,
//   curbs, steps, ankles, and walls (0 harsh slice intersections).
// - Physical Bevy PBR lighting (`apply_pbr_lighting`) + Henyey-Greenstein forward-scattering
//   lobe strictly modulated by live PBR radiance (`rec709_luma(lit.rgb)`) so dark night shadows
//   stay moody while courtyard bollards and dawn sunbeams illuminate swirling mist eddies.

import bevy_pbr::{
    render::{
        forward_io::{VertexOutput, FragmentOutput},
        pbr_fragment::pbr_input_from_standard_material,
        pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
        mesh_view_bindings::{view, globals},
        view_transformations::{frag_coord_to_ndc, position_ndc_to_world},
    },
};

@if(DEPTH_PREPASS)
import bevy_pbr::prepass::utils::prepass_depth;

struct GroundMistRenderParams {
    // x = origin_cell_x, y = origin_cell_z, z = grid_n (128), w = active_flag (0 or 1)
    origin_and_grid: vec4<i32>,
    // x = pitch_m (0.50), y = base_height_m (0.12), z = top_height_m (2.35), w = z_feather_m (0.48)
    scale_and_height: vec4<f32>,
    // rgb = linear mist tint, a = master opacity (0.48..0.72 Fog/Wetland/Dawn/Rain/Night; 0.06..0.14 clear midday)
    tint_and_opacity: vec4<f32>,
    // xy = AetherWind xz (m/s), z = sun_dir_x, w = sun_dir_z
    wind_and_sun: vec4<f32>,
    // xy = origin_render_xz_m (sub-mm precision across +-300km), z = sun_dir_y, w = scatter_gain
    render_origin_and_sun_y: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> mist_render: GroundMistRenderParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<storage, read> mist_field: array<vec4<f32>>;

fn rem_euclid_i32(v: i32, m: i32) -> i32 {
    return ((v % m) + m) % m;
}

// Cross-vendor bit-exact u32 PCG hash (zero trigonometric float hashes).
fn pcg_u32(v: u32) -> u32 {
    let state = v * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn pcg_hash21(p: vec2<f32>) -> f32 {
    let ix = bitcast<u32>(i32(p.x));
    let iy = bitcast<u32>(i32(p.y));
    let h = pcg_u32(ix ^ pcg_u32(iy + 0x9e3779b9u));
    return f32(h & 0x00ffffffu) * (1.0 / 16777216.0);
}

fn pcg_value_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let a = pcg_hash21(i);
    let b = pcg_hash21(i + vec2<f32>(1.0, 0.0));
    let c = pcg_hash21(i + vec2<f32>(0.0, 1.0));
    let d = pcg_hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn rec709_luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn henyey_greenstein_phase(cos_theta: f32, g: f32) -> f32 {
    let g2 = g * g;
    let denom = max(1.0 + g2 - 2.0 * g * cos_theta, 1e-4);
    return (1.0 - g2) / (12.56637061 * pow(denom, 1.5));
}

fn mist_read_local_cell(lx: i32, lz: i32) -> vec4<f32> {
    let n_i = mist_render.origin_and_grid.z;
    if (n_i <= 0 || mist_render.origin_and_grid.w == 0) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let clx = clamp(lx, 0, n_i - 1);
    let clz = clamp(lz, 0, n_i - 1);
    let gx = mist_render.origin_and_grid.x + clx;
    let gz = mist_render.origin_and_grid.y + clz;
    let tx = u32(rem_euclid_i32(gx, n_i));
    let tz = u32(rem_euclid_i32(gz, n_i));
    let idx = tz * u32(n_i) + tx;
    if (idx >= arrayLength(&mist_field)) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    return mist_field[idx];
}

fn mist_sample_bilinear(rel_xz: vec2<f32>) -> vec4<f32> {
    let pitch = max(mist_render.scale_and_height.x, 0.05);
    let fx = rel_xz.x / pitch - 0.5;
    let fz = rel_xz.y / pitch - 0.5;
    let lx0 = i32(floor(fx));
    let lz0 = i32(floor(fz));
    let ux = clamp(fx - f32(lx0), 0.0, 1.0);
    let uz = clamp(fz - f32(lz0), 0.0, 1.0);
    let c00 = mist_read_local_cell(lx0, lz0);
    let c10 = mist_read_local_cell(lx0 + 1, lz0);
    let c01 = mist_read_local_cell(lx0, lz0 + 1);
    let c11 = mist_read_local_cell(lx0 + 1, lz0 + 1);
    return mix(mix(c00, c10, ux), mix(c01, c11, ux), uz);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    if (mist_render.origin_and_grid.w == 0 || mist_render.tint_and_opacity.a <= 0.002) {
        var empty_out: FragmentOutput;
        empty_out.color = vec4<f32>(0.0, 0.0, 0.0, 0.0);
        return empty_out;
    }

    var pbr = pbr_input_from_standard_material(in, is_front);

    let t = globals.time % 3600.0;
    let layer_t = clamp(in.uv.y, 0.0, 1.0);
    let mesh_edge_fade = clamp(in.uv.x, 0.0, 1.0);
    let pitch = max(mist_render.scale_and_height.x, 0.05);
    let grid_n = max(f32(mist_render.origin_and_grid.z), 1.0);
    let half_span = 0.5 * grid_n * pitch;

    let rel_xz = in.world_position.xz - mist_render.render_origin_and_sun_y.xy;
    let wind_xz = mist_render.wind_and_sun.xy;
    let layer_shear = wind_xz * (layer_t * 0.42);
    let sample_rel = rel_xz - layer_shear;

    // Bilinearly sample live fluid field + velocity-advected swirl offset.
    let cell_base = mist_sample_bilinear(sample_rel);
    let vel = cell_base.xy;
    let swirl_rel = sample_rel - vel * (0.16 + 0.28 * layer_t);
    let cell_swirl = mist_sample_bilinear(swirl_rel);
    let fluid_density = clamp(mix(cell_base.z, cell_swirl.z, 0.35), 0.0, 1.25);
    let height_scale = clamp(mix(cell_base.w, cell_swirl.w, 0.35), 0.20, 1.45);
    let vel_mag = length(vel);

    // Seamless world-locked PCG wisp coordinates (stable across toroidal scroll & render_origin rebase).
    let ox_mod = f32(rem_euclid_i32(mist_render.origin_and_grid.x, 2048)) * pitch;
    let oz_mod = f32(rem_euclid_i32(mist_render.origin_and_grid.y, 2048)) * pitch;
    let world_p = vec2<f32>(ox_mod, oz_mod) + rel_xz;

    let drift_a = wind_xz * (t * 0.24) + vel * (0.46 + 0.24 * layer_t);
    let drift_b = wind_xz * (t * 0.41) - vec2<f32>(vel.y, -vel.x) * (0.34 * (0.45 + layer_t));
    let layer_off = vec2<f32>(layer_t * 4.73, -layer_t * 3.19);
    let n1 = pcg_value_noise(world_p * 0.22 - drift_a * 0.28 + layer_off);
    let n2 = pcg_value_noise(
        world_p * 0.56 - drift_b * 0.42 - layer_off * 1.35 + vec2<f32>(n1 * 1.15, -n1 * 0.85),
    );
    let n3 = pcg_value_noise(world_p * 1.35 - drift_a * 0.65 + vec2<f32>(layer_t * 9.1, layer_t * 6.4));
    let wisp = n1 * 0.52 + n2 * 0.33 + n3 * 0.15;

    // Vertical smooth dome height taper (`exp(-eff_layer_t * 1.45) * (1 - layer_t)^2`) so upper
    // slices dissolve seamlessly into airy tendrils with zero horizontal ceiling cliff.
    let eff_layer_t = layer_t / max(height_scale, 0.25);
    let dome = (1.0 - layer_t) * (1.0 - layer_t);
    let height_profile = exp(-eff_layer_t * 1.45) * dome;

    // Grazing view-angle anti-slice fade: eliminates horizontal flat-sheet banding when camera
    // eye elevation passes near a slice plane.
    let view_angle_fade = smoothstep(0.10, 0.36, abs(pbr.V.y));

    // Smooth radial canopy fade near the 64x64 m domain perimeter (zero hard square seams).
    let grid_center = vec2<f32>(half_span, half_span);
    let radial_frac = length(rel_xz - grid_center) / max(half_span, 1.0);
    let edge_fade = (1.0 - smoothstep(0.66, 0.96, radial_frac)) * mesh_edge_fade;

    // Soft camera near-plane fade so walking through wisps never clips harshly.
    let cam_dist = length(view.world_position.xyz - in.world_position.xyz);
    let cam_fade = smoothstep(0.40, 1.50, cam_dist);

    // Soft `DEPTH_PREPASS` Z-feathering fading cleanly near terrain, curbs, ankles, and walls.
    var depth_fade = 1.0;
    @if(DEPTH_PREPASS) {
        let scene_depth = prepass_depth(in.position, 0u);
        if (scene_depth > 0.0) {
            let scene_world = position_ndc_to_world(
                frag_coord_to_ndc(vec4<f32>(in.position.xy, scene_depth, 1.0)),
            );
            let dist_to_geom = length(scene_world - in.world_position.xyz);
            let feather_m = max(mist_render.scale_and_height.w, 0.18);
            depth_fade = smoothstep(0.04, feather_m * 1.25, dist_to_geom);
        }
    }

    // Organic height-varying cloud-wisp breakup: knee-height mist curls into ribbons while upper
    // wisps break into feathery plumes instead of uniform grey glass planes.
    let wake_billow = clamp(vel_mag * 0.26, 0.0, 0.38);
    let wisp_lo = mix(0.26, 0.44, layer_t);
    let wisp_hi = mix(0.74, 0.90, layer_t);
    let wisp_mask = smoothstep(wisp_lo, wisp_hi, wisp + wake_billow * 0.42);
    let layer_alpha = clamp(
        fluid_density
            * wisp_mask
            * height_profile
            * view_angle_fade
            * edge_fade
            * cam_fade
            * depth_fade
            * mist_render.tint_and_opacity.a
            * 0.48,
        0.0,
        0.70,
    );

    // Soft volumetric normal perturbed by wisp & swirl gradients so streetlamps/sun wrap around eddies.
    let wisp_grad = vec2<f32>(n2 - n1, n3 - n2) * 0.45 + vel * 0.05;
    pbr.N = normalize(vec3<f32>(wisp_grad.x, 1.0, wisp_grad.y));
    pbr.material.base_color = vec4<f32>(mist_render.tint_and_opacity.rgb, layer_alpha);
    pbr.material.perceptual_roughness = 0.94;
    pbr.material.reflectance = vec3<f32>(0.08, 0.08, 0.08);

    var lit = apply_pbr_lighting(pbr);

    // Henyey-Greenstein forward-scattering lobe strictly modulated by live PBR radiance
    // (`rec709_luma(lit.rgb)`) so night shadows stay dark while dawn sunbeams & bollards glow.
    let live_luma = rec709_luma(lit.rgb);
    let raw_sun = vec3<f32>(
        mist_render.wind_and_sun.z,
        mist_render.render_origin_and_sun_y.z,
        mist_render.wind_and_sun.w,
    );
    let sun_dir = select(
        vec3<f32>(0.35, 0.65, 0.67),
        normalize(raw_sun),
        dot(raw_sun, raw_sun) > 1e-4,
    );
    let cos_theta = clamp(dot(-pbr.V, sun_dir), -1.0, 1.0);
    let hg_lobe = clamp(henyey_greenstein_phase(cos_theta, 0.62) * 12.56637061, 0.0, 3.2);
    let scatter_gain = max(mist_render.render_origin_and_sun_y.w, 0.0);
    let scatter_weight = hg_lobe * scatter_gain * live_luma * (0.35 + 0.65 * (1.0 - layer_t * 0.5));
    let warm_scatter = vec3<f32>(1.08, 0.94, 0.76) * scatter_weight;

    lit = vec4<f32>(lit.rgb + warm_scatter, layer_alpha);
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, lit);
    if (layer_alpha <= 0.002) {
        discard;
    }
    return out;
}
