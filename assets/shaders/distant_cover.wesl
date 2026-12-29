// Terrain and forest share a mesh. The fourth colour channel carries coverage,
// never opacity. 0.25 marks the crown atlas, 0.5 is turf, 1 is mineral,
// paved or wet. Terrain vertices blend only with other terrain vertices.
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_vertex_output,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_types::STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT,
};
import package::shaders::sward::{meadow, grass_footprint, thatch};

import package::shaders::crown_mask::leaf_sample;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> frame: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<uniform> turf_tint: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var atlas: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var filtering: sampler;

@fragment
fn fragment(vertex: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    let sprig = leaf_sample(atlas, filtering, vertex.uv, vertex.color.a);
    var pbr = pbr_input_from_vertex_output(vertex, front, false);
    pbr.material.flags |= STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
    pbr.material.perceptual_roughness = 0.92;
    pbr.material.reflectance = vec3<f32>(0.18);
    let q = vertex.world_position.xyz;
    let px = grass_footprint(dpdx(q.xz), dpdy(q.xz));
    let cover = vertex.color.a;
    var pigment = vertex.color.rgb;
    if cover < 0.44 {
        // The relief map contains projected normal slopes and a cavity term.
        // Mix in the real sky-facing mesh normals to keep the same stand
        // stable across a slope, a camera orbit and the overhead projection.
        let right_raw = vec3<f32>(pbr.V.z, 0.0, -pbr.V.x);
        let right = right_raw * inverseSqrt(max(dot(right_raw, right_raw), 0.001));
        let up = cross(pbr.V, right);
        let normal = sprig.rg * 2.0 - 1.0;
        let local = right * normal.x + up * normal.y;
        let wood = 1.0 - smoothstep(0.032, 0.12, sprig.b);
        let gain = 0.056 + sprig.b * sprig.b * 0.40;
        let leaves = pigment * vec3<f32>(0.38, 0.65, 0.66) * gain;
        pigment = mix(leaves, vec3<f32>(0.026, 0.017, 0.010), wood);
        pbr.N = normalize(vertex.world_normal + 0.42 * local + vec3<f32>(0.0, 0.42, 0.0));
    } else {
        let field = meadow(frame.xy, q.xz);
        let cover_weight = clamp(2.0 * (1.0 - cover), 0.0, 1.0);
        let light = 0.76 + 0.34 * field.tuft_band + 0.20 * (0.5 - field.stand);
        pigment *= mix(1.0, light, 1.0 - smoothstep(0.9, 3.3, px));
        if cover_weight > 0.001 {
            let height = (0.15 + 0.30 * field.stand) * (1.0 - turf_tint.a);
            let grass = thatch(frame, turf_tint, q.xz, field, pbr.V, pbr.N, px, height);
            let slope = (grass.slope + grass.sway) * cover_weight;
            pigment = mix(pigment, grass.pigment * mix(0.69, 1.04, grass.tip), cover_weight * 0.94);
            pbr.N = normalize(pbr.N + vec3<f32>(slope.x, 0.0, slope.y));
        }
    }
    pbr.material.base_color = vec4<f32>(pigment, 1.0);
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
    return out;
}
