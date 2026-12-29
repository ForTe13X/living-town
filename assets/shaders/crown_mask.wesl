// The depth and colour passes must cut the exact same gaps. Calling this in
// uniform control flow supplies derivatives even along a silhouette's edge.
// One filtered sample on canopy fragments. Terrain never fetches the atlas.
fn leaf_sample(atlas: texture_2d<f32>, filtering: sampler, uv: vec2<f32>, marker: f32) -> vec4<f32> {
    let dx = dpdx(uv);
    let dy = dpdy(uv);
    if marker >= 0.44 {
        return vec4<f32>(0.5, 0.5, 1.0, 1.0);
    }
    let tile = floor(uv * 4.0) * 0.25;
    let footprint = max(length(dx), length(dy));
    let border = vec2<f32>(clamp(footprint, 0.5 / 512.0, 8.0 / 512.0));
    let safe = clamp(uv, tile + border, tile + vec2<f32>(0.25) - border);
    let leaf = textureSampleGrad(atlas, filtering, safe, dx, dy);
    if leaf.a < 0.385 {
        discard;
    }
    return leaf;
}
