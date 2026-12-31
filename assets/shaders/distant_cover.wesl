// Terrain and forest share a mesh. The fourth colour channel carries coverage,
// never opacity. Zero selects relief, (0, 0.44) carries a crown radius, 0.5 is turf,
// 1 is mineral, paved or wet. Terrain vertices blend only with other terrain vertices.
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::lights,
    pbr_fragment::pbr_input_from_vertex_output,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_types::STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT,
};
import package::shaders::sward::{SwardFrame, meadow, grass_footprint, frost_layer, thatch};
import package::shaders::bedrock::{rock_cover, broken_edge, outcrop, stone_span, stone_normal};

import package::shaders::crown_mask::leaf_sample;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<storage, read> climate: SwardFrame;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var atlas: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var filtering: sampler;

@fragment
fn fragment(vertex: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    let sprig = leaf_sample(atlas, filtering, vertex.uv, vertex.color.a, vertex.world_position.xyz);
    var pbr = pbr_input_from_vertex_output(vertex, front, false);
    pbr.material.flags |= STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
    pbr.material.perceptual_roughness = 0.92;
    pbr.material.reflectance = vec3<f32>(climate.surface.dry_reflectance);
    let frame = climate.current;
    let turf_tint = climate.tint;
    let q = vertex.world_position.xyz;
    let cliff_px = stone_span(dpdx(q), dpdy(q));
    let px = grass_footprint(dpdx(q.xyz), dpdy(q.xyz));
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
        let gain = 0.049 + sprig.b * sprig.b * 0.375;
        let leaves = pigment * vec3<f32>(0.38, 0.56, 0.65) * gain;
        pigment = mix(leaves, vec3<f32>(0.026, 0.017, 0.010), wood);
        let sheet = fract(vertex.uv * 4.0);
        let ridge = vec2<f32>(sheet.x - 0.5, sheet.y - 0.44);
        let core = 1.0 - smoothstep(0.12, 0.60, length(ridge));
        let upness = 1.0 - smoothstep(0.19, 0.76, sheet.y);
        let cap = vertex.uv.y >= 0.75;
        let top = select(upness, 0.7 + core * 0.3, cap);
        let axis = vertex.world_normal.xz * (1.6 - 0.52 * top);
        let curl = vec3<f32>(axis.x, 0.54 + 0.40 * top, axis.y);
        pbr.N = normalize(curl + 0.78 * local);
        pigment *= (0.30 + 0.74 * top) * (0.73 + 0.37 * core);
        // Snow lodges on the upper sprays while the trunk stays dark.
        let catchment = (1.0 - wood) * top * smoothstep(0.42, 0.93, pbr.N.y);
        let rime = climate.surface.snow * catchment * smoothstep(0.10, 0.81, sprig.b);
        pigment = mix(pigment, vec3<f32>(0.56, 0.63, 0.69), 0.54 * rime);
        // Crossed profiles place leaves through the middle of the canopy.
        // Estimate incident light on its sunward shell to avoid projecting
        // a dark cross from one sheet onto the next. Keep trunks in shade.
        if lights.n_directional_lights > 0u {
            let sun = normalize(lights.directional_lights[0].direction_to_light);
            let radius = cover * 16.0;
            let outer = sun * (radius * (0.94 + 0.43 * core) * (1.0 - wood));
            pbr.world_position = vec4(q + outer, 1.);
        }
    } else {
        let field = meadow(frame.xy, q.xz);
        // The same two coordinates that select leaves on the crown mesh
        // carry wetness and natural ground on the terrain. Interpolate silt,
        // then resolve the river edge after the actual slope is known.
        let strata = field.tuft_band - 0.5;
        let wild = clamp(vertex.uv.y, 0., 1.);
        let steep = wild * rock_cover(pbr.N.y, q.y, vertex.uv.y - 1.);
        let water = smoothstep(0.44, 0.68, vertex.uv.x + strata * 0.17)
            * smoothstep(0.69, 0.95, pbr.N.y);
        let frost = frost_layer(frame.xy, q.xz, climate.surface.snow, pbr.N.y);
        let drift = frost.a * wild * (1.0 - water);
        let cover_weight = clamp(2.0 * (1.0 - cover), 0.0, 1.0)
            * (1.0 - smoothstep(0.28, 0.72, drift))
            * (1.0 - water) * (1. - smoothstep(0.73, 0.96, steep));
        let light = 0.76 + 0.34 * field.tuft_band + 0.20 * (0.5 - field.stand);
        pigment *= mix(1.0, light, 1.0 - smoothstep(0.9, 3.3, px));
        if cover_weight > 0.001 {
            let height = (0.15 + 0.30 * field.stand) * (1.0 - turf_tint.a);
            let grass = thatch(frame, turf_tint, q.xz, field, pbr.V, pbr.N, px, height);
            let slope = (grass.slope + grass.sway) * cover_weight;
            pigment = mix(pigment, grass.pigment * mix(0.69, 1.04, grass.tip), cover_weight * 0.94);
            pbr.N = normalize(pbr.N + vec3<f32>(slope.x, 0.0, slope.y));
        }
        if steep > 0.02 {
            let cut = outcrop(frame.xy, q, cliff_px);
            let w = broken_edge(steep, cut.exposure);
            pigment = mix(pigment, cut.color, w);
            pbr.N = stone_normal(pbr.N, w * cut.tilt * 0.72);
        }
        pigment = mix(pigment, frost.rgb, drift);
        pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, 0.42, drift);
        if water > 0.001 {
            let silt = vec3<f32>(0.013, 0.046, 0.055) * (1.0 + 0.33 * strata);
            pigment = mix(pigment, silt, water);
            pbr.material.perceptual_roughness -= water * 0.40;
            pbr.material.reflectance = mix(pbr.material.reflectance, vec3(0.34), water);
        }
    }
    pbr.material.base_color = vec4<f32>(pigment, 1.0);
    var out: FragmentOutput;
    let lit = apply_pbr_lighting(pbr);
    // Fog, depth and motion use the real surface.
    pbr.world_position = vertex.world_position;
    out.color = main_pass_post_lighting_processing(pbr, lit);
    return out;
}
