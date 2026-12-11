//! Hardware on the generated service partitions and rear door.
use super::*;
use crate::assembly_view::work_block::lettering::letters;

pub(super) fn staff_portal(batch: &mut Batch, face: &FacadeFace) {
    let enamel = color([0.19, 0.28, 0.25], 1.);
    let frame = color([0.37, 0.40, 0.38], 1.);
    for x in [-0.465, 0.465] {
        block(batch, face, [x, 1.58, -0.5], [0.068, 0.33, 0.12], frame);
    }
    block(batch, face, [0., 1.68, -0.5], [0.96, 0.26, 0.12], enamel);
    for y in [1.56, 1.80] {
        block(batch, face, [0., y, -0.5], [0.97, 0.024, 0.136], frame);
    }
    let back = FacadeFace {
        base: face.base + face.rotation * Vec3::NEG_Z,
        rotation: face.rotation * Quat::from_rotation_y(std::f32::consts::PI),
    };
    for side in [face, &back] {
        letters(
            batch,
            side,
            "STAFF",
            Vec3::new(0., 1.68, -0.562),
            0.112,
            [0.88, 0.87, 0.73],
        );
    }
}

pub(super) fn wall(batch: &mut Batch, face: &FacadeFace, full: bool) {
    let base = color([0.38, 0.43, 0.40], 1.);
    let strip = color([0.27, 0.37, 0.33], 1.);
    let paint = color([0.72, 0.71, 0.63], 1.);
    let height = if full { 0.93 } else { 0.38 };
    block(
        batch,
        face,
        [0., height * 0.5, -0.5],
        [1., height, 0.13],
        base,
    );
    block(batch, face, [0., 0.06, -0.5], [1., 0.12, 0.16], strip);
    block(
        batch,
        face,
        [0., height - 0.023, -0.5],
        [1., 0.05, 0.17],
        strip,
    );
    if full {
        block(batch, face, [0., 1.60, -0.5], [1., 1.34, 0.13], paint);
    }
}
