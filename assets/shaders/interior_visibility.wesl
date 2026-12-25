import bevy_pbr::render::view_transformations::{frag_coord_to_ndc, position_ndc_to_world};
@if(DEPTH_PREPASS)
import bevy_pbr::prepass::utils::prepass_depth;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> region: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var cell_mask: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var mask_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> params: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var<uniform> obb: vec4<f32>;

@vertex
fn vertex(@location(0) position: vec3<f32>) -> @builtin(position) vec4<f32> {
    return vec4<f32>(position.xy, 1.0, 1.0);
}

fn linden_linear_surround_alpha(srgb_alpha: f32) -> f32 {
    let clamped = clamp(srgb_alpha, 0.0, 0.68);
    let linear_trans = pow(max(1.0 - clamped, 0.22), 1.75);
    return clamp(1.0 - linear_trans, 0.0, 0.85);
}

@fragment
fn fragment(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    @if(DEPTH_PREPASS) {
        let depth = prepass_depth(pos, 0u);
        let surround_alpha = params.y;
        let unseen_alpha = params.z;
        let feather_m = max(params.w, 0.25);
        // Deep cool charcoal-slate surround matching LINDEN architectural cutaways:
        // linear `(0.0055, 0.0075, 0.0115)` encodes above the AgX toe (~17 sRGB luma -> 0% black crush)
        // while keeping outer streets & buildings subtly legible in cool architectural slate.
        let slate_tint = vec3<f32>(0.0055, 0.0075, 0.0115);
        let room_tint = vec3<f32>(0.0075, 0.0095, 0.0135);

        if (depth == 0.0) {
            if (surround_alpha <= 0.001) {
                discard;
            }
            return vec4<f32>(slate_tint, linden_linear_surround_alpha(surround_alpha + 0.07));
        }

        let world = position_ndc_to_world(frag_coord_to_ndc(vec4<f32>(pos.xy, depth, 1.0)));
        let in_y = world.y >= region.z && world.y <= region.w;

        // Rotated OBB focal-unit mode (`obb.x > 0.0`): used for `RotatedInterior` (`OakAndBrassTavern`
        // & peers) and `v400` non-grid interiors in ISO 3D and top-down Plan cutaway views.
        if (obb.x > 0.0) {
            let delta = world.xz - region.xy;
            let local_xz = vec2<f32>(
                delta.x * obb.z + delta.y * obb.w,
                -delta.x * obb.w + delta.y * obb.z,
            );
            let half_ext = obb.xy;
            let in_xz = all(abs(local_xz) <= half_ext);
            if (in_xz && in_y) {
                discard;
            }
            if (surround_alpha <= 0.001) {
                discard;
            }
            let beyond = max(abs(local_xz) - half_ext, vec2<f32>(0.0));
            let horiz_dist = length(beyond);
            let below_dist = max(region.z - world.y, 0.0);
            let above_dist = max(world.y - region.w, 0.0);
            let dist = max(horiz_dist, max(below_dist, above_dist));
            let ramp = smoothstep(0.05, feather_m, dist);
            let far_boost = smoothstep(feather_m, feather_m * 3.0, dist) * 0.09;
            let srgb_alpha = mix(surround_alpha * 0.72, surround_alpha, ramp) + far_boost;
            return vec4<f32>(slate_tint, linden_linear_surround_alpha(srgb_alpha));
        }

        let extent = vec2<f32>(textureDimensions(cell_mask));
        let local = world.xz - region.xy;
        let uv = local / extent;
        let in_xz = all(uv >= vec2<f32>(0.0)) && all(uv <= vec2<f32>(1.0));

        if (in_xz && in_y) {
            let shade = textureSampleLevel(cell_mask, mask_sampler, uv, 0.0).rg;
            let unseen = mix(shade.r, shade.g, params.x);
            if (unseen <= 0.002) {
                discard;
            }
            return vec4<f32>(room_tint, linden_linear_surround_alpha(unseen * unseen_alpha));
        }

        if (surround_alpha <= 0.001) {
            discard;
        }

        // LINDEN focal-unit contrast: smoothly attenuate surrounding exterior ground, neighboring
        // structures, and lower storeys (~0.35x perceptual cool-slate) while keeping the inspected unit warmly lit.
        let beyond = max(max(-local, local - extent), vec2<f32>(0.0));
        let horiz_dist = length(beyond);
        let below_dist = max(region.z - world.y, 0.0);
        let above_dist = max(world.y - region.w, 0.0);
        let dist = max(horiz_dist, max(below_dist, above_dist));
        let ramp = smoothstep(0.06, feather_m, dist);
        let far_boost = smoothstep(feather_m, feather_m * 3.5, dist) * 0.08;
        let srgb_alpha = mix(surround_alpha * 0.65, surround_alpha, ramp) + far_boost;
        return vec4<f32>(slate_tint, linden_linear_surround_alpha(srgb_alpha));
    }
    @else { return vec4<f32>(0.0); }
}
