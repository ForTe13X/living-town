// Report 47 (Vertical Slice 2): Live Bevy 0.20.1 GPU-Storage-Buffered Instanced Facade Shader.
//
// Reads 64-byte `GpuFacadeInstancePod` records directly from `@storage(1, read_only)` `ShaderBuffer`
// (`GpuIndirectFacadeMaterial`) — rendering distant horizon modular facade bays with matched
// L1/L3 ray-box interior parallax, 4x4 Bayer cross-fade, and mobile-safe Schlick Fresnel glazing.

import bevy_pbr::render::{
    forward_io::{Vertex, decompress_vertex},
    mesh_functions,
    mesh_view_bindings::view,
    view_transformations::position_world_to_clip,
};

struct IndirectFacadeUniforms {
    // `.x` = night_glow [0..2], `.y` = room_depth (e.g. 1.65), `.z` = fresnel_f0 (0.04..0.10), `.w` = time_s.
    frame_params: vec4<f32>,
    // `.rgb` = twilight/sky Fresnel tint, `.a` = global dither override [0..1].
    sky_tint: vec4<f32>,
};

struct GpuFacadeInstancePod {
    pos_scale: vec4<f32>,
    yaw_height_width_fade: vec4<f32>,
    interior_rgba: vec4<f32>,
    packed_meta: vec4<u32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> u_frame: IndirectFacadeUniforms;

@group(constants::MATERIAL_BIND_GROUP) @binding(1)
var<storage, read> instances: array<GpuFacadeInstancePod>;

struct VertexOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_position: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) interior_rgba: vec4<f32>,
    // `.x` = fade_01, `.y` = room_sig, `.z` = mullion_kit (0..7), `.w` = bay_rhythm (1..8)
    @location(4) fade_and_sig: vec4<f32>,
    // `.x` = storey_rows, `.y` = dist_to_cam_m, `.z` = active_01, `.w` = reserved
    @location(5) inst_metrics: vec4<f32>,
};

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

@vertex
fn vertex(vertex_no_morph: Vertex) -> VertexOut {
    let vertex = decompress_vertex(vertex_no_morph, vertex_no_morph.instance_index);
    let inst_count = arrayLength(&instances);
@if(VERTEX_UVS_B)
    let raw_slot = u32(max(vertex.uv_b.x, 0.0)) + vertex_no_morph.instance_index;
@else
    let raw_slot = vertex_no_morph.instance_index;

    let has_slot = inst_count > 0u && raw_slot < inst_count;
    let safe_idx = select(0u, raw_slot, has_slot);
    let inst = instances[safe_idx];

    let inst_scale = max(inst.pos_scale.w, 0.25);
    let inst_yaw = inst.yaw_height_width_fade.x;
    let inst_height = inst.yaw_height_width_fade.y * inst_scale;
    let inst_width = max(inst.yaw_height_width_fade.z, 1.0) * inst_scale;
    let inst_fade = clamp(inst.yaw_height_width_fade.w, 0.0, 1.0);
    // Keep foreground Ring-1 hero streets clear (< 105 m) and skip tiny sub-1.5 m SKU prop records.
    let dist_xz = length(inst.pos_scale.xz - view.world_position.xz);
    let is_active = has_slot && inst_height >= 1.5 && inst_fade > 0.001 && dist_xz >= 105.0;

    let c_yaw = cos(inst_yaw);
    let s_yaw = sin(inst_yaw);
    let local_scaled = vec3<f32>(
        vertex.position.x * inst_width,
        vertex.position.y * max(inst_height, 1.0),
        vertex.position.z * inst_width,
    );
    let rotated_offset = vec3<f32>(
        local_scaled.x * c_yaw + local_scaled.z * s_yaw,
        local_scaled.y,
        -local_scaled.x * s_yaw + local_scaled.z * c_yaw,
    );
    let inst_local_pos = inst.pos_scale.xyz + rotated_offset;
    let world_from_local = mesh_functions::get_world_from_local(vertex_no_morph.instance_index);
    let world_pos = select(
        vec3<f32>(0.0),
        mesh_functions::mesh_position_local_to_world(
            world_from_local,
            vec4<f32>(inst_local_pos, 1.0),
        ).xyz,
        is_active,
    );

@if(VERTEX_NORMALS)
    let raw_n = vertex.normal;
@else
    let raw_n = vec3<f32>(0.0, 0.0, 1.0);
    let rotated_n = vec3<f32>(
        raw_n.x * c_yaw + raw_n.z * s_yaw,
        raw_n.y,
        -raw_n.x * s_yaw + raw_n.z * c_yaw,
    );
    let world_n = normalize(mesh_functions::mesh_normal_local_to_world(
        rotated_n,
        vertex_no_morph.instance_index,
    ));

@if(VERTEX_UVS_A)
    let uv = vertex.uv;
@else
    let uv = vec2<f32>(0.5, 0.5);

    let variant_bits = inst.packed_meta.y >> 16u;
    let mullion_kit = f32(variant_bits & 7u);
    let bay_rhythm = f32(((variant_bits >> 3u) & 7u) + 1u);
    let storey_rows = clamp(round(max(inst_height, 3.1) / 3.1), 1.0, 24.0);
    let dist_to_cam = length(world_pos - view.world_position.xyz);

    var out: VertexOut;
    out.clip_position = select(
        vec4<f32>(0.0, 0.0, 2.0, 1.0),
        position_world_to_clip(world_pos),
        is_active,
    );
    out.world_position = world_pos;
    out.world_normal = world_n;
    out.uv = uv;
    out.interior_rgba = inst.interior_rgba;
    out.fade_and_sig = vec4<f32>(
        inst_fade,
        f32(inst.packed_meta.z & 255u),
        mullion_kit,
        bay_rhythm,
    );
    out.inst_metrics = vec4<f32>(storey_rows, dist_to_cam, select(0.0, 1.0, is_active), 0.0);
    return out;
}

