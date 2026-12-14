// Box-projected interior-mapping parallax glazing (`v12c`) for non-grid building windows,
// shopfronts, and skylights. Uses `-pbr.V` so parallax stays exact under orthographic cameras.
import bevy_pbr::{
    render::{
        forward_io::{VertexOutput, FragmentOutput},
        pbr_fragment::pbr_input_from_standard_material,
        pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    },
};

struct FacadeGlassParams {
    // x = room_depth, y = night_glow (0..2), z = lit_share (0.28 day .. 0.62 dusk), w = unused
    interior_params: vec4<f32>,
    // xyz = sky reflection tint (linear), w = fresnel_strength
    reflection_params: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> glass_cfg: FacadeGlassParams;

// Report 59 cross-vendor bit-exact u32 PCG hash for deterministic room seeds across NVIDIA & AMD GPUs.
fn pcg_u32(v: u32) -> u32 {
    let state = v * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn hash31(p: vec3<f32>) -> f32 {
    let ix = bitcast<u32>(i32(p.x));
    let iy = bitcast<u32>(i32(p.y));
    let iz = bitcast<u32>(i32(p.z));
    let h = pcg_u32(ix ^ pcg_u32(iy ^ pcg_u32(iz + 0x9e3779b9u)));
    return f32(h & 0x00ffffffu) * (1.0 / 16777216.0);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    let n = normalize(pbr.world_normal);
    let view_to_cam = normalize(pbr.V);
    let ray_world = -view_to_cam;
    let is_skylight = abs(n.y) >= 0.72;

    let right = select(
        normalize(cross(vec3(0.0, 1.0, 0.0), n)),
        vec3(1.0, 0.0, 0.0),
        is_skylight,
    );
    let up = select(vec3(0.0, 1.0, 0.0), normalize(cross(n, right)), is_skylight);

    // Deterministic per-room seed quantized cleanly across walls, storeys, and building faces.
    let cell_u = dot(in.world_position.xz, right.xz);
    let cell_n = dot(in.world_position.xz, n.xz);
    let room_id = floor(vec3(cell_u * 0.44, in.world_position.y * 0.36, cell_n * 0.65));
    let r0 = hash31(room_id);
    let r1 = hash31(room_id + vec3(17.3, 5.1, 11.7));
    let r2 = hash31(room_id + vec3(41.9, 23.4, 3.8));
    let r3 = hash31(room_id + vec3(9.2, 61.7, 29.1));

    // Normalized pane coordinates `uv` in [0, 1] (`v` runs downward from top of window opening).
    let uv = fract(in.uv * vec2(0.84, 0.68));
    let p2 = uv * 2.0 - vec2(1.0, 1.0);
    let depth = select(1.85, glass_cfg.interior_params.x, glass_cfg.interior_params.x > 0.2);

    // Ray-box intersection inside `[-1, 1] x [-1, 1] x [0, depth]`.
    let rdx_raw = dot(ray_world, right);
    let rdy_raw = -dot(ray_world, up);
    let rdx = select(rdx_raw, 0.0005, abs(rdx_raw) < 0.0005);
    let rdy = select(rdy_raw, 0.0005, abs(rdy_raw) < 0.0005);
    let rdz = max(dot(ray_world, -n), 0.14);

    let tx = (select(-1.0, 1.0, rdx > 0.0) - p2.x) / rdx;
    let ty = (select(-1.0, 1.0, rdy > 0.0) - p2.y) / rdy;
    let tz = depth / rdz;
    let t_hit = min(min(tx, ty), tz);
    let hit = vec3(p2.x + rdx * t_hit, p2.y + rdy * t_hit, rdz * t_hit);

    let is_back = tz <= tx && tz <= ty;
    let is_horiz = !is_back && ty <= tx;
    let is_ceiling = is_horiz && rdy < 0.0;

    // Distinct lived-in room wall, floor, and ceiling base tones (linear RGB).
    var wall_col = vec3(0.24, 0.22, 0.19);
    if r0 < 0.25 {
        wall_col = vec3(0.30, 0.25, 0.19); // warm plaster
    } else if r0 < 0.50 {
        wall_col = vec3(0.18, 0.21, 0.25); // cool slate plaster
    } else if r0 < 0.72 {
        wall_col = vec3(0.22, 0.24, 0.19); // muted sage interior
    } else if r0 < 0.88 {
        wall_col = vec3(0.27, 0.17, 0.12); // warm loft brick
    } else {
        wall_col = vec3(0.32, 0.30, 0.27); // bright studio white
    }

    // Realistic three-Kelvin interior lighting: warm 2700K tungsten, cozy 3400K cream, 5200K office.
    var lamp_warm = vec3(1.00, 0.68, 0.30);
    if r1 >= 0.78 {
        lamp_warm = vec3(0.76, 0.88, 1.00);
    } else if r1 >= 0.46 {
        lamp_warm = vec3(1.00, 0.84, 0.56);
    }
    var room_col = wall_col * 0.74;
    var fixture_boost = 0.0;

    if is_ceiling {
        room_col = vec3(0.34, 0.34, 0.32);
        let cz = abs(hit.z / depth - 0.48);
        let in_panel = abs(hit.x) < 0.38 && cz < 0.22;
        fixture_boost = select(0.0, 1.45, in_panel);
    } else if is_horiz {
        // Hardwood plank strip bands on room floor.
        let plank = 0.84 + 0.16 * sin(hit.x * 16.0 + r2 * 6.28);
        room_col = vec3(0.16, 0.11, 0.075) * plank;
    } else if is_back {
        let base_board = select(1.0, 0.52, hit.y > 0.78);
        let lamp_pool = exp(-dot(hit.xy - vec2((r2 - 0.5) * 0.7, -0.18), hit.xy - vec2((r2 - 0.5) * 0.7, -0.18)) * 3.1);
        let art_frame = r1 > 0.42 && abs(hit.x) < 0.42 && hit.y > -0.44 && hit.y < 0.18;
        let shelves = r1 <= 0.42 && hit.y > -0.15 && hit.y < 0.72 && fract(hit.y * 5.2) < 0.24;
        var detail = wall_col * base_board * (0.78 + 0.45 * lamp_pool);
        if art_frame {
            detail = mix(detail, vec3(0.08, 0.10, 0.13) + wall_col * 0.25, 0.72);
        } else if shelves {
            detail *= 0.62;
        }
        room_col = detail;
    } else {
        let wall_grad = mix(1.06, 0.64, clamp(hit.y * 0.5 + 0.5, 0.0, 1.0));
        room_col = wall_col * 0.68 * wall_grad;
    }

    let depth_ao = exp(-hit.z * 0.56);
    room_col *= depth_ao;

    // Horizontal Venetian blinds & subtle pleated vertical side curtains behind the glass pane.
    if !is_skylight {
        let blind_drop = select(0.0, 0.16 + r2 * 0.50, r1 < 0.66);
        if uv.y < blind_drop {
            let slat = 0.72 + 0.28 * sin(uv.y * 58.0);
            let blind_col = mix(vec3(0.36, 0.34, 0.30), vec3(0.14, 0.16, 0.19), step(0.74, r3));
            room_col = mix(room_col, blind_col * slat, 0.86);
            fixture_boost *= 0.18;
        }
        let has_drapes = r3 < 0.52;
        if has_drapes {
            let edge = 0.62 + r0 * 0.22;
            if abs(p2.x) > edge {
                let fold = 0.76 + 0.24 * sin(p2.x * 28.0);
                let drape_col = mix(vec3(0.30, 0.29, 0.26), vec3(0.14, 0.19, 0.24), step(0.55, r2));
                room_col = mix(room_col, drape_col * fold, 0.88);
                fixture_boost *= 0.15;
            }
        }
    }

    // Perimeter sash AO grounds the recessed pane softly into its dark window casing.
    let edge_d = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
    let sash_ao = smoothstep(0.0, 0.11, edge_d);
    let vertex_tint = pbr.material.base_color.rgb;
    let tint_luma = dot(vertex_tint, vec3(0.299, 0.587, 0.114));

    let lit_share = glass_cfg.interior_params.z;
    let night_glow = glass_cfg.interior_params.y;
    let is_shopfront = in.world_position.y < 3.4 || tint_luma > 0.085;
    let effective_share = select(lit_share, min(lit_share + 0.24, 0.82), is_shopfront);
    let is_lit = r3 < effective_share;
    let lit_strength = select(0.005, 0.52 + 0.54 * r2, is_lit);
    let day_vis_strength = select(0.26, 0.58 + 0.50 * r2, is_lit);

    // Subtle crisp reflected sky gradient blended with Schlick Fresnel across the outer glazing.
    let refl = reflect(ray_world, n);
    let horizon_col = glass_cfg.reflection_params.rgb * vec3(0.82, 0.88, 0.94);
    let zenith_col = glass_cfg.reflection_params.rgb * vec3(0.36, 0.56, 0.86);
    let ground_bounce = vec3(0.07, 0.08, 0.09);
    let sky_refl = select(
        mix(horizon_col, zenith_col, pow(clamp(refl.y, 0.0, 1.0), 0.65)),
        mix(horizon_col * 0.55, ground_bounce, clamp(-refl.y * 2.2, 0.0, 1.0)),
        refl.y < 0.0,
    );
    let band_glint = 0.06 * smoothstep(0.38, 0.88, sin((uv.x * 1.15 - uv.y * 1.65 + r0 * 2.0) * 3.14159));
    let ndotv = max(dot(n, view_to_cam), 0.001);
    let fresnel = clamp((0.08 + 0.72 * pow(1.0 - ndotv, 3.6)) * glass_cfg.reflection_params.w, 0.08, 0.74);

    let interior_vis = room_col * sash_ao * (0.40 + day_vis_strength * 0.72);
    let glass_base = mix(interior_vis * 0.96 + vertex_tint * 0.18, sky_refl + vec3(band_glint), fresnel * 0.48);
    let room_emissive = (room_col * lamp_warm * (0.68 + fixture_boost * 1.05) + lamp_warm * fixture_boost * 0.24)
        * sash_ao
        * lit_strength
        * night_glow
        * (1.0 - fresnel * 0.30);

    pbr.material.base_color = vec4(clamp(glass_base, vec3(0.01), vec3(0.76)), 1.0);
    // Add calibrated post-exposure HDR interior room glow directly before fog processing so
    // occupied rooms illuminate cleanly across three Kelvin hues under deferred/forward pipelines.
    pbr.material.emissive = vec4(0.0);
    pbr.material.perceptual_roughness = 0.06;
    pbr.material.metallic = 0.12;
    pbr.material.reflectance = vec3(0.76);
    pbr.material.clearcoat = 1.0;
    pbr.material.clearcoat_perceptual_roughness = 0.03;

    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(
        pbr,
        apply_pbr_lighting(pbr) + vec4(room_emissive * 1.22, 0.0),
    );
    return out;
}
