// Integer-seeded world field for the soil and both visible terrain rings.
// Keep the anchor and the local position separate until lattice addressing.
struct SwardSurface {
    wetness: f32,
    dry_reflectance: f32,
    snow: f32,
    puddles: f32,
};

struct SwardFrame {
    current: vec4<f32>,
    previous: vec4<f32>,
    surface: SwardSurface,
    tint: vec4<f32>,
};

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
    let fresh = mix(vec3<f32>(0.003, 0.022, 0.004), vec3<f32>(0.022, 0.049, 0.006), field.warmth);
    let straw = vec3<f32>(0.164, 0.133, 0.061);
    let leaf = mix(fresh * tint.rgb, straw, smoothstep(0.06, 0.39, tint.a));
    let light = 1.0 + (0.5 - field.stand) * 0.95 + (field.tuft_band - 0.5) * 0.39;
    return leaf * light;
}

// The narrow axis of a pixel stays small when it spans many metres
// along the line of sight. Derive it from the projected area and longest
// axis so camera roll leaves the width of an upright blade unchanged.
fn grass_footprint(dx: vec3<f32>, dy: vec3<f32>) -> f32 {
    let area = cross(dx, dy);
    let a2 = dot(area, area);
    let total = dot(dx, dx) + dot(dy, dy);
    let longest = 0.5 * (total + sqrt(max(0., total * total - 4. * a2)));
    return sqrt(a2 / max(longest, 0.0000001));
}

// Use perpendicular axes oblique to the world grid. Keep integral coefficients for
// the row and lane indices so origin shifts never change the seed.
fn strand_coords(q: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(3. * q.x - 2. * q.y, 12. * q.y + 8. * q.x);
}

