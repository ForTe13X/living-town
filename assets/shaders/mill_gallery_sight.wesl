import bevy_pbr::render::view_transformations::{frag_coord_to_ndc, position_ndc_to_world};
@if(DEPTH_PREPASS)
import bevy_pbr::prepass::utils::prepass_depth;
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> grid: vec4<f32>; // minimum XZ, grade, top floor
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<uniform> eye: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var<uniform> upper_entry: vec4<f32>; // midpoint and outward direction
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> street_entry: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var<uniform> loading_entry: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var<uniform> open: vec2<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var floors: texture_2d<f32>;

@vertex fn vertex(@location(0) position: vec3<f32>) -> @builtin(position) vec4<f32> {
    return vec4(position.xy,1.0,1.0);
}

fn cell(point: vec2<f32>) -> vec2<f32> {
    let tile=vec2<i32>(floor(point-grid.xy));
    if (any(tile < vec2<i32>(0)) || any(tile >= vec2<i32>(textureDimensions(floors)))) {return vec2(0.0);}
    return textureLoad(floors,tile,0).rg;
}

fn through(world:vec3<f32>, gate:vec4<f32>, low:f32, high:f32, radius:f32)->bool {
    let dir=world-eye.xyz;
    let dot_dir=dot(dir.xz,gate.zw);
    if (dot_dir <= 0.0001) {return false;}
    let t=dot(gate.xy-eye.xz,gate.zw)/dot_dir;
    if (t<=0.0 || t>=1.0) {return false;}
    let hit=eye.xyz+t*dir;
    return hit.y>=low && hit.y<=high && abs(dot(hit.xz-gate.xy,vec2(-gate.w,gate.z)))<radius;
}

fn from_landing(world: vec3<f32>, data: vec2<f32>) -> bool {
    if (world.y >= grid.w-0.18 && data.g > 0.25) {return true;}
    // A storey cutaway at the stair head exposes the portion of the
    // descending treads inside the modeled well. Remote furniture and lower
    // aisles are level-one surfaces outside this aperture.
    let inside_well=data.g>0.25 && data.g<0.75;
    if (!inside_well || world.y < grid.w-(grid.w-grid.z)*0.25) {return false;}
    if (world.y < grid.w) {
        let t=(grid.w-eye.y)/(world.y-eye.y);
        let crossed=cell(mix(eye.xz,world.xz,t)).g;
        if (crossed>0.25 && crossed<0.75) {return true;}
    }
    // The returning flight has one real open head rather than a full fourth wall.
    return through(world,upper_entry,grid.w-0.1,grid.w+2.95,0.48);
}

@fragment fn fragment(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    @if(DEPTH_PREPASS) {
        let depth=prepass_depth(pos,0u);
        if (depth>0.0) {
            let world=position_ndc_to_world(frag_coord_to_ndc(vec4(pos.xy,depth,1.0)));
            let data=cell(world.xz);
            if (eye.w<1.5 || from_landing(world.xyz,data)) {
                if (data.r>0.5 && world.y >= grid.z-0.17) {discard;}
                if (open.x>0.5 && through(world.xyz,street_entry,grid.z,grid.z+2.25,0.43)) {discard;}
                if (open.y>0.5 && through(world.xyz,loading_entry,grid.z,grid.z+2.56,0.50)) {discard;}
            }
        }
        return vec4(0.055,0.064,0.078,0.50);
    }
    @else {return vec4(0.0);}
}
