// `v50` WGPU OGC Cloth & Hair Material Extension (`OgcGarmentMaterial`).
// Reads live GPU-simulated `OgcClothVertex` storage buffer directly in the vertex shader
// with ZERO GPU->CPU readback, blending pinned vertices cleanly with skeletal skinning.

import bevy_pbr::render::{
    mesh_bindings::mesh,
    mesh_functions,
    skinning,
    view_transformations::position_world_to_clip,
};

@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io::{Vertex, VertexOutput, decompress_vertex};
@else
import bevy_pbr::render::forward_io::{Vertex, VertexOutput, decompress_vertex};

struct OgcClothVertex {
    pos: vec4<f32>,
    prev_pos: vec4<f32>,
    rest_pos: vec4<f32>,
    cloth_meta: vec4<f32>,
};

struct OgcGarmentMaterialParams {
    // x = vertex_offset in global OGC buffer, y = vertex_count, z = blend_strength, w = unused
    buffer_info: vec4<u32>,
    // rgb = linear fabric/hair tint multiplier, a = weave micro-contrast
    tint_rgba: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<storage, read> ogc_vertices: array<OgcClothVertex>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<uniform> ogc_params: OgcGarmentMaterialParams;

@vertex
fn vertex(
    vertex_no_morph: Vertex,
    @builtin(vertex_index) vertex_index: u32,
) -> VertexOutput {
    var out: VertexOutput;
    let vertex = decompress_vertex(vertex_no_morph, vertex_no_morph.instance_index);

    let first_vertex = mesh[vertex_no_morph.instance_index].first_vertex_index;
    let local_vid = vertex_index - first_vertex;
    let buf_len = arrayLength(&ogc_vertices);
    let sim_idx = min(ogc_params.buffer_info.x + local_vid, max(buf_len, 1u) - 1u);
    let sim_v = ogc_vertices[sim_idx];

    let mesh_world_from_local = mesh_functions::get_world_from_local(vertex_no_morph.instance_index);

@if(SKINNED)
    var world_from_local = skinning::skin_model(
        vertex.joint_indices,
        vertex.joint_weights,
        vertex_no_morph.instance_index
    );
@else
    var world_from_local = mesh_world_from_local;

    let skinned_world = (world_from_local * vec4<f32>(vertex.position, 1.0)).xyz;
    let sim_delta_local = sim_v.pos.xyz - sim_v.rest_pos.xyz;
    let sim_delta_world = (world_from_local * vec4<f32>(sim_delta_local, 0.0)).xyz;
    let pin_free = clamp(sim_v.pos.w * clamp(sim_v.cloth_meta.x, 0.20, 1.0), 0.0, 1.0)
        * select(0.0, 1.0, ogc_params.buffer_info.y > 0u);
    let final_world_pos = skinned_world + sim_delta_world * pin_free;

    out.world_position = vec4<f32>(final_world_pos, 1.0);
    out.position = position_world_to_clip(final_world_pos);

@if(PREPASS_PIPELINE) {
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(NORMAL_PREPASS_OR_DEFERRED_PREPASS && VERTEX_NORMALS && SKINNED)
    out.world_normal = skinning::skin_normals(world_from_local, vertex.normal);
@if(NORMAL_PREPASS_OR_DEFERRED_PREPASS && VERTEX_NORMALS && !SKINNED)
    out.world_normal = mesh_functions::mesh_normal_local_to_world(vertex.normal, vertex_no_morph.instance_index);
@if(NORMAL_PREPASS_OR_DEFERRED_PREPASS && VERTEX_TANGENTS)
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(
        world_from_local,
        vertex.tangent,
        vertex_no_morph.instance_index
    );
@if(MOTION_VECTOR_PREPASS) {
@if(SKINNED && HAS_PREVIOUS_SKIN)
    let prev_world_from_local = skinning::skin_prev_model(
        vertex.joint_indices,
        vertex.joint_weights,
        vertex_no_morph.instance_index
    );
@elif(SKINNED)
    let prev_world_from_local = world_from_local;
@else
    let prev_world_from_local = mesh_functions::get_previous_world_from_local(
        vertex_no_morph.instance_index
    );

    let prev_skinned_world = (prev_world_from_local * vec4<f32>(vertex.position, 1.0)).xyz;
    let prev_sim_delta_local = sim_v.prev_pos.xyz - sim_v.rest_pos.xyz;
    let prev_sim_delta_world = (prev_world_from_local * vec4<f32>(prev_sim_delta_local, 0.0)).xyz;
    let prev_world_pos = prev_skinned_world + prev_sim_delta_world * pin_free;
    out.previous_world_position = vec4<f32>(prev_world_pos, 1.0);
}
}
@else {
@if(VERTEX_NORMALS && SKINNED)
    out.world_normal = skinning::skin_normals(world_from_local, vertex.normal);
@if(VERTEX_NORMALS && !SKINNED)
    out.world_normal = mesh_functions::mesh_normal_local_to_world(vertex.normal, vertex_no_morph.instance_index);
@if(VERTEX_TANGENTS)
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(
        world_from_local,
        vertex.tangent,
        vertex_no_morph.instance_index
    );
}

@if(VERTEX_COLORS)
    // Pins are already in the simulation buffer. The prepared mesh
    // carries the same tailoring colours as the standard cloth path.
    out.color = vertex.color;
@if(VERTEX_UVS_A)
    out.uv = vertex.uv;
@if(VERTEX_UVS_B)
    out.uv_b = vertex.uv_b;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = vertex_no_morph.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(
        vertex_no_morph.instance_index, mesh_world_from_local[3]);

    return out;
}
