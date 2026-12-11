import bevy_pbr::render::{
    mesh_view_bindings::view,
    pbr_functions::{apply_pbr_lighting, calculate_view, main_pass_post_lighting_processing},
    pbr_types::{
        PbrInput,
        STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT,
        pbr_input_new,
    },
    forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    view_transformations::position_world_to_clip,
};

struct CrowdInstance {
    world_pos: vec3<f32>,
    yaw: f32,
    clip_frame_a: f32,
    clip_frame_b: f32,
    clip_blend: f32,
    height_scale: f32,
    palette_packed: vec4<u32>,
    flags_lod: vec4<u32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var impostor_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var impostor_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var<storage, read> instances: array<CrowdInstance>;

fn srgb_to_linear_vec3(c: vec3<f32>) -> vec3<f32> {
    let low = c / 12.92;
    let high = pow((c + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));
    return select(high, low, c <= vec3<f32>(0.04045));
}

fn unpack_palette_rgba(packed: u32) -> vec4<f32> {
    let r = f32(packed & 0xffu) / 255.0;
    let g = f32((packed >> 8u) & 0xffu) / 255.0;
    let b = f32((packed >> 16u) & 0xffu) / 255.0;
    let a = f32((packed >> 24u) & 0xffu) / 255.0;
    return vec4<f32>(srgb_to_linear_vec3(vec3<f32>(r, g, b)), a);
}

@vertex
fn vertex(vertex_no_morph: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let vertex = decompress_vertex(vertex_no_morph, vertex_no_morph.instance_index);

    let inst_count = max(arrayLength(&instances), 1u);
    let inst_idx = min(vertex_no_morph.instance_index, inst_count - 1u);
    let inst = instances[inst_idx];

    let to_cam = view.world_position.xyz - inst.world_pos;
    let horiz = vec2<f32>(to_cam.x, to_cam.z);
    let fwd = select(vec2<f32>(0.0, 1.0), normalize(horiz), dot(horiz, horiz) > 1e-6);
    let right = vec2<f32>(fwd.y, -fwd.x);

    // Select the closest of 8 azimuthal cells (4x2 atlas).
    let cy = cos(inst.yaw);
    let sy = sin(inst.yaw);
    let local_cam_x = fwd.x * cy - fwd.y * sy;
    let local_cam_z = fwd.x * sy + fwd.y * cy;
    let az = atan2(local_cam_x, local_cam_z);
    let tau = 6.2831853;
    let wrapped = fract(az / tau + 1.0);
    let sector = u32(floor(wrapped * 8.0 + 0.5)) % 8u;
    let col = f32(sector % 4u);
    let row = f32(sector / 4u);

    let h_scale = select(1.0, inst.height_scale, inst.height_scale > 0.1);
    let xz_scale = mix(1.0, h_scale, 0.45);
    let local_x = vertex.position.x * xz_scale;
    let local_y = vertex.position.y * h_scale;
    let world_pos = inst.world_pos + vec3<f32>(right.x * local_x, local_y, right.y * local_x);

    out.world_position = vec4<f32>(world_pos, 1.0);
    out.position = position_world_to_clip(world_pos);
    out.world_normal = normalize(vec3<f32>(fwd.x, 0.35, fwd.y));

@if(VERTEX_UVS_A)
    out.uv = vec2<f32>((col + vertex.uv.x) * 0.25, (row + vertex.uv.y) * 0.5);

@if(VERTEX_COLORS) {
    let shirt = unpack_palette_rgba(inst.palette_packed.y).rgb;
    out.color = vec4<f32>(mix(vec3<f32>(1.0), shirt * 1.4, 0.35), 1.0);
}

@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = 0u;

    return out;
}

@fragment
fn fragment(in: VertexOutput) -> FragmentOutput {
@if(VERTEX_UVS_A)
    let texel = textureSample(impostor_tex, impostor_sampler, in.uv);
@else
    let texel = vec4<f32>(0.5, 0.5, 0.5, 1.0);

    if (texel.a < 0.45) {
        discard;
    }

    var pbr: PbrInput = pbr_input_new();
    pbr.is_orthographic = view.clip_from_view[3].w == 1.0;
    pbr.V = calculate_view(in.world_position, pbr.is_orthographic);
    pbr.frag_coord = in.position;
    pbr.world_position = in.world_position;
    pbr.world_normal = normalize(in.world_normal);
    pbr.N = pbr.world_normal;
    pbr.material.flags |= STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;

@if(VERTEX_COLORS)
    pbr.material.base_color = vec4<f32>(texel.rgb * in.color.rgb, 1.0);
@else
    pbr.material.base_color = vec4<f32>(texel.rgb, 1.0);

    pbr.material.perceptual_roughness = 0.88;
    pbr.material.metallic = 0.0;
    pbr.material.reflectance = vec3<f32>(0.16);

    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
    return out;
}
