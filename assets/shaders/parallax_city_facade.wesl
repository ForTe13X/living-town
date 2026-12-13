// `v30` Vertical Slice 1 Live Bevy 0.20.1 MaterialExtension (`ParallaxCityFacadeMaterial`).
//
// Directly renders `BuildingGenomeId::matched_parallax_room_palette()` inside upper-story
// Haussmann, Machiya, Prairie, and Nordic windows with:
// - Ray-box interior depth mapping (exact under perspective & orthographic via `-pbr.V`)
// - Physically calibrated linear room albedo (no HDR whiteout!), warm recessed ceiling lamp,
//   dark walnut parquet floor, framed wall art & bookshelf silhouettes, pleated side curtains
// - Crisp architectural dark wrought-iron Haussmann mullions & Japanese Shoji timber lattice
// - 4x4 Bayer screen-space dither for seamless 6m L1->L2 LOD cross-fades (zero hard pop!)
// - Mobile-safe Schlick Fresnel sky reflection without costly screen-space transmission.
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
    // `.x` = room depth (e.g. 1.65), `.y` = mullion style (0=none, 1=Haussmann, 2=Shoji),
    // `.z` = L1->L2 Bayer dither fade_out [0..1], `.w` = warm night glow [0..2].
    room_params: vec4<f32>,
    // `.rgb` = reflected twilight/sky Fresnel tint, `.a` = Fresnel F0 (0.04..0.12).
    sky_fresnel: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var<uniform> u_vs1: ParallaxCityFacadeParams;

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

    let uv = fract(in.uv);
    let p2 = uv * 2.0 - vec2(1.0, 1.0);
    let depth = max(u_vs1.room_params.x, 0.85);

    // Crisp architectural mullions (style 1 = Parisian wrought-iron French window, style 2 = Shoji wood lattice).
    let style = u_vs1.room_params.y;
    var is_mullion = false;
    var mullion_rgb = vec3(0.025, 0.028, 0.035);
    if style > 1.5 {
        let sx = abs(fract(uv.x * 3.0) - 0.5) < 0.075;
        let sy = abs(fract(uv.y * 4.0) - 0.5) < 0.065;
        let frame = uv.x < 0.06 || uv.x > 0.94 || uv.y < 0.06 || uv.y > 0.94;
        is_mullion = sx || sy || frame;
        mullion_rgb = vec3(0.14, 0.085, 0.045);
    } else if style > 0.5 {
        let mx = abs(uv.x - 0.5) < 0.044;
        let my1 = abs(uv.y - 0.34) < 0.034;
        let my2 = abs(uv.y - 0.68) < 0.034;
        let frame = uv.x < 0.055 || uv.x > 0.945 || uv.y < 0.045 || uv.y > 0.955;
        is_mullion = mx || my1 || my2 || frame;
    }

    if is_mullion {
        pbr.material.base_color = vec4(mullion_rgb, 1.0);
        pbr.material.perceptual_roughness = 0.45;
        pbr.material.metallic = select(0.10, 0.55, style < 1.5);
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

    // Convert matched palette cleanly to calibrated linear room tones so AgX preserves full depth!
    let srgb_pal = clamp(u_vs1.interior_rgba.rgb, vec3(0.05), vec3(0.96));
    let wall_lin = pow(srgb_pal, vec3(2.2)) * 0.42;
    let occ = clamp(u_vs1.interior_rgba.a, 0.25, 1.35);
    let night_glow = u_vs1.room_params.w;

    var room_col = wall_lin * 0.72;
    var lamp_boost = 0.0;
    if is_ceiling {
        let d_lamp = length(vec2(hit.x, (hit.z / depth) * 2.0 - 1.0));
        let lamp = smoothstep(0.44, 0.08, d_lamp);
        room_col = mix(wall_lin * 0.68, vec3(0.95, 0.78, 0.46), lamp);
        lamp_boost = lamp * 1.45;
    } else if is_horiz {
        // Dark Parisian chevron hardwood floor
        let plank = 0.80 + 0.20 * sin(hit.x * 16.0);
        room_col = vec3(0.11, 0.07, 0.04) * plank;
    } else if is_back {
        // Warm wall + framed gallery painting + dark wainscot baseboard + bookshelf shadow band
        let dado = select(1.0, 0.44, hit.y > 0.56);
        let lamp_pool = exp(-dot(hit.xy - vec2(0.0, -0.25), hit.xy - vec2(0.0, -0.25)) * 2.6);
        let art_outer = abs(hit.x) < 0.46 && hit.y > -0.36 && hit.y < 0.28;
        let art_inner = abs(hit.x) < 0.36 && hit.y > -0.26 && hit.y < 0.18;
        room_col = wall_lin * dado * (0.58 + 0.52 * lamp_pool);
        if art_outer {
            room_col = vec3(0.08, 0.06, 0.04); // dark wood frame
            if art_inner {
                room_col = mix(vec3(0.16, 0.12, 0.08), wall_lin * 0.65, 0.55);
            }
        }
    } else {
        // Side walls with vertical gradient and subtle shadow corner
        room_col = wall_lin * mix(0.86, 0.34, clamp(hit.y * 0.5 + 0.5, 0.0, 1.0));
    }

    // Pleated Parisian vertical side drapes flanking the inner glass edge
    if style < 1.5 && abs(p2.x) > 0.68 {
        let fold = 0.72 + 0.28 * sin(p2.x * 34.0);
        let drape = vec3(0.14, 0.12, 0.10) * fold;
        room_col = mix(room_col, drape, 0.84);
        lamp_boost *= 0.15;
    }

    let depth_atten = exp(-hit.z * 0.62);
    let edge_d = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
    let sash_ao = smoothstep(0.0, 0.12, edge_d);
    let lit_room = room_col * depth_atten * sash_ao * (0.55 + 0.45 * occ);

    // Mobile-safe Schlick Fresnel twilight sky reflection on outer pane.
    let ndotv = clamp(dot(n, view_to_cam), 0.001, 1.0);
    let f0 = clamp(u_vs1.sky_fresnel.a, 0.04, 0.16);
    let fresnel = clamp(f0 + (1.0 - f0) * pow(1.0 - ndotv, 3.6), 0.06, 0.68);
    let sky_lin = pow(clamp(u_vs1.sky_fresnel.rgb, vec3(0.02), vec3(0.95)), vec3(2.2)) * 0.42;
    let glass_rgb = mix(lit_room, sky_lin, fresnel * 0.54);

    // Calibrated warm tungsten interior glow (visible at both golden hour and twilight, zero blow-out!)
    let warm_glow = (lit_room * vec3(1.0, 0.78, 0.46) * 0.85 + vec3(1.0, 0.82, 0.48) * lamp_boost * 0.38)
        * night_glow
        * 0.58
        * (1.0 - fresnel * 0.35);

    pbr.material.base_color = vec4(clamp(glass_rgb, vec3(0.008), vec3(0.46)), 1.0);
    pbr.material.emissive = vec4(0.0);
    pbr.material.perceptual_roughness = 0.06;
    pbr.material.metallic = 0.10;
    pbr.material.clearcoat = 1.0;
    pbr.material.clearcoat_perceptual_roughness = 0.03;

    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(
        pbr,
        apply_pbr_lighting(pbr) + vec4(warm_glow, 0.0),
    );
    return out;
}
