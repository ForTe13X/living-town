//! Welded floor panels and rail infill. Gaps are actual holes in the mesh:
//! stock, people and shadows can occupy the space beneath the steel.
use super::*;
use crate::assembly_view::color;

fn oxide(key: u64, level: f32) -> Tint {
    let t = (key % 19) as f32 / 18.;
    color([0.38 + 0.07 * t, 0.25 + 0.044 * t, 0.19 + 0.034 * t], level)
}

fn rail_tint() -> Tint {
    color([0.44, 0.31, 0.25], 1.)
}

/// Flat expanded metal has two diagonal families of strands, each clipped
/// to one framed panel. The slight fold leaves a brighter bearing edge.
#[allow(clippy::too_many_arguments)]
fn lattice(
    mesh: &mut Batch,
    base: Vec3,
    u: Vec3,
    v: Vec3,
    size: Vec2,
    spacing: f32,
    strand: f32,
    key: u64,
) {
    let normal = v.cross(u).normalize();
    let half = size * 0.5;
    for direction in [-1., 1.] {
        let slope: f32 = 0.60 * direction;
        let limit = half.y + half.x * slope.abs();
        let count = (limit / spacing).ceil() as i32;
        for i in -count..=count {
            let intercept = i as f32 * spacing;
            let cuts = [(-half.y - intercept) / slope, (half.y - intercept) / slope];
            let lo = (-half.x).max(cuts[0].min(cuts[1]));
            let hi = half.x.min(cuts[0].max(cuts[1]));
            if hi - lo < strand {
                continue;
            }
            let world = |x| base + u * x + v * (slope * x + intercept);
            let a = world(lo);
            let b = world(hi);
            let across = (-u * slope + v).normalize() * (strand * 0.5);
            let crest = normal * (strand * 0.21);
            let tint = oxide(
                key.wrapping_add(i.unsigned_abs() as u64 * 5),
                if direction > 0. { 1.06 } else { 0.83 },
            );
            mesh.face([a - across, a + crest, b + crest, b - across], tint);
            mesh.face(
                [a + crest, a + across, b + across, b + crest],
                oxide(key, 0.85),
            );
        }
    }
}

pub(super) fn deck(mesh: &mut Batch, point: Point, center: Vec3, u: Vec3, v: Vec3) {
    let key = visual_sample(0x13a8_9017, point);
    lattice(mesh, center, u, v, Vec2::splat(0.974), 0.075, 0.0125, key);
    let rotation = Quat::from_rotation_y(v.x.atan2(v.z));
    for side in [-0.493, 0.493] {
        mesh.surface_oriented_box(
            center + u * side - Vec3::Y * 0.032,
            Vec3::new(0.014, 0.07, 1.),
            rotation,
            oxide(key, 0.95),
            Surface::Concrete,
        );
        mesh.surface_oriented_box(
            center + v * side - Vec3::Y * 0.032,
            Vec3::new(0.974, 0.07, 0.014),
            rotation,
            oxide(key, 0.85),
            Surface::Concrete,
        );
    }
}

/// The web carries vertical load between two broad horizontal flanges.
pub(super) fn joist(mesh: &mut Batch, at: Vec3, width: Vec3, length: f32) {
    let rot = Quat::from_rotation_y(width.x.atan2(width.z));
    let iron = color([0.32, 0.22, 0.18], 0.93);
    mesh.surface_oriented_box(
        at - Vec3::Y * 0.135,
        Vec3::new(0.027, 0.228, length),
        rot,
        iron,
        Surface::Sheet,
    );
    for drop in [0.03, 0.245] {
        mesh.surface_oriented_box(
            at - Vec3::Y * drop,
            Vec3::new(0.115, 0.028, length),
            rot,
            iron,
            Surface::Sheet,
        );
    }
}

/// Posts align with existing solid wall cells instead of occupying a passage
/// on the working floor. Their flanges support the ledger beneath the deck.
pub(super) fn post(mesh: &mut Batch, point: Point, base: Vec3, normal: Vec3, height: f32) {
    let rot = Quat::from_rotation_y(normal.x.atan2(normal.z));
    let key = visual_sample(0x80543c, point);
    mesh.surface_oriented_box(
        base + Vec3::Y * (height * 0.5),
        Vec3::new(0.052, height, 0.25),
        rot,
        oxide(key, 0.82),
        Surface::Concrete,
    );
    for z in [-0.113, 0.113] {
        mesh.surface_oriented_box(
            base + rot * Vec3::new(0., height * 0.5, z),
            Vec3::new(0.263, height, 0.034),
            rot,
            oxide(key, 0.98),
            Surface::Concrete,
        );
    }
    mesh.surface_oriented_box(
        base + Vec3::Y * 0.022,
        Vec3::new(0.355, 0.044, 0.358),
        rot,
        oxide(key, 0.81),
        Surface::Concrete,
    );
}

