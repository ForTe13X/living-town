import package::shaders::sward::value_noise;

// The same normal and mineral weight must expose the same rock at
// any distance. Don't sample the outcrop on gentle, covered ground.
fn rock_cover(up: f32, altitude: f32, mineral: f32) -> f32 {
    let alpine = smoothstep(380., 620., altitude);
    let slope = 1. - smoothstep(0.56 + 0.06 * alpine, 0.86 + 0.04 * alpine, up);
    return max(slope, clamp(mineral, 0., 1.));
}

fn broken_edge(rock: f32, relief: f32) -> f32 {
    return smoothstep(0.025, 0.84, rock + rock * (1. - rock) * 1.9 * relief);
}

// Sample the same outcrop on detailed and coarse terrain. The bedding
// cuts both cliff faces. Keep all axes in the seeded frame so a floating
// origin change never slides the strata, even at negative positions.
struct Outcrop {
    color: vec3<f32>,
    tilt: vec3<f32>,
    exposure: f32,
};

fn outcrop(anchor: vec2<f32>, q: vec3<f32>, px: f32) -> Outcrop {
    let a = vec2<f32>(anchor.x + 0.5 * anchor.y, anchor.y - 0.5 * anchor.x);
    let b = vec2<f32>(q.x + 0.5 * q.z, q.z - 0.5 * q.x);
    // Two joint directions and a folded bed, with rounded weathering
    // between steps. Binary fractions preserve the locator on rebase.
    let fault = value_noise(a * 0.125, b * 0.125 + vec2<f32>(0.032, 0.064) * q.y) - 0.5;
    let bed = q.y * 0.32 + fault * 0.69;
    let layer = vec2<f32>(b.y * 0.25, bed + b.x * 0.03125);
    let key = a.yx * vec2<f32>(0.25, 0.03125);
    let seam = value_noise(key, layer) - 0.5;
    let block = value_noise(a * 0.5, b * 0.5 + vec2<f32>(-0.31, 0.27) * q.y - seam * vec2<f32>(0.22, 0.63)) - 0.5;
    let rift = 0.75 * (1. - smoothstep(0.5, 2.1, px));
    let cut = seam * 0.94 + fault * 0.63 + block * rift;
    var chip = 0.;
    if px < 0.72 {
        let detail = 1. - smoothstep(0.12, 0.72, px);
        let fleck = value_noise(key * 5., layer * 5. + vec2<f32>(0.2, 1.35) * block) - 0.5;
        let scratch = value_noise(a * 3., b * 3. + vec2<f32>(seam + q.y * 1.89, fleck - q.y * 2.37)) - 0.5;
        chip = (fleck + scratch * 0.78) * detail;
    }
    let crease = cut + chip * 0.29;
    let joint = smoothstep(0.01, 0.16, crease) * (1. - smoothstep(0.17, 0.29, crease));
    let relief = 1. - smoothstep(1.1, 4.8, px);
    let light = max(0.37, 0.96 + relief * (0.46 * cut + 0.94 * chip - joint * 0.51));
    let stone = mix(vec3<f32>(0.014, 0.016, 0.018), vec3<f32>(0.044, 0.041, 0.035),
        smoothstep(-0.45, 0.54, fault + seam));
    let tilt = vec3<f32>(block + chip, cut - joint * 0.52, seam - chip * 0.61);
    return Outcrop(stone * light, tilt * (0.86 * relief), (cut + chip * 0.63) * relief);
}

// A rock face has detail in every direction. Filter the bedding with
// the RMS pixel span, including the long axis of a grazing view.
fn stone_span(dx: vec3<f32>, dy: vec3<f32>) -> f32 {
    return sqrt(0.5 * (dot(dx, dx) + dot(dy, dy)));
}

// Keep the relief in the tangent plane, so a narrow fissure cannot
// reverse the direction of a face on a steep slope.
fn stone_normal(surface: vec3<f32>, detail: vec3<f32>) -> vec3<f32> {
    let tilt = detail - surface * dot(detail, surface);
    return normalize(surface + tilt * inverseSqrt(1. + 8. * dot(tilt, tilt)));
}

// Return cycles. Only the fractional part of the translated origin
// matters to the periodic material. Use binary frequencies for the
// horizontal axes so sub-metre movement survives large signed origins.
fn cycles(anchor: vec2<f32>, local: vec2<f32>, rate: vec2<f32>) -> f32 {
    return fract(dot(anchor, rate)) + dot(local, rate);
}
