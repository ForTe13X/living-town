import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::{view, lights},
    pbr_fragment::pbr_input_from_vertex_output,
    pbr_functions::{apply_pbr_lighting, calculate_tbn_mikktspace, main_pass_post_lighting_processing},
    pbr_types::STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var dry_color: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var dry_normal: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var dry_arm: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var litter_color: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var litter_normal: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var litter_arm: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var silt_color: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(7) var silt_normal: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(8) var silt_arm: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(9) var grass_color: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(10) var ground_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(11) var grass_normal: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(12) var grass_arm: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(13) var<uniform> shore: ShorePalette;
@group(constants::MATERIAL_BIND_GROUP) @binding(14) var<uniform> soil_params: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(15) var<storage, read> continuum_cells: array<vec4<f32>>;
@group(constants::MATERIAL_BIND_GROUP) @binding(16) var<uniform> continuum_meta: ContinuumSoilMeta;
@group(constants::MATERIAL_BIND_GROUP) @binding(17) var<uniform> soil_weather_season: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(18) var<uniform> seasonal_turf_tint: vec4<f32>;

struct ShorePalette {
    deep: vec4<f32>,
    shallow: vec4<f32>,
    silt: vec4<f32>,
    grass: vec4<f32>,
};

struct ContinuumSoilMeta {
    // x = origin_cell_x, y = origin_cell_z, z = grid_n, w = enabled_flag
    origin_and_grid: vec4<i32>,
    // x = cell_pitch_m, y = granular_normal_scale, z = wake_normal_scale, w = pore_wet_darkening
    scale_params: vec4<f32>,
};

