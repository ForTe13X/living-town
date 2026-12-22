import bevy_pbr::{
    render::{
        forward_io::{VertexOutput, FragmentOutput},
        pbr_fragment::pbr_input_from_standard_material,
        pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
        mesh_view_bindings::{view, globals},
        view_transformations::{frag_coord_to_ndc, position_ndc_to_world},
    },
};

@if(DEPTH_PREPASS)
import bevy_pbr::prepass::utils::prepass_depth;

@if(VIEW_TRANSMISSION_TEXTURE)
import bevy_pbr::render::mesh_view_bindings::{view_transmission_texture, view_transmission_sampler};

struct WaterParams {
    deep_color: vec4<f32>,    // rgb = linear deep tint, a = absorption_scale (1.0)
    shallow_color: vec4<f32>, // rgb = linear shallow tint, a = foam_depth_m (0.28)
    flow_params: vec4<f32>,   // xy = flow_dir, z = flow_speed (0.35), w = uv_scale (0.25)
    wave_params: vec4<f32>,   // x = normal_strength (0.65), y = refraction_strength (0.04), z = fresnel_f0 (0.02), w = wet_band_m (0.35)
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> water: WaterParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var water_normal_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var water_normal_sampler: sampler;

fn unpack_bc5_normal(rg: vec2<f32>) -> vec3<f32> {
    let xy = rg * 2.0 - 1.0;
    let z = sqrt(max(1.0 - dot(xy, xy), 0.0));
    return vec3(xy, z);
}

// Report 59 cross-vendor bit-exact u32 PCG hash for water foam parity across NVIDIA & AMD GPUs.
fn pcg_u32(v: u32) -> u32 {
    let state = v * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn hash21(p: vec2<f32>) -> f32 {
    let ix = bitcast<u32>(i32(p.x));
    let iy = bitcast<u32>(i32(p.y));
    let h = pcg_u32(ix ^ pcg_u32(iy + 0x9e3779b9u));
    return f32(h & 0x00ffffffu) * (1.0 / 16777216.0);
}

fn foam_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2(1.0, 0.0));
    let c = hash21(i + vec2(0.0, 1.0));
    let d = hash21(i + vec2(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);

    let t = globals.time % 3600.0;
    let uv_scale = select(0.25, water.flow_params.w, water.flow_params.w > 0.001);
    let flow_len = length(water.flow_params.xy);
    let flow_dir = select(vec2(0.85, 0.52), water.flow_params.xy / max(flow_len, 1e-5), flow_len > 1e-4);
    let flow_speed = water.flow_params.z;
    let normal_strength = select(0.65, water.wave_params.x, water.wave_params.x > 0.001);

    let world_xz = in.world_position.xz;
    let base_uv = world_xz * uv_scale;
    // Dual counter-scrolling flow-aligned wave bands
    let uv_a = base_uv + flow_dir * (t * flow_speed);
    let rot = mat2x2(vec2(0.866, 0.5), vec2(-0.5, 0.866));
    let uv_b = (rot * base_uv) * 1.43 - flow_dir * (t * flow_speed * 0.74);

    let n_a = unpack_bc5_normal(textureSample(water_normal_map, water_normal_sampler, uv_a).rg);
    let n_b = unpack_bc5_normal(textureSample(water_normal_map, water_normal_sampler, uv_b).rg);
    let n_ts = normalize(vec3((n_a.xy + n_b.xy) * normal_strength, max(n_a.z * n_b.z, 1e-3)));

    // Map tangent-space wave normal onto horizontal water plane (+Y up, OpenGL +G = -Z north)
    let base_n = normalize(pbr.world_normal);
    let world_n = normalize(vec3(base_n.x + n_ts.x, max(base_n.y * n_ts.z, 0.25), base_n.z - n_ts.y));
    pbr.N = world_n;

    // Measure water column depth via prepass_depth of underwater bed
    var water_depth = 1.15;
    @if(DEPTH_PREPASS) {
        let bed_depth = prepass_depth(in.position, 0u);
        if bed_depth > 0.0 {
            let bed_world = position_ndc_to_world(frag_coord_to_ndc(vec4(in.position.xy, bed_depth, 1.0)));
            let dy = max(in.world_position.y - bed_world.y, 0.0);
            let dist = length(in.world_position.xyz - bed_world);
            water_depth = select(dy, dist * 0.65, dy < 0.001 && dist > 0.01);
        }
    }

    // Beer-Lambert silt absorption: exp(-depth * vec3(0.42, 0.16, 0.08))
    let absorb_scale = select(1.0, water.deep_color.a, water.deep_color.a > 0.01);
    let sigma = vec3(0.42, 0.16, 0.08) * absorb_scale;
    let transmittance = exp(-water_depth * sigma);
    let volume_scatter = mix(water.deep_color.rgb, water.shallow_color.rgb, exp(-water_depth * 0.55));

    // Shallow UV refraction
    let refract_str = select(0.04, water.wave_params.y, water.wave_params.y > 0.0);
    var refracted_bed = water.shallow_color.rgb * (0.85 + 0.15 * n_ts.x);
    @if(VIEW_TRANSMISSION_TEXTURE) {
        let screen_uv = in.position.xy / view.viewport.zw;
        let refract_uv = clamp(
            screen_uv + world_n.xz * refract_str * clamp(water_depth * 0.9, 0.05, 1.0),
            vec2(0.001),
            vec2(0.999),
        );
        refracted_bed = textureSample(view_transmission_texture, view_transmission_sampler, refract_uv).rgb;
    }

    let water_body = refracted_bed * transmittance + volume_scatter * (vec3(1.0) - transmittance);

    // Schlick Fresnel
    let ndotv = max(dot(world_n, pbr.V), 0.001);
    let f0 = select(0.02, water.wave_params.z, water.wave_params.z > 0.0);
    let fresnel = f0 + (1.0 - f0) * pow(1.0 - ndotv, 5.0);

    // Animated shoreline / pier foam (depth < 0.28 m) + organically warped wet-bank feather.
    // Architectural pools & fountains pass `shallow_color.a` in `(0.005, 0.05)` to opt out of
    // muddy river-bank foam & depth-fade edge clipping while retaining dual-ripple wave shimmer.
    let is_pool = water.shallow_color.a > 0.005 && water.shallow_color.a < 0.05;
    let shore_warp = (foam_noise(world_xz * 1.15) - 0.5) * 0.14
                   + (foam_noise(world_xz * 2.9 + vec2(4.1, -2.7)) - 0.5) * 0.06;
    let organic_depth = max(water_depth + shore_warp, 0.0);
    let foam_limit = select(0.28, water.shallow_color.a, water.shallow_color.a > 0.01);
    let shore_factor = smoothstep(foam_limit, 0.02, organic_depth);
    let wave_lap = 0.5 + 0.5 * sin(organic_depth * 24.0 - t * 2.6 + n_ts.x * 4.0);
    let f_tex = foam_noise(world_xz * 3.8 + flow_dir * (t * 0.55)) * 0.65
              + foam_noise(world_xz * 9.5 - flow_dir * (t * 0.85)) * 0.35;
    let foam_mask = smoothstep(0.42, 0.78, f_tex + wave_lap * 0.35) * shore_factor;
    let wet_splash = smoothstep(0.085, 0.0, organic_depth) * (0.24 + 0.22 * f_tex);
    let foam = select(clamp(foam_mask + wet_splash, 0.0, 1.0), 0.0, is_pool);

    let caustic_raw = pow(clamp(1.0 - abs(n_ts.x - n_ts.y) * 2.4, 0.0, 1.0), 5.0)
                    * (0.55 + 0.45 * foam_noise(world_xz * 2.4 + flow_dir * (t * 0.42)));
    let pool_tint = mix(water.shallow_color.rgb, water.deep_color.rgb, clamp(water_depth * 1.15, 0.15, 0.68));
    let pool_albedo = mix(water_body, pool_tint, 0.74) + vec3(0.04, 0.16, 0.19) * caustic_raw;

    let foam_albedo = vec3(0.84, 0.86, 0.85);
    let final_albedo = select(mix(water_body, foam_albedo, foam * 0.78), pool_albedo, is_pool);
    let base_alpha = clamp(mix(0.42 + 0.52 * (1.0 - transmittance.r), 0.96, fresnel * 0.6 + foam * 0.75), 0.18, 0.98);
    let raw_vertex_feather = clamp(pbr.material.base_color.a, 0.0, 1.0);
    let vertex_feather = smoothstep(0.06, 0.94, clamp(raw_vertex_feather + shore_warp * 1.35, 0.0, 1.0));
    let edge_feather = smoothstep(0.0, 0.18, organic_depth) * vertex_feather;
    let natural_alpha = clamp(base_alpha * mix(0.08 * vertex_feather, 1.0, edge_feather) + foam * 0.24 * edge_feather, 0.0, 0.98);
    let alpha = select(natural_alpha, clamp(mix(0.76, 0.92, fresnel * 0.55), 0.74, 0.94), is_pool);

    pbr.material.base_color = vec4(final_albedo, alpha);
    pbr.material.perceptual_roughness = select(mix(0.06, 0.72, foam), 0.07, is_pool);
    pbr.material.reflectance = select(vec3(clamp(0.48 + fresnel * 0.52, 0.0, 1.0)), vec3(0.26 + fresnel * 0.28), is_pool);

    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
    return out;
}
