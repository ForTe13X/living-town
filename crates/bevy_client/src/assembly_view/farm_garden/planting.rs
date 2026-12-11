//! Plant crowns and their supports fit into the raised part of each signed bed.
use super::{
    BED_HEIGHT, Batch, FRAC_PI_2, FarmGardenCrop, Frame, Lod, TAU, Tint, color, stake, unit,
};
use bevy::prelude::*;
use std::f32::consts::PI;

const GOLDEN_ANGLE: f32 = 2.399_963_1;

pub(super) fn draw(
    batch: &mut Batch,
    frame: Frame,
    crop: FarmGardenCrop,
    growth: u8,
    seed: u64,
    lod: Lod,
) {
    let phase = unit(seed) * TAU + FRAC_PI_2 * f32::from(frame.bearing);
    let scale = 0.76 + 0.24 * f32::from(growth) / 255.;
    let tone = 0.86 + 0.26 * unit(seed.rotate_left(23));
    match crop {
        FarmGardenCrop::Cabbage => cabbage(batch, frame, phase, scale, tone, lod),
        FarmGardenCrop::Chard => chard(batch, frame, phase, scale, tone, lod),
        FarmGardenCrop::Beans => beans(batch, frame, phase, scale, tone, lod),
        FarmGardenCrop::Tomato => tomatoes(batch, frame, phase, scale, tone, lod),
    }
}

fn axis(yaw: f32) -> Vec3 {
    Vec3::new(yaw.cos(), 0., yaw.sin())
}

fn lighten(shade: Tint, factor: f32) -> Tint {
    [
        shade[0] * factor,
        shade[1] * factor,
        shade[2] * factor,
        shade[3],
    ]
}

/// A cupped blade with a brighter raised midrib and alternating edge ripples.
fn leaf(batch: &mut Batch, base: Vec3, yaw: f32, size: Vec3, shade: Tint, ruffle: f32, lod: Lod) {
    let out = axis(yaw);
    let across = axis(yaw + FRAC_PI_2);
    let samples: &[f32] = if lod == Lod::Near {
        &[0., 0.21, 0.47, 0.72, 0.88, 1.]
    } else {
        &[0., 0.42, 0.72, 1.]
    };
    let section = |t: f32| {
        let span = (PI * t).sin().max(0.03).powf(0.72) * size.z;
        let bend = (PI * t).sin() * 0.052 + (t - 0.25) * 0.01;
        let ridge = base + out * (size.x * t) + Vec3::Y * (size.y * t + bend);
        let edge = |side: f32| {
            let wave = (24. * t + yaw + side * 1.3).sin();
            ridge
                + across * (side * span * (1. + ruffle * wave))
                + Vec3::Y * (span * (ruffle * wave - 0.39))
        };
        [edge(1.), ridge, edge(-1.)]
    };
    let mut previous = section(samples[0]);
    for pair in samples.windows(2) {
        let next = section(pair[1]);
        let tint = |t| lighten(shade, 0.88 + 0.22 * t);
        let a = tint(pair[0]);
        let b = tint(pair[1]);
        batch.face_colors(
            [previous[1], previous[0], next[0], next[1]],
            [lighten(a, 1.18), a, b, lighten(b, 1.19)],
        );
        batch.face_colors(
            [previous[2], previous[1], next[1], next[2]],
            [
                lighten(a, 0.82),
                lighten(a, 1.13),
                lighten(b, 1.14),
                lighten(b, 0.88),
            ],
        );
        previous = next;
    }
}

fn cabbage(batch: &mut Batch, frame: Frame, phase: f32, scale: f32, tone: f32, lod: Lod) {
    let root = frame.at(0., BED_HEIGHT + 0.009, 0.028 * phase.sin());
    let bands = [
        (0.316, 0.080, 0.102, [0.24, 0.43, 0.34], 8),
        (0.231, 0.141, 0.088, [0.34, 0.55, 0.42], 7),
        (0.144, 0.150, 0.063, [0.51, 0.65, 0.43], 6),
    ];
    for (band, (long, rise, wide, green, count)) in bands.into_iter().enumerate() {
        let count = if lod == Lod::Near { count } else { 5 };
        for i in 0..count {
            let yaw = phase + band as f32 * 0.44 + TAU * i as f32 / count as f32;
            let size = Vec3::new(long * (1. + 0.1 * yaw.cos()), rise, wide) * scale;
            let base = root + Vec3::Y * (band as f32 * 0.044);
            leaf(batch, base, yaw, size, color(green, tone), 0.18, lod);
        }
    }
}

