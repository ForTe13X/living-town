import bevy_pbr::render::{
    forward_io::VertexOutput,
    view_transformations::{frag_coord_to_ndc, position_ndc_to_world},
};
@if(DEPTH_PREPASS)
import bevy_pbr::prepass::utils::prepass_depth;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> region: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var cell_mask: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var mask_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> transition: f32;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    @if(DEPTH_PREPASS) {
        let depth = prepass_depth(in.position, 0u);
        if (depth == 0.0) { discard; }
        let world = position_ndc_to_world(frag_coord_to_ndc(vec4(in.position.xy, depth, 1.0)));
        let uv = (world.xz - region.xy) / vec2<f32>(textureDimensions(cell_mask));
        if (world.y < region.z || world.y > region.w || any(uv < vec2(0.0)) || any(uv > vec2(1.0))) {
            discard;
        }
        let shade = textureSampleLevel(cell_mask, mask_sampler, uv, 0.0).rg;
        return vec4(0.032, 0.038, 0.046, mix(shade.r, shade.g, transition) * 0.84);
    }
    @else { return vec4(0.0); }
}