fn soil_continuum_read_cell(gx: i32, gz: i32) -> vec4<f32> {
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

fn soil_continuum_sample_bilinear(world_xz: vec2<f32>) -> vec4<f32> {
    let pitch = max(continuum_meta.scale_params.x, 0.05);
    let fx = world_xz.x / pitch - 0.5;
    let fz = world_xz.y / pitch - 0.5;
    let gx0 = i32(floor(fx));
    let gz0 = i32(floor(fz));
    let ux = fx - f32(gx0);
    let uz = fz - f32(gz0);
    let c00 = soil_continuum_read_cell(gx0, gz0);
    let c10 = soil_continuum_read_cell(gx0 + 1, gz0);
    let c01 = soil_continuum_read_cell(gx0, gz0 + 1);
    let c11 = soil_continuum_read_cell(gx0 + 1, gz0 + 1);
    return mix(mix(c00, c10, ux), mix(c01, c11, ux), uz);
}

struct GroundLayer {
    albedo: vec3<f32>,
    height: f32,
    normal: vec3<f32>,
    ao_roughness: vec2<f32>,
};

// Report 59 cross-vendor bit-exact u32 PCG hash for terrain soil micro-tiling parity across NVIDIA & AMD.
fn pcg_u32(v: u32) -> u32 {
    let state = v * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn hash22(p: vec2<f32>) -> vec2<f32> {
    let ix = bitcast<u32>(i32(p.x));
    let iy = bitcast<u32>(i32(p.y));
    let h1 = pcg_u32(ix ^ pcg_u32(iy + 0x9e3779b9u));
    let h2 = pcg_u32(h1 ^ 0x85ebca6bu);
    return vec2<f32>(
        f32(h1 & 0x00ffffffu) * (1.0 / 16777216.0),
        f32(h2 & 0x00ffffffu) * (1.0 / 16777216.0),
    );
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

fn unpack_bc5_normal(rg: vec2<f32>) -> vec3<f32> {
    let xy = rg * 2.0 - 1.0;
    let z = sqrt(max(1.0 - dot(xy, xy), 0.0));
    return vec3(xy, z);
}

// P2 Chrominance Lock (Truth Tracks Rule #2): Rec.709 luminance & unit-luma chromaticity helpers.
fn rec709_luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn unit_luma_chroma(c: vec3<f32>) -> vec3<f32> {
    return c / max(rec709_luma(c), 1e-4);
}

// Strictly zero-mean luminance-only micro-detail modulation backed purely by integer PCG noise.
fn pcg_zero_mean_detail_luma(world_xz: vec2<f32>, layer_height: f32) -> f32 {
    let n_fine = value_noise(world_xz * 2.15 + vec2<f32>(31.7, -19.3)) - 0.5;
    let n_mid = value_noise(world_xz * 0.73 + vec2<f32>(-13.1, 27.9)) - 0.5;
    let h_centered = clamp(layer_height - 0.5, -0.5, 0.5);
    return clamp(0.11 * n_fine + 0.08 * n_mid + 0.09 * h_centered, -0.18, 0.18);
}

// Shared Ring 1-3 macro-chrominance field (linear RGB matched to distant_lod Ring 2/3 soil tints)
// synced with `seasonal_turf_tint` so close hex-tiled scans & outdoors grass match across all 4 seasons.
fn shared_ring123_macro_chroma(hw: vec4<f32>, macro_n: f32) -> vec3<f32> {
    let w_sum = max(hw.r + hw.g + hw.b + hw.a, 1e-5);
    let wn = hw / w_sum;
    let loam_ring = vec3<f32>(0.178, 0.147, 0.078);
    let litter_ring = vec3<f32>(0.043, 0.095, 0.030);
    let silt_ring = vec3<f32>(0.107, 0.156, 0.059);
    let summer_grass_ring = vec3<f32>(0.188, 0.262, 0.076);
    let tint_valid = dot(seasonal_turf_tint.rgb, vec3<f32>(1.0)) > 0.01;
    let tint_rgb = select(vec3<f32>(1.0), seasonal_turf_tint.rgb, tint_valid);
    let dormant_mix = clamp(seasonal_turf_tint.a, 0.0, 0.85);
    // Warm dormant olive/sage-ochre target for winter/late-autumn turf (never neutral concrete grey).
    let dormant_sage_ochre = vec3<f32>(0.198, 0.204, 0.112);
    let grass_ring = mix(summer_grass_ring * tint_rgb, dormant_sage_ochre, dormant_mix);
    let seasonal_litter = mix(litter_ring, vec3<f32>(0.102, 0.098, 0.058), dormant_mix * 0.55);
    let ring_base = loam_ring * wn.r + seasonal_litter * wn.g + silt_ring * wn.b + grass_ring * wn.a;
    let macro_tint = mix(vec3<f32>(0.94, 0.97, 0.90), vec3<f32>(1.08, 1.06, 0.97), macro_n);
    return ring_base * macro_tint;
}

// Mikkelsen / Heitz-Neyret simplex hex-tiling: computes 3 triangle vertices & barycentric weights.
struct HexCell {
    v1: vec2<f32>,
    v2: vec2<f32>,
    v3: vec2<f32>,
    w: vec3<f32>,
};

fn hex_grid(uv: vec2<f32>) -> HexCell {
    // Skew UV into equilateral triangle lattice (scale 3.464 = 2*sqrt(3))
    let p = uv * 3.4641016;
    let skew = vec2(p.x - 0.57735027 * p.y, 1.15470054 * p.y);
    let i = floor(skew);
    let f = fract(skew);
    let upper = step(f.x, f.y);
    let v1 = i;
    let v2 = i + vec2(1.0 - upper, upper);
    let v3 = i + vec2(1.0, 1.0);
    let w1 = 1.0 - max(f.x, f.y);
    let w2 = abs(f.x - f.y);
    let w3 = min(f.x, f.y);
    var weights = vec3(w1, w2, w3);
    // Sharpen blend slightly while keeping smooth transitions (exact cube avoids HLSL pow(0, 3) log2(0))
    let clamped_w = max(weights, vec3(0.0));
    weights = clamped_w * clamped_w * clamped_w;
    weights /= max(weights.x + weights.y + weights.z, 1e-6);
    return HexCell(v1, v2, v3, weights);
}

// Bounded 6-tap hex-tiled soil layer sample (3 diffuse hex taps + top-2 normal hex taps + 1 ARM tap).
// Worst-case fragment budget stays <= 16 taps/px across top-2 dominant splat layers + POM or cliff!
fn sample_soil_hex(
    diffuse: texture_2d<f32>,
    normal_map: texture_2d<f32>,
    arm: texture_2d<f32>,
    uv: vec2<f32>,
    du: vec2<f32>,
    dv: vec2<f32>,
    hex: HexCell,
) -> GroundLayer {
    let uv1 = uv + hash22(hex.v1);
    let uv2 = uv + hash22(hex.v2);
    let uv3 = uv + hash22(hex.v3);

    let c1 = textureSampleGrad(diffuse, ground_sampler, uv1, du, dv);
    let c2 = textureSampleGrad(diffuse, ground_sampler, uv2, du, dv);
    let c3 = textureSampleGrad(diffuse, ground_sampler, uv3, du, dv);

    let w = hex.w;
    var n_uv_a = uv1;
    var n_uv_b = uv2;
    var nw_a = w.x;
    var nw_b = w.y;
    if w.z > nw_a {
        if nw_a >= nw_b {
            n_uv_b = n_uv_a;
            nw_b = nw_a;
        }
        n_uv_a = uv3;
        nw_a = w.z;
    } else if w.z > nw_b {
        n_uv_b = uv3;
        nw_b = w.z;
    }
    let nw_sum = max(nw_a + nw_b, 1e-6);
    let n1 = unpack_bc5_normal(textureSampleGrad(normal_map, ground_sampler, n_uv_a, du, dv).rg);
    let n2 = unpack_bc5_normal(textureSampleGrad(normal_map, ground_sampler, n_uv_b, du, dv).rg);
    let n_blend = normalize(n1 * (nw_a / nw_sum) + n2 * (nw_b / nw_sum));

    let ao_r = textureSampleGrad(arm, ground_sampler, uv, du, dv).rg;
    let color_h = c1 * w.x + c2 * w.y + c3 * w.z;
    return GroundLayer(color_h.rgb, color_h.a, n_blend, ao_r);
}

fn sample_splat_layer(
    layer_idx: u32,
    uv: vec2<f32>,
    du: vec2<f32>,
    dv: vec2<f32>,
    hex: HexCell,
    roadside: f32,
) -> GroundLayer {
    if layer_idx == 0u {
        var loam = sample_soil_hex(dry_color, dry_normal, dry_arm, uv, du, dv, hex);
        // Lift dry topsoil out of near-black charcoal under overcast dawn light.
        loam.albedo *= vec3(1.18, 1.06, 0.86);
        return loam;
    }
    if layer_idx == 1u {
        var litter = sample_soil_hex(litter_color, litter_normal, litter_arm, uv, du, dv, hex);
        litter.albedo *= vec3(1.12, 1.08, 0.98);
        return litter;
    }
    if layer_idx == 2u {
        var silt = sample_soil_hex(silt_color, silt_normal, silt_arm, uv, du, dv, hex);
        silt.albedo *= vec3(1.04, 1.02, 0.96);
        return silt;
    }
    let grass_scale = max(shore.grass.w, 0.1);
    let grass_uv = uv * grass_scale;
    let grass_hex = hex_grid(grass_uv);
    var turf = sample_soil_hex(
        grass_color,
        grass_normal,
        grass_arm,
        grass_uv,
        du * grass_scale,
        dv * grass_scale,
        grass_hex,
    );
    let tint_valid = dot(seasonal_turf_tint.rgb, vec3<f32>(1.0)) > 0.01;
    let tint_rgb = select(vec3<f32>(1.0), seasonal_turf_tint.rgb, tint_valid);
    let dormant_mix = clamp(seasonal_turf_tint.a, 0.0, 0.85);
    turf.albedo *= shore.grass.rgb * vec3(1.02, 1.10, 0.94) * tint_rgb;
    if dormant_mix > 0.001 {
        let t_luma = rec709_luma(turf.albedo);
        let dormant_target = vec3<f32>(t_luma * 1.08, t_luma * 1.06, t_luma * 0.66);
        turf.albedo = mix(turf.albedo, dormant_target, dormant_mix);
    }
    if roadside > 0.0 {
        turf.normal = normalize(vec3(turf.normal.xy * (1.0 - 0.46 * roadside), turf.normal.z));
        turf.albedo *= 1.0 - 0.06 * roadside;
    }
    return turf;
}

// Bounded POM: max 3 march steps + 1 initial tap = <= 4 taps (reuses prev_h, zero redundant tap).
fn parallax_offset_uv(
    height_tex: texture_2d<f32>,
    uv: vec2<f32>,
    du: vec2<f32>,
    dv: vec2<f32>,
    view_ts: vec3<f32>,
    steps: i32,
    depth_scale: f32,
) -> vec2<f32> {
    let n_steps = clamp(steps, 1, 3);
    let layer_step = 1.0 / f32(n_steps);
    let dir = view_ts.xy / max(view_ts.z, 0.25) * depth_scale;
    let delta_uv = dir * layer_step;

    var cur_uv = uv;
    var cur_depth = 0.0;
    var h_sample = 1.0 - textureSampleGrad(height_tex, ground_sampler, cur_uv, du, dv).a;
    var prev_h = h_sample;

    for (var i = 0; i < n_steps; i++) {
        if cur_depth >= h_sample {
            break;
        }
        prev_h = h_sample;
        cur_uv -= delta_uv;
        cur_depth += layer_step;
        h_sample = 1.0 - textureSampleGrad(height_tex, ground_sampler, cur_uv, du, dv).a;
    }

    let prev_uv = cur_uv + delta_uv;
    let after_depth = h_sample - cur_depth;
    let before_depth = prev_h - (cur_depth - layer_step);
    let denom = after_depth - before_depth;
    let weight = select(0.5, clamp(after_depth / denom, 0.0, 1.0), abs(denom) > 1e-5);
    return mix(cur_uv, prev_uv, weight);
}

// Single-axis triplanar rock PBR fetch (3 taps: color + normal + ARM).
fn sample_cliff_axis(
    uv: vec2<f32>,
    dx: vec2<f32>,
    dy: vec2<f32>,
) -> GroundLayer {
    let c = textureSampleGrad(dry_color, ground_sampler, uv, dx, dy);
    let n = unpack_bc5_normal(textureSampleGrad(dry_normal, ground_sampler, uv, dx, dy).rg);
    let a = textureSampleGrad(dry_arm, ground_sampler, uv, dx, dy).rg;
    return GroundLayer(c.rgb, c.a, n, a);
}

fn cliff_axis_world_normal(n_ts: vec3<f32>, axis: u32, wn: vec3<f32>) -> vec3<f32> {
    if axis == 0u {
        return vec3(0.0, n_ts.y, n_ts.x) * sign(wn.x);
    }
    if axis == 1u {
        return vec3(n_ts.x, 0.0, n_ts.y) * sign(wn.y);
    }
    return vec3(n_ts.x, n_ts.y, 0.0) * sign(wn.z);
}

// Wave 16 P31a — `@EvaFrise` `FT DistantGrass v2`-inspired single-noise distant lush grass.
// Driven purely by our integer-PCG `value_noise` basis (`0` extra texture samplers, zero float sin-hash):
// - Tangent-projected virtual blade-height parallax (`0.12..0.22 m`) with clump density & root-to-tip micro-AO (`0.68..1.08`).
// - Seamless FG->Mid->BG envelope (`5..18 m` undergrowth fill -> `18..95 m` full lush relief -> `95..165 m` anti-shimmer taper).
// - Synchronized rolling gust waves (`world_xz.x * 0.43 + world_xz.y * 0.31 - wind_t * 1.4`) matching `grass_wind.wesl`.
// - Directional blade-tip normal tilt + live PBR radiance-gated sun-facing backlit translucency.
struct FtDistantGrassResult {
    albedo_tint: vec3<f32>,
    micro_ao: f32,
    roughness_delta: f32,
    normal_tilt_xz: vec2<f32>,
    tip_factor: f32,
    sss_weight: f32,
    strength: f32,
};

fn ft_distant_grass_eval(
    world_xz: vec2<f32>,
    wn: vec3<f32>,
    view_dir: vec3<f32>,
    cam_dist: f32,
    world_px_size: f32,
    grass_splat: f32,
    rock_blend: f32,
    arid_mask: f32,
    shore_dist: f32,
    snow_cover: f32,
    rut_dep: f32,
    puddle_w: f32,
    roadside: f32,
    wind_time_raw: f32,
) -> FtDistantGrassResult {
    let neutral = FtDistantGrassResult(
        vec3<f32>(1.0),
        1.0,
        0.0,
        vec2<f32>(0.0),
        0.5,
        0.0,
        0.0,
    );

    // Gate strictly on grassy terrain (`hw.a > 0.15`) and suppress cleanly on cliffs,
    // submerged/tidal beds, arid rock/desert, deep snow, crushed ruts, and standing puddles.
    let turf_mask = smoothstep(0.15, 0.56, grass_splat);
    let slope_keep = smoothstep(0.62, 0.86, wn.y) * (1.0 - smoothstep(0.08, 0.42, rock_blend));
    let dry_bank_keep = smoothstep(0.35, 2.2, shore_dist);
    let arid_keep = 1.0 - clamp(arid_mask, 0.0, 1.0);
    let snow_keep = 1.0 - smoothstep(0.28, 0.72, snow_cover);
    let surface_keep = (1.0 - 0.75 * clamp(rut_dep, 0.0, 1.0)) * (1.0 - smoothstep(0.15, 0.65, puddle_w));
    let habitat_mask = turf_mask * slope_keep * dry_bank_keep * arid_keep * snow_keep * surface_keep;

    // Seamless FG -> Mid -> BG distance envelope & anti-shimmer filter:
    // - 5..18 m: gentle undergrowth depth right beneath Ring-1 instanced grass tufts
    // - 18..95 m: full lush distant grass parallax relief & tuft silhouette grain
    // - 95..165 m: smooth anti-shimmer attenuation of high-frequency spatial grain
    let fg_fill = smoothstep(5.0, 18.0, cam_dist);
    let mid_bloom = smoothstep(16.0, 36.0, cam_dist);
    let far_grain_keep = 1.0 - smoothstep(95.0, 165.0, cam_dist);
    let far_macro_keep = 1.0 - smoothstep(175.0, 310.0, cam_dist);
    let nyquist_keep = 1.0 - smoothstep(0.11, 0.24, world_px_size);

    let base_ramp = mix(0.36 * fg_fill, 1.0, mid_bloom);
    let detail_strength = habitat_mask * base_ramp * far_grain_keep * nyquist_keep;
    let macro_strength = habitat_mask * base_ramp * far_macro_keep;
    if macro_strength <= 0.001 {
        return neutral;
    }

    // Wrapped continuous wind clock (strictly bounded `[0, 3600)` per G4, phase-locked to `grass_wind.wesl`).
    let wind_t = max(wind_time_raw, 0.0) % 3600.0;
    let gust_phase = world_xz.x * 0.43 + world_xz.y * 0.31 - wind_t * 1.4;
    let ripple_phase = world_xz.x * 1.13 - world_xz.y * 0.89 + wind_t * (1.4 * 1.6);
    let macro_wind_band = value_noise(world_xz * 0.048 - vec2<f32>(wind_t * 0.11, wind_t * 0.08));
    let gust_wave = (sin(gust_phase) * 0.65 + sin(ripple_phase) * 0.35) * (0.62 + 0.38 * macro_wind_band);
    let wind_dir_xz = vec2<f32>(0.8111, 0.5849);

    // Clump-modulated virtual blade canopy height (`0.12..0.22 m`), trimmed gently at verges & winter dormancy.
    let dormant_mix = clamp(seasonal_turf_tint.a, 0.0, 0.85);
    let clump_n = value_noise(world_xz * 0.55 + vec2<f32>(7.3, -4.1));
    let lawn_trim = mix(1.0, 0.64, clamp(roadside, 0.0, 1.0));
    let season_h = mix(1.0, 0.74, dormant_mix);
    let blade_height_m = mix(0.12, 0.22, clump_n) * lawn_trim * season_h;

    // Tangent-projected view-ray parallax offset through the virtual grass canopy.
    let ndotv_raw = clamp(dot(wn, view_dir), 0.0, 1.0);
    let ndotv = max(ndotv_raw, 0.24);
    let v_tan = view_dir - wn * dot(view_dir, wn);
    let ray_step_xz = -v_tan.xz * min(blade_height_m / ndotv, blade_height_m * 2.5);
    let wind_lean_xz = wind_dir_xz * (gust_wave * blade_height_m * 0.42);

    // Single-noise (`value_noise`) multi-slice virtual blade stratification (`0` extra texture taps).
    let tuft_scale = 3.35;
    let p_mid = world_xz + ray_step_xz * 0.5 + wind_lean_xz * 0.45;
    let p_tip = world_xz + ray_step_xz + wind_lean_xz;
    let h_root = value_noise(world_xz * tuft_scale);
    let h_mid = value_noise(p_mid * tuft_scale + vec2<f32>(3.1, -2.7));
    let h_tip = value_noise(p_tip * tuft_scale + vec2<f32>(3.1, -2.7));
    let fine_grain = value_noise(p_tip * 6.7 + vec2<f32>(-11.4, 6.2));
    let grain_mix = mix(0.5, fine_grain, far_grain_keep * nyquist_keep);

    // Volumetric parallax height-slice intersection: grazing rays catch sunlit tips; steep rays expose root thatch.
    let raw_tip = clamp(h_tip * 0.50 + h_mid * 0.28 + grain_mix * 0.22, 0.0, 1.0);
    let grazing_canopy = (1.0 - ndotv_raw) * 0.24;
    let parallax_relief = (h_tip - h_root) * 0.46;
    let tip_factor = clamp(raw_tip + grazing_canopy + parallax_relief, 0.0, 1.0);

    // Root-to-tip micro-AO (`0.68..1.08`) blended smoothly by `detail_strength` (+ gentle macro clump modulation).
    let raw_micro_ao = mix(0.68, 1.08, smoothstep(0.12, 0.88, tip_factor));
    let macro_ao = mix(0.92, 1.04, 0.5 * clump_n + 0.5 * macro_wind_band);
    let micro_ao = mix(mix(1.0, macro_ao, macro_strength * 0.65), raw_micro_ao, detail_strength);

    // Root-to-tip lush chroma lift synced to `seasonal_turf_tint` + rolling meadow wind streaks.
    let root_chroma = vec3<f32>(0.84, 0.87, 0.80);
    let tip_chroma = mix(vec3<f32>(1.05, 1.11, 0.91), vec3<f32>(1.09, 1.04, 0.88), dormant_mix);
    let blade_tint = mix(root_chroma, tip_chroma, smoothstep(0.15, 0.88, tip_factor));
    let gust_luma_streak = 1.0 + gust_wave * 0.055 * macro_strength;
    let albedo_tint = mix(vec3<f32>(1.0), blade_tint, detail_strength * 0.78) * gust_luma_streak;

    // Directional blade-tip normal tilt: synchronized rolling gust wave + micro tuft crown relief.
    let gust_tilt_xz = vec2<f32>(gust_wave * 0.36, gust_wave * 0.26) * macro_strength;
    let tuft_tilt_xz = vec2<f32>(h_tip - h_root, h_mid - h_root) * (0.40 * detail_strength);
    let normal_tilt_xz = gust_tilt_xz + tuft_tilt_xz;

    // Subtle cuticle tip sheen vs matte root thatch roughness shift.
    let roughness_delta = mix(0.06, -0.10, tip_factor) * detail_strength
        - max(gust_wave, 0.0) * 0.04 * macro_strength;

    return FtDistantGrassResult(
        albedo_tint,
        micro_ao,
        roughness_delta,
        normal_tilt_xz,
        tip_factor,
        macro_strength,
        max(detail_strength, macro_strength),
    );
}

@fragment
fn fragment(vertex: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_vertex_output(vertex, is_front, false);
    pbr.material.flags |= STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
    let tbn = calculate_tbn_mikktspace(pbr.world_normal, vertex.world_tangent);

    let lod_bias = exp2(view.mip_bias);
    var uv = vertex.uv;
    let du = dpdx(uv) * lod_bias;
    let dv = dpdy(uv) * lod_bias;

    // Precompute triplanar & distant-grass screen-space derivatives in uniform control flow (DXC/SPIR-V safe).
    let cliff_scale = select(0.35, soil_params.w, soil_params.w > 0.01);
    let wp = vertex.world_position.xyz * cliff_scale;
    let dwp_x = dpdx(wp) * lod_bias;
    let dwp_y = dpdy(wp) * lod_bias;
    let world_px_size = max(length(dpdx(vertex.world_position.xz)), length(dpdy(vertex.world_position.xz)));

    var weights = max(vertex.color - vec4(0.003), vec4(0.0));
    weights /= max(dot(weights, vec4(1.0)), 1e-6);

    // Gently feather multi-layer terrain boundaries (sand <-> grass <-> loam) using
    // world-space value noise to break up rigid diagonal tile stair-stepping.
    let edge_xz = vertex.world_position.xz;
    let w_peak = max(max(weights.r, weights.g), max(weights.b, weights.a));
    if w_peak < 0.97 {
        let edge_n = (0.62 * value_noise(edge_xz * 0.68) + 0.38 * value_noise(edge_xz * 1.95 + vec2(5.7, -11.3)) - 0.5) * 0.30;
        let edge_m = (value_noise(edge_xz * 1.15 + vec2(-8.1, 3.4)) - 0.5) * 0.24;
        weights = max(
            vec4(
                select(0.0, weights.r + edge_n, weights.r > 0.005),
                select(0.0, weights.g - edge_m, weights.g > 0.005),
                select(0.0, weights.b + edge_m, weights.b > 0.005),
                select(0.0, weights.a - edge_n, weights.a > 0.005),
            ),
            vec4(0.0),
        );
        weights /= max(dot(weights, vec4(1.0)), 1e-6);
    }

    // Select only top-2 dominant splat weights (pruning sub-5% minor channels to cap taps <= 16/px).
    var idx0: u32 = 0u;
    var w0: f32 = weights.r;
    var idx1: u32 = 1u;
    var w1: f32 = weights.g;
    if w1 > w0 {
        let ti = idx0;
        idx0 = idx1;
        idx1 = ti;
        let tw = w0;
        w0 = w1;
        w1 = tw;
    }
    if weights.b > w0 {
        idx1 = idx0;
        w1 = w0;
        idx0 = 2u;
        w0 = weights.b;
    } else if weights.b > w1 {
        idx1 = 2u;
        w1 = weights.b;
    }
    if weights.a > w0 {
        idx1 = idx0;
        w1 = w0;
        idx0 = 3u;
        w0 = weights.a;
    } else if weights.a > w1 {
        idx1 = 3u;
        w1 = weights.a;
    }
    let has_second = w1 > 0.05;
    if has_second {
        let inv_top2 = 1.0 / max(w0 + w1, 1e-6);
        w0 *= inv_top2;
        w1 *= inv_top2;
    } else {
        w0 = 1.0;
        w1 = 0.0;
    }

    // Slope & altitude masks computed up front so POM is skipped on cliffs and pure cliffs skip ground taps.
    let wn = normalize(pbr.world_normal);
    let alt_m = vertex.world_position.y;
    let highland_mask = smoothstep(380.0, 620.0, alt_m);
    let alpine_rock_mask = smoothstep(1050.0, 1480.0, alt_m);
    let cliff_start = mix(0.78, 0.86, highland_mask);
    let cliff_end = mix(0.56, 0.62, highland_mask);
    let cliff_mask = smoothstep(cliff_start, cliff_end, wn.y);
    let cliff_active = cliff_mask > 0.02 || (highland_mask > 0.01 && weights.r > 0.75);
    let rock_blend = max(cliff_mask, highland_mask * smoothstep(0.72, 0.92, weights.r) * 0.88);
    let pure_cliff = cliff_active && rock_blend >= 0.96;

    // Zoom-faded Parallax Occlusion Mapping: skipped when zoomed out (>= 1.15), on cliffs, or outside primary layer.
    let zoom = max(soil_params.x, 0.4);
    let pom_steps = i32(round(soil_params.y));
    let pom_depth = max(soil_params.z, 0.0);
    let pom_fade = smoothstep(1.15, 0.85, zoom);
    if !cliff_active && pom_steps >= 1 && pom_fade > 0.01 && pom_depth > 0.0005 && w0 > 0.50 {
        let view_ts = vec3(dot(pbr.V, tbn[0]), dot(pbr.V, tbn[1]), dot(pbr.V, tbn[2]));
        let eff_depth = pom_depth * pom_fade;
        if idx0 == 3u {
            let gs = max(shore.grass.w, 0.1);
            uv = parallax_offset_uv(grass_color, uv * gs, du * gs, dv * gs, view_ts, pom_steps, eff_depth) / gs;
        } else if idx0 == 1u {
            uv = parallax_offset_uv(litter_color, uv, du, dv, view_ts, pom_steps, eff_depth);
        } else if idx0 == 2u {
            uv = parallax_offset_uv(silt_color, uv, du, dv, view_ts, pom_steps, eff_depth);
        } else {
            uv = parallax_offset_uv(dry_color, uv, du, dv, view_ts, pom_steps, eff_depth);
        }
    }

    var ground = GroundLayer(vec3(0.45), 0.5, vec3(0.0, 0.0, 1.0), vec2(1.0, 0.9));
    var hw = vec4<f32>(0.0);

    if !pure_cliff {
        let hex = hex_grid(uv);
        let roadside = vertex.uv_b.y;
        let layer0 = sample_splat_layer(idx0, uv, du, dv, hex, roadside);
        var hw0 = 1.0;
        var hw1 = 0.0;
        if has_second {
            let layer1 = sample_splat_layer(idx1, uv, du, dv, hex, roadside);
            let splat_contrast = 0.22;
            let s0 = w0 + layer0.height * splat_contrast;
            let s1 = w1 + layer1.height * splat_contrast;
            let s_max = max(s0, s1);
            let b0 = max(s0 - (s_max - splat_contrast), 0.0);
            let b1 = max(s1 - (s_max - splat_contrast), 0.0);
            let b_inv = 1.0 / max(b0 + b1, 1e-6);
            hw0 = b0 * b_inv;
            hw1 = b1 * b_inv;
            ground = GroundLayer(
                layer0.albedo * hw0 + layer1.albedo * hw1,
                layer0.height * hw0 + layer1.height * hw1,
                normalize(layer0.normal * hw0 + layer1.normal * hw1),
                layer0.ao_roughness * hw0 + layer1.ao_roughness * hw1,
            );
        } else {
            ground = layer0;
        }

        if idx0 == 0u { hw.r += hw0; } else if idx0 == 1u { hw.g += hw0; } else if idx0 == 2u { hw.b += hw0; } else { hw.a += hw0; }
        if has_second {
            if idx1 == 0u { hw.r += hw1; } else if idx1 == 1u { hw.g += hw1; } else if idx1 == 2u { hw.b += hw1; } else { hw.a += hw1; }
        }
    } else {
        hw = weights;
    }

    // P2 Chrominance Lock: strictly zero-mean delta-L micro-detail modulation + shared Ring 1-3
    // macro-chrominance blend so close terrain tiles match mid/far horizon soil chroma seamlessly
    // without mip/distance chromaticity drift (pure integer PCG hash, zero extra texture taps).
    let world_xz = vertex.world_position.xz;
    let macro_n = 0.65 * value_noise(world_xz * 0.031) + 0.35 * value_noise(world_xz * 0.097 + vec2(17.3, -9.1));
    let cam_dist = length(view.world_position.xyz - vertex.world_position.xyz);
    let macro_rgb = shared_ring123_macro_chroma(hw, macro_n);
    let macro_luma = max(rec709_luma(macro_rgb), 1e-4);
    let macro_chroma = macro_rgb / macro_luma;
    let scan_luma = max(rec709_luma(ground.albedo), 1e-4);
    let scan_chroma = ground.albedo / scan_luma;
    let ring_blend = smoothstep(26.0, 132.0, cam_dist);
    let chroma_lock = mix(0.24, 0.90, ring_blend);
    let locked_chroma = unit_luma_chroma(mix(scan_chroma, macro_chroma, chroma_lock));
    let base_luma = mix(scan_luma, macro_luma, smoothstep(52.0, 140.0, cam_dist) * 0.42);
    let macro_luma_mod = 1.0 + (macro_n - 0.5) * 0.14;
    let micro_fade = smoothstep(140.0, 18.0, cam_dist);
    let detail_luma = pcg_zero_mean_detail_luma(world_xz, ground.height);
    let final_luma = max(base_luma * macro_luma_mod * (1.0 + detail_luma * micro_fade), 0.0);
    ground.albedo = locked_chroma * final_luma;
    ground.ao_roughness.y = clamp(ground.ao_roughness.y + (macro_n - 0.5) * 0.10, 0.15, 0.99);

    let arid_rock_mask = smoothstep(0.32, 0.72, hw.r + hw.b) * (1.0 - smoothstep(0.08, 0.36, hw.a)) * smoothstep(135.0, 260.0, alt_m) * (1.0 - alpine_rock_mask);
    let n_mapped = tbn * ground.normal;
    var world_n = select(wn, normalize(n_mapped), dot(n_mapped, n_mapped) > 1e-8);

    // v18 golden wind-rippled inland erg sand & terracotta badlands floor (strictly >135 m & inland so lowland cities are untouched).
    let shore_dist = vertex.uv_b.x;
    let desert_sand_mask = smoothstep(0.28, 0.72, hw.b)
        * smoothstep(7.0, 14.0, shore_dist)
        * smoothstep(135.0, 220.0, alt_m)
        * (1.0 - alpine_rock_mask);
    if desert_sand_mask > 0.001 {
        let ripple = sin(world_xz.x * 2.6 + world_xz.y * 1.15 + macro_n * 4.5);
        let erg_albedo = mix(vec3(0.76, 0.52, 0.28), vec3(0.88, 0.68, 0.42), 0.5 + 0.5 * ripple);
        ground.albedo = mix(ground.albedo, erg_albedo * (0.90 + 0.14 * macro_n), desert_sand_mask * 0.86);
        ground.ao_roughness.y = mix(ground.ao_roughness.y, 0.84, desert_sand_mask * 0.65);
        world_n = normalize(mix(world_n, normalize(wn + vec3(ripple * 0.11, 0.0, ripple * 0.05)), desert_sand_mask * 0.55));
    }

    // v18 warm terracotta redrock mesa floor & canyon strata tint on arid barren highland terrain (>135 m, <1050 m).
    let mesa_floor_mask = arid_rock_mask * smoothstep(0.45, 0.85, hw.r + hw.b * 0.65) * smoothstep(6.0, 14.0, shore_dist);
    if mesa_floor_mask > 0.001 {
        let dip_m = alt_m * 0.24 + vertex.world_position.x * 0.011 - vertex.world_position.z * 0.0045 + macro_n * 2.4;
        let band = 0.5 + 0.5 * sin(dip_m * 6.28318);
        let redrock_flat = mix(vec3(0.72, 0.36, 0.21), vec3(0.88, 0.60, 0.36), band);
        ground.albedo = mix(ground.albedo, redrock_flat * (0.86 + 0.20 * macro_n), mesa_floor_mask * 0.72);
    }

    // Cliff sampling gated behind `cliff_mask > 0.02` with single-tap distant fallback (zoom > 1.15).
    // Worst-case cliff rim: 0 (POM) + <= 12 (ground top-2 hex) + <= 4 (cliff) = <= 16 taps/px.
    // Pure cliff (`rock_blend >= 0.96`): 0 (POM) + 0 (ground) + <= 6 (2-axis triplanar) = <= 6 taps/px.
    if cliff_active {
        let aw = abs(wn);
        let aw2 = aw * aw;
        let tri_w = aw2 * aw2;
        let tri_norm = tri_w / max(tri_w.x + tri_w.y + tri_w.z, 1e-6);

        // Identify top-2 triplanar projection axes.
        var ax0: u32 = 0u;
        var tw0: f32 = tri_norm.x;
        var uv0 = wp.zy;
        var dx0 = dwp_x.zy;
        var dy0 = dwp_y.zy;

        var ax1: u32 = 1u;
        var tw1: f32 = tri_norm.y;
        var uv1 = wp.xz;
        var dx1 = dwp_x.xz;
        var dy1 = dwp_y.xz;

        if tw1 > tw0 {
            let ta = ax0; ax0 = ax1; ax1 = ta;
            let tw = tw0; tw0 = tw1; tw1 = tw;
            let tu = uv0; uv0 = uv1; uv1 = tu;
            let tdx = dx0; dx0 = dx1; dx1 = tdx;
            let tdy = dy0; dy0 = dy1; dy1 = tdy;
        }
        if tri_norm.z > tw0 {
            ax1 = ax0; tw1 = tw0; uv1 = uv0; dx1 = dx0; dy1 = dy0;
            ax0 = 2u; tw0 = tri_norm.z; uv0 = wp.xy; dx0 = dwp_x.xy; dy0 = dwp_y.xy;
        } else if tri_norm.z > tw1 {
            ax1 = 2u; tw1 = tri_norm.z; uv1 = wp.xy; dx1 = dwp_x.xy; dy1 = dwp_y.xy;
        }

        let primary_cliff = sample_cliff_axis(uv0, dx0, dy0);
        var cliff_base = primary_cliff.albedo;
        var cliff_wn_delta = cliff_axis_world_normal(primary_cliff.normal, ax0, wn);
        var cliff_ar = primary_cliff.ao_roughness;

        if zoom <= 1.15 && tw1 > 0.08 {
            let inv_t2 = 1.0 / max(tw0 + tw1, 1e-6);
            let k0 = tw0 * inv_t2;
            let k1 = tw1 * inv_t2;
            if pure_cliff {
                let sec_cliff = sample_cliff_axis(uv1, dx1, dy1);
                cliff_base = cliff_base * k0 + sec_cliff.albedo * k1;
                cliff_wn_delta = cliff_wn_delta * k0 + cliff_axis_world_normal(sec_cliff.normal, ax1, wn) * k1;
                cliff_ar = cliff_ar * k0 + sec_cliff.ao_roughness * k1;
            } else {
                let sec_col = textureSampleGrad(dry_color, ground_sampler, uv1, dx1, dy1).rgb;
                cliff_base = cliff_base * k0 + sec_col * k1;
            }
        }

        // 3D dipping geological rock strata (tilted ~9 deg along E-W tectonic axis).
        let dip_coord = alt_m * 0.24 + vertex.world_position.x * 0.011 - vertex.world_position.z * 0.0045 + macro_n * 2.4;
        let strata_fine = 0.5 + 0.5 * sin(dip_coord * 6.28318);
        let strata_bold = 0.5 + 0.5 * sin(dip_coord * 1.85 + 0.9);
        let strata = mix(0.88 + 0.12 * sin(alt_m * 5.5 + macro_n * 3.0), 0.76 + 0.26 * strata_fine * (0.65 + 0.35 * strata_bold), highland_mask);

        // Lithological rock palette: lowland loam-grey -> canyon buff limestone -> redrock terracotta -> alpine crystalline granite.
        let lowland_rock = vec3(0.62, 0.60, 0.56);
        let canyon_limestone = mix(vec3(0.58, 0.52, 0.43), vec3(0.74, 0.67, 0.56), strata_bold);
        let redrock_sandstone = mix(vec3(0.68, 0.32, 0.19), vec3(0.84, 0.54, 0.32), strata_fine);
        let alpine_granite = mix(vec3(0.36, 0.38, 0.41), vec3(0.64, 0.65, 0.67), strata_bold);
        var lith_tint = mix(lowland_rock, canyon_limestone, highland_mask);
        lith_tint = mix(lith_tint, redrock_sandstone, arid_rock_mask * 0.88);
        lith_tint = mix(lith_tint, alpine_granite, alpine_rock_mask);
        let cliff_albedo = cliff_base * lith_tint * strata * mix(1.0, 1.38, highland_mask);
        let cliff_n = normalize(wn + cliff_wn_delta * 0.88);

        ground.albedo = mix(ground.albedo, cliff_albedo, rock_blend);
        ground.ao_roughness = mix(ground.ao_roughness, vec2(cliff_ar.x, clamp(cliff_ar.y, 0.68, 0.94)), rock_blend);
        world_n = normalize(mix(world_n, cliff_n, rock_blend));
    }

    // Physical altitude- and slope-gated alpine snowline & glacial firn (strictly 0.0 below 1,360 m).
    var total_snow_cover = 0.0;
    let snow_alt = smoothstep(1360.0, 1690.0, alt_m);
    if snow_alt > 0.001 {
        let snow_slope = smoothstep(0.68, 0.88, wn.y);
        let high_firn = smoothstep(2050.0, 2320.0, alt_m) * smoothstep(0.46, 0.70, wn.y) * 0.55;
        let snow_w = clamp(snow_alt * snow_slope + high_firn, 0.0, 1.0);
        total_snow_cover = max(total_snow_cover, snow_w);
        let snow_albedo = mix(vec3(0.80, 0.86, 0.94), vec3(0.95, 0.97, 0.99), 0.35 + 0.65 * macro_n);
        ground.albedo = mix(ground.albedo, snow_albedo, snow_w);
        ground.ao_roughness = mix(ground.ao_roughness, vec2(0.96, 0.34), snow_w);
        world_n = normalize(mix(world_n, wn, snow_w * 0.65));
    }

    // Physical wet-shore darkening and organic mossy riparian tint along banks
    if shore_dist > 0.0 && shore_dist < 6.0 && hw.b > 0.25 {
        let bank_n = 0.6 * value_noise(world_xz * 0.21 + vec2(5.1, -3.7))
            + 0.4 * value_noise(world_xz * 0.53 - vec2(11.4, 8.2));
        let moss_w = smoothstep(5.8, 0.35, shore_dist) * smoothstep(0.28, 0.72, bank_n) * hw.b * 0.42;
        ground.albedo = mix(ground.albedo, ground.albedo * vec3(0.76, 0.96, 0.64), moss_w);
    }
    let exposed = smoothstep(0.0, 1.65, shore_dist);
    if exposed < 1.0 {
        let damp_band = smoothstep(0.0, 1.65, shore_dist);
        let wet_albedo = ground.albedo * mix(0.46, 1.0, damp_band);
        let wet_rough = mix(0.16, ground.ao_roughness.y, damp_band);
        if shore_dist < 0.0 {
            let deep_shallow = clamp((shore_dist + 2.8) / 2.2, 0.0, 1.0);
            let shallow_silt = clamp((shore_dist + 0.6) / 0.8, 0.0, 1.0);
            let water_tint = mix(shore.deep.rgb, shore.shallow.rgb, deep_shallow);
            let bed_tint = mix(water_tint, shore.silt.rgb, shallow_silt);
            ground.albedo = mix(bed_tint, wet_albedo, smoothstep(-0.6, 0.0, shore_dist));
        } else {
            ground.albedo = wet_albedo;
        }
        ground.ao_roughness.y = wet_rough;
        world_n = normalize(mix(normalize(mix(wn, world_n, 0.85)), world_n, exposed));
    }

    // Ring-1 toroidal continuum granular footprints/tire tracks + live rain wetness & soil puddles
    // (0 extra texture taps; pure storage buffer + integer PCG value noise).
    var continuum_cell = vec4<f32>(0.0);
    var continuum_wake_grad = vec2<f32>(0.0);
    var continuum_rut_dep = 0.0;
    if continuum_meta.origin_and_grid.w != 0 && continuum_meta.origin_and_grid.z > 0 {
        let pitch = max(continuum_meta.scale_params.x, 0.05);
        continuum_cell = soil_continuum_sample_bilinear(world_xz);
        let c_px = soil_continuum_sample_bilinear(world_xz + vec2<f32>(pitch, 0.0));
        let c_nx = soil_continuum_sample_bilinear(world_xz - vec2<f32>(pitch, 0.0));
        let c_pz = soil_continuum_sample_bilinear(world_xz + vec2<f32>(0.0, pitch));
        let c_nz = soil_continuum_sample_bilinear(world_xz - vec2<f32>(0.0, pitch));
        let inv_2p = 1.0 / (2.0 * pitch);
        let gran_grad = vec2<f32>(c_px.x - c_nx.x, c_pz.x - c_nz.x) * (continuum_meta.scale_params.y * inv_2p);
        continuum_wake_grad = vec2<f32>(c_px.z - c_nx.z, c_pz.z - c_nz.z) * (continuum_meta.scale_params.z * inv_2p);
        continuum_rut_dep = smoothstep(0.002, 0.028, -continuum_cell.x);
        let rut_rim = smoothstep(0.002, 0.018, continuum_cell.x);
        if continuum_rut_dep > 0.001 || rut_rim > 0.001 {
            ground.albedo *= (1.0 - 0.34 * continuum_rut_dep + 0.05 * rut_rim);
            ground.ao_roughness.x *= (1.0 - 0.24 * continuum_rut_dep);
            world_n = normalize(vec3<f32>(
                world_n.x - gran_grad.x,
                max(world_n.y, 0.25),
                world_n.z - gran_grad.y,
            ));
        }
    }

    // Lowland winter snow / cold-snap dusting (`soil_weather_season.z`), carved open by continuum tracks.
    let winter_snow = clamp(soil_weather_season.z, 0.0, 1.0);
    if winter_snow > 0.02 {
        let snow_n = 0.62 * value_noise(world_xz * 0.22 + vec2<f32>(4.3, -7.1))
            + 0.38 * value_noise(world_xz * 0.68 - vec2<f32>(12.1, 6.4));
        let dust_w = clamp(
            winter_snow * smoothstep(0.68, 0.90, wn.y) * (0.58 + 0.42 * snow_n) * (1.0 - 0.72 * continuum_rut_dep),
            0.0,
            0.88,
        );
        total_snow_cover = max(total_snow_cover, dust_w);
        let frost_albedo = mix(vec3<f32>(0.76, 0.81, 0.88), vec3<f32>(0.90, 0.93, 0.96), snow_n);
        ground.albedo = mix(ground.albedo, frost_albedo, dust_w);
        ground.ao_roughness.y = mix(ground.ao_roughness.y, 0.42, dust_w);
    }

    // Live rain wetness, squeezed pore-water sheen, and organic rain puddles on flat earth/turf.
    let rain_wetness = clamp(soil_weather_season.x, 0.0, 1.0);
    let puddle_cov = clamp(soil_weather_season.w, 0.0, 1.0);
    let pore_wet = clamp(continuum_cell.y * continuum_meta.scale_params.w, 0.0, 1.0);
    let eff_wet = clamp(max(rain_wetness, pore_wet * 0.85), 0.0, 1.0);
    var soil_puddle = 0.0;
    var soil_reflectance = mix(0.46, 0.29, exposed);
    if eff_wet > 0.01 && shore_dist >= 0.0 {
        let wet_var = 0.56 + 0.44 * macro_n;
        let damp_soil = clamp(eff_wet * wet_var, 0.0, 1.0);
        let puddle_n = 0.62 * value_noise(world_xz * 0.28 + vec2<f32>(3.7, -5.1))
            + 0.38 * value_noise(world_xz * 0.82 - vec2<f32>(9.3, 4.2));
        let thresh = mix(0.76, 0.54, puddle_cov);
        let flat_ground = smoothstep(0.84, 0.95, wn.y);
        soil_puddle = smoothstep(thresh, thresh + 0.14, puddle_n)
            * flat_ground
            * eff_wet
            * smoothstep(0.05, 0.28, puddle_cov)
            * (1.0 - hw.a * 0.35);

        let damp_dark = mix(1.0, mix(0.68, 0.46, soil_puddle), damp_soil);
        ground.albedo *= damp_dark;
        let damp_rough = mix(ground.ao_roughness.y, max(ground.ao_roughness.y * 0.52, 0.24), damp_soil);
        ground.ao_roughness.y = mix(damp_rough, 0.032, soil_puddle);
        soil_reflectance = mix(soil_reflectance, 0.78, max(soil_puddle, damp_soil * 0.32));
        if soil_puddle > 0.01 {
            let wake_n = normalize(vec3<f32>(
                wn.x - continuum_wake_grad.x,
                max(wn.y, 0.45),
                wn.z - continuum_wake_grad.y,
            ));
            world_n = normalize(mix(world_n, wake_n, soil_puddle * 0.92));
        }
    }

    // Single-noise FT DistantGrass v2 relief bridging Ring-1 grass cards into distant meadows (`0` extra texture taps).
    let arid_suppress = clamp(max(arid_rock_mask, max(desert_sand_mask, mesa_floor_mask)), 0.0, 1.0);
    let dg = ft_distant_grass_eval(
        world_xz,
        wn,
        pbr.V,
        cam_dist,
        world_px_size,
        hw.a,
        rock_blend,
        arid_suppress,
        shore_dist,
        total_snow_cover,
        continuum_rut_dep,
        soil_puddle,
        vertex.uv_b.y,
        soil_weather_season.y,
    );
    if dg.strength > 0.001 {
        ground.albedo *= dg.albedo_tint * mix(1.0, dg.micro_ao, 0.72);
        ground.ao_roughness.x = clamp(ground.ao_roughness.x * clamp(dg.micro_ao, 0.68, 1.04), 0.12, 1.08);
        ground.ao_roughness.y = clamp(ground.ao_roughness.y + dg.roughness_delta, 0.18, 0.99);
        world_n = normalize(vec3<f32>(
            world_n.x + dg.normal_tilt_xz.x,
            max(world_n.y, 0.25),
            world_n.z + dg.normal_tilt_xz.y,
        ));
    }

    pbr.material.base_color = vec4(ground.albedo, 1.0);
    pbr.material.perceptual_roughness = ground.ao_roughness.y;
    pbr.material.reflectance = vec3(soil_reflectance);
    pbr.diffuse_occlusion *= ground.ao_roughness.x;
    pbr.N = world_n;

    var result: FragmentOutput;
    var lit = apply_pbr_lighting(pbr);
    if dg.sss_weight > 0.001 {
        let lit_luma = rec709_luma(lit.rgb);
        let daylight_radiance_gate = smoothstep(0.015, 0.12, lit_luma);
        if daylight_radiance_gate > 0.001 {
            var sun_dir = normalize(vec3<f32>(0.42, 0.68, 0.60));
            if lights.n_directional_lights > 0u {
                let d_raw = lights.directional_lights[0].direction_to_light;
                if dot(d_raw, d_raw) > 1e-6 {
                    sun_dir = normalize(d_raw);
                }
            }
            let sun_elev_gate = smoothstep(0.01, 0.25, sun_dir.y);
            let v_dot_neg_l = clamp(dot(pbr.V, -sun_dir), 0.0, 1.0);
            let back_lobe = v_dot_neg_l * v_dot_neg_l * v_dot_neg_l;
            let view_grazing = 1.0 - clamp(dot(pbr.N, pbr.V), 0.0, 1.0);
            let wrap_ndotl = clamp(dot(pbr.N, sun_dir) * 0.6 + 0.4, 0.0, 1.0);
            let tint_valid = dot(seasonal_turf_tint.rgb, vec3<f32>(1.0)) > 0.01;
            let tint_rgb = select(vec3<f32>(1.0), seasonal_turf_tint.rgb, tint_valid);
            let dormant_mix = clamp(seasonal_turf_tint.a, 0.0, 0.85);
            let spring_summer_sss = vec3<f32>(0.58, 0.78, 0.20) * tint_rgb;
            let autumn_ochre_sss = vec3<f32>(0.82, 0.62, 0.24);
            let sss_chroma = mix(spring_summer_sss, autumn_ochre_sss, clamp(dormant_mix * 2.2, 0.0, 1.0));
            let season_sss_gain = 1.0 - smoothstep(0.28, 0.55, dormant_mix) * 0.65;
            let scatter = (back_lobe * 0.72 + view_grazing * view_grazing * wrap_ndotl * 0.34)
                * sun_elev_gate
                * daylight_radiance_gate
                * (0.35 + 0.65 * dg.tip_factor)
                * dg.sss_weight
                * season_sss_gain;
            let sss_glow = sss_chroma * (lit_luma * min(scatter, 0.42));
            lit = vec4<f32>(lit.rgb + sss_glow, lit.a);
        }
    }
    if soil_puddle > 0.01 {
        let ndotv = max(dot(pbr.N, pbr.V), 0.001);
        let fresnel = 0.04 + 0.96 * pow(1.0 - ndotv, 4.0);
        let sky_mirror = vec3<f32>(0.36, 0.43, 0.52) * ((0.16 + 0.84 * fresnel) * soil_puddle * 0.48);
        lit = vec4<f32>(lit.rgb + sky_mirror, lit.a);
    }
    result.color = main_pass_post_lighting_processing(pbr, lit);
    return result;
}
