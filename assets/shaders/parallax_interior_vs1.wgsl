// Vertical Slice 1 (Report 46): Ray-Box Interior Mapping Parallax + Fresnel Glazing
// + 4x4 Bayer Dither L1->L2 Cross-Fade Shader for Zero-Pop Modular Facades (Bevy 0.20 / wgpu).
//
// Consumes the exact 64-byte `GpuFacadeInstancePod` room palette (`interior_rgba`) derived from
// `BuildingGenomeId::matched_interior_signature()` so upper-story L1 windows match L3 interiors 1:1.

struct ParallaxFacadeUniforms {
    // Matched room RGB from `matched_parallax_room_palette` + warm occupancy intensity in `.a`.
    interior_rgba: vec4<f32>,
    // `.x` = virtual room depth (e.g. 0.65), `.y` = mullion count, `.z` = L1->L2 dither fade [0..1], `.w` = night_factor [0..1].
    room_params: vec4<f32>,
    // `.rgb` = twilight/sky Fresnel tint, `.a` = Fresnel F0 (0.04 glass).
    sky_fresnel: vec4<f32>,
};

@group(2) @binding(0)
var<uniform> u_facade: ParallaxFacadeUniforms;

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) view_dir_ts: vec3<f32>,
    @location(2) normal_ws: vec3<f32>,
};

fn bayer4x4(pixel: vec2<u32>) -> f32 {
    let idx = (pixel.y & 3u) * 4u + (pixel.x & 3u);
    let m = array<f32, 16>(
         0.0,  8.0,  2.0, 10.0,
        12.0,  4.0, 14.0,  6.0,
         3.0, 11.0,  1.0,  9.0,
        15.0,  7.0, 13.0,  5.0
    );
    return (m[idx] + 0.5) / 16.0;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    // Smooth 6m L1->L2 cross-fade via screen-space Bayer dither (eliminates hard binary pop!).
    let fade_out = u_facade.room_params.z;
    if (fade_out > 0.001) {
        let thresh = bayer4x4(vec2<u32>(in.clip_position.xy));
        if (fade_out >= thresh) {
            discard;
        }
    }

    let uv = fract(in.uv);
    let v = normalize(in.view_dir_ts);
    let depth = max(u_facade.room_params.x, 0.25);

    // Ray-box intersection inside canonical unit room [0..1] x [0..1] x [-depth..0]
    let pos = vec3<f32>(uv.x, uv.y, 0.0);
    let inv_v = 1.0 / select(v, vec3<f32>(1e-4), abs(v) < vec3<f32>(1e-4));

    let t_x = select((0.0 - pos.x) * inv_v.x, (1.0 - pos.x) * inv_v.x, v.x > 0.0);
    let t_y = select((0.0 - pos.y) * inv_v.y, (1.0 - pos.y) * inv_v.y, v.y > 0.0);
    let t_z = (-depth - pos.z) * inv_v.z;

    let t_hit = min(min(max(t_x, 0.0), max(t_y, 0.0)), max(t_z, 0.0));
    let hit = pos + v * t_hit;

    // Differentiate back wall, warm ceiling, floor, and side walls without extra texture lookups!
    let base_rgb = u_facade.interior_rgba.rgb;
    let occ = u_facade.interior_rgba.a * mix(0.28, 1.0, u_facade.room_params.w);

    var room_col = base_rgb * 0.65;
    if (hit.y > 0.96) {
        // Warm recessed ceiling lamp glow
        let lamp_dist = length(hit.xz - vec2<f32>(0.5, -depth * 0.5));
        let lamp = smoothstep(0.32, 0.06, lamp_dist);
        room_col = mix(base_rgb * 0.85, vec3<f32>(1.0, 0.90, 0.70) * 1.45, lamp);
    } else if (hit.y < 0.04) {
        // Timber parquet floor (darker than walls)
        room_col = base_rgb * 0.38;
    } else if (hit.z <= -depth + 0.02) {
        // Back wall with subtle framed artwork / bookshelf silhouette band
        let band = smoothstep(0.30, 0.34, hit.y) * (1.0 - smoothstep(0.68, 0.72, hit.y));
        room_col = mix(base_rgb * 0.74, base_rgb * 0.52, band * 0.55);
    }

    // Subtle interior depth fog + occupancy emission scaling
    let depth_atten = mix(1.0, 0.68, clamp(-hit.z / depth, 0.0, 1.0));
    room_col = room_col * depth_atten * occ;

    // Architectural dark wrought-iron window mullions matching the L3 window grammar
    let mull_x = abs(uv.x - 0.5) < 0.022;
    let mull_y = abs(uv.y - 0.62) < 0.022;
    if (mull_x || mull_y) {
        return vec4<f32>(0.07, 0.08, 0.09, 1.0);
    }

    // Mobile-safe Schlick Fresnel glass reflection (avoids costly screen-space transmission!)
    let ndotv = clamp(abs(v.z), 0.0, 1.0);
    let f0 = u_facade.sky_fresnel.a;
    let fresnel = f0 + (1.0 - f0) * pow(1.0 - ndotv, 5.0);
    let final_rgb = mix(room_col, u_facade.sky_fresnel.rgb, clamp(fresnel * 0.75, 0.0, 0.82));

    return vec4<f32>(final_rgb, 1.0);
}
