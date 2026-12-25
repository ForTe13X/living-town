import bevy_pbr::render::{
    mesh_view_bindings::view,
    pbr_functions::{apply_pbr_lighting, calculate_view, main_pass_post_lighting_processing, prepare_world_normal},
    pbr_types::{
        PbrInput,
        STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT,
        pbr_input_new,
    },
    view_transformations::position_world_to_clip,
};

@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex};
@else
import bevy_pbr::render::forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex};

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

struct VatParams {
    bbox_min: vec4<f32>,
    bbox_max: vec4<f32>,
    tex_info: vec4<f32>, // x = vertex_count, y = total_frames, z = 1/vertex_count, w = 1/total_frames
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> vat_params: VatParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var vat_pos_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var vat_nrm_tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var vat_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var<storage, read> instances: array<CrowdInstance>;

fn decode_octa_normal(e: vec2<f32>) -> vec3<f32> {
    var v = vec3<f32>(e.x, e.y, 1.0 - abs(e.x) - abs(e.y));
    if (v.z < 0.0) {
        let ox = v.x;
        let oy = v.y;
        let sx = select(-1.0, 1.0, ox >= 0.0);
        let sy = select(-1.0, 1.0, oy >= 0.0);
        v.x = (1.0 - abs(oy)) * sx;
        v.y = (1.0 - abs(ox)) * sy;
    }
    return normalize(v);
}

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

fn resolve_instance_tint(inst: CrowdInstance, region_weights: vec4<f32>) -> vec4<f32> {
    let c0 = unpack_palette_rgba(inst.palette_packed.x); // skin (ResidentDNA pigment)
    let c1 = unpack_palette_rgba(inst.palette_packed.y); // primary outfit (outer/inner top)
    let c2 = unpack_palette_rgba(inst.palette_packed.z); // secondary outfit (bottoms)
    let c3 = unpack_palette_rgba(inst.palette_packed.w); // accent / footwear / hair
    let w_sum = max(dot(region_weights, vec4<f32>(1.0)), 1e-5);
    let w = region_weights / w_sum;
    let rgb = c0.rgb * w.x + c1.rgb * w.y + c2.rgb * w.z + c3.rgb * w.w;
    // Pack skin mask (`w.x`) into vertex-color alpha so fragment shading matches CC0 skin vs fabric PBR.
    return vec4<f32>(rgb, clamp(w.x, 0.0, 1.0));
}

fn sample_vat_pos(u: f32, frame: f32) -> vec3<f32> {
    let inv_h = vat_params.tex_info.w;
    let max_row = max(vat_params.tex_info.y - 1.0, 0.0);
    // Snap strictly to integer texel row centers so linear-filtered VAT atlases never bleed
    // across adjacent clip row boundaries during crossfades; temporal blend uses mix(pos_a, pos_b).
    let row = clamp(floor(frame + 0.5), 0.0, max_row);
    let v = clamp((row + 0.5) * inv_h, 0.5 * inv_h, 1.0 - 0.5 * inv_h);
    let raw = textureSampleLevel(vat_pos_tex, vat_sampler, vec2<f32>(u, v), 0.0).xyz;
    let encoded = clamp(raw, vec3<f32>(0.0), vec3<f32>(1.0));
    return mix(vat_params.bbox_min.xyz, vat_params.bbox_max.xyz, encoded);
}

fn sample_vat_normal(u: f32, frame: f32) -> vec3<f32> {
    let inv_h = vat_params.tex_info.w;
    let max_row = max(vat_params.tex_info.y - 1.0, 0.0);
    let row = clamp(floor(frame + 0.5), 0.0, max_row);
    let v = clamp((row + 0.5) * inv_h, 0.5 * inv_h, 1.0 - 0.5 * inv_h);
    let encoded = textureSampleLevel(vat_nrm_tex, vat_sampler, vec2<f32>(u, v), 0.0).xy;
    return decode_octa_normal(encoded);
}

fn rotate_y(v: vec3<f32>, yaw: f32) -> vec3<f32> {
    let c = cos(yaw);
    let s = sin(yaw);
    return vec3<f32>(v.x * c + v.z * s, v.y, -v.x * s + v.z * c);
}

// Inverse-transpose normal transform for non-uniform (xz_scale, h_scale, xz_scale) + Y rotation.
fn transform_vat_normal(local_n: vec3<f32>, xz_scale: f32, h_scale: f32, yaw: f32) -> vec3<f32> {
    let inv_scale = vec3<f32>(
        1.0 / max(xz_scale, 1e-4),
        1.0 / max(h_scale, 1e-4),
        1.0 / max(xz_scale, 1e-4),
    );
    let scaled_n = normalize(local_n * inv_scale);
    return normalize(rotate_y(scaled_n, yaw));
}

@vertex
fn vertex(vertex_no_morph: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let vertex = decompress_vertex(vertex_no_morph, vertex_no_morph.instance_index);

    let inst_count = max(arrayLength(&instances), 1u);
    let inst_idx = min(vertex_no_morph.instance_index, inst_count - 1u);
    let inst = instances[inst_idx];

@if(VERTEX_UVS_B)
    let vat_u = vertex.uv_b.x;
@else
    let vat_u = 0.5 * vat_params.tex_info.z;

    let blend = clamp(inst.clip_blend, 0.0, 1.0);
    let pos_a = sample_vat_pos(vat_u, inst.clip_frame_a);
    let pos_b = sample_vat_pos(vat_u, inst.clip_frame_b);
    let local_pos = mix(pos_a, pos_b, blend);

    // Unify stature & XZ proportion scaling 1:1 with `CrowdCC0` (`Vec3::splat(h_scale)`) and
    // `LOD3Impostor` so crossing `55 m / 65 m / 250 m` preserves silhouette height & breadth.
    let h_scale = select(1.0, inst.height_scale, inst.height_scale > 0.1);
    let xz_scale = h_scale;
    let scaled_pos = vec3<f32>(local_pos.x * xz_scale, local_pos.y * h_scale, local_pos.z * xz_scale);
    let world_pos = rotate_y(scaled_pos, inst.yaw) + inst.world_pos;

    out.world_position = vec4<f32>(world_pos, 1.0);
    out.position = position_world_to_clip(world_pos);

@if(PREPASS_PIPELINE) {
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(NORMAL_PREPASS_OR_DEFERRED_PREPASS) {
    let nrm_a = sample_vat_normal(vat_u, inst.clip_frame_a);
    let nrm_b = sample_vat_normal(vat_u, inst.clip_frame_b);
    let local_n = normalize(mix(nrm_a, nrm_b, blend));
    out.world_normal = transform_vat_normal(local_n, xz_scale, h_scale, inst.yaw);
}
@if(MOTION_VECTOR_PREPASS) {
    // Reconstruct genuine previous-frame world vertex position from per-instance XZ locomotion
    // delta packed into `flags_lod.w` (2x16 snorm in [-4, 4] m/frame), dt-invariant VAT
    // clip-phase step ([0, 2] frames) and shortest-arc yaw turn delta ([-PI, PI] rad) packed
    // into `flags_lod.y >> 16u` (`bits 16..23` = i8 yaw/PI, `bits 24..31` = u8 step/2.0), plus
    // high-precision i16 yaw delta in `flags_lod.x[16..32]` and crossfade sign bit `flags_lod.x & 1u`:
    // - Normal playback (`flags_lod.x & 1 == 0`): `pos_a` is older frame, `pos_b` is newer frame.
    // - Crossfade (`flags_lod.x & 1 != 0`): `pos_a` is new clip, `pos_b` is old clip (blend 1->0).
    let world_delta_xz = unpack2x16snorm(inst.flags_lod.w) * 4.0;
    let prev_inst_pos = inst.world_pos - vec3<f32>(world_delta_xz.x, 0.0, world_delta_xz.y);
    let kin_packed = inst.flags_lod.y >> 16u;
    let raw_yaw_u = kin_packed & 0xffu;
    let raw_yaw_i = select(i32(raw_yaw_u), i32(raw_yaw_u) - 256, raw_yaw_u >= 128u);
    let yaw_delta_kin = clamp(f32(raw_yaw_i) / 127.0, -1.0, 1.0) * 3.14159265;
    let raw_yaw_i16 = bitcast<i32>(inst.flags_lod.x) >> 16;
    let yaw_delta_hi = (f32(raw_yaw_i16) / 32767.0) * 3.14159265;
    let yaw_delta = select(yaw_delta_kin, yaw_delta_hi, raw_yaw_i16 != 0);
    let frame_step = (f32((kin_packed >> 8u) & 0xffu) / 255.0) * 2.0;
    let is_crossfade = (inst.flags_lod.x & 1u) != 0u;
    let frame_dir_sign = select(1.0, -1.0, is_crossfade);
    let prev_local_pos = local_pos - (pos_b - pos_a) * (frame_step * frame_dir_sign);
    let prev_scaled_pos = vec3<f32>(
        prev_local_pos.x * xz_scale,
        prev_local_pos.y * h_scale,
        prev_local_pos.z * xz_scale,
    );
    let prev_world_pos = rotate_y(prev_scaled_pos, inst.yaw - yaw_delta) + prev_inst_pos;
    out.previous_world_position = vec4<f32>(prev_world_pos, 1.0);
}
}
@else {
    let nrm_a = sample_vat_normal(vat_u, inst.clip_frame_a);
    let nrm_b = sample_vat_normal(vat_u, inst.clip_frame_b);
    let local_n = normalize(mix(nrm_a, nrm_b, blend));
    out.world_normal = transform_vat_normal(local_n, xz_scale, h_scale, inst.yaw);
}

@if(VERTEX_UVS_A)
    out.uv = vertex.uv;
@if(VERTEX_UVS_B)
    out.uv_b = vertex.uv_b;

@if(VERTEX_COLORS)
    out.color = resolve_instance_tint(inst, vertex.color);

@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = 0u;

    return out;
}

@if(!PREPASS_PIPELINE)
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr: PbrInput = pbr_input_new();
    pbr.is_orthographic = view.clip_from_view[3].w == 1.0;
    pbr.V = calculate_view(in.world_position, pbr.is_orthographic);
    pbr.frag_coord = in.position;
    pbr.world_position = in.world_position;
    pbr.world_normal = prepare_world_normal(in.world_normal, false, is_front);
    pbr.N = normalize(pbr.world_normal);

