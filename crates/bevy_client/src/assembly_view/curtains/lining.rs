//! The cutaway keeps the interior finish on the far side of the occupied house.
use super::*;

pub(super) fn wall(
    batch: &mut Batch,
    base: Vec3,
    inward: Vec3,
    window: bool,
    height: f32,
    seed: u64,
) {
    let rotation = Quat::from_rotation_y(inward.x.atan2(inward.z));
    let finishes = [[0.77, 0.73, 0.63], [0.76, 0.71, 0.66], [0.65, 0.69, 0.61]];
    let plaster = finishes[(seed % 3) as usize];
    let mut section =
        |x0: f32, x1: f32, low: f32, high: f32, depth: f32, width: f32, tone: Tint| {
            if high <= low {
                return;
            }
            let center = base + rotation * Vec3::new((x0 + x1) * 0.5, (low + high) * 0.5, depth);
            batch.oriented_box(
                center,
                Vec3::new(x1 - x0, high - low, width),
                rotation,
                tone,
            );
        };
    let shade = color(plaster, 1.);
    if window {
        section(-0.5, 0.5, 0., 0.95, -0.065, 0.10, shade);
        section(-0.5, 0.5, 2.23, height, -0.065, 0.10, shade);
        let oak = color([0.29, 0.20, 0.14], 1.);
        for x in [-0.46, 0.46] {
            section(x - 0.0325, x + 0.0325, 0.945, 2.235, 0., 0.11, oak);
        }
        for y in [0.948, 2.235] {
            section(
                -0.49,
                0.49,
                y - 0.0375,
                y + 0.0375,
                0.04,
                0.16,
                color([0.40, 0.28, 0.18], 1.),
            );
        }
        section(-0.019, 0.019, 0.97, 2.21, 0.004, 0.032, oak);
        section(-0.45, 0.45, 1.532, 1.568, 0.006, 0.038, oak);
        for (a, b) in [(-0.5, -0.445), (0.445, 0.5)] {
            section(a, b, 0.95, 2.23, -0.065, 0.10, shade);
        }
    } else {
        section(-0.5, 0.5, 0., height, -0.065, 0.10, shade);
    }
    for x in [-0.33, 0., 0.33] {
        let tone = color(plaster, 0.935);
        section(
            x - 0.008,
            x + 0.008,
            0.1,
            if window { 0.95 } else { height },
            -0.011,
            0.012,
            tone,
        );
        if window {
            section(x - 0.008, x + 0.008, 2.23, height, -0.011, 0.012, tone);
        }
    }
    section(
        -0.5,
        0.5,
        0.035,
        0.14,
        0.,
        0.065,
        color([0.39, 0.30, 0.22], 1.),
    );
    section(
        -0.5,
        0.5,
        height - 0.073,
        height,
        0.,
        0.065,
        color(plaster, 1.12),
    );
}