// Intersect the sightline with two crossing families of virtual stems.
// Coordinates are metres in a signed world grid. Keep the lane and the
// position along it separate so rebasing never re-seeds a blade.
fn stems(base: vec2<f32>, p: vec2<f32>, ray: vec2<f32>, wind: f32, px: f32) -> vec2<f32> {
    let anchor = bitcast<vec2<u32>>(vec2<i32>(base));
    let origin = vec2<u32>(3u * anchor.x - 2u * anchor.y, 12u * anchor.y + 8u * anchor.x);
    let root = strand_coords(p);
    let d = strand_coords(ray);
    let face = smoothstep(0.4, 2.4, abs(d.x));
    if face <= 0.0 {
        return vec2<f32>(0.);
    }
    let inverse = 1. / d.x;
    let step = sign(d.x);
    var row = floor(root.x + d.x) + 0.5;
    var shade = 0.;
    var weight = 0.;
    let aa = min(0.48, 0.035 + px * 6.8);
    for (var j = 0; j < 9; j = j + 1) {
        let key = origin.x + bitcast<u32>(i32(row - 0.5));
        let seed = pcg_u32(key);
        let h = (row + (f32(seed & 255u) * (0.76 / 255.) - 0.38) - root.x) * inverse;
        row -= step;
        if h <= 0.0 { break; }
        if h > 1.0 { continue; }
        let bend = f32((seed >> 8u) & 255u) * (4.4 / 255.) - 2.2;
        let contact = root.y + h * (d.y - bend - h * wind * 0.96) + f32(seed >> 24u) / 255.;
        let id = origin.y + bitcast<u32>(i32(floor(contact)));
        let r = pcg_u32(seed ^ id);
        let height = 0.28 + 0.72 * f32(r & 255u) / 255.;
        let x = fract(contact) - 0.5 + (f32((r >> 8u) & 255u) / 255. - 0.5) * 0.43;
        let taper = clamp(1.0 - h / height, 0., 1.);
        let width = 0.045 + 0.33 * sqrt(taper);
        let hit = (1. - smoothstep(width - aa, width + aa, abs(x)))
            * smoothstep(0., 0.09, taper) * (1. - smoothstep(0.93, 1., h));
        let clump = pcg_u32(seed ^ (id >> 3u));
        let pigment = 0.018 + 0.83 * h + 0.76 * (f32(r >> 24u) / 255. - 0.5)
            + 0.52 * (f32(clump & 255u) / 255. - 0.5);
        let add = (1. - weight) * hit;
        weight += add;
        shade += add * pigment;
    }
    return vec2<f32>(shade, weight) * face;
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
          view_dir: vec3<f32>, normal: vec3<f32>, width: f32, height: f32) -> Thatch {
    let ndotv = clamp(dot(normal, view_dir), 0.0, 1.0);
    let cosine = max(0.025, ndotv);
    let px = width * max(inverseSqrt(cosine), 0.28 / cosine);
    let gust = wind_pulse(frame, p) * (1.0 - smoothstep(0.65, 2.6, px));
    let wind = vec2<f32>(1.0, 0.72) * gust;
    let ray = (view_dir - normal * ndotv).xz * (height / max(ndotv, 0.31));
    // Break up the row direction. A low-frequency
    // field displaces every tier in the same signed world coordinates.
    let twist = value_noise(frame.xy * 0.75, p * 0.75) - 0.5;
    let bend = lay(field) * 0.71 + vec2<f32>(twist, -twist * 0.63) * 0.53;
    let parallax = 1. - smoothstep(0.09, 0.40, px);
    let tip_p = p + bend + (ray - wind * 0.062) * parallax;
    let root_uv = tuft_coords(frame.xy);
    let tuft = value_noise(root_uv, tuft_coords(tip_p));
    var ridge = tuft;
    var slope = vec2<f32>(0.);
    var petals = 0.;
    if px < 0.43 {
        let root = value_noise(root_uv, tuft_coords(p + bend));
        let mid = value_noise(root_uv, tuft_coords(p + bend + (0.52 * ray - wind * 0.016) * parallax));
        let layers = 1.0 - smoothstep(0.13, 0.43, px);
        let coarse = max(tuft, max(0.84 * mid, 0.62 * root));
        ridge = mix(tuft, coarse - 0.09, layers);
        slope = vec2<f32>(tuft - root, mid - root) * (0.51 * layers);
        if px < 0.17 {
            // Bend each stand into local gaps. Orient the two layers on
            // different axes so oblique views do not preserve the lattice.
            let loose = value_noise(root_uv * 3.5, tuft_coords(tip_p + slope * 0.18) * 3.5);
            let weave = vec2<f32>(loose, tuft) - 0.5;
            let low = p + 0.37 * ray - wind * 0.017 + bend * 0.5;
            let face = tuft_coords(tip_p + weave * 0.083);
            let fiber = value_noise(root_uv * vec2<f32>(12., 7.), face * vec2<f32>(12., 7.));
            let seed = value_noise(root_uv * vec2<f32>(8., 14.), tuft_coords(low) * vec2<f32>(8., 14.));
            let detail = 1.0 - smoothstep(0.012, 0.073, px);
            let keep = 1.0 - smoothstep(0.036, 0.17, px);
            let blade = mix(loose, max(fiber, 0.82 * seed) - 0.08, detail);
            ridge = mix(ridge, 0.22 * ridge + 0.78 * blade, keep);
            slope += (vec2<f32>(fiber, seed) - 0.5) * 0.48 * detail;
            let flowers = smoothstep(0.68, 0.84, field.bloom) * (1. - smoothstep(0.05, 0.23, tint.a));
            petals = flowers * 0.23 * smoothstep(0.74, 0.93, blade) * keep;
        }
    }
    // At high view angles several stems share a pixel. Ease their
    // contrast as the footprint grows to avoid dark diagonal stripes.
    let atten = smoothstep(0.05, 0.19, width) * smoothstep(0.21, 0.8, ndotv);
    var tip = 0.5 + (smoothstep(0.12, 0.86, ridge) - 0.5)
        * (1.0 - smoothstep(0.11, 0.32, px)) * (1.0 - 0.46 * atten);
    if width < 0.105 && ndotv < 0.87 {
        // Intersect the actual canopy thickness, even at grazing incidence.
        // Work from the observer towards the roots. A fixed row projects to
        // the same world position along its axis at any height on the blade.
        let reach = (view_dir - normal * ndotv).xz * (height / cosine);
        let along_ray = reach * 1.21 - wind * 0.024;
        let a = stems(frame.xy, p, along_ray, wind.y, width);
        let across = vec2<f32>(1., -1.);
        let b = stems(frame.yx * across, p.yx * across,
            along_ray.yx * across, -wind.x, width);
        let veil = a + b;
        let resolved = mix(0.38 * tip + 0.14, veil.x / max(0.001, veil.y), min(1., veil.y))
            + 0.08 * (field.tuft_band - 0.5);
        let keep = (1. - smoothstep(0.019, 0.105, width)) * smoothstep(0.07, 0.52, length(reach))
            * (1. - smoothstep(0.57, 0.87, ndotv));
        tip = mix(tip, clamp(resolved, 0.02, 1.0), keep);
    }
    let meadow_view = smoothstep(0.26, 0.8, ndotv);
    tip = 0.5 + (tip - 0.5) * (1.0 - 0.41 * meadow_view);
    let light = mix(0.32, 1.91, tip) * (1.0 + 0.094 * gust);
    let leaf = leaf_bed(field, tint) * light;
    // The far side of a grazing pixel spans several clumps. Average
    // ground-aligned slopes there while upright blades still resolve.
    let run = width / cosine;
    let micro = 1.0 - smoothstep(0.06, 0.37, run);
    let ripple = 1.0 - smoothstep(0.09, 0.68, run);
    let tips = (tip - 0.5) * vec2(0.32, -0.21) * (1. - smoothstep(0.036, 0.119, width));
    return Thatch(mix(leaf, vec3<f32>(0.84, 0.82, 0.56), petals), tip,
        mix(tips, slope, micro), wind * (0.145 * ripple));
}