    pbr.material.flags |= STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
@if(VERTEX_COLORS)
    let raw_col = in.color;
@else
    let raw_col = vec4<f32>(0.55, 0.58, 0.62, 1.0);

    // Per-region calibrated skin vs woven-fabric PBR shading so LOD2 VAT crowd matches
    // LOD0/LOD1 CC0 ResidentDNA albedo, roughness, reflectance & grazing sheen seamlessly at 65 m.
    let skin_w = clamp(raw_col.a, 0.0, 1.0);
    let luma = dot(raw_col.rgb, vec3<f32>(0.299, 0.587, 0.114));
    let ndotv = clamp(dot(pbr.N, pbr.V), 0.0, 1.0);
    let cloth_sheen = pow(1.0 - ndotv, 3.2) * mix(0.088, 0.018, skin_w);
    let height_ao = clamp(0.89 + 0.14 * clamp(pbr.N.y * 0.5 + 0.5, 0.0, 1.0), 0.86, 1.04);
    let rgb_floored = max(raw_col.rgb, vec3<f32>(0.048));
    pbr.material.base_color = vec4<f32>(
        clamp(rgb_floored * height_ao + vec3<f32>(cloth_sheen), vec3<f32>(0.0), vec3<f32>(1.0)),
        1.0
    );
    let cloth_rough = mix(0.70, 0.86, clamp(luma * 1.12, 0.0, 1.0));
    pbr.material.perceptual_roughness = mix(cloth_rough, 0.54, skin_w);
    pbr.material.metallic = 0.0;
    let cloth_refl = mix(0.28, 0.22, clamp(luma, 0.0, 1.0));
    pbr.material.reflectance = vec3<f32>(mix(cloth_refl, 0.36, skin_w));

    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
    return out;
}

@if(PREPASS_PIPELINE && PREPASS_FRAGMENT)
@fragment
fn fragment(in: VertexOutput) -> FragmentOutput {
    var out: FragmentOutput;
@if(NORMAL_PREPASS)
    out.normal = vec4<f32>(in.world_normal * 0.5 + vec3<f32>(0.5), 1.0);
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    out.frag_depth = in.unclipped_depth;
    return out;
}
