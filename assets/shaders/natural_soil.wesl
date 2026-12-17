import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::view,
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

struct ShorePalette {
    deep: vec4<f32>,
    shallow: vec4<f32>,
    silt: vec4<f32>,
    grass: vec4<f32>,
};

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

fn blend_whiteout(n1: vec3<f32>, n2: vec3<f32>) -> vec3<f32> {
    return normalize(vec3(n1.xy + n2.xy, max(n1.z * n2.z, 1e-4)));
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

    let n1 = unpack_bc5_normal(textureSampleGrad(normal_map, ground_sampler, uv1, du, dv).rg);
    let n2 = unpack_bc5_normal(textureSampleGrad(normal_map, ground_sampler, uv2, du, dv).rg);
    let n3 = unpack_bc5_normal(textureSampleGrad(normal_map, ground_sampler, uv3, du, dv).rg);

    let a1 = textureSampleGrad(arm, ground_sampler, uv1, du, dv).rg;
    let a2 = textureSampleGrad(arm, ground_sampler, uv2, du, dv).rg;
    let a3 = textureSampleGrad(arm, ground_sampler, uv3, du, dv).rg;

    let w = hex.w;
    let color_h = c1 * w.x + c2 * w.y + c3 * w.z;
    let n_blend = normalize(n1 * w.x + n2 * w.y + n3 * w.z);
    let ao_r = a1 * w.x + a2 * w.y + a3 * w.z;
    return GroundLayer(color_h.rgb, color_h.a, n_blend, ao_r);
}