fn chard(batch: &mut Batch, frame: Frame, phase: f32, scale: f32, tone: f32, lod: Lod) {
    let count = if lod == Lod::Near { 7 } else { 4 };
    for (group, along) in [-0.19_f32, 0.19].into_iter().enumerate() {
        let base = frame.at(along, BED_HEIGHT + 0.009, -0.035 * along.signum());
        let red = if (phase + group as f32).sin() < -0.63 {
            color([0.65, 0.51, 0.20], tone)
        } else {
            color([0.58, 0.18, 0.27], tone)
        };
        for i in 0..count {
            let yaw = phase + group as f32 + TAU * i as f32 / count as f32;
            let height = 0.16 + 0.046 * ((i * 7) % 5) as f32;
            let join = base + (axis(yaw) * 0.047 + Vec3::Y * height) * scale;
            stake(batch, base, join, 0.011, red);
            leaf(
                batch,
                join,
                yaw,
                Vec3::new(0.159, 0.123, 0.052) * scale,
                color([0.20, 0.42, 0.27], tone),
                0.24,
                lod,
            );
        }
    }
}

fn beans(batch: &mut Batch, frame: Frame, phase: f32, scale: f32, tone: f32, lod: Lod) {
    let cane = color([0.55, 0.43, 0.25], tone);
    let cords = color([0.76, 0.67, 0.43], 0.88);
    let top = frame.at(0., 1.087, 0.);
    let feet = [(-0.24, 0.18), (0.24, 0.18), (-0.05, -0.21)];
    let count = if lod == Lod::Near { 7 } else { 4 };
    for (arm, (x, z)) in feet.into_iter().enumerate() {
        let foot = frame.at(x, BED_HEIGHT, z);
        let spread = foot - top;
        let crown = top + Vec3::new(spread.x, 0., spread.z) * 0.15;
        stake(batch, foot, crown, 0.028, cane);
        for i in 0..count {
            let yaw = phase + arm as f32 * 2.07 + i as f32 * GOLDEN_ANGLE;
            let p = (0.21 + 0.63 * i as f32 / (count - 1) as f32) * scale;
            let knot = foot.lerp(crown, p);
            for delta in [-0.66, 0.66] {
                leaf(
                    batch,
                    knot,
                    yaw + delta,
                    Vec3::new(0.142, 0.065, 0.043) * scale,
                    color([0.28, 0.48, 0.21], tone),
                    0.07,
                    lod,
                );
            }
            if i % 3 == 1 && lod == Lod::Near {
                let shoulder = knot + axis(yaw) * 0.071 + Vec3::Y * 0.018;
                let bud = shoulder + axis(yaw + 0.29) * 0.049 - Vec3::Y * 0.061;
                stake(
                    batch,
                    knot,
                    shoulder,
                    0.0065,
                    color([0.38, 0.49, 0.24], tone),
                );
                stake(
                    batch,
                    shoulder,
                    bud,
                    0.0105,
                    color([0.42, 0.52, 0.25], tone),
                );
            }
        }
    }
    batch.box_at(top - Vec3::Y * 0.073, Vec3::new(0.122, 0.033, 0.119), cords);
}

