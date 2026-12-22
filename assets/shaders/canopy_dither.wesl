// Screen-door 4x4 Bayer dither cutaway shader for tree foliage crowns (`CanopyDitherMaterial`).
// Keeps foliage strictly in the AlphaMask3d / early-Z path with zero transparent blend overdraw.
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct CanopyDitherParams {
    // `.x` = cutaway fade_out [0..1] (0.0 = solid canopy, 1.0 = fully dithered away).
    params: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var<uniform> u_canopy: CanopyDitherParams;

fn bayer4x4(pixel: vec2<u32>) -> f32 {
    let idx = (pixel.y & 3u) * 4u + (pixel.x & 3u);
    var m = array<f32, 16>(
         0.0,  8.0,  2.0, 10.0,
        12.0,  4.0, 14.0,  6.0,
         3.0, 11.0,  1.0,  9.0,
        15.0,  7.0, 13.0,  5.0,
    );
    return (m[idx] + 0.5) / 16.0;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    // Sample standard foliage PBR maps in uniform control flow before screen-door dither discard.
    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color = alpha_discard(
        pbr.material.flags,
        pbr.material.alpha_cutoff,
        pbr.material.base_color,
    );

    let fade_out = clamp(u_canopy.params.x, 0.0, 1.0);
    if fade_out > 0.001 {
        let thresh = bayer4x4(vec2<u32>(in.position.xy));
        if fade_out >= thresh {
            discard;
        }
    }

    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
    return out;
}
