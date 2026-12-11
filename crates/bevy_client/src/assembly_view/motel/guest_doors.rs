//! A front-facing cut section exposes the usable lock and handle. The rear door keeps its full leaf.
use super::*;
pub(super) fn draw(mesh: &mut Batch, base: Vec3, facing: usize, open: bool, exterior: bool) {
    let frame = Quat::from_rotation_y(-FRAC_PI_2 * facing as f32);
    let hinge = base + frame * Vec3::new(-0.414, 0., 0.);
    let swing = if open {
        frame * Quat::from_rotation_y(-FRAC_PI_2)
    } else {
        frame
    };
    let walnut = color([0.397, 0.283, 0.190], 1.);
    let veneer = if exterior {
        color([0.465, 0.325, 0.216], 1.)
    } else {
        color([0.648, 0.498, 0.336], 1.)
    };
    let bead = if exterior {
        color([0.549, 0.394, 0.268], 1.)
    } else {
        color([0.697, 0.552, 0.393], 1.)
    };
    let brass = color([0.699, 0.579, 0.328], 1.);
    // The room finish supplies the full-height rear casing. Near cut edges show the two stiles
    // and strike jamb, leaving the part of the opening above the latch out of the sightline.
    for x in [-0.455, 0.455] {
        mesh.oriented_box(
            base + frame * Vec3::new(x, 0.558, 0.),
            Vec3::new(0.074, 1.116, 0.114),
            frame,
            walnut,
        );
        mesh.oriented_box(
            base + frame * Vec3::new(x, 0.558, -0.061),
            Vec3::new(0.094, 1.116, 0.018),
            frame,
            bead,
        );
    }
    mesh.oriented_box(
        base + Vec3::Y * 0.019,
        Vec3::new(0.874, 0.036, 0.157),
        frame,
        brass,
    );
    let leaf = |part: &mut Batch, x, y, z, w, h, d, tint| {
        part.oriented_box(
            hinge + swing * Vec3::new(x, y, z),
            Vec3::new(w, h, d),
            swing,
            tint,
        );
    };
    leaf(mesh, 0.411, 0.564, 0., 0.822, 1.080, 0.048, veneer);
    for side in [-1., 1.] {
        for x in [0.226, 0.599] {
            leaf(mesh, x, 0.505, 0.028 * side, 0.284, 0.692, 0.015, walnut);
            leaf(mesh, x, 0.505, 0.038 * side, 0.245, 0.650, 0.014, bead);
        }
        leaf(mesh, 0.730, 0.966, 0.033 * side, 0.058, 0.139, 0.015, brass);
        leaf(mesh, 0.730, 0.966, 0.060 * side, 0.036, 0.036, 0.046, brass);
        leaf(mesh, 0.689, 0.966, 0.084 * side, 0.111, 0.026, 0.027, brass);
    }
    let back = mesh.exterior_details.entry((facing + 2) % 4).or_default();
    leaf(back, 0.411, 1.581, 0., 0.822, 0.956, 0.048, veneer);
    for side in [-1., 1.] {
        for x in [0.226, 0.599] {
            leaf(back, x, 1.592, 0.028 * side, 0.284, 0.720, 0.015, walnut);
            leaf(back, x, 1.592, 0.038 * side, 0.245, 0.678, 0.014, bead);
        }
    }
}
