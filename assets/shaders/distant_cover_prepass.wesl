import bevy_pbr::prepass::io::{VertexOutput, FragmentOutput};

@if(MOTION_VECTOR_PREPASS)
import bevy_pbr::render::mesh_view_bindings::view;
@if(MOTION_VECTOR_PREPASS)
import bevy_pbr::prepass::bindings::previous_view_uniforms;

import package::shaders::crown_mask::leaf_sample;

@group(constants::MATERIAL_BIND_GROUP) @binding(2) var atlas: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var filtering: sampler;

@if(PREPASS_FRAGMENT)
@fragment
fn fragment(vertex: VertexOutput) -> FragmentOutput {
    let cover = leaf_sample(atlas, filtering, vertex.uv, vertex.color.a, vertex.world_position.xyz);
    var out: FragmentOutput;
    @if(NORMAL_PREPASS)
    out.normal = vec4<f32>(normalize(vertex.world_normal) * 0.5 + vec3<f32>(0.5), 1.0);
    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    out.frag_depth = vertex.unclipped_depth;
    @if(MOTION_VECTOR_PREPASS) {
        let now = view.unjittered_clip_from_world * vertex.world_position;
        let prev = previous_view_uniforms.unjittered_clip_from_world * vertex.previous_world_position;
        out.motion_vector = (now.xy / now.w - prev.xy / prev.w) * vec2<f32>(0.5, -0.5);
    }
    return out;
}

@if(!PREPASS_FRAGMENT)
@fragment
fn fragment(vertex: VertexOutput) {
    let cover = leaf_sample(atlas, filtering, vertex.uv, vertex.color.a, vertex.world_position.xyz);
}
