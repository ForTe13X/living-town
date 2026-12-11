import bevy_pbr::render::view_transformations::{frag_coord_to_ndc, position_ndc_to_world};
@if(DEPTH_PREPASS)
import bevy_pbr::prepass::utils::prepass_depth;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> grid: vec4<f32>; // corner XZ, floor Y, wall height
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<uniform> eye: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var<uniform> port: vec4<f32>; // midpoint XZ and normal
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var sight: texture_2d<f32>;

@vertex
fn vertex(@location(0) position: vec3<f32>) -> @builtin(position) vec4<f32> {
    return vec4<f32>(position.xy, 1.0, 1.0);
}

fn retained(cell: vec2<i32>) -> bool {
    let size = vec2<i32>(textureDimensions(sight));
    return all(cell >= vec2<i32>(0)) && all(cell < size) && textureLoad(sight,cell,0).r > 0.75;
}

fn aperture(world: vec3<f32>) -> bool {
    let offset = world - eye.xyz;
    let direction = dot(offset.xz, port.zw);
    if (direction <= 0.0001) { return false; }
    let t = dot(port.xy - eye.xz, port.zw) / direction;
    if (t <= 0.0 || t >= 1.0) { return false; }
    let hit = eye.xyz + offset * t;
    let along = dot(hit.xz - port.xy, vec2(-port.w, port.z));
    return abs(along) < 0.322 && hit.y > grid.z + 1.009 && hit.y < grid.z + 1.771;
}

@fragment
fn fragment(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    @if(DEPTH_PREPASS) {
        let depth = prepass_depth(pos, 0u);
        if (depth > 0.0) {
            let world = position_ndc_to_world(frag_coord_to_ndc(vec4(pos.xy, depth, 1.0)));
            let location = world.xz - grid.xy;
            let index = vec2<i32>(floor(location));
            if (all(index >= vec2<i32>(0)) && all(index < vec2<i32>(textureDimensions(sight)))) {
                let value = textureLoad(sight, index, 0).rg;
                if (world.y >= grid.z - 0.14 && world.y <= grid.z + grid.w) {
                    if (value.r > 0.75) { discard; }
                    if (value.r > 0.25) {
                        let f = fract(location);
                        if ((f.x < 0.065 && retained(index + vec2<i32>(-1,0))) ||
                            (f.x > 0.935 && retained(index + vec2<i32>(1,0))) ||
                            (f.y < 0.065 && retained(index + vec2<i32>(0,-1))) ||
                            (f.y > 0.935 && retained(index + vec2<i32>(0,1)))) { discard; }
                    }
                }
                // The window frame and paint straddle the real partition by a few cm.
                let wall_depth = dot(world.xz - port.xy, port.zw);
                if (eye.w > 0.5 && value.g > 0.5 && abs(wall_depth) < 0.055
                    && world.y >= grid.z - 0.14 && world.y <= grid.z + grid.w) { discard; }
                // Only the matching lower hall is behind this upstairs aperture.
                if (eye.w > 0.5 && value.g > 0.5 && aperture(world.xyz)) { discard; }
            }
        }
        return vec4(0.032, 0.038, 0.046, 0.90);
    }
    @else { return vec4(0.0); }
}