fn parallax_offset_uv(
    height_tex: texture_2d<f32>,
    uv: vec2<f32>,
    du: vec2<f32>,
    dv: vec2<f32>,
    view_ts: vec3<f32>,
    steps: i32,
    depth_scale: f32,
) -> vec2<f32> {
    let n_steps = clamp(steps, 1, 12);
    let layer_step = 1.0 / f32(n_steps);
    let dir = view_ts.xy / max(view_ts.z, 0.25) * depth_scale;
    let delta_uv = dir * layer_step;

    var cur_uv = uv;
    var cur_depth = 0.0;
    var h_sample = 1.0 - textureSampleGrad(height_tex, ground_sampler, cur_uv, du, dv).a;

    for (var i = 0; i < n_steps; i++) {
        if cur_depth >= h_sample {
            break;
        }
        cur_uv -= delta_uv;
        cur_depth += layer_step;
        h_sample = 1.0 - textureSampleGrad(height_tex, ground_sampler, cur_uv, du, dv).a;
    }

    let prev_uv = cur_uv + delta_uv;
    let after_depth = h_sample - cur_depth;
    let before_depth = (1.0 - textureSampleGrad(height_tex, ground_sampler, prev_uv, du, dv).a) - (cur_depth - layer_step);
    let denom = after_depth - before_depth;
    let weight = select(0.5, clamp(after_depth / denom, 0.0, 1.0), abs(denom) > 1e-5);
    return mix(cur_uv, prev_uv, weight);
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

    // Zoom-faded Parallax Occlusion Mapping (active when zoom <= 1.3 and pom_steps >= 1)
    let zoom = max(soil_params.x, 0.4);
    let pom_steps = i32(round(soil_params.y));
    let pom_depth = max(soil_params.z, 0.0);
    let pom_fade = smoothstep(1.32, 0.95, zoom);
    if pom_steps >= 1 && pom_fade > 0.01 && pom_depth > 0.0005 {
        let view_ts = vec3(dot(pbr.V, tbn[0]), dot(pbr.V, tbn[1]), dot(pbr.V, tbn[2]));
        let eff_depth = pom_depth * pom_fade;
        if weights.a >= max(max(weights.r, weights.g), weights.b) {
            let gs = max(shore.grass.w, 0.1);
            uv = parallax_offset_uv(grass_color, uv * gs, du * gs, dv * gs, view_ts, pom_steps, eff_depth) / gs;
        } else if weights.g >= max(weights.r, weights.b) {
            uv = parallax_offset_uv(litter_color, uv, du, dv, view_ts, pom_steps, eff_depth);
        } else if weights.b >= weights.r {
            uv = parallax_offset_uv(silt_color, uv, du, dv, view_ts, pom_steps, eff_depth);
        } else {
            uv = parallax_offset_uv(dry_color, uv, du, dv, view_ts, pom_steps, eff_depth);
        }
    }

    let hex = hex_grid(uv);
    var loam = GroundLayer(vec3(0.0), 0.0, vec3(0.0, 0.0, 1.0), vec2(1.0, 0.9));
    var litter = GroundLayer(vec3(0.0), 0.0, vec3(0.0, 0.0, 1.0), vec2(1.0, 0.9));
    var silt = GroundLayer(vec3(0.0), 0.0, vec3(0.0, 0.0, 1.0), vec2(1.0, 0.9));
    var turf = GroundLayer(vec3(0.0), 0.0, vec3(0.0, 0.0, 1.0), vec2(1.0, 0.9));

    if weights.r > 0.0 {
        loam = sample_soil_hex(dry_color, dry_normal, dry_arm, uv, du, dv, hex);
        // Lift dry topsoil out of near-black charcoal under overcast dawn light.
        loam.albedo *= vec3(1.18, 1.06, 0.86);
    }
    if weights.g > 0.0 {
        litter = sample_soil_hex(litter_color, litter_normal, litter_arm, uv, du, dv, hex);
        litter.albedo *= vec3(1.12, 1.08, 0.98);
    }
    if weights.b > 0.0 {
        silt = sample_soil_hex(silt_color, silt_normal, silt_arm, uv, du, dv, hex);
        silt.albedo *= vec3(1.04, 1.02, 0.96);
    }
    if weights.a > 0.0 {
        let grass_scale = max(shore.grass.w, 0.1);
        let grass_uv = uv * grass_scale;
        let grass_hex = hex_grid(grass_uv);
        turf = sample_soil_hex(
            grass_color,
            grass_normal,
            grass_arm,
            grass_uv,
            du * grass_scale,
            dv * grass_scale,
            grass_hex,
        );
        turf.albedo *= shore.grass.rgb * vec3(1.02, 1.10, 0.94);
        let roadside = vertex.uv_b.y;
        if roadside > 0.0 {
            turf.normal = normalize(vec3(turf.normal.xy * (1.0 - 0.46 * roadside), turf.normal.z));
            turf.albedo *= 1.0 - 0.06 * roadside;
        }
    }

    // Height-based 4-layer splat blending using Diffuse .a height
    let splat_contrast = 0.22;
    let h_scores = vec4(
        select(-10.0, weights.r + loam.height * splat_contrast, weights.r > 0.0),
        select(-10.0, weights.g + litter.height * splat_contrast, weights.g > 0.0),
        select(-10.0, weights.b + silt.height * splat_contrast, weights.b > 0.0),
        select(-10.0, weights.a + turf.height * splat_contrast, weights.a > 0.0),
    );
    let h_max = max(max(h_scores.r, h_scores.g), max(h_scores.b, h_scores.a));
    var hw = max(h_scores - vec4(h_max - splat_contrast), vec4(0.0));
    hw /= max(dot(hw, vec4(1.0)), 1e-6);

    var ground = GroundLayer(
        loam.albedo * hw.r + litter.albedo * hw.g + silt.albedo * hw.b + turf.albedo * hw.a,
        loam.height * hw.r + litter.height * hw.g + silt.height * hw.b + turf.height * hw.a,
        normalize(loam.normal * hw.r + litter.normal * hw.g + silt.normal * hw.b + turf.normal * hw.a),
        loam.ao_roughness * hw.r + litter.ao_roughness * hw.g + silt.ao_roughness * hw.b + turf.ao_roughness * hw.a,
    );

    // Macro low-frequency color & roughness variation (~0.03 m^-1)
    let world_xz = vertex.world_position.xz;
    let macro_n = 0.65 * value_noise(world_xz * 0.031) + 0.35 * value_noise(world_xz * 0.097 + vec2(17.3, -9.1));
    let macro_tint = mix(vec3(0.92, 0.96, 0.88), vec3(1.12, 1.09, 0.96), macro_n);
    ground.albedo *= macro_tint;
    ground.ao_roughness.y = clamp(ground.ao_roughness.y + (macro_n - 0.5) * 0.10, 0.15, 0.99);

    // Slope-gated triplanar cliff blending + v18 real-geology 3D lithological strata & alpine snowline.
    let wn = normalize(pbr.world_normal);
    let alt_m = vertex.world_position.y;
    let highland_mask = smoothstep(380.0, 620.0, alt_m);
    let alpine_rock_mask = smoothstep(1050.0, 1480.0, alt_m);
    let arid_rock_mask = smoothstep(0.32, 0.72, hw.r + hw.b) * (1.0 - smoothstep(0.08, 0.36, hw.a)) * smoothstep(135.0, 260.0, alt_m) * (1.0 - alpine_rock_mask);
    let cliff_start = mix(0.78, 0.86, highland_mask);
    let cliff_end = mix(0.56, 0.62, highland_mask);
    let cliff_mask = smoothstep(cliff_start, cliff_end, wn.y);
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

    // Precompute triplanar coordinates and screen-space gradients in uniform control flow
    // so cliff sampling inside the branch uses explicit textureSampleGrad (DXC/HLSL & SPIR-V safe).
    let cliff_scale = select(0.35, soil_params.w, soil_params.w > 0.01);
    let wp = vertex.world_position.xyz * cliff_scale;
    let dwp_x = dpdx(wp) * lod_bias;
    let dwp_y = dpdy(wp) * lod_bias;
    if cliff_mask > 0.001 || (highland_mask > 0.01 && hw.r > 0.75) {
        let rock_blend = max(cliff_mask, highland_mask * smoothstep(0.72, 0.92, hw.r) * 0.88);
        let aw = abs(wn);
        let aw2 = aw * aw;
        let tri_w = aw2 * aw2;
        let tri_norm = tri_w / max(tri_w.x + tri_w.y + tri_w.z, 1e-6);

        let cx = textureSampleGrad(dry_color, ground_sampler, wp.zy, dwp_x.zy, dwp_y.zy);
        let cy = textureSampleGrad(dry_color, ground_sampler, wp.xz, dwp_x.xz, dwp_y.xz);
        let cz = textureSampleGrad(dry_color, ground_sampler, wp.xy, dwp_x.xy, dwp_y.xy);
        let cliff_base = (cx.rgb * tri_norm.x + cy.rgb * tri_norm.y + cz.rgb * tri_norm.z);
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

        let nx = unpack_bc5_normal(textureSampleGrad(dry_normal, ground_sampler, wp.zy, dwp_x.zy, dwp_y.zy).rg);
        let ny = unpack_bc5_normal(textureSampleGrad(dry_normal, ground_sampler, wp.xz, dwp_x.xz, dwp_y.xz).rg);
        let nz = unpack_bc5_normal(textureSampleGrad(dry_normal, ground_sampler, wp.xy, dwp_x.xy, dwp_y.xy).rg);
        let cliff_wn_x = vec3(0.0, nx.y, nx.x) * sign(wn.x);
        let cliff_wn_y = vec3(ny.x, 0.0, ny.y) * sign(wn.y);
        let cliff_wn_z = vec3(nz.x, nz.y, 0.0) * sign(wn.z);
        let cliff_n = normalize(wn + (cliff_wn_x * tri_norm.x + cliff_wn_y * tri_norm.y + cliff_wn_z * tri_norm.z) * 0.88);

        let ax = textureSampleGrad(dry_arm, ground_sampler, wp.zy, dwp_x.zy, dwp_y.zy).rg;
        let ay = textureSampleGrad(dry_arm, ground_sampler, wp.xz, dwp_x.xz, dwp_y.xz).rg;
        let az = textureSampleGrad(dry_arm, ground_sampler, wp.xy, dwp_x.xy, dwp_y.xy).rg;
        let cliff_ar = ax * tri_norm.x + ay * tri_norm.y + az * tri_norm.z;

        ground.albedo = mix(ground.albedo, cliff_albedo, rock_blend);
        ground.ao_roughness = mix(ground.ao_roughness, vec2(cliff_ar.x, clamp(cliff_ar.y, 0.68, 0.94)), rock_blend);
        world_n = normalize(mix(world_n, cliff_n, rock_blend));
    }

    // Physical altitude- and slope-gated alpine snowline & glacial firn (strictly 0.0 below 1,360 m).
    // Steep alpine headwalls shed snow cleanly so jagged crystalline granite crags contrast against snowfields.
    let snow_alt = smoothstep(1360.0, 1690.0, alt_m);
    if snow_alt > 0.001 {
        let snow_slope = smoothstep(0.68, 0.88, wn.y);
        let high_firn = smoothstep(2050.0, 2320.0, alt_m) * smoothstep(0.46, 0.70, wn.y) * 0.55;
        let snow_w = clamp(snow_alt * snow_slope + high_firn, 0.0, 1.0);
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
        // Capillary water darkens porous albedo while keeping pebble normal relief crisp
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

    pbr.material.base_color = vec4(ground.albedo, 1.0);
    pbr.material.perceptual_roughness = ground.ao_roughness.y;
    pbr.material.reflectance = vec3(mix(0.46, 0.29, exposed));
    pbr.diffuse_occlusion *= ground.ao_roughness.x;
    pbr.N = world_n;

    var result: FragmentOutput;
    result.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
    return result;
}
