//! Finishes for the floor cells reserved by a facility's service handoff.
use super::*;
use worldgen::furnishing::service_landing::{ServiceLanding, ServiceLandingKind};

pub(super) fn corridor(out: &mut SurfaceBatches, at: Vec3, point: Point, row: [Point; 2]) {
    let other = if row[0] == point { row[1] } else { row[0] };
    let side = Vec3::new((point.x - other.x) as f32, 0., (point.y - other.y) as f32);
    let slab = out.with(Surface::ShopConcrete);
    slab.horizontal(at, Vec2::ONE, color([0.47, 0.48, 0.43], 1.));
    let strip = if side.x == 0. {
        Vec2::new(1.0, 0.08)
    } else {
        Vec2::new(0.08, 1.0)
    };
    slab.horizontal(
        at + side * 0.425 + Vec3::Y * 0.003,
        strip,
        color([0.66, 0.66, 0.50], 1.),
    );
}

pub(super) fn finish(out: &mut SurfaceBatches, at: Vec3, point: Point, fit: &ServiceLanding) {
    let (surface, field, trim, rib) = match fit.kind {
        ServiceLandingKind::MedicalReceiving => (
            Surface::ClinicalSheet,
            [0.63, 0.71, 0.74],
            [0.40, 0.52, 0.56],
            [0.72, 0.82, 0.81],
        ),
        ServiceLandingKind::HotelService => (
            Surface::ShopConcrete,
            [0.60, 0.54, 0.47],
            [0.34, 0.31, 0.27],
            [0.74, 0.62, 0.45],
        ),
    };
    let floor = out.with(surface);
    floor.horizontal(at, Vec2::ONE, color(field, 1.0));
    let joined = |next| {
        (fit.landing.contains(&point) && fit.landing.contains(&next))
            || (point == fit.working && next == fit.fixture.point)
    };
    for (dx, dz) in SIDES {
        if joined(Point::new(point.x + dx, point.y + dz)) {
            continue;
        }
        let along_x = dx == 0;
        let size = if along_x {
            Vec2::new(0.904, 0.058)
        } else {
            Vec2::new(0.058, 0.904)
        };
        let offset = Vec3::new(0.423 * dx as f32, 0.003, 0.423 * dz as f32);
        floor.horizontal(at + offset, size, color(trim, 1.0));
    }

    // Align the non-slip inlay with travel at the entry and with the existing
    // fixture contact at the handoff. Keep the spare turning square clear.
    let axis = if point == fit.working {
        [fit.fixture.point.x - point.x, fit.fixture.point.y - point.y]
    } else if point == fit.landing[0] {
        fit.inward
    } else {
        return;
    };
    let [dx, dz] = axis;
    let bar = if dx == 0 {
        Vec2::new(0.68, 0.025)
    } else {
        Vec2::new(0.025, 0.68)
    };
    for k in -3..=3 {
        let shift = k as f32 * 0.083;
        let center = at + Vec3::new(shift * dx as f32, 0.005, shift * dz as f32);
        floor.horizontal(center, bar, color(rib, 0.95));
    }
}
