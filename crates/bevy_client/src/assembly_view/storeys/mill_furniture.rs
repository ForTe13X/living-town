//! The inspection gallery carries a pair of long timber tables, open chairs
//! and a two-bay steel rack. Each item's span is supplied by the fitted floor.
use super::*;

fn span(points: [Point; 2], origin: Vec3, y: f32) -> (Vec3, Quat) {
    let a = ground(points[0]) - origin;
    let b = ground(points[1]) - origin;
    let width = (b - a).normalize();
    (
        a.midpoint(b) + Vec3::Y * y,
        Quat::from_rotation_y((-width.z).atan2(width.x)),
    )
}

pub(super) fn table(scene: &mut MillScene, points: [Point; 2], origin: Vec3, y: f32) {
    let (at, rot) = span(points, origin, y);
    let place = |x, y, z| at + rot * Vec3::new(x, y, z);
    let wood = color([0.57, 0.38, 0.19], 1.);
    for x in [-0.89, 0.89] {
        for z in [-0.317, 0.317] {
            scene.plain.oriented_box(
                place(x, 0.37, z),
                Vec3::new(0.073, 0.74, 0.073),
                rot,
                color([0.30, 0.23, 0.17], 0.9),
            );
        }
        scene.plain.oriented_box(
            place(x, 0.677, 0.),
            Vec3::new(0.052, 0.127, 0.65),
            rot,
            wood,
        );
    }
    for side in [-0.319, 0.319] {
        scene.plain.oriented_box(
            place(0., 0.69, side),
            Vec3::new(1.79, 0.12, 0.05),
            rot,
            wood,
        );
    }
    scene.plain.oriented_box(
        place(0., 0.76, 0.),
        Vec3::new(1.95, 0.075, 0.78),
        rot,
        color([0.57, 0.39, 0.21], 1.),
    );
    for i in 0..4 {
        let front = -0.389 + i as f32 * 0.195;
        let back = front + 0.193;
        scene.surfaces.with(Surface::Oak).face(
            [
                place(-0.973, 0.800, front),
                place(-0.973, 0.800, back),
                place(0.973, 0.800, back),
                place(0.973, 0.800, front),
            ],
            color([0.77, 0.57, 0.29], 0.91 + 0.052 * (i % 2) as f32),
        );
    }
}

pub(super) fn chair(mesh: &mut Batch, at: Vec3, facing: u8) {
    let rot = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2 * f32::from(facing));
    let p = |x, y, z| at + rot * Vec3::new(x, y, z);
    let resin = color([0.79, 0.76, 0.68], 1.);
    // The tapered apron and splayed legs are molded as one shell; light and
    // background remain visible between the vertical slots in the backrest.
    mesh.oriented_box(p(0., 0.438, 0.), Vec3::new(0.475, 0.066, 0.458), rot, resin);
    for sign in [-1., 1.] {
        for dz in [-1., 1.] {
            rail_segment(
                mesh,
                p(sign * 0.238, 0.024, dz * 0.202),
                p(sign * 0.196, 0.429, dz * 0.173),
                0.050,
                resin,
            );
        }
        rail_segment(
            mesh,
            p(sign * 0.218, 0.449, -0.167),
            p(sign * 0.231, 0.617, -0.175),
            0.039,
            resin,
        );
        rail_segment(
            mesh,
            p(sign * 0.231, 0.617, -0.184),
            p(sign * 0.234, 0.638, 0.168),
            0.044,
            resin,
        );
        rail_segment(
            mesh,
            p(sign * 0.220, 0.463, 0.166),
            p(sign * 0.235, 0.789, 0.217),
            0.046,
            resin,
        );
        rail_segment(
            mesh,
            p(sign * 0.235, 0.789, 0.217),
            p(sign * 0.169, 0.901, 0.256),
            0.052,
            resin,
        );
        rail_segment(
            mesh,
            p(sign * 0.169, 0.901, 0.256),
            p(sign * 0.070, 0.929, 0.273),
            0.049,
            resin,
        );
    }
    rail_segment(
        mesh,
        p(-0.074, 0.929, 0.273),
        p(0.074, 0.929, 0.273),
        0.052,
        resin,
    );
    for i in -2..=2 {
        let x = i as f32 * 0.071;
        let spread = 1. - x.abs() / 0.22;
        rail_segment(
            mesh,
            p(x, 0.481, 0.211),
            p(x, 0.891 + 0.023 * spread, 0.254 + 0.012 * spread),
            0.033,
            resin,
        );
    }
}

pub(super) fn rack(scene: &mut MillScene, points: [Point; 2], origin: Vec3, y: f32) {
    let (at, rot) = span(points, origin, y);
    let p = |x, h, z| at + rot * Vec3::new(x, h, z);
    let frame = color([0.29, 0.34, 0.36], 0.95);
    let lip = color([0.46, 0.51, 0.51], 1.);
    for z in [-0.281, 0.281] {
        for x in [-0.95, 0., 0.95] {
            scene
                .metal
                .oriented_box(p(x, 0.84, z), Vec3::new(0.039, 1.68, 0.039), rot, frame);
        }
    }
    for h in [0.08, 0.38, 0.86, 1.48] {
        scene
            .metal
            .oriented_box(p(0., h - 0.026, 0.), Vec3::new(1.93, 0.052, 0.60), rot, lip);
        for z in [-0.298, 0.298] {
            scene.metal.oriented_box(
                p(0., h - 0.053, z),
                Vec3::new(1.96, 0.058, 0.018),
                rot,
                frame,
            );
        }
    }
    for x in [-0.949, 0.949] {
        rail_segment(
            &mut scene.metal,
            p(x, 0.105, -0.28),
            p(x, 0.838, 0.28),
            0.02,
            frame,
        );
        rail_segment(
            &mut scene.metal,
            p(x, 0.105, 0.28),
            p(x, 0.838, -0.28),
            0.02,
            frame,
        );
    }
}
