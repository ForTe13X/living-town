import bevy_pbr::render::{
    mesh_bindings::mesh,
    mesh_functions,
    mesh_view_bindings::view,
    skinning,
    morph::{morph_position, morph_normal, morph_tangent},
    view_transformations::position_world_to_clip,
};

@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io::{Vertex, VertexOutput, decompress_vertex};
@else
import bevy_pbr::render::forward_io::{Vertex, UncompressedVertex, VertexOutput, decompress_vertex};

// x = current sway time, y = amplitude, z = angular speed, w = previous frame sway time
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> wind_params: vec4<f32>;

fn wind_gust(wp: vec3<f32>, t: f32) -> f32 {
    let phase = wp.x * 0.43 + wp.z * 0.31 - t * wind_params.z;
    let ripple = wp.x * 1.13 - wp.z * 0.89 + t * (wind_params.z * 1.6);
    return sin(phase) * 0.65 + sin(ripple) * 0.35;
}

@if(!PREPASS_PIPELINE && MORPH_TARGETS)
fn morph_vertex(vertex_in: UncompressedVertex, instance_index: u32) -> UncompressedVertex {
    var vertex = vertex_in;
    let first_vertex = mesh[instance_index].first_vertex_index;
    let vertex_index = vertex.index - first_vertex;
    let morph_descriptor_index = mesh[instance_index].morph_descriptor_index;

    let weight_count = bevy_pbr::render::morph::layer_count(morph_descriptor_index);
    for (var i: u32 = 0u; i < weight_count; i++) {
        let weight = bevy_pbr::render::morph::weight_at(i, morph_descriptor_index);
        if weight == 0.0 {
            continue;
        }
        vertex.position += weight * morph_position(vertex_index, i, morph_descriptor_index);
        @if(VERTEX_NORMALS)
        vertex.normal += weight * morph_normal(vertex_index, i, morph_descriptor_index);
        @if(VERTEX_TANGENTS)
        vertex.tangent += vec4(weight * morph_tangent(vertex_index, i, morph_descriptor_index), 0.0);
    }
    return vertex;
}

@vertex
fn vertex(vertex_no_morph: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let uncompressed_vertex_no_morph = decompress_vertex(vertex_no_morph, vertex_no_morph.instance_index);
@if(!PREPASS_PIPELINE && MORPH_TARGETS)
    var vertex = morph_vertex(uncompressed_vertex_no_morph, vertex_no_morph.instance_index);
@else
    var vertex = uncompressed_vertex_no_morph;

    let mesh_world_from_local = mesh_functions::get_world_from_local(vertex_no_morph.instance_index);

@if(SKINNED)
    var world_from_local = skinning::skin_model(
        vertex.joint_indices,
        vertex.joint_weights,
        vertex_no_morph.instance_index
    );
@else
    var world_from_local = mesh_world_from_local;

    var base_world_pos = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    var sway_h = 0.0;
    var gust = 0.0;
    var fg_fade = 0.0;
    var settle_drop = 0.0;

@if(VERTEX_POSITIONS) {
    base_world_pos = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(vertex.position, 1.0));
}
@if(VERTEX_POSITIONS && VERTEX_UVS_B) {
    sway_h = clamp(vertex.uv_b.x, 0.0, 1.0);
}
@if(VERTEX_POSITIONS && !VERTEX_UVS_B) {
    sway_h = clamp(vertex.position.y, 0.0, 1.0);
}
@if(VERTEX_POSITIONS) {
    let cam_dist = length(view.world_position.xyz - base_world_pos.xyz);
    // Smooth Ring-1 foreground -> distant-grass handoff band (22..38 m):
    // gently settle blade tips into `natural_soil.wesl`'s distant grass canopy
    // so instanced grass cards dissolve organically with zero hard geometry edge.
    fg_fade = smoothstep(22.0, 38.0, cam_dist);
    settle_drop = sway_h * fg_fade * 0.12;
    gust = wind_gust(base_world_pos.xyz, wind_params.x);
    let bend = sway_h * sway_h * wind_params.y * mix(1.0, 0.55, fg_fade);
    var world_pos = base_world_pos;
    world_pos.y -= settle_drop;
    world_pos.x += gust * bend;
    world_pos.z += gust * 0.65 * bend;
    out.world_position = world_pos;
    out.position = position_world_to_clip(world_pos.xyz);
}

@if(PREPASS_PIPELINE) {
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(NORMAL_PREPASS_OR_DEFERRED_PREPASS && VERTEX_NORMALS) {
    var wn = mesh_functions::mesh_normal_local_to_world(
        vertex.normal,
        vertex_no_morph.instance_index
    );
    let tip_blend = clamp(sway_h * mix(0.35, 0.24, fg_fade), 0.0, 0.35);
    let gust_tilt = vec3<f32>(gust * 0.45, 0.0, gust * 0.30);
    let animated_n = normalize(mix(wn, normalize(wn + gust_tilt), tip_blend));
    let ground_n = normalize(vec3<f32>(gust * 0.28, 1.0, gust * 0.20));
    out.world_normal = normalize(mix(animated_n, ground_n, fg_fade * 0.72));
}
@if(MOTION_VECTOR_PREPASS) {
    let prev_model = mesh_functions::get_previous_world_from_local(vertex_no_morph.instance_index);
    var prev_world = mesh_functions::mesh_position_local_to_world(prev_model, vec4<f32>(vertex.position, 1.0));
    let prev_gust = wind_gust(prev_world.xyz, wind_params.w);
    let prev_bend = sway_h * sway_h * wind_params.y * mix(1.0, 0.55, fg_fade);
    prev_world.y -= settle_drop;
    prev_world.x += prev_gust * prev_bend;
    prev_world.z += prev_gust * 0.65 * prev_bend;
    out.previous_world_position = prev_world;
}
}
@else {
@if(VERTEX_NORMALS && SKINNED)
    out.world_normal = skinning::skin_normals(world_from_local, vertex.normal);
@if(VERTEX_NORMALS && !SKINNED)
    out.world_normal = mesh_functions::mesh_normal_local_to_world(
        vertex.normal,
        vertex_no_morph.instance_index
    );
@if(VERTEX_NORMALS && VERTEX_POSITIONS) {
    let tip_blend = clamp(sway_h * mix(0.35, 0.24, fg_fade), 0.0, 0.35);
    let gust_tilt = vec3<f32>(gust * 0.45, 0.0, gust * 0.30);
    let animated_n = normalize(mix(out.world_normal, normalize(out.world_normal + gust_tilt), tip_blend));
    let ground_n = normalize(vec3<f32>(gust * 0.28, 1.0, gust * 0.20));
    out.world_normal = normalize(mix(animated_n, ground_n, fg_fade * 0.72));
}
@if(VERTEX_TANGENTS)
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(
        world_from_local,
        vertex.tangent,
        vertex_no_morph.instance_index
    );
@if(VERTEX_COLORS)
    out.color = vertex.color;
}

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
