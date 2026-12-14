// `v34` Anti-Immaculate World-Space Architectural Weathering & Patina Shader (`FacadeWeatheringMaterial`).
//
// Eliminates "too clean / immaculate CG" on 2K Haussmann limestone, poured nuclear concrete,
// and riveted corrugated industrial steel via 5 continuous world-space physical aging layers
// (zero tile repetition!):
//   1. Sidewalk / Basin Splashback Dirt-Skirt (`y_rel in 0..1.35 m`) with organic FBM edge
//   2. Vertical Anisotropic Rainwater Runoff & Soot / Rust Drip Bleeds under ledges & joints
//   3. Macro-Scale Mineral / Age Hue Patina Variation (`6..14 m` wavelength world FBM)
//   4. Damp Streak vs Chalky Efflorescence Roughness Contrast
//   5. Upward-Facing Ledge Grime / Moss Accumulation (`normal.y > 0.35`)
import bevy_pbr::{
    render::{
        forward_io::{VertexOutput, FragmentOutput},
        pbr_fragment::pbr_input_from_standard_material,
        pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    },
};

struct FacadeWeatheringParams {
    // `.x` = base ground world_y (for splashback skirt height), `.y` = dirt_skirt_height_m (1.1..2.4),
    // `.z` = dirt_skirt_strength [0..1], `.w` = rain_streak_strength [0..1].
    skirt_and_streaks: vec4<f32>,
    // `.x` = macro_patina_strength [0..1], `.y` = macro_freq (~0.16),
    // `.z` = streak_horiz_freq (~1.85), `.w` = crevice_damp_rough_shift (~0.14).
    patina_params: vec4<f32>,
    // `.rgb` = grime/soot/rust bleed linear tint, `.a` = upper cornice soot height_m (optional, 0=off).
    grime_tint: vec4<f32>,
    // `.rgb` = warm mineral/efflorescence patina tint, `.a` = moss/ledge grime strength [0..1].
    mineral_tint: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> u_weath: FacadeWeatheringParams;

// Report 59 cross-vendor bit-exact u32 PCG hash (eliminates NVIDIA PTX / AMD RDNA 3.5 float/sin divergence!).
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

fn fbm3(p: vec2<f32>) -> f32 {
    var acc = 0.0;
    var amp = 0.54;
    var freq = 1.0;
    let rot = mat2x2(vec2(0.80, -0.60), vec2(0.60, 0.80));
    var q = p;
    for (var i = 0; i < 3; i = i + 1) {
        acc += amp * value_noise(q * freq);
        q = rot * q + vec2(7.3, 13.1);
        freq *= 2.08;
        amp *= 0.48;
    }
    return acc;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);

    let wp = in.world_position.xyz;
    let wn = normalize(pbr.world_normal);
    // Project horizontal facade coordinate continuously around both X and Z walls + curved cylinders
    let wall_u = wp.x * abs(wn.z) + wp.z * abs(wn.x) + (wp.x + wp.z) * 0.35;
    let y_rel = max(wp.y - u_weath.skirt_and_streaks.x, 0.0);

    // 1. Macro-scale architectural patina & age hue shift (breaks repetitive tiled wallpaper look!)
    let m_freq = max(u_weath.patina_params.y, 0.04);
    let macro_n = fbm3(vec2(wall_u, wp.y) * m_freq);
    let macro_fine = fbm3(vec2(wall_u * 2.1, wp.y * 1.4) * m_freq + vec2(19.4, 3.7));
    let patina_str = clamp(u_weath.patina_params.x, 0.0, 1.0);
    let patina_shift = (macro_n - 0.5) * 0.42 + (macro_fine - 0.5) * 0.22;
    let mineral_mix = clamp((macro_n - 0.48) * 1.8, 0.0, 1.0) * patina_str * 0.32;

    var base_rgb = pbr.material.base_color.rgb;
    base_rgb *= (1.0 + patina_shift * patina_str);
    base_rgb = mix(base_rgb, base_rgb * u_weath.mineral_tint.rgb, mineral_mix);

    // 2. Vertical anisotropic rainwater runoff & soot/rust bleed streaks!
    let s_freq = max(u_weath.patina_params.z, 0.4);
    let streak_a = fbm3(vec2(wall_u * s_freq, wp.y * 0.18));
    let streak_b = fbm3(vec2(wall_u * (s_freq * 2.3) + 5.7, wp.y * 0.36));
    let raw_streak = smoothstep(0.46, 0.78, streak_a * 0.65 + streak_b * 0.35);
    // Concentrate rainwater streaks along periodic architectural drip bands (window sills / formwork lifts)
    let drip_band = 0.58 + 0.42 * pow(fract(-y_rel * 0.31), 0.75);
    let rain_streak = raw_streak * drip_band * clamp(u_weath.skirt_and_streaks.w, 0.0, 1.0);

    // 3. Sidewalk / cooling-basin splashback dirt-skirt with soft capillary gradient & organic top edge!
    let skirt_h = max(u_weath.skirt_and_streaks.y, 0.2);
    let skirt_edge = skirt_h * (0.55 + 0.85 * fbm3(vec2(wall_u * 0.72, 1.7)));
    let raw_skirt = 1.0 - smoothstep(0.0, skirt_edge, y_rel);
    let dirt_skirt = pow(raw_skirt, 1.65) * clamp(u_weath.skirt_and_streaks.z, 0.0, 1.0);

    // 4. Optional upper cornice / rim exhaust soot darkening
    var top_soot = 0.0;
    let cornice_h = u_weath.grime_tint.a;
    if cornice_h > 1.0 {
        let near_top = smoothstep(cornice_h - 2.6, cornice_h, y_rel);
        top_soot = near_top * (0.40 + 0.60 * streak_a) * clamp(u_weath.skirt_and_streaks.w, 0.0, 1.0) * 0.65;
    }

    // 5. Upward-facing sill / ledge damp moss & dust accumulation
    let ledge_mask = smoothstep(0.32, 0.78, wn.y) * (0.45 + 0.55 * macro_fine) * clamp(u_weath.mineral_tint.a, 0.0, 1.0);

    let total_grime = clamp(dirt_skirt * 0.72 + rain_streak * 0.54 + top_soot * 0.52 + ledge_mask * 0.40, 0.0, 0.82);
    // Desaturate grime target slightly so limestone splashback reads as authentic charcoal soot & damp stone
    // (never overly saturated mustard-olive!).
    let base_luma = dot(base_rgb, vec3(0.299, 0.587, 0.114));
    let soot_rgb = mix(base_rgb, vec3(base_luma), 0.58) * u_weath.grime_tint.rgb;
    base_rgb = mix(base_rgb, soot_rgb, total_grime);
    pbr.material.base_color = vec4(base_rgb, pbr.material.base_color.a);

    // Modulate micro-roughness: damp splashback & wet streaks catch subtle grazing sheen,
    // while dry weathered stone crests turn slightly chalkier!
    let damp_shift = u_weath.patina_params.w;
    let wet_patina = clamp(dirt_skirt * 0.75 + rain_streak * 0.55, 0.0, 1.0);
    let rough_delta = -wet_patina * damp_shift + (1.0 - wet_patina) * (macro_fine - 0.5) * 0.14 * patina_str;
    pbr.material.perceptual_roughness = clamp(pbr.material.perceptual_roughness + rough_delta, 0.18, 0.98);

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr);
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
}