@fragment
fn fragment(in: VertexOut) -> @location(0) vec4<f32> {
    if in.inst_metrics.z < 0.5 || u_frame.sky_tint.a >= 0.995 {
        discard;
    }

    // Genuine per-instance LOD cross-fade uses 4x4 Bayer dithering; weather/night uses smooth
    // distance atmospheric haze instead of discarding the entire horizon silhouette.
    let lod_fade_out = clamp(1.0 - in.fade_and_sig.x, 0.0, 1.0);
    if lod_fade_out > 0.001 {
        let thresh = bayer4x4(vec2<u32>(in.clip_position.xy));
        if lod_fade_out >= thresh {
            discard;
        }
    }

    let n = normalize(in.world_normal);
    let view_to_cam = normalize(view.world_position.xyz - in.world_position);
    let ray_world = -view_to_cam;
    let up_ref = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(n.y) > 0.92);
    let right = normalize(cross(up_ref, n));
    let up = normalize(cross(n, right));

    let bay_cols = clamp(round(in.fade_and_sig.w), 1.0, 8.0);
    let storey_rows = clamp(round(in.inst_metrics.x), 1.0, 24.0);
    let uv = fract(vec2<f32>(in.uv.x * max(bay_cols * 0.5, 1.0), in.uv.y * storey_rows));
    let kit = u32(round(clamp(in.fade_and_sig.z, 0.0, 7.0)));
    // 8 code-driven architectural mullion/shoji/curtain-wall/factory-sash kits (0 texture taps!)
    var is_mullion = false;
    if kit == 1u {
        // Machiya Shoji fine timber lattice
        let gx = abs(fract(uv.x * 3.0) - 0.5);
        let gy = abs(fract(uv.y * 4.0) - 0.5);
        is_mullion = gx > 0.44 || gy > 0.44;
    } else if kit == 2u {
        // Prairie Chicago horizontal ribbon transom + wide side piers
        is_mullion = uv.x < 0.06 || uv.x > 0.94 || abs(uv.y - 0.26) < 0.025;
    } else if kit == 3u {
        // Bauhaus / Contemporary slim steel curtain-wall grid
        is_mullion = abs(uv.x - 0.33) < 0.016 || abs(uv.x - 0.67) < 0.016 || abs(uv.y - 0.50) < 0.018;
    } else if kit == 4u {
        // Art Deco fluted vertical piers + spandrel band
        is_mullion = uv.x < 0.09 || uv.x > 0.91 || abs(uv.x - 0.5) < 0.032 || uv.y > 0.86;
    } else if kit == 5u {
        // Industrial Heritage 3x3 multi-pane factory sash
        let sx = abs(fract(uv.x * 3.0) - 0.5);
        let sy = abs(fract(uv.y * 3.0) - 0.5);
        is_mullion = sx > 0.45 || sy > 0.45;
    } else if kit == 6u {
        // Nordic Timber & Brick asymmetric casement + hopper
        is_mullion = abs(uv.x - 0.38) < 0.022 || abs(uv.y - 0.72) < 0.020;
    } else if kit == 7u {
        // Mass Timber Contemporary deep brise-soleil post & lintel
        is_mullion = uv.x < 0.07 || uv.y < 0.07 || abs(uv.x - 0.5) < 0.020;
    } else {
        // Default Haussmann wrought-iron double casement matching L3 window geometry
        is_mullion = abs(uv.x - 0.5) < 0.025 || abs(uv.y - 0.35) < 0.020 || abs(uv.y - 0.68) < 0.020;
    }

    let dist_m = max(in.inst_metrics.y, 1.0);
    let dist_haze = 1.0 - exp(-pow(dist_m * (0.00055 + u_frame.sky_tint.a * 0.0028), 2.0));
    let atmo_blend = clamp(max(u_frame.sky_tint.a * 0.65, dist_haze), 0.0, 0.92);

    if is_mullion {
        let frame_tone = select(vec3<f32>(0.05, 0.055, 0.065), vec3<f32>(0.16, 0.12, 0.08), kit == 1u || kit == 7u);
        let fogged_frame = mix(frame_tone, u_frame.sky_tint.rgb, atmo_blend);
        return vec4<f32>(fogged_frame, 1.0);
    }

    let p2 = uv * 2.0 - vec2<f32>(1.0, 1.0);
    let depth = max(u_frame.frame_params.y, 0.55);
    let rdx_raw = dot(ray_world, right);
    let rdy_raw = -dot(ray_world, up);
    let rdx = select(rdx_raw, 0.0005, abs(rdx_raw) < 0.0005);
    let rdy = select(rdy_raw, 0.0005, abs(rdy_raw) < 0.0005);
    let rdz = max(dot(ray_world, -n), 0.14);

    let tx = (select(-1.0, 1.0, rdx > 0.0) - p2.x) / rdx;
    let ty = (select(-1.0, 1.0, rdy > 0.0) - p2.y) / rdy;
    let tz = depth / rdz;
    let t_hit = min(min(tx, ty), tz);
    let hit = vec3<f32>(p2.x + rdx * t_hit, p2.y + rdy * t_hit, rdz * t_hit);

    let base = in.interior_rgba.rgb;
    let occ = clamp(in.interior_rgba.a * max(u_frame.frame_params.x, 0.12), 0.08, 1.6);
    var room_rgb = base * 0.72;
    if !(tz <= tx && tz <= ty) && ty <= tx && rdy < 0.0 {
        let d_lamp = length(hit.xz - vec2<f32>(0.0, depth * 0.5));
        room_rgb = mix(base * 0.85, vec3<f32>(1.0, 0.88, 0.66) * 1.4, smoothstep(0.45, 0.08, d_lamp));
    } else if tz <= tx && tz <= ty {
        // Framed artwork / bookcase silhouette band on back wall
        let shelf = smoothstep(-0.2, -0.15, hit.y) * (1.0 - smoothstep(0.45, 0.50, hit.y));
        room_rgb = mix(base * 0.78, base * 0.50, shelf * 0.45);
    }

    let atten = mix(1.0, 0.65, clamp(hit.z / depth, 0.0, 1.0));
    let ndotv = clamp(dot(n, view_to_cam), 0.0, 1.0);
    let f0 = u_frame.frame_params.z;
    let fresnel = f0 + (1.0 - f0) * pow(1.0 - ndotv, 5.0);
    let lit_rgb = mix(room_rgb * atten * occ, u_frame.sky_tint.rgb, clamp(fresnel * 0.78, 0.0, 0.82));
    let final_rgb = mix(lit_rgb, u_frame.sky_tint.rgb, atmo_blend);
    return vec4<f32>(final_rgb, 1.0);
}
