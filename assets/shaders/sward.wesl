// Integer-seeded world field for the soil and both visible terrain rings.
// Keep the anchor and the local position separate until lattice addressing.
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

// Keep sub-centimetre offsets in local space. Add the large integer part
// only when addressing the lattice. Frequencies are binary fractions.
fn value_noise(anchor: vec2<f32>, local: vec2<f32>) -> f32 {
    let p = local + fract(anchor);
    let i = floor(anchor) + floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2(1.0, 0.0));
    let c = hash21(i + vec2(0.0, 1.0));
    let d = hash21(i + vec2(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// Evaluate density and tint at the same signed coordinates as sward::sample.
// The non-orthogonal axes stretch clearings into irregular bands across a hill.
fn swale_coords(p: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(2.0 * p.x - p.y, 2.0 * p.x + 4.0 * p.y) / 32.0;
}

fn patch_coords(p: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(2.0 * p.x + 6.0 * p.y, p.y - 3.0 * p.x) / 16.0;
}

fn tuft_coords(p: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(1.5 * p.x + 0.75 * p.y, 2.0 * p.y - p.x);
}

struct Sward {
    stand: f32,
    tuft_band: f32,
    warmth: f32,
    bloom: f32,
};

fn meadow(anchor: vec2<f32>, local: vec2<f32>) -> Sward {
    let swale = value_noise(swale_coords(anchor), swale_coords(local));
    let tuft_band = value_noise(patch_coords(anchor), patch_coords(local));
    return Sward(0.68 * swale + 0.32 * tuft_band, tuft_band,
        clamp(0.72 - 0.70 * swale + 0.28 * tuft_band, 0.0, 1.0), 0.60 * tuft_band + 0.40 * swale);
}

// Vary the lay of the thatch over several metres to break up parallel ridges.
// Constant within a ray so the virtual root, middle and tip stay registered.
fn lay(field: Sward) -> vec2<f32> {
    return vec2<f32>(field.stand - 0.5, field.tuft_band - 0.5) * vec2<f32>(1.75, 0.92);
}

fn wind_pulse(frame: vec4<f32>, p: vec2<f32>) -> f32 {
    let gust = dot(p, vec2<f32>(0.43, 0.31)) + frame.z;
    let ripple = dot(p, vec2<f32>(1.13, -0.89)) + frame.w;
    return 0.65 * sin(gust) + 0.35 * sin(ripple);
}

fn leaf_bed(field: Sward, tint: vec4<f32>) -> vec3<f32> {
    let fresh = mix(vec3<f32>(0.014, 0.054, 0.010), vec3<f32>(0.050, 0.085, 0.012), field.warmth);
    let straw = vec3<f32>(0.164, 0.133, 0.061);
    let leaf = mix(fresh * tint.rgb, straw, smoothstep(0.06, 0.39, tint.a));
    let light = 1.0 + (0.5 - field.stand) * 0.95 + (field.tuft_band - 0.5) * 0.39;
    return leaf * light;
}

fn grass_footprint(dx: vec2<f32>, dz: vec2<f32>) -> f32 {
    // Keep detail across a grazing slope but never reintroduce flickering
    // rows as the footprint grows into the distance.
    let area = abs(dx.x * dz.y - dx.y * dz.x);
    let major = max(max(length(dx), length(dz)), 0.00001);
    return min(major, max(area / major, sqrt(area) * 0.65));
}

struct Thatch {
    pigment: vec3<f32>,
    tip: f32,
    slope: vec2<f32>,
    sway: vec2<f32>,
};

// Both land materials follow the same virtual stems. The observer sees
// through the bed along a tilted ray, with floating origin and wind in
// the same space as the blade meshes. Attenuate each octave separately.
fn thatch(frame: vec4<f32>, tint: vec4<f32>, p: vec2<f32>, field: Sward,
          view_dir: vec3<f32>, normal: vec3<f32>, px: f32, height: f32) -> Thatch {
    let gust = wind_pulse(frame, p) * (1.0 - smoothstep(0.65, 2.6, px));
    let wind = vec2<f32>(1.0, 0.72) * gust;
    let ndotv = clamp(dot(normal, view_dir), 0.0, 1.0);
    let ray = (view_dir - normal * ndotv).xz * (height / max(ndotv, 0.31));
    let bend = lay(field);
    let tip_p = p + bend + ray - wind * 0.062;
    let root_uv = tuft_coords(frame.xy);
    let tuft = value_noise(root_uv, tuft_coords(tip_p));
    var ridge = tuft;
    var slope = vec2<f32>(0.);
    var petals = 0.;
    if px < 0.43 {
        let root = value_noise(root_uv, tuft_coords(p + bend));
        let mid = value_noise(root_uv, tuft_coords(p + bend + 0.52 * ray - wind * 0.016));
        let layers = 1.0 - smoothstep(0.13, 0.43, px);
        let coarse = max(tuft, max(0.84 * mid, 0.62 * root));
        ridge = mix(tuft, coarse - 0.09, layers);
        slope = vec2<f32>(tuft - root, mid - root) * (0.59 * layers);
        if px < 0.17 {
            // Long, narrow ridges divide the tufts. Deflect the strands by
            // their parent clump so the grain cannot form a continuous stripe.
            let along = vec2<f32>(1.5, 5.);
            let blade = value_noise(root_uv * along, tuft_coords(tip_p + slope * 0.08) * along);
            let keep = 1.0 - smoothstep(0.026, 0.17, px);
            ridge += (blade - 0.5) * 0.62 * keep;
            slope.y += (blade - 0.5) * 0.35 * keep;
            let flowers = smoothstep(0.68, 0.84, field.bloom) * (1. - smoothstep(0.05, 0.23, tint.a));
            petals = flowers * 0.23 * smoothstep(0.74, 0.93, blade) * keep;
        }
    }
    let tip = mix(0.5, smoothstep(0.22, 0.82, ridge), 1.0 - smoothstep(0.14, 0.58, px));
    let light = mix(0.48, 1.45, tip) * (1.0 + 0.094 * gust);
    let leaf = leaf_bed(field, tint) * light;
    return Thatch(mix(leaf, vec3<f32>(0.84, 0.82, 0.56), petals), tip, slope, wind * 0.145);
}
