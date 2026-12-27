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

@if(VIEW_TRANSMISSION_TEXTURE)
import bevy_pbr::render::mesh_view_bindings::{view_transmission_texture, view_transmission_sampler};

struct WaterParams {
    deep_color: vec4<f32>,    // rgb = linear deep tint, a = absorption_scale (1.0)
    shallow_color: vec4<f32>, // rgb = linear shallow tint, a = foam_depth_m (0.28)
    flow_params: vec4<f32>,   // xy = flow_dir, z = flow_speed (0.35), w = uv_scale (0.25)
    wave_params: vec4<f32>,   // x = normal_strength (0.65), y = refraction_strength (0.04), z = fresnel_f0 (0.02), w = wet_band_m (0.35)
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> water: WaterParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var water_normal_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var water_normal_sampler: sampler;

struct ContinuumWaterMeta {
    // x = origin_cell_x, y = origin_cell_z, z = grid_n, w = enabled_flag
    origin_and_grid: vec4<i32>,
    // x = cell_pitch_m, y = wake_normal_scale, z = wake_foam_scale, w = pore_wet_darkening
    scale_params: vec4<f32>,
};

@if(RING1_CONTINUUM_WATER)
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var<storage, read> continuum_cells: array<vec4<f32>>;
@if(RING1_CONTINUUM_WATER)
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var<uniform> continuum_meta: ContinuumWaterMeta;

@if(RING1_CONTINUUM_WATER)
fn continuum_read_cell(gx: i32, gz: i32) -> vec4<f32> {
    let n_i = continuum_meta.origin_and_grid.z;
    if (n_i <= 0 || continuum_meta.origin_and_grid.w == 0) {
        return vec4(0.0);
    }
    let ox = continuum_meta.origin_and_grid.x;
    let oz = continuum_meta.origin_and_grid.y;
    if (gx < ox || gx >= ox + n_i || gz < oz || gz >= oz + n_i) {
        return vec4(0.0);
    }
    let tx = u32(((gx % n_i) + n_i) % n_i);
    let tz = u32(((gz % n_i) + n_i) % n_i);
    let idx = tz * u32(n_i) + tx;
    if (idx >= arrayLength(&continuum_cells)) {
        return vec4(0.0);
    }
    return continuum_cells[idx];
}

@if(RING1_CONTINUUM_WATER)
fn continuum_sample_bilinear(world_xz: vec2<f32>) -> vec4<f32> {
    let pitch = max(continuum_meta.scale_params.x, 0.05);
    let fx = world_xz.x / pitch - 0.5;
    let fz = world_xz.y / pitch - 0.5;
    let gx0 = i32(floor(fx));
    let gz0 = i32(floor(fz));
    let ux = fx - f32(gx0);
    let uz = fz - f32(gz0);
    let c00 = continuum_read_cell(gx0, gz0);
    let c10 = continuum_read_cell(gx0 + 1, gz0);
    let c01 = continuum_read_cell(gx0, gz0 + 1);
    let c11 = continuum_read_cell(gx0 + 1, gz0 + 1);
    return mix(mix(c00, c10, ux), mix(c01, c11, ux), uz);
}

fn unpack_bc5_normal(rg: vec2<f32>) -> vec3<f32> {
    let xy = rg * 2.0 - 1.0;
    let z = sqrt(max(1.0 - dot(xy, xy), 0.0));
    return vec3(xy, z);
}

// Report 59 cross-vendor bit-exact u32 PCG hash for water foam parity across NVIDIA & AMD GPUs.
fn pcg_u32(v: u32) -> u32 {
    let state = v * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn hash21(p: vec2<f32>) -> f32 {
    let ix = bitcast<u32>(i32(p.x));
    let iy = bitcast<u32>(i32(p.y));
    let h = pcg_u32(ix ^ pcg_u32(iy + 0x9e3779b9u));
    return f32(h & 0x00ffffffu) * (1.0 / 16777216.0);
}

fn hash22(p: vec2<f32>) -> vec2<f32> {
    let ix = bitcast<u32>(i32(p.x));
    let iy = bitcast<u32>(i32(p.y));
    let hx = pcg_u32(ix ^ pcg_u32(iy + 0x9e3779b9u));
    let hy = pcg_u32(iy ^ pcg_u32(ix + 0x85ebca6bu));
    return vec2(
        f32(hx & 0x00ffffffu) * (1.0 / 16777216.0),
        f32(hy & 0x00ffffffu) * (1.0 / 16777216.0),
    );
}

fn foam_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2(1.0, 0.0));
    let c = hash21(i + vec2(0.0, 1.0));
    let d = hash21(i + vec2(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// Wave 16 P32: Analytical animated Voronoi ridge + counter-scrolling wave interference web
// for refracted underwater caustics (0 extra texture taps, bit-exact u32 PCG hash).
fn caustic_voronoi_ridge(p: vec2<f32>, phase: f32) -> f32 {
    let cell = floor(p);
    let f = fract(p);
    var f1 = 8.0;
    var f2 = 8.0;
    for (var oy: i32 = -1; oy <= 1; oy = oy + 1) {
        for (var ox: i32 = -1; ox <= 1; ox = ox + 1) {
            let g = vec2(f32(ox), f32(oy));
            let h = hash22(cell + g);
            let site = g + vec2(0.5) + 0.36 * sin(vec2(phase, phase * 0.89) + h * 6.2831853);
            let d = length(site - f);
            if (d < f1) {
                f2 = f1;
                f1 = d;
            } else if (d < f2) {
                f2 = d;
            }
        }
    }
    let ridge = clamp(f2 - f1, 0.0, 1.0);
    return pow(clamp(1.0 - ridge * 2.4, 0.0, 1.0), 3.4);
}

fn caustic_dual_layer_web(p: vec2<f32>, flow_dir: vec2<f32>, t: f32) -> f32 {
    let rot = mat2x2(vec2(0.80, 0.60), vec2(-0.60, 0.80));
    let q_a = p * 1.45 + flow_dir * (t * 0.44);
    let q_b = (rot * p) * 2.10 - flow_dir * (t * 0.36);
    let vor = caustic_voronoi_ridge(q_a, t * 1.15);
    let w1 = sin(q_b.x * 2.8 + sin(q_b.y * 2.2 + t * 1.28));
    let w2 = cos(q_b.y * 2.6 - cos(q_b.x * 2.4 - t * 1.08));
    let interf = pow(clamp(1.0 - abs(w1 + w2) * 0.50, 0.0, 1.0), 3.6);
    return clamp(vor * 0.72 + interf * 0.42 + vor * interf * 0.65, 0.0, 1.5);
}

// Wave 16 P32: Dual-layer analytical refracted Voronoi/interference caustics evaluated at
// 3 chromatic RGB dispersion offsets (R: +0.024, G: 0.0, B: -0.024) driven by surface wave
// slope `n_ts.xy`, attenuated by shallow water depth (0.04..2.4 m) and Beer-Lambert transmittance.
fn chromatic_water_caustics(
    world_xz: vec2<f32>,
    flow_dir: vec2<f32>,
    t: f32,
    n_ts: vec3<f32>,
    depth_m: f32,
) -> vec3<f32> {
    let shallow_fade = smoothstep(0.04, 0.22, depth_m) * (1.0 - smoothstep(1.15, 2.40, depth_m));
    if (shallow_fade <= 1e-4) {
        return vec3(0.0);
    }
    let proj_depth = clamp(depth_m, 0.15, 1.80);
    let base_p = world_xz * 1.15 + n_ts.xy * (0.38 * proj_depth);
    let disp_vec = n_ts.xy * (0.85 + 0.35 * proj_depth) + flow_dir * 0.28;
    let c_r = caustic_dual_layer_web(base_p + disp_vec * 0.024, flow_dir, t);
    let c_g = caustic_dual_layer_web(base_p, flow_dir, t);
    let c_b = caustic_dual_layer_web(base_p - disp_vec * 0.024, flow_dir, t);
    let caustic_trans = exp(-vec3(0.42, 0.14, 0.065) * depth_m);
    return vec3(c_r, c_g, c_b) * shallow_fade * caustic_trans;
}

// Wave 16 P32: Multi-scale cellular bubble froth (0 extra texture taps) driven by breaking
// wave slope + oscillating shoreline run-up/backwash.
fn bubble_cell_ring(p: vec2<f32>) -> f32 {
    let cell = floor(p);
    let f = fract(p);
    var min_d = 8.0;
    for (var oy: i32 = -1; oy <= 1; oy = oy + 1) {
        for (var ox: i32 = -1; ox <= 1; ox = ox + 1) {
            let g = vec2(f32(ox), f32(oy));
            let h = hash22(cell + g);
            let center = g + vec2(0.18) + 0.64 * h;
            min_d = min(min_d, length(center - f));
        }
    }
    return smoothstep(0.18, 0.46, min_d);
}

fn cellular_bubble_foam(
    world_xz: vec2<f32>,
    flow_dir: vec2<f32>,
    t: f32,
    break_slope: f32,
    wave_lap: f32,
) -> f32 {
    let p_coarse = world_xz * 4.8 + flow_dir * (t * 0.48);
    let p_fine = world_xz * 12.6 - flow_dir * (t * 0.72) + vec2(3.1, -1.9);
    let froth_web = bubble_cell_ring(p_coarse) * 0.58 + bubble_cell_ring(p_fine) * 0.42;
    let energy = clamp(smoothstep(0.14, 0.52, break_slope) * 0.85 + wave_lap * 0.45, 0.0, 1.0);
    return smoothstep(0.34, 0.78, froth_web * (0.55 + 0.65 * energy)) * energy;
}

// P18 Subnautica 2: Analytical Henyey-Greenstein scattering phase function (0 texture taps).
fn henyey_greenstein_phase(cos_theta: f32, g: f32) -> f32 {
    let g2 = g * g;
    let denom = max(1.0 + g2 - 2.0 * g * cos_theta, 1e-4);
    return (1.0 - g2) / (12.56637061 * pow(denom, 1.5));
}

// Dual-lobe water volume in-scattering: forward-peaked marine suspension (g = +0.72)
// blended with fine mineral backscatter (g = -0.25), normalized around isotropic 1/(4*PI).
fn dual_lobe_water_inscatter(cos_theta: f32) -> f32 {
    let fwd = henyey_greenstein_phase(cos_theta, 0.72);
    let back = henyey_greenstein_phase(cos_theta, -0.25);
    let phase = mix(back, fwd, 0.68);
    return clamp(phase * 12.56637061, 0.35, 2.85);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);

    let t = globals.time % 3600.0;
    let uv_scale = select(0.25, water.flow_params.w, water.flow_params.w > 0.001);
    let flow_len = length(water.flow_params.xy);
    let flow_dir = select(vec2(0.85, 0.52), water.flow_params.xy / max(flow_len, 1e-5), flow_len > 1e-4);
    let flow_speed = water.flow_params.z;
    let normal_strength = select(0.65, water.wave_params.x, water.wave_params.x > 0.001);

    let world_xz = in.world_position.xz;
    let base_uv = world_xz * uv_scale;
    // Dual counter-scrolling flow-aligned wave bands
    let uv_a = base_uv + flow_dir * (t * flow_speed);
    let rot = mat2x2(vec2(0.866, 0.5), vec2(-0.5, 0.866));
    let uv_b = (rot * base_uv) * 1.43 - flow_dir * (t * flow_speed * 0.74);

    let n_a = unpack_bc5_normal(textureSample(water_normal_map, water_normal_sampler, uv_a).rg);
    let n_b = unpack_bc5_normal(textureSample(water_normal_map, water_normal_sampler, uv_b).rg);
    let n_ts = normalize(vec3((n_a.xy + n_b.xy) * normal_strength, max(n_a.z * n_b.z, 1e-3)));

    // Wave 5A P9: Ring-1 toroidal shallow-water wake coupling (0 extra texture taps!).
    let is_pool = water.shallow_color.a > 0.005 && water.shallow_color.a < 0.05;
    var continuum_wake_h = 0.0;
    var continuum_wake_grad = vec2(0.0, 0.0);
    var continuum_wake_foam = 0.0;
    var continuum_pore_wet = 0.0;
    @if(RING1_CONTINUUM_WATER) {
        let pitch = max(continuum_meta.scale_params.x, 0.05);
        let center_c = continuum_sample_bilinear(world_xz);
        let h_px = continuum_sample_bilinear(world_xz + vec2(pitch, 0.0)).z;
        let h_nx = continuum_sample_bilinear(world_xz - vec2(pitch, 0.0)).z;
        let h_pz = continuum_sample_bilinear(world_xz + vec2(0.0, pitch)).z;
        let h_nz = continuum_sample_bilinear(world_xz - vec2(0.0, pitch)).z;
        let nrm_scale = continuum_meta.scale_params.y;
        continuum_wake_h = center_c.z;
        continuum_wake_grad = vec2(h_px - h_nx, h_pz - h_nz) * (nrm_scale / (2.0 * pitch));
        let slope_mag = length(continuum_wake_grad);
        continuum_wake_foam = smoothstep(0.08, 0.42, slope_mag + abs(center_c.w) * 0.35)
            * continuum_meta.scale_params.z;
        continuum_pore_wet = clamp(center_c.y, 0.0, 1.0) * continuum_meta.scale_params.w;
    } @else {
        // Live Ring-1 wake energy envelope driven through `water.wave_params.w` above baseline
        // (`0.35` natural water, `0.05` architectural/glacial pool; identically `0.0` at rest!).
        let rest_w = select(0.35, 0.05, is_pool);
        let wake_env = clamp((water.wave_params.w - rest_w) * 1.65, 0.0, 1.0);
        if wake_env > 0.001 {
            let k1 = sin(world_xz.x * 3.4 + world_xz.y * 2.1 - t * 4.2);
            let k2 = cos(world_xz.x * 2.3 - world_xz.y * 3.7 - t * 3.6);
            continuum_wake_h = wake_env * 0.018 * (k1 + k2);
            continuum_wake_grad = vec2(k2 * 0.14, -k1 * 0.14) * wake_env;
            continuum_wake_foam = smoothstep(0.45, 0.95, abs(k1 * k2)) * wake_env * 0.22;
        }
    }

    // Map tangent-space wave normal + shallow-water wake slope + crisp analytical capillary
    // micro-ripples onto horizontal water plane (+Y up) with zero extra texture taps.
    // Architectural pools damp coarse river waves (`0.22x`) so the basin reads as a taut
    // architectural mirror with fine multi-frequency capillary shimmer rather than lumpy waves.
    let cap_a = sin(world_xz.x * 9.6 + world_xz.y * 6.2 + t * 1.85);
    let cap_b = cos(world_xz.x * 7.1 - world_xz.y * 11.4 - t * 1.45);
    let cap_c = sin(world_xz.x * 16.4 - world_xz.y * 13.8 + t * 2.40);
    let cap_slope = select(
        vec2(0.0),
        vec2(cap_a * 0.022 + cap_c * 0.011, cap_b * 0.022 - cap_c * 0.011),
        is_pool,
    );
    let wave_xy = n_ts.xy * select(1.0, 0.22, is_pool);
    let wave_z = select(n_ts.z, mix(1.0, n_ts.z, 0.22), is_pool);
    let base_n = normalize(pbr.world_normal);
    let world_n = normalize(vec3(
        base_n.x + wave_xy.x - continuum_wake_grad.x + cap_slope.x,
        max(base_n.y * wave_z, 0.25),
        base_n.z - wave_xy.y - continuum_wake_grad.y + cap_slope.y,
    ));
    pbr.N = world_n;

    // Measure water column depth via prepass_depth of underwater bed
    var water_depth = 1.15;
    @if(DEPTH_PREPASS) {
        let bed_depth = prepass_depth(in.position, 0u);
        if bed_depth > 0.0 {
            let bed_world = position_ndc_to_world(frag_coord_to_ndc(vec4(in.position.xy, bed_depth, 1.0)));
            let dy = max(in.world_position.y - bed_world.y, 0.0);
            let dist = length(in.world_position.xyz - bed_world);
            water_depth = select(dy, dist * 0.65, dy < 0.001 && dist > 0.01);
        }
    }
    water_depth = max(water_depth + continuum_wake_h, 0.0);

    // P18 Subnautica 2: Physical wavelength-dependent Beer-Lambert RGB optical extinction
    // + analytical dual-lobe Henyey-Greenstein forward/back water volume in-scattering (0 extra taps).
    let ndotv = max(dot(world_n, pbr.V), 0.001);
    let sin2_refract = (1.0 - ndotv * ndotv) * (1.0 / (1.333 * 1.333));
    let cos_refract = sqrt(max(1.0 - sin2_refract, 0.20));
    let absorb_scale = select(1.0, water.deep_color.a, water.deep_color.a > 0.01);
    let optical_depth = water_depth * (absorb_scale / max(cos_refract, 0.45));
    let extinction_rgb = select(vec3(0.42, 0.14, 0.065), vec3(0.72, 0.34, 0.22), is_pool);
    let transmittance = exp(-extinction_rgb * optical_depth);

    let light_down = normalize(vec3(-0.32, -0.84, -0.44) - world_n * 0.22);
    let hg_cos = clamp(dot(pbr.V, light_down), -1.0, 1.0);
    let hg_inscatter = dual_lobe_water_inscatter(hg_cos);
    let depth_scatter = mix(water.deep_color.rgb, water.shallow_color.rgb, exp(-optical_depth * 0.48));
    let volume_scatter = depth_scatter * (0.72 + 0.28 * hg_inscatter);

    // Shallow UV refraction
    let refract_str = select(0.04, water.wave_params.y, water.wave_params.y > 0.0);
    var refracted_bed = water.shallow_color.rgb * (0.85 + 0.15 * n_ts.x);
    @if(VIEW_TRANSMISSION_TEXTURE) {
        let screen_uv = in.position.xy / view.viewport.zw;
        let refract_uv = clamp(
            screen_uv + world_n.xz * refract_str * clamp(water_depth * 0.9, 0.05, 1.0),
            vec2(0.001),
            vec2(0.999),
        );
        refracted_bed = textureSample(view_transmission_texture, view_transmission_sampler, refract_uv).rgb;
    }

    let caustics_rgb = chromatic_water_caustics(world_xz, flow_dir, t, n_ts, water_depth);
    let sun_caustic_factor = clamp(0.45 + 0.55 * max(dot(world_n, -light_down), 0.0), 0.25, 1.0);
    let shore_wet_dark = 1.0 - continuum_pore_wet * 0.26 * smoothstep(0.34, 0.0, water_depth);
    let natural_caustic_bed = select(
        caustics_rgb * (vec3(0.28, 0.34, 0.38) * sun_caustic_factor * (vec3(0.45) + 0.55 * refracted_bed)),
        vec3(0.0),
        is_pool,
    );
    let water_body = (refracted_bed * shore_wet_dark + natural_caustic_bed) * transmittance
        + volume_scatter * (vec3(1.0) - transmittance);

    // Schlick Fresnel
    let f0 = select(0.02, water.wave_params.z, water.wave_params.z > 0.0);
    let fresnel = f0 + (1.0 - f0) * pow(1.0 - ndotv, 5.0);

    // Animated shoreline / pier foam (depth < 0.28 m) + organically warped wet-bank feather +
    // Wave 16 P32 multi-scale cellular bubble froth & thin-water backwash meniscus sheen.
    // Architectural pools & fountains pass `shallow_color.a` in `(0.005, 0.05)` to opt out of
    // muddy river-bank foam & depth-fade edge clipping while retaining dual-ripple wave shimmer.
    let shore_warp = (foam_noise(world_xz * 1.15) - 0.5) * 0.14
                   + (foam_noise(world_xz * 2.9 + vec2(4.1, -2.7)) - 0.5) * 0.06;
    let organic_depth = max(water_depth + shore_warp, 0.0);
    let foam_limit = select(0.28, water.shallow_color.a, water.shallow_color.a > 0.01);
    let shore_factor = smoothstep(foam_limit, 0.02, organic_depth);
    let wave_lap = 0.5 + 0.5 * sin(organic_depth * 24.0 - t * 2.6 + n_ts.x * 4.0);
    let break_slope = length(continuum_wake_grad) + length(n_ts.xy) * 0.42;
    let bubble_froth = cellular_bubble_foam(world_xz, flow_dir, t, break_slope, wave_lap);
    let f_tex = foam_noise(world_xz * 3.8 + flow_dir * (t * 0.55)) * 0.65
              + foam_noise(world_xz * 9.5 - flow_dir * (t * 0.85)) * 0.35;
    let foam_mask = smoothstep(0.42, 0.78, f_tex + wave_lap * 0.35) * shore_factor;
    let crest_froth = bubble_froth * max(shore_factor, smoothstep(0.24, 0.62, break_slope) * 0.75);
    let wet_splash = smoothstep(0.085, 0.0, organic_depth) * (0.24 + 0.22 * f_tex);
    let foam = select(
        clamp(
            foam_mask * (0.68 + 0.48 * bubble_froth)
                + crest_froth * 0.48
                + wet_splash
                + continuum_wake_foam,
            0.0,
            1.0,
        ),
        clamp(continuum_wake_foam * (0.45 + 0.30 * bubble_froth), 0.0, 0.65),
        is_pool,
    );

    // Thin-water shoreline backwash meniscus sheen (`organic_depth < 0.09 m`) boosting wet
    // shoreline grazing reflectance on natural water (disabled on architectural pools).
    let backwash_film = select(
        smoothstep(0.09, 0.012, organic_depth) * smoothstep(0.0, 0.008, organic_depth),
        0.0,
        is_pool,
    );
    let meniscus_sheen = backwash_film * (0.45 + 0.55 * wave_lap) * (1.0 - foam * 0.65);

    // Deep dark architectural charcoal-slate/teal diffuse base (`luminance ~0.02-0.048`) so bright
    // sky diffuse never washes reflecting basins pale grey, while preserving crisp submerged
    // dark-stone Beer-Lambert visibility + delicate prismatic RGB caustics at steep viewing angles.
    let pool_deep_base = vec3(0.008, 0.020, 0.026);
    let pool_shallow_base = vec3(0.018, 0.044, 0.052);
    let pool_tint = mix(pool_shallow_base, pool_deep_base, clamp(1.0 - transmittance.g, 0.15, 0.92));
    let pool_caustic = caustics_rgb * vec3(0.014, 0.022, 0.028) * smoothstep(0.10, 0.60, ndotv) * transmittance;
    let pool_albedo = clamp(
        mix(water_body * 0.42, pool_tint, 0.62) + pool_caustic,
        vec3(0.004, 0.010, 0.014),
        vec3(0.032, 0.054, 0.062),
    );

    let foam_albedo = vec3(0.84, 0.86, 0.85);
    let final_albedo = select(mix(water_body, foam_albedo, foam * 0.78), pool_albedo, is_pool);
    let base_alpha = clamp(mix(0.42 + 0.52 * (1.0 - transmittance.r), 0.96, fresnel * 0.6 + foam * 0.75), 0.18, 0.98);
    let raw_vertex_feather = clamp(pbr.material.base_color.a, 0.0, 1.0);
    let vertex_feather = smoothstep(0.06, 0.94, clamp(raw_vertex_feather + shore_warp * 1.35, 0.0, 1.0));
    let edge_feather = smoothstep(0.0, 0.18, organic_depth) * vertex_feather;
    let natural_alpha = clamp(base_alpha * mix(0.08 * vertex_feather, 1.0, edge_feather) + foam * 0.24 * edge_feather, 0.0, 0.98);
    // Steep viewing angles stay semi-translucent (`~0.56-0.66`) to reveal submerged dark stone bed
    // via Beer-Lambert absorption; grazing angles rise smoothly toward an opaque dark mirror (`0.96`).
    let pool_alpha = clamp(
        mix(0.54 + 0.22 * (1.0 - transmittance.r), 0.96, clamp(fresnel * 1.45, 0.0, 1.0)),
        0.54,
        0.97,
    );
    let alpha = select(natural_alpha, pool_alpha, is_pool);

    pbr.material.base_color = vec4(final_albedo, alpha);
    pbr.material.perceptual_roughness = select(
        clamp(mix(0.06, 0.72, foam) - meniscus_sheen * 0.04, 0.025, 0.85),
        0.026,
        is_pool,
    );
    // Calibrated dielectric water reflectance (`F0 ~ 0.021` at normal incidence, rising cleanly
    // at grazing angles) + wet backwash meniscus grazing sheen on natural shorelines.
    pbr.material.reflectance = select(
        vec3(clamp(0.48 + fresnel * (0.52 + meniscus_sheen * 0.42) + meniscus_sheen * 0.14, 0.0, 1.0)),
        vec3(clamp(0.36 + fresnel * 0.28, 0.0, 0.68)),
        is_pool,
    );
    pbr.material.clearcoat = select(meniscus_sheen * (0.28 + 0.52 * fresnel), 0.45, is_pool);
    pbr.material.clearcoat_perceptual_roughness = select(mix(0.10, 0.028, meniscus_sheen), 0.020, is_pool);

    var lit_color = apply_pbr_lighting(pbr);
    if is_pool {
        // Grazing Fresnel architectural mirror: high-contrast reflection of surrounding courtyard
        // tree canopies, warm stone facades, and clear sky pockets + delicate capillary sparkle,
        // scaled strictly by live PBR radiance so dusk/night stays dark and physically grounded (0 extra taps).
        let refl = reflect(-pbr.V, world_n);
        let refl_xz = world_xz + refl.xz * (3.8 / max(refl.y, 0.16));
        let canopy_coarse = foam_noise(refl_xz * 0.34);
        let canopy_detail = foam_noise(refl_xz * 0.92 + vec2(3.7, -2.1));
        let canopy_mask = smoothstep(0.26, 0.70, canopy_coarse * 0.68 + canopy_detail * 0.32);
        let sky_opening = smoothstep(0.18, 0.56, refl.y) * smoothstep(0.42, 0.78, canopy_mask);
        let foliage_refl = mix(
            vec3(0.016, 0.044, 0.036),
            vec3(0.095, 0.118, 0.072),
            smoothstep(0.35, 0.78, canopy_detail),
        );
        let sky_refl = mix(vec3(0.18, 0.28, 0.42), vec3(0.36, 0.54, 0.78), smoothstep(0.28, 0.72, refl.y));
        let courtyard_refl = mix(foliage_refl, sky_refl, sky_opening);

        let cap_ridge = pow(clamp(1.0 - abs(cap_a - cap_b) * 0.58, 0.0, 1.0), 16.0)
            * (0.55 + 0.45 * smoothstep(0.20, 0.90, cap_c));
        let ripple_sparkle = cap_ridge * smoothstep(0.03, 0.34, fresnel) * (0.30 + 0.70 * sky_opening);

        let lit_luma = dot(lit_color.rgb, vec3(0.2126, 0.7152, 0.0722));
        let live_energy = clamp(lit_luma * 4.2, 0.0, 1.35);
        let mirror_w = clamp(smoothstep(0.02, 0.42, fresnel) * 0.78 + (1.0 - ndotv) * 0.14, 0.04, 0.86);
        let deep_floor = lit_color.rgb * mix(0.68, 0.40, fresnel);
        let spec_glint = max(lit_color.rgb - vec3(0.24), vec3(0.0));
        let mirror_rgb = mix(deep_floor, courtyard_refl * live_energy, mirror_w)
            + spec_glint
            + vec3(0.92, 0.96, 1.00) * (ripple_sparkle * live_energy * 0.38);
        lit_color = vec4(mirror_rgb, lit_color.a);
    }

    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, lit_color);
    return out;
}
