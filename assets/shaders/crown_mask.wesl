// A nearly edge-on sheet puts a dark line through its neighbour.
// Compare the area and squared spans of the surface under one pixel.
// The ratio falls to zero when either axis vanishes, at any zoom.
fn profile_weight(sx: vec3<f32>, sy: vec3<f32>, cap: bool, radius_hint: f32) -> f32 {
    // The relief tier has only a roof. Keep it at every inclination.
    if radius_hint == 0. {
        return 1.;
    }
    let area = cross(sx, sy);
    let span = dot(sx, sx) + dot(sy, sy);
    let facing = 4. * dot(area, area) / max(1e-18, span * span);
    return select(smoothstep(0.13, 0.61, facing), smoothstep(0.36, 0.82, facing), cap);
}

// The depth and colour passes must cut the exact same gaps. Calling this in
// uniform control flow supplies derivatives even along a silhouette's edge.
// One filtered sample on canopy fragments. Terrain never fetches the atlas.
fn leaf_sample(atlas: texture_2d<f32>, filtering: sampler, uv: vec2<f32>,
               marker: f32, position: vec3<f32>) -> vec4<f32> {
    let dx = dpdx(uv);
    let dy = dpdy(uv);
    let sx = dpdx(position);
    let sy = dpdy(position);
    if marker >= 0.44 {
        return vec4<f32>(0.5, 0.5, 1.0, 1.0);
    }
    let width = profile_weight(sx, sy, uv.y >= 0.75, marker);
    if width <= 0. {
        discard;
    }
    let tile = floor(uv * 4.0) * 0.25;
    let footprint = max(length(dx), length(dy));
    let border = vec2<f32>(clamp(footprint, 0.5 / 512.0, 8.0 / 512.0));
    let safe = clamp(uv, tile + border, tile + vec2<f32>(0.25) - border);
    let leaf = textureSampleGrad(atlas, filtering, safe, dx, dy);
    // Thin the cavities first. The existing relief varies the cut
    // within the crown without screen-door noise or extra samples.
    let cavity = 1. - clamp(leaf.b, 0., 1.);
    let lost = (1. - width) * (0.77 + 0.67 * cavity);
    if leaf.a - lost < 0.385 {
        discard;
    }
    return leaf;
}