fn tomatoes(batch: &mut Batch, frame: Frame, phase: f32, scale: f32, tone: f32, lod: Lod) {
    let post = color([0.35, 0.43, 0.34], tone);
    let corners = [0., TAU / 3., TAU * 2. / 3.];
    let offset = |angle: f32, y: f32| {
        frame.at(
            (phase + angle).cos() * 0.22,
            y,
            (phase + angle).sin() * 0.22,
        )
    };
    // Three joined powder-coated hoops keep the fruiting branches inside the bed.
    for (index, angle) in corners.into_iter().enumerate() {
        stake(
            batch,
            offset(angle, BED_HEIGHT),
            offset(angle, 0.98),
            0.013,
            post,
        );
        let next = corners[(index + 1) % corners.len()];
        for h in [0.39, 0.66, 0.92] {
            stake(batch, offset(angle, h), offset(next, h), 0.0085, post);
        }
    }
    let base = frame.at(0., BED_HEIGHT, 0.);
    let crown = base + Vec3::Y * (0.82 * scale) + axis(phase) * 0.05;
    stake(batch, base, crown, 0.016, color([0.35, 0.46, 0.17], tone));
    let layers = if lod == Lod::Near { 7 } else { 4 };
    for i in 0..layers {
        let fraction = 0.20 + 0.73 * i as f32 / (layers - 1) as f32;
        let at = base.lerp(crown, fraction);
        let yaw = phase + i as f32 * GOLDEN_ANGLE;
        let tip = at + axis(yaw) * (0.105 + 0.061 * (1. - fraction)) + Vec3::Y * 0.045;
        stake(batch, at, tip, 0.009, color([0.36, 0.49, 0.24], tone));
        for (a, tilt) in [(0.38, -0.9), (0.63, 0.84), (0.89, -0.2)] {
            leaf(
                batch,
                at.lerp(tip, a),
                yaw + tilt,
                Vec3::new(0.103, 0.051, 0.039) * scale,
                color([0.22, 0.46, 0.24], tone),
                0.22,
                lod,
            );
        }
        if (i + 1) % 2 == 0 {
            for (n, tangent) in [-0.043, 0.045].into_iter().enumerate() {
                let center =
                    tip + axis(yaw + FRAC_PI_2) * tangent - Vec3::Y * (0.058 + 0.008 * n as f32);
                let radius = (0.032 + 0.009 * (fraction * PI).sin()) * scale;
                let skin = if phase.cos() + i as f32 * 0.31 > 0.95 {
                    color([0.79, 0.32, 0.11], tone)
                } else {
                    color([0.49, 0.57, 0.22], tone)
                };
                stake(
                    batch,
                    tip,
                    center + Vec3::Y * radius * 0.62,
                    0.007,
                    color([0.29, 0.44, 0.18], tone),
                );
                tomato(batch, center, radius, skin);
            }
        }
    }
}

fn tomato(batch: &mut Batch, center: Vec3, radius: f32, shade: Tint) {
    let ring = |y, scale| {
        std::array::from_fn::<_, 6, _>(|i| {
            center + (Vec3::Y * y + axis(TAU * i as f32 / 6.) * scale) * radius
        })
    };
    let rings = [
        ring(-0.79, 0.55),
        ring(-0.28, 1.),
        ring(0.37, 0.97),
        ring(0.76, 0.59),
    ];
    for (i, pair) in rings.windows(2).enumerate() {
        for face in 0..6 {
            let next = (face + 1) % 6;
            let tint = lighten(shade, 0.83 + 0.10 * i as f32 + 0.06 * (face % 3) as f32);
            batch.face(
                [pair[0][face], pair[1][face], pair[1][next], pair[0][next]],
                tint,
            );
        }
    }
    let [a, b, c, d, e, f] = rings[3];
    batch.face([a, d, c, b], lighten(shade, 1.15));
    batch.face([a, f, e, d], lighten(shade, 1.15));
    let [a, b, c, d, e, f] = rings[0];
    batch.face([a, b, c, d], shade);
    batch.face([a, d, e, f], shade);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mature_crop_profiles_stay_inside_the_signed_garden_bed() {
        for crop in [
            FarmGardenCrop::Cabbage,
            FarmGardenCrop::Chard,
            FarmGardenCrop::Beans,
            FarmGardenCrop::Tomato,
        ] {
            for bearing in 0..4 {
                for (seed, stage) in [124u8, 193, 255].into_iter().enumerate() {
                    for lod in [Lod::Near, Lod::Mid] {
                        let mut batch = Batch::default();
                        let frame = Frame {
                            center: Vec3::ZERO,
                            bearing,
                        };
                        draw(&mut batch, frame, crop, stage, seed as u64 * 91, lod);
                        assert!(!batch.positions.is_empty());
                        assert!(batch.indices.len() <= 6300);
                        assert!(
                            batch
                                .normals
                                .iter()
                                .all(|&n| Vec3::from_array(n).is_normalized())
                        );
                        for &[x, y, z] in &batch.positions {
                            let [along, across] = if bearing % 2 == 0 { [x, z] } else { [z, x] };
                            assert!(
                                along.abs() < 0.49
                                    && across.abs() < 0.395
                                    && (0.1..1.15).contains(&y),
                                "{crop:?} point ({x}, {y}, {z})"
                            );
                        }
                    }
                }
            }
        }
    }
}
