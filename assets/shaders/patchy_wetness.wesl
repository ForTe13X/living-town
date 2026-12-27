// `v33` Report 48 Layer 3 Live Bevy 0.20.1 MaterialExtension (`PatchyWetnessMaterial`).
//
// Translates Report 48's verified bimodal patchy rain-puddle shader directly into real-time
// Bevy 0.20.1 PBR:
// - Outside puddles (~70-75%): preserves crisp damp 2K Megascans cobblestone/flagstone/concrete
//   roughness (0.28..0.82) and full 3-octave Scharr tangent-space normal relief (NO flooded ice rink!).
// - Inside puddles (~25-30%, pooling naturally where low-frequency world noise intersects
//   depressed mortar crevices / slab valleys from our baked 1K depth map):
//     * Water-absorbed darkened albedo (0.36..0.44x)
//     * Mirror water meniscus roughness (0.022..0.032)
//     * Flattened upward water normal + subtle animated raindrop concentric micro-ripples
//     * Crisp Schlick Fresnel reflection of sky, 2400K marquee bulbs, streetlamps & dawn sun!
import bevy_pbr::render::pbr_fragment::pbr_input_from_standard_material;

@if(PREPASS_PIPELINE)
import bevy_pbr::{
    prepass::io::{VertexOutput, FragmentOutput},
    deferred::functions::deferred_output,
};
@else
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::globals,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct PatchyWetnessParams {
    // `.x` = global wetness [0..1], `.y` = puddle threshold (~0.52..0.64),
    // `.z` = world noise freq (~0.34), `.w` = puddle albedo dark mult (~0.40).
    wet_params: vec4<f32>,
    // `.x` = puddle roughness (~0.022), `.y` = damp stone min roughness (~0.30),
    // `.z` = Fresnel specular glint boost (~0.28), `.w` = rain ripple strength (~0.014).
    specular_params: vec4<f32>,
    // `.rgb` = ambient/marquee/dawn grazing reflection tint, `.a` = crevice depth weight (~0.44).
    reflect_tint: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> u_wet: PatchyWetnessParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var depth_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var depth_sampler: sampler;

struct ContinuumPuddleMeta {
    // x = origin_cell_x, y = origin_cell_z, z = grid_n, w = enabled_flag
    origin_and_grid: vec4<i32>,
    // x = cell_pitch_m, y = wake_normal_scale, z = ripple_shimmer_scale, w = pore_wet_darkening
    scale_params: vec4<f32>,
};

@if(RING1_CONTINUUM_PUDDLES)
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var<storage, read> continuum_cells: array<vec4<f32>>;
@if(RING1_CONTINUUM_PUDDLES)
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var<uniform> continuum_meta: ContinuumPuddleMeta;

@if(RING1_CONTINUUM_PUDDLES)
fn puddle_continuum_read_cell(gx: i32, gz: i32) -> vec4<f32> {
    let n_i = continuum_meta.origin_and_grid.z;
    if (n_i <= 0 || continuum_meta.origin_and_grid.w == 0) {
        return vec4<f32>(0.0);
    }
    let ox = continuum_meta.origin_and_grid.x;
    let oz = continuum_meta.origin_and_grid.y;
    if (gx < ox || gx >= ox + n_i || gz < oz || gz >= oz + n_i) {
        return vec4<f32>(0.0);
    }
    let tx = u32(((gx % n_i) + n_i) % n_i);
    let tz = u32(((gz % n_i) + n_i) % n_i);
    let idx = tz * u32(n_i) + tx;
    if (idx >= arrayLength(&continuum_cells)) {
        return vec4<f32>(0.0);
    }
    return continuum_cells[idx];
}

@if(RING1_CONTINUUM_PUDDLES)
fn puddle_continuum_sample_bilinear(world_xz: vec2<f32>) -> vec4<f32> {
    let pitch = max(continuum_meta.scale_params.x, 0.05);
    let fx = world_xz.x / pitch - 0.5;
    let fz = world_xz.y / pitch - 0.5;
    let gx0 = i32(floor(fx));
    let gz0 = i32(floor(fz));
    let ux = fx - f32(gx0);
    let uz = fz - f32(gz0);
    let c00 = puddle_continuum_read_cell(gx0, gz0);
    let c10 = puddle_continuum_read_cell(gx0 + 1, gz0);
    let c01 = puddle_continuum_read_cell(gx0, gz0 + 1);
    let c11 = puddle_continuum_read_cell(gx0 + 1, gz0 + 1);
    return mix(mix(c00, c10, ux), mix(c01, c11, ux), uz);
}

// Report 59 cross-vendor bit-exact u32 PCG hash (99.98% NVIDIA 4090 / AMD 8060S parity!).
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

fn value_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2(1.0, 0.0));
    let c = hash21(i + vec2(0.0, 1.0));
    let d = hash21(i + vec2(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn fbm_puddle(p: vec2<f32>) -> f32 {
    var acc = 0.0;
    var amp = 0.54;
    var freq = 1.0;
    let rot = mat2x2(vec2(0.80, -0.60), vec2(0.60, 0.80));
    var q = p;
    for (var i = 0; i < 4; i = i + 1) {
        acc += amp * value_noise(q * freq);
        q = rot * q + vec2(11.7, 5.3);
        freq *= 2.06;
        amp *= 0.48;
    }
    return acc;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);

    let wetness = clamp(u_wet.wet_params.x, 0.0, 1.0);
    var puddle_mask = 0.0;
    var continuum_ripple_energy = 0.0;
    if wetness > 0.01 {
        let world_xz = in.world_position.xz;
        let up_n = normalize(pbr.world_normal);
        // Gate puddle accumulation to upward-facing pavement/roads/plazas so shared concrete walls
        // receive authentic rain-damp darkening & sheen without horizontal puddle rings.
        let upward = smoothstep(0.55, 0.85, up_n.y);
        let macro_n = fbm_puddle(world_xz * max(u_wet.wet_params.z, 0.05));
        // `.r` holds inverted depth (0.0 = raised granite crown, 1.0 = deep mortar valley)
        let crevice_depth = textureSample(depth_tex, depth_sampler, in.uv).r;
        let crevice_w = select(0.42, u_wet.reflect_tint.a, u_wet.reflect_tint.a > 0.01);

        var continuum_wake_grad = vec2<f32>(0.0);
        var continuum_pore_wet = 0.0;
        @if(RING1_CONTINUUM_PUDDLES) {
            if continuum_meta.origin_and_grid.w != 0 && continuum_meta.origin_and_grid.z > 0 {
                let pitch = max(continuum_meta.scale_params.x, 0.05);
                let center_c = puddle_continuum_sample_bilinear(world_xz);
                let h_px = puddle_continuum_sample_bilinear(world_xz + vec2<f32>(pitch, 0.0)).z;
                let h_nx = puddle_continuum_sample_bilinear(world_xz - vec2<f32>(pitch, 0.0)).z;
                let h_pz = puddle_continuum_sample_bilinear(world_xz + vec2<f32>(0.0, pitch)).z;
                let h_nz = puddle_continuum_sample_bilinear(world_xz - vec2<f32>(0.0, pitch)).z;
                continuum_wake_grad = vec2<f32>(h_px - h_nx, h_pz - h_nz)
                    * (continuum_meta.scale_params.y / (2.0 * pitch));
                continuum_pore_wet = clamp(center_c.y * continuum_meta.scale_params.w, 0.0, 1.0);
                continuum_ripple_energy = clamp(
                    (length(continuum_wake_grad) * 1.4 + abs(center_c.w) * 0.55)
                        * continuum_meta.scale_params.z,
                    0.0,
                    1.0,
                );
            }
        }

        let puddle_field = macro_n * 0.68 + crevice_depth * crevice_w;
        let thresh = u_wet.wet_params.y;
        // Naturally feathered water-meniscus puddle boundary + capillary moisture halo (no binary ink blots).
        puddle_mask = smoothstep(thresh, thresh + 0.085, puddle_field) * wetness * upward;
        let capillary_rim =
            smoothstep(thresh - 0.11, thresh + 0.025, puddle_field) * wetness * upward;
        let damp_mask =
            clamp(max(wetness * (0.76 + 0.24 * macro_n), continuum_pore_wet * 0.94), 0.0, 1.0);

        // 1. Physical Angström porous wet darkening + chroma deepening, with an asphalt floor
        //    preventing already-dark road tarmac from crushing to `#040608` black blobs.
        let puddle_dark = clamp(u_wet.wet_params.w, 0.18, 0.74);
        let stone_dark = mix(0.48, 0.34, capillary_rim * 0.68 + crevice_depth * 0.32);
        let raw_dark_mult = mix(1.0, mix(stone_dark, puddle_dark, puddle_mask), damp_mask);
        let base_luma = dot(pbr.material.base_color.rgb, vec3(0.2126, 0.7152, 0.0722));
        let asphalt_floor_w = smoothstep(0.14, 0.025, base_luma);
        let dark_mult = mix(raw_dark_mult, max(raw_dark_mult, 0.56), asphalt_floor_w);
        let deepened_rgb = mix(
            pbr.material.base_color.rgb,
            pow(max(pbr.material.base_color.rgb, vec3(0.0001)), vec3(1.12)),
            damp_mask * (0.85 - 0.45 * asphalt_floor_w),
        );
        let wet_rgb = max(deepened_rgb * dark_mult, vec3(0.026, 0.028, 0.031) * asphalt_floor_w);
        pbr.material.base_color = vec4(wet_rgb, pbr.material.base_color.a);

        // 2. Tactile damp stone/asphalt satin sheen outside vs mirror-smooth water meniscus inside puddles.
        let damp_rough = clamp(
            pbr.material.perceptual_roughness * mix(1.0, mix(0.88, 0.68, asphalt_floor_w), damp_mask)
                - capillary_rim * 0.05,
            mix(u_wet.specular_params.y, 0.30, asphalt_floor_w),
            0.95,
        );
        pbr.material.perceptual_roughness = mix(damp_rough, u_wet.specular_params.x, puddle_mask);
        pbr.material.reflectance = mix(vec3(mix(0.28, 0.42, asphalt_floor_w)), vec3(0.96), puddle_mask);

        // 3. Flattened water meniscus normal + animated raindrop concentric ripples + live Ring-1 footfall wakes!
        let ripple_amp = u_wet.specular_params.w * puddle_mask;
        var meniscus_n = up_n;
        if ripple_amp > 0.0005 || length(continuum_wake_grad) > 0.0005 {
            var delta_xz = -continuum_wake_grad * puddle_mask;
            if ripple_amp > 0.0005 {
                // `mesh_view_bindings::globals` (`@binding(11)`) is only bound in forward passes,
                // never in `pbr_prepass_pipeline`; deferred prepass gets live wave wakes from
                // `continuum_cells` plus crisp micro-ripple facets without binding 11.
                @if(PREPASS_PIPELINE)
                let t = 1.35;
                @else
                let t = (globals.time % 3600.0) * 2.4;
                let cell = floor(world_xz * 1.45);
                let local = fract(world_xz * 1.45) - vec2(0.5, 0.5);
                let phase = fract(t * 0.35 + hash21(cell) * 7.1);
                let r = length(local);
                let ring = sin((r - phase * 0.65) * 34.0) * exp(-r * 6.5) * (1.0 - phase);
                let dir = local / max(r, 0.02);
                delta_xz += dir * (ring * ripple_amp);
            }
            meniscus_n = normalize(up_n + vec3(delta_xz.x, 0.0, delta_xz.y));
        }
        pbr.N = normalize(mix(pbr.N, meniscus_n, smoothstep(0.12, 0.88, puddle_mask) * 0.98));
    }

    @if(PREPASS_PIPELINE) {
        return deferred_output(in, pbr);
    } @else {
        var out: FragmentOutput;
        out.color = apply_pbr_lighting(pbr);

        // Forward DX12 fallback: crisp Schlick Fresnel grazing sky/streetlamp reflection strictly
        // inside actual puddle pools (zero flat constant milky glare on non-puddle stone).
        let mirror_mask = smoothstep(0.18, 0.85, puddle_mask);
        if mirror_mask > 0.005 {
            let ndotv = max(dot(pbr.N, pbr.V), 0.001);
            let fresnel = 0.02 + 0.98 * pow(1.0 - ndotv, 5.0);
            let mirror_weight = fresnel * (1.0 + continuum_ripple_energy * 0.45);
            let glint =
                u_wet.reflect_tint.rgb * (mirror_weight * mirror_mask * u_wet.specular_params.z);
            out.color = vec4(out.color.rgb + glint, out.color.a);
        }

        out.color = main_pass_post_lighting_processing(pbr, out.color);
        return out;
    }
}
