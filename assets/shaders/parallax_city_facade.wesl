// `v30` / Wave 15 `P25b` Live Bevy 0.20.1 MaterialExtension (`ParallaxCityFacadeMaterial`).
//
// Renders deep, inhabited architectural windows matched to `BuildingGenomeId` palettes with:
// - Ray-box interior room-depth mapping (exact under perspective & orthographic via `-pbr.V`)
// - Deterministic per-window PCG room variation (`0` extra texture taps, `G4 <= 20` compliant)
// - Rich warm interior room-depth gradient, ceiling crown & recessed pendant lamp glow,
//   hardwood floor, framed gallery art, bookcase/shelving silhouettes, and deep soffit cast shadow
// - Subtle tilted horizontal venetian blinds & organically pleated tied-back linen side curtains
// - Crisp recessed architectural mullions/transoms & Schlick Fresnel sky-gradient glazing reflection.
import bevy_pbr::{
    render::{
        forward_io::{VertexOutput, FragmentOutput},
        pbr_fragment::pbr_input_from_standard_material,
        pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    },
};

struct ParallaxCityFacadeParams {
    // `.rgb` = matched L1/L3 room wall color (sRGB-like palette), `.a` = occupancy warmth [0..1.5].
    interior_rgba: vec4<f32>,
    // `.x` = room depth (e.g. 1.65), `.y` = mullion style (0=recessed frame, 1=Haussmann, 2=Shoji),
    // `.z` = L1->L2 Bayer dither fade_out [0..1], `.w` = warm night glow [0..2].
    room_params: vec4<f32>,
    // `.rgb` = reflected twilight/sky Fresnel tint, `.a` = Fresnel F0 (0.04..0.14).
    sky_fresnel: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var<uniform> u_vs1: ParallaxCityFacadeParams;

fn pcg_u32(v: u32) -> u32 {
    let state = v * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn hash_room(p: vec3<f32>) -> f32 {
    let ix = bitcast<u32>(i32(p.x));
    let iy = bitcast<u32>(i32(p.y));
    let iz = bitcast<u32>(i32(p.z));
    let h = pcg_u32(ix ^ pcg_u32(iy ^ pcg_u32(iz + 0x9e3779b9u)));
    return f32(h & 0x00ffffffu) * (1.0 / 16777216.0);
}

fn bayer4x4(pixel: vec2<u32>) -> f32 {
    let idx = (pixel.y & 3u) * 4u + (pixel.x & 3u);
    var m = array<f32, 16>(
         0.0,  8.0,  2.0, 10.0,
        12.0,  4.0, 14.0,  6.0,
         3.0, 11.0,  1.0,  9.0,
        15.0,  7.0, 13.0,  5.0
    );
    return (m[idx] + 0.5) / 16.0;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    // Smooth 6m L1->L2 cross-fade via screen-space 4x4 Bayer dither.
    let fade_out = u_vs1.room_params.z;
    if fade_out > 0.001 {
        let thresh = bayer4x4(vec2<u32>(in.position.xy));
        if fade_out >= thresh {
            discard;
        }
    }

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

    // Deterministic per-window seed so neighboring rooms vary curtain/blind drop, warmth & art.
    let cell_u = dot(in.world_position.xz, right.xz);
    let cell_n = dot(in.world_position.xz, n.xz);
    let room_id = floor(vec3(cell_u * 0.45, in.world_position.y * 0.35, cell_n * 0.65));
    let r0 = hash_room(room_id);
    let r1 = hash_room(room_id + vec3(19.3, 7.1, 13.7));
    let r2 = hash_room(room_id + vec3(43.9, 29.4, 5.8));

    let uv = fract(in.uv);
    let p2 = uv * 2.0 - vec2(1.0, 1.0);
    let depth = max(u_vs1.room_params.x, 1.15);

    // Crisp recessed architectural mullions & sash frame:
    // style 0 = clean recessed casement perimeter + transom, style 1 = Haussmann French casement,
    // style 2 = Shoji warm cedar lattice.
    let style = u_vs1.room_params.y;
    var is_mullion = false;
    var mullion_rgb = vec3(0.032, 0.035, 0.042);
    var mullion_edge = 0.0;
    if style > 1.5 {
        let fx = abs(fract(uv.x * 3.0) - 0.5);
        let fy = abs(fract(uv.y * 4.0) - 0.5);
        let sx = fx < 0.072;
        let sy = fy < 0.062;
        let frame = uv.x < 0.058 || uv.x > 0.942 || uv.y < 0.058 || uv.y > 0.942;
        is_mullion = sx || sy || frame;
        mullion_rgb = vec3(0.145, 0.088, 0.048);
        mullion_edge = select(0.0, 1.0, abs(fx - 0.064) < 0.012 || abs(fy - 0.054) < 0.012);
    } else if style > 0.5 {
        let dx_mid = abs(uv.x - 0.5);
        let mx = dx_mid < 0.042;
        let my1 = abs(uv.y - 0.32) < 0.030;
        let my2 = abs(uv.y - 0.68) < 0.026;
        let frame = uv.x < 0.052 || uv.x > 0.948 || uv.y < 0.044 || uv.y > 0.956;
        is_mullion = mx || my1 || my2 || frame;
        mullion_edge = select(0.0, 1.0, abs(dx_mid - 0.036) < 0.008 || abs(uv.y - 0.305) < 0.008);
    } else {
        let frame = uv.x < 0.036 || uv.x > 0.964 || uv.y < 0.036 || uv.y > 0.964;
        let transom = abs(uv.y - 0.30) < 0.020;
        is_mullion = frame || transom;
    }

    if is_mullion {
        // Subtle top-to-bottom reveal shadow on recessed mullions + chamfer catchlight.
        let mullion_ao = mix(0.62, 1.06, clamp(uv.y * 1.15, 0.0, 1.0));
        let bevel_lift = 1.0 + mullion_edge * 0.18;
        pbr.material.base_color = vec4(mullion_rgb * mullion_ao * bevel_lift, 1.0);
        pbr.material.perceptual_roughness = select(0.46, 0.38, style < 1.5);
        pbr.material.metallic = select(0.0, 0.42, style > 0.5 && style < 1.5);
        pbr.material.emissive = vec4(0.0);
        var out_m: FragmentOutput;
        out_m.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
        return out_m;
    }

    // Ray-box intersection inside canonical unit room `[-1, 1] x [-1, 1] x [0, depth]`.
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

    // Calibrated linear room wall tones with subtle per-room warmth shift so AgX preserves full depth.
    let srgb_pal = clamp(u_vs1.interior_rgba.rgb, vec3(0.06), vec3(0.96));
    let warm_shift = mix(vec3(0.96, 0.98, 1.04), vec3(1.08, 1.00, 0.88), r0);
    let wall_lin = pow(srgb_pal, vec3(2.2)) * 0.48 * warm_shift;
    let occ = clamp(u_vs1.interior_rgba.a, 0.30, 1.40);
    let night_glow = u_vs1.room_params.w;

    // Warm interior room-depth gradient: sunlit/lamp-warm upper half tapering into rich corner shadow.
    let corner_ao = smoothstep(1.06, 0.68, abs(hit.x)) * smoothstep(1.06, 0.72, abs(hit.y));
    let corner_factor = 0.64 + 0.36 * corner_ao;

    var room_col = wall_lin * 0.76;
    var lamp_boost = 0.0;
    if is_ceiling {
        let d_lamp = length(vec2(hit.x, (hit.z / depth) * 2.0 - 0.92));
        let lamp = smoothstep(0.42, 0.07, d_lamp);
        let crown_band = smoothstep(0.18, 0.02, 1.0 - abs(hit.x));
        let ceil_base = mix(wall_lin * 0.74, wall_lin * 0.50, crown_band * 0.45);
        room_col = mix(ceil_base, vec3(1.00, 0.80, 0.46), lamp);
        lamp_boost = lamp * 1.55;
    } else if is_horiz {
        // Warm chevron walnut parquet floor with soft sunlit window spill near the sill (`hit.z -> 0`).
        let plank = 0.82 + 0.18 * sin(hit.x * 16.0 + hit.z * 5.0);
        let spill = exp(-hit.z * 1.35) * 0.45;
        room_col = vec3(0.13, 0.082, 0.048) * plank * (0.85 + spill);
    } else if is_back {
        // Warm wall gradient + wainscot dado rail + gallery painting / bookcase / floor-lamp silhouette.
        let dado = select(1.0, 0.48, hit.y > 0.56);
        let lamp_center = vec2((r1 - 0.5) * 0.55, -0.26);
        let lamp_pool = exp(-dot(hit.xy - lamp_center, hit.xy - lamp_center) * 2.4);
        let warm_vert = mix(1.12, 0.62, clamp(hit.y * 0.5 + 0.5, 0.0, 1.0));
        room_col = wall_lin * dado * warm_vert * (0.58 + 0.58 * lamp_pool);
        if r1 > 0.44 {
            let art_outer = abs(hit.x) < 0.46 && hit.y > -0.36 && hit.y < 0.26;
            let art_inner = abs(hit.x) < 0.36 && hit.y > -0.26 && hit.y < 0.16;
            if art_outer {
                room_col = vec3(0.075, 0.055, 0.038);
                if art_inner {
                    let canvas_grad = mix(vec3(0.24, 0.17, 0.11), wall_lin * 0.72, clamp(hit.y + 0.3, 0.0, 1.0));
                    room_col = canvas_grad;
                }
            }
        } else {
            // Subtle bookcase shelves & upright book-spine silhouette along back wall.
            let in_case = abs(hit.x) < 0.68 && hit.y > -0.20 && hit.y < 0.76;
            let shelf_bar = fract(hit.y * 4.8) < 0.20;
            let book_var = 0.72 + 0.28 * sin(hit.x * 26.0 + floor(hit.y * 4.8) * 3.1);
            if in_case {
                room_col *= select(0.68 * book_var, 0.38, shelf_bar);
            }
        }
        // Soft warm table/floor lamp glow on one side of the room.
        let shade_d = length(vec2(hit.x - (r2 - 0.5) * 0.9, hit.y - 0.14));
        let shade = smoothstep(0.24, 0.05, shade_d);
        room_col = mix(room_col, vec3(0.95, 0.74, 0.40), shade * 0.45);
        lamp_boost = max(lamp_boost, shade * 0.75);
    } else {
        // Side walls with warm interior depth gradient from front reveal to deep rear corner.
        let side_vert = mix(1.02, 0.44, clamp(hit.y * 0.5 + 0.5, 0.0, 1.0));
        let side_warm = mix(vec3(1.06, 0.98, 0.88), vec3(0.84, 0.88, 0.96), clamp(hit.z / depth, 0.0, 1.0));
        room_col = wall_lin * side_vert * side_warm;
    }

    room_col *= corner_factor;

    // Subtle horizontal venetian blinds in upper portion (varies per window via `r2`).
    if !is_skylight && style < 1.5 && r2 < 0.62 {
        let blind_drop = 0.18 + r0 * 0.36;
        if uv.y < blind_drop {
            let slat_phase = fract(uv.y * 34.0);
            let slat_shade = mix(0.56, 1.08, smoothstep(0.10, 0.82, slat_phase));
            let slat_gap = smoothstep(0.86, 0.98, slat_phase);
            let blind_tint = mix(vec3(0.32, 0.29, 0.24), vec3(0.18, 0.19, 0.21), step(0.68, r1));
            let blind_col = blind_tint * slat_shade + vec3(0.18, 0.14, 0.08) * slat_gap * occ;
            let bottom_bar = smoothstep(0.018, 0.0, abs(uv.y - blind_drop));
            room_col = mix(room_col, blind_col * (1.0 - 0.42 * bottom_bar), 0.84);
            lamp_boost *= 0.22;
        }
    }

    // Soft folded linen side curtains with organic tied-back curve & warm backlit edge.
    if !is_skylight && style < 1.5 {
        let tie_waist = 0.09 * exp(-pow((uv.y - 0.62) * 3.8, 2.0));
        let drape_edge = (0.58 + r1 * 0.16) + tie_waist;
        let abs_x = abs(p2.x);
        if abs_x > drape_edge {
            let pleat = 0.68 + 0.32 * sin(p2.x * 32.0 + uv.y * 3.2);
            let inner_rim = smoothstep(0.12, 0.0, abs_x - drape_edge);
            let linen_base = mix(vec3(0.24, 0.21, 0.17), vec3(0.15, 0.17, 0.20), step(0.62, r0));
            let drape_col = linen_base * pleat + vec3(0.11, 0.09, 0.06) * inner_rim * occ;
            room_col = mix(room_col, drape_col, 0.86);
            lamp_boost *= 0.16;
        }
    }

    // Deep physical reveal shadow: strong top soffit overhang + perimeter sash jamb AO.
    let depth_atten = exp(-hit.z * 0.58);
    let top_soffit_shadow = mix(0.40, 1.0, smoothstep(0.0, 0.20, uv.y));
    let edge_d = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
    let sash_ao = smoothstep(0.0, 0.11, edge_d);
    let lit_room = room_col * depth_atten * top_soffit_shadow * sash_ao * (0.58 + 0.46 * occ);

    // Crisp specular sky-gradient reflection on recessed architectural float glass.
    let pane_wave = vec3(
        sin(uv.x * 9.0 + uv.y * 4.0) * 0.005,
        cos(uv.y * 7.0 - uv.x * 3.0) * 0.005,
        0.0,
    );
    let glass_n = normalize(n + right * pane_wave.x + up * pane_wave.y);
    let refl = reflect(ray_world, glass_n);
    let sky_base = pow(clamp(u_vs1.sky_fresnel.rgb, vec3(0.03), vec3(0.95)), vec3(2.2)) * 0.52;
    let horizon_col = sky_base * vec3(1.12, 1.08, 1.02) + vec3(0.04, 0.035, 0.028);
    let zenith_col = sky_base * vec3(0.54, 0.78, 1.18);
    let ground_bounce = vec3(0.045, 0.050, 0.055);
    let sky_refl = select(
        mix(horizon_col, zenith_col, pow(clamp(refl.y, 0.0, 1.0), 0.62)),
        mix(horizon_col * 0.48, ground_bounce, clamp(-refl.y * 2.4, 0.0, 1.0)),
        refl.y < 0.0,
    );
    let sky_glint = 0.075
        * smoothstep(0.45, 0.92, sin((uv.x * 1.10 - uv.y * 1.55 + r0 * 2.2) * 3.14159));

    let ndotv = clamp(dot(glass_n, view_to_cam), 0.001, 1.0);
    let f0 = clamp(u_vs1.sky_fresnel.a, 0.04, 0.16);
    let fresnel = clamp(f0 + (1.0 - f0) * pow(1.0 - ndotv, 4.2), 0.06, 0.72);
    let glass_rgb = mix(lit_room, sky_refl + vec3(sky_glint), fresnel * 0.56);

    // Calibrated warm tungsten interior glow (rich depth at daytime, golden hour, and twilight).
    let warm_tint = mix(vec3(1.0, 0.76, 0.44), vec3(1.0, 0.86, 0.62), r2);
    let warm_glow = (lit_room * warm_tint * 0.88 + vec3(1.0, 0.82, 0.48) * lamp_boost * 0.42)
        * max(night_glow, 0.24)
        * 0.56
        * (1.0 - fresnel * 0.34);

    pbr.material.base_color = vec4(clamp(glass_rgb, vec3(0.010), vec3(0.56)), 1.0);
    pbr.material.emissive = vec4(0.0);
    pbr.material.perceptual_roughness = 0.045;
    pbr.material.metallic = 0.0;
    pbr.material.reflectance = vec3(0.76);
    pbr.material.clearcoat = 1.0;
    pbr.material.clearcoat_perceptual_roughness = 0.025;

    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(
        pbr,
        apply_pbr_lighting(pbr) + vec4(warm_glow, 0.0),
    );
    return out;
}