pub(super) fn guard(mesh: &mut Batch, center: Vec3, toward_void: Vec3, point: Point) {
    let edge = center + toward_void * 0.474;
    let along = Vec3::new(toward_void.z, 0., -toward_void.x);
    let key = visual_sample(0xa5bccdc, point);
    let rot = Quat::from_rotation_y(toward_void.x.atan2(toward_void.z));
    // Toe board, angle below the walk and an open guard welded between posts.
    mesh.surface_oriented_box(
        edge - Vec3::Y * 0.11,
        Vec3::new(1., 0.22, 0.056),
        rot,
        oxide(key, 0.79),
        Surface::Concrete,
    );
    mesh.surface_oriented_box(
        edge + Vec3::Y * 0.055,
        Vec3::new(1., 0.11, 0.023),
        rot,
        oxide(key, 0.9),
        Surface::Concrete,
    );
    mesh.surface_oriented_box(
        edge + Vec3::Y * 0.995,
        Vec3::new(1., 0.052, 0.057),
        rot,
        rail_tint(),
        Surface::Sheet,
    );
    for end in [-0.479, 0.479] {
        mesh.surface_oriented_box(
            edge + along * end + Vec3::Y * 0.49,
            Vec3::new(0.043, 0.98, 0.039),
            rot,
            oxide(key, 0.97),
            Surface::Concrete,
        );
    }
    lattice(
        mesh,
        edge + Vec3::Y * 0.535,
        along,
        Vec3::Y,
        Vec2::new(0.93, 0.832),
        0.112,
        0.007,
        key,
    );
}

pub(super) fn flight(mesh: &mut Batch, flight: &StairFlight, origin: Vec3) {
    let along = (ground(flight.upper.point) - ground(flight.lower.point)).normalize();
    let across = Vec3::new(along.z, 0., -along.x);
    let turn = Quat::from_rotation_y(along.x.atan2(along.z));
    let start = ground(flight.treads[0]) - origin - along * 0.5
        + Vec3::Y * (FLOOR + storey_elevation(BuildingKind::Workshop, flight.lower.level));
    let rise = storey_elevation(BuildingKind::Workshop, 1);
    let length = flight.treads.len() as f32;
    let slope = along * length + Vec3::Y * rise;
    let key = visual_sample(0x27ce796d, flight.lower.point);
    let count = 12;
    for i in 0..count {
        let t = i as f32 / count as f32;
        let at =
            start + along * (length * t + 0.125) + Vec3::Y * (rise * (i + 1) as f32 / count as f32);
        // Serrated open-riser steps leave a view through the flight.
        lattice(
            mesh,
            at,
            across,
            along,
            Vec2::new(0.79, 0.212),
            0.069,
            0.015,
            key + i as u64,
        );
        for edge in [-0.116, 0.116] {
            mesh.surface_oriented_box(
                at + along * edge - Vec3::Y * 0.017,
                Vec3::new(0.82, 0.042, 0.022),
                turn,
                oxide(key, 0.98),
                Surface::Concrete,
            );
        }
    }
    for side in [-0.431, 0.431] {
        let foot = start + across * side;
        rail_segment(
            mesh,
            foot - Vec3::Y * 0.03,
            foot + slope - Vec3::Y * 0.03,
            0.092,
            oxide(key, 0.75),
        );
        for (height, thick) in [(0.53, 0.032), (0.99, 0.050)] {
            rail_segment(
                mesh,
                foot + Vec3::Y * height,
                foot + slope + Vec3::Y * height,
                thick,
                rail_tint(),
            );
        }
        for t in [0., 0.33, 0.67, 1.] {
            mesh.surface_box(
                foot + slope * t + Vec3::Y * 0.49,
                Vec3::new(0.042, 0.98, 0.042),
                oxide(key, 0.86),
                Surface::Concrete,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expanded_steel_has_real_holes_and_a_framed_edge_after_rotation() {
        for (u, v) in [(Vec3::X, Vec3::Z), (Vec3::NEG_Z, Vec3::X)] {
            let mut panel = Batch::default();
            lattice(
                &mut panel,
                Vec3::ZERO,
                u,
                v,
                Vec2::splat(0.974),
                0.075,
                0.0125,
                4,
            );
            let mut area = 0.;
            for triangle in panel.indices.chunks_exact(3) {
                let p = |i: usize| Vec3::from_array(panel.positions[triangle[i] as usize]);
                let n = (p(1) - p(0)).cross(p(2) - p(0));
                assert!(n.y >= 0.);
                area += n.y * 0.5;
            }
            // About two-thirds of the projected square is air. The overlap
            // of crossing ribbons can only make the actual open fraction larger.
            assert!((0.28..0.43).contains(&area));
            assert!(
                panel
                    .positions
                    .iter()
                    .all(|p| p[0].abs() < 0.5 && p[2].abs() < 0.5)
            );
        }
    }
}