// Each virtual layer uses the same tuft field. Offset it by the sightline
// and prevailing bend so that grazing rays catch tips of the nearer tufts.
struct GroundCover {
    canopy: vec3<f32>,
    micro_ao: f32,
    roughness_delta: f32,
    normal_tilt_xz: vec2<f32>,
    tip_factor: f32,
    sss_weight: f32,
    strength: f32,
};

fn ground_cover(
    meadow_frame: vec4<f32>,
    seasonal_turf_tint: vec4<f32>,
    world_xz: vec2<f32>,
    wn: vec3<f32>,
    view_dir: vec3<f32>,
    cam_dist: f32,
    world_px_size: f32,
    grass_splat: f32,
    rock_blend: f32,
    arid_mask: f32,
    shore_dist: f32,
    snow_cover: f32,
    rut_dep: f32,
    puddle_w: f32,
    roadside: f32,
) -> GroundCover {
    let neutral = GroundCover(
        vec3<f32>(1.0),
        1.0,
        0.0,
        vec2<f32>(0.0),
        0.5,
        0.0,
        0.0,
    );

    // Gate strictly on grassy terrain (`hw.a > 0.15`) and suppress cleanly on cliffs,
    // submerged/tidal beds, arid rock/desert, deep snow, crushed ruts, and standing puddles.
    let turf_mask = smoothstep(0.15, 0.56, grass_splat);
    let slope_keep = smoothstep(0.62, 0.86, wn.y) * (1.0 - smoothstep(0.08, 0.42, rock_blend));
    let dry_bank_keep = smoothstep(0.35, 2.2, shore_dist);
    let arid_keep = 1.0 - clamp(arid_mask, 0.0, 1.0);
    let snow_keep = 1.0 - smoothstep(0.28, 0.72, snow_cover);
    let surface_keep = (1.0 - 0.75 * clamp(rut_dep, 0.0, 1.0)) * (1.0 - smoothstep(0.15, 0.65, puddle_w));
    let habitat_mask = turf_mask * slope_keep * dry_bank_keep * arid_keep * snow_keep * surface_keep;

    if habitat_mask <= 0.001 {
        return neutral;
    }
    let field = meadow(meadow_frame.xy, world_xz);
    let stand = field.stand;
    let dormant = clamp(seasonal_turf_tint.a, 0.0, 0.85);

    // Under the individual blades the bed already carries the roots' pigment.
    // Keep this large-scale structure when high frequency detail falls below a pixel.
    let turf_strength = habitat_mask * (1.0 - 0.58 * clamp(roadside, 0.0, 1.0));
    let fg_fill = smoothstep(5.0, 18.0, cam_dist);
    let mid_bloom = smoothstep(16.0, 36.0, cam_dist);
    let far_grain_keep = 1.0 - smoothstep(95.0, 165.0, cam_dist);
    let far_macro_keep = 1.0 - smoothstep(175.0, 310.0, cam_dist);
    let nyquist_keep = 1.0 - smoothstep(0.11, 0.24, world_px_size);
    let base_ramp = mix(0.49 + 0.32 * fg_fill, 1.0, mid_bloom);
    let detail_strength = habitat_mask * base_ramp * far_grain_keep * nyquist_keep;
    let macro_strength = habitat_mask * base_ramp * far_macro_keep;

    let blade_height = (0.15 + 0.30 * stand) * (1.0 - dormant) * (1.0 - 0.4 * roadside);
    let grass = thatch(meadow_frame, seasonal_turf_tint, world_xz, field, view_dir,
        wn, world_px_size, blade_height);
    let relief = grass.tip;
    let micro_ao = 1.0 + (mix(0.69, 1.04, relief) - 1.0) * turf_strength;
    return GroundCover(
        grass.pigment,
        micro_ao,
        (0.07 - 0.16 * relief) * detail_strength,
        grass.sway * macro_strength + grass.slope * detail_strength,
        relief,
        macro_strength,
        turf_strength,
    );
}
