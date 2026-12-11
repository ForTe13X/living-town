import bevy_pbr::render::view_transformations::{frag_coord_to_ndc, position_ndc_to_world};
@if(DEPTH_PREPASS)
import bevy_pbr::prepass::utils::prepass_depth;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> eye: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<uniform> grid_corner: vec2<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var clinical_floor: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var bearings: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var<uniform> ground_context: u32;

@vertex
fn vertex(@location(0) position: vec3<f32>) -> @builtin(position) vec4<f32> {
    return vec4<f32>(position.xy, 1.0, 1.0);
}

fn exposure(delta: vec2<f32>, height: f32) -> f32 {
    let turn = fract(atan2(delta.y, delta.x) * 0.159154943 + 1.0);
    let width = textureDimensions(bearings).x;
    let col = min(u32(turn * f32(width)), width - 1u);
    let span = textureLoad(bearings, vec2<i32>(i32(col), 0), 0).rg;
    let slope = height / max(length(delta), 0.01);
    return select(0.0, 1.0, slope >= span.x && slope <= span.y);
}

@fragment
fn fragment(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    @if(DEPTH_PREPASS) {
        let depth = prepass_depth(pos, 0u);
        if (depth == 0.0) { return vec4(0.025, 0.030, 0.038, 1.0); }
        let world = position_ndc_to_world(frag_coord_to_ndc(vec4(pos.xy, depth, 1.0)));
        let extent = vec2<i32>(textureDimensions(clinical_floor));
        let local = world.xz - grid_corner;
        let p = vec2<i32>(floor(local));
        if (all(p >= vec2<i32>(0)) && all(p < extent)) {
            let footprint = textureLoad(clinical_floor, p, 0).r;
            if (footprint > 0.75) {
                // The active slab and its wall faces remain legible. Facades
                // and props on lower storeys behind this solid slab do not.
                if (world.y >= eye.w - 0.16) { discard; }
                return vec4(0.032, 0.038, 0.046, 0.90);
            }
            if (footprint > 0.25) { discard; } // A real stair opening.
        }
        if (ground_context != 0u) {
            // The grade section reads from the overhead camera. Its exterior
            // context follows the site and does not move with the player.
            let beyond = max(max(-local, local - vec2<f32>(extent)), vec2<f32>(0.0));
            let distance = length(beyond);
            let opacity = mix(0.55, 0.88, smoothstep(2.0, 21.0, distance));
            return vec4(0.025, 0.030, 0.038, opacity * 0.85);
        }
        let delta = world.xz - eye.xz;
        let height = world.y - eye.y;
        if (exposure(delta, height) > 0.5) { discard; }
        // A supported opaque-edge sample immediately adjoining glazing in the
        // source reached half light. A second sample farther into shadow was black.
        let tangent = normalize(vec2(-delta.y, delta.x));
        let near = max(exposure(delta + tangent * 0.5, height), exposure(delta - tangent * 0.5, height));
        let far = max(exposure(delta + tangent, height), exposure(delta - tangent, height));
        let fringe = 0.5 * max(near, 0.5 * far);
        return vec4(0.032, 0.038, 0.046, (1.0 - fringe) * 0.88);
    }
    @else { return vec4(0.0); }
}
