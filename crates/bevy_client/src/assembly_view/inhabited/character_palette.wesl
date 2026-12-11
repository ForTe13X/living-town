import bevy_pbr::{
    render::{
        pbr_fragment::pbr_input_from_standard_material,
        pbr_functions::alpha_discard,
    },
    decal::clustered::apply_decals,
};

@if(PREPASS_PIPELINE)
import bevy_pbr::{
    prepass::io::{VertexOutput, FragmentOutput},
    deferred::functions::deferred_output,
};
@else
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT,
};

struct CharacterPalette {
    skin: vec4<f32>,
    shirt: vec4<f32>,
    trousers: vec4<f32>,
    hair: vec4<f32>,
    accent: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> palette: CharacterPalette;

fn palette_tint_for_zone(zone: f32) -> vec3<f32> {
    if (zone < 0.1) {
        return vec3<f32>(1.0, 1.0, 1.0);
    } else if (zone < 0.3) {
        return palette.skin.rgb;
    } else if (zone < 0.5) {
        return palette.shirt.rgb;
    } else if (zone < 0.7) {
        return palette.trousers.rgb;
    } else if (zone < 0.9) {
        return palette.hair.rgb;
    } else {
        return palette.accent.rgb;
    }
}

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);

@if(VERTEX_UVS_B)
    let zone = in.uv_b.x;
@else
    let zone = 0.0;

@if(VERTEX_UVS_B)
    let shade_h = clamp(in.uv_b.y, 0.0, 1.0);
@else
    let shade_h = 0.5;

    let geo_n = normalize(in.world_normal);
    let up_soft = clamp(geo_n.y * 0.5 + 0.5, 0.0, 1.0);
    let ndotv = clamp(dot(geo_n, pbr_input.V), 0.0, 1.0);
    let fresnel_sheen = pow(1.0 - ndotv, 3.0);
    // Preserve high-frequency KTX2 ARM weave/grain variation around each zone's target roughness.
    let micro_rough = (pbr_input.material.perceptual_roughness - 0.65) * 0.28;
    let tint = palette_tint_for_zone(zone);

    // Per-zone PBR surface separation so skin, hair, cloth, and leather boots
    // read distinctly while retaining baked micro-roughness and grazing cloth/hair sheen.
    var color_rgb = pbr_input.material.base_color.rgb * tint;

    if (zone >= 0.1 && zone < 0.3) {
        // Skin: smooth out coarse cloth weave texture & normal, add warm subsurface & rim lift.
        let flat_skin = tint * mix(0.84, 1.08, up_soft);
        let warm_sss = tint * vec3<f32>(1.09, 0.93, 0.85);
        color_rgb = mix(color_rgb, mix(warm_sss, flat_skin, 0.58), 0.74);
        color_rgb += warm_sss * fresnel_sheen * 0.09;
        pbr_input.N = normalize(mix(pbr_input.N, geo_n, 0.84));
        pbr_input.material.perceptual_roughness = clamp(0.54 + micro_rough * 0.35, 0.42, 0.68);
        pbr_input.material.reflectance = vec3<f32>(0.28);
    } else if (zone >= 0.3 && zone < 0.5) {
        // Shirt / coat / apron: woven cloth with shoulder catch, hem AO & subtle fabric sheen.
        let fold_shade = mix(0.82, 1.09, shade_h * 0.65 + up_soft * 0.35);
        color_rgb *= fold_shade * 1.07;
        color_rgb += mix(tint, vec3<f32>(1.0), 0.25) * fresnel_sheen * 0.10;
        pbr_input.material.perceptual_roughness = clamp(0.83 + micro_rough, 0.62, 0.96);
        pbr_input.material.reflectance = vec3<f32>(0.20);
    } else if (zone >= 0.5 && zone < 0.7) {
        // Trousers / denim: grounded darker ankle AO with subtle thigh highlight & weave sheen.
        let leg_shade = mix(0.72, 1.06, shade_h);
        color_rgb *= leg_shade * 1.05;
        color_rgb += mix(tint, vec3<f32>(0.95), 0.18) * fresnel_sheen * 0.07;
        pbr_input.material.perceptual_roughness = clamp(0.87 + micro_rough, 0.68, 0.97);
        pbr_input.material.reflectance = vec3<f32>(0.17);
    } else if (zone >= 0.7 && zone < 0.9) {
        // Hair: dual-band anisotropic-feel sheen along the crown + subtle rim separation.
        let crown_band = pow(clamp(1.0 - abs(geo_n.y - 0.58) * 1.9, 0.0, 1.0), 2.4);
        let hair_sheen = mix(0.79, 1.22, up_soft * 0.58 + crown_band * 0.42);
        color_rgb = mix(color_rgb, tint * hair_sheen, 0.80);
        color_rgb += mix(tint, vec3<f32>(1.0, 0.97, 0.92), 0.35) * fresnel_sheen * 0.14;
        pbr_input.N = normalize(mix(pbr_input.N, geo_n, 0.72));
        pbr_input.material.perceptual_roughness = clamp(0.39 + micro_rough * 0.5, 0.26, 0.56);
        pbr_input.material.reflectance = vec3<f32>(0.38);
    } else if (zone >= 0.9) {
        // Leather boots, belts, satchels, lapels & metallic/trim accents.
        let accent_shade = mix(0.78, 1.13, up_soft);
        color_rgb = mix(color_rgb, tint * accent_shade, 0.58);
        pbr_input.N = normalize(mix(pbr_input.N, geo_n, 0.50));
        pbr_input.material.perceptual_roughness = clamp(0.36 + micro_rough * 0.75, 0.20, 0.58);
        pbr_input.material.reflectance = vec3<f32>(0.42);
    } else {
        // Zone 0.0: authored high-contrast details (eyes, irises, lips, kitchen toque, boots).
        pbr_input.N = normalize(mix(pbr_input.N, geo_n, 0.85));
        pbr_input.material.perceptual_roughness = clamp(0.46 + micro_rough * 0.4, 0.28, 0.64);
    }

    pbr_input.material.base_color = vec4<f32>(
        color_rgb,
        pbr_input.material.base_color.a,
    );

    pbr_input.material.base_color = alpha_discard(
        pbr_input.material.flags,
        pbr_input.material.alpha_cutoff,
        pbr_input.material.base_color,
    );

    apply_decals(&pbr_input);

@if(PREPASS_PIPELINE)
    return deferred_output(in, pbr_input);
@else {
    var out: FragmentOutput;
    if (pbr_input.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u {
        out.color = apply_pbr_lighting(pbr_input);
    } else {
        out.color = pbr_input.material.base_color;
    }
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
}
