import bevy_pbr::render::{
    mesh_bindings::mesh,
    mesh_functions,
    mesh_view_bindings::view,
    skinning,
    morph::{morph_position, morph_normal, morph_tangent},
    view_transformations::position_world_to_clip,
};
import package::shaders::sward::{blade_motion, shoe_load, flatten_blade};

@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io::{Vertex, VertexOutput, decompress_vertex};
@else
import bevy_pbr::render::forward_io::{Vertex, UncompressedVertex, VertexOutput, decompress_vertex};

@if(PREPASS_PIPELINE && MOTION_VECTOR_PREPASS)
import bevy_pbr::prepass::bindings::previous_view_uniforms;

// SwardFrame prefix, then two bounds and four soles per frame (now, previous).
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<storage, read> wind: array<vec4<f32>, 22>;

fn press(p: vec3<f32>, rise: f32, m: vec4<f32>, first: u32) -> vec4<f32> {
    let bounds = wind[first];
    if (any(p.xz < bounds.xy) || any(p.xz > bounds.zw) || rise == 0.0 || m.w >= 1.) {
        return m;
    }
    let soil = vec3<f32>(p.x, p.y - abs(rise), p.z);
    return flatten_blade(m, rise,
        shoe_load(soil, wind[first + 1u], wind[first + 2u]),
        shoe_load(soil, wind[first + 3u], wind[first + 4u]),
        shoe_load(soil, wind[first + 5u], wind[first + 6u]),
        shoe_load(soil, wind[first + 7u], wind[first + 8u]));
}

fn wind_gust(p: vec2<f32>, phases: vec2<f32>) -> f32 {
    let gust = dot(p, vec2<f32>(0.43, 0.31)) + phases.x;
    let ripple = dot(p, vec2<f32>(1.13, -0.89)) + phases.y;
    return 0.65 * sin(gust) + 0.35 * sin(ripple);
}

// In plan and isometric views the distance to the camera is arbitrary.
// Use the vertical span in metres for an equivalent perspective footprint.
fn canopy_distance(eye_distance: f32, clip: mat4x4<f32>) -> f32 {
    return select(eye_distance, 1.05 / max(abs(clip[1].y), 0.0001), clip[3].w == 1.0);
}

fn blade_normal(wn: vec3<f32>, gust: f32, bend: f32, fade: f32) -> vec3<f32> {
    let tilt = vec3<f32>(0.30, 0.0, 0.216) * gust;
    let ground_n = normalize(vec3<f32>(0.0, 1.0, 0.0) + tilt);
    return normalize(mix(wn + tilt * (bend * 0.72), ground_n, fade * 0.80));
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
    var local_rise = 0.0;

@if(VERTEX_POSITIONS) {
    base_world_pos = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(vertex.position, 1.0));
}
@if(VERTEX_POSITIONS && VERTEX_UVS_B) {
    sway_h = clamp(vertex.uv_b.x, 0.0, 1.0);
    local_rise = vertex.uv_b.y;
}
@elif(VERTEX_POSITIONS && VERTEX_UVS_A) {
    // Untextured ribbons only need one pair of signed wind coordinates.
    sway_h = clamp(vertex.uv.x, 0.0, 1.0);
    local_rise = vertex.uv.y;
}
@elif(VERTEX_POSITIONS) {
    sway_h = clamp(vertex.position.y, 0.0, 1.0);
}
@if(VERTEX_POSITIONS) {
    // Instanced accent cards carry their stem length in the model.
    let rise = local_rise * world_from_local[1].y;
    let cam_dist = canopy_distance(length(view.world_position.xyz - base_world_pos.xyz), view.clip_from_view);
    gust = wind_gust(base_world_pos.xz, wind[0].zw);
    let motion = press(base_world_pos.xyz, rise, blade_motion(cam_dist, sway_h, rise, gust, wind[1].x), 4u);
    fg_fade = motion.w;
    let world_pos = base_world_pos + vec4<f32>(motion.xyz, 0.0);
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
    out.world_normal = blade_normal(wn, gust, sway_h, fg_fade);
}
@if(MOTION_VECTOR_PREPASS) {
    let prev_model = mesh_functions::get_previous_world_from_local(vertex_no_morph.instance_index);
    var prev_world = mesh_functions::mesh_position_local_to_world(prev_model, vec4<f32>(vertex.position, 1.0));
    let prev_distance = canopy_distance(
        length((previous_view_uniforms.view_from_world * prev_world).xyz),
        previous_view_uniforms.clip_from_view,
    );
    let prev_rise = local_rise * prev_model[1].y;
    let prev_gust = wind_gust(prev_world.xz, wind[1].zw);
    let prev_motion = press(prev_world.xyz, prev_rise,
        blade_motion(prev_distance, sway_h, prev_rise, prev_gust, wind[1].y), 13u);
    prev_world += vec4<f32>(prev_motion.xyz, 0.0);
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
    out.world_normal = blade_normal(out.world_normal, gust, sway_h, fg_fade);
}
@if(VERTEX_TANGENTS)
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(
        world_from_local,
        vertex.tangent,
        vertex_no_morph.instance_index
    );
}
@if(VERTEX_COLORS)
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
