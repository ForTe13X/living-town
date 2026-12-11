//! Fit the stockroom finish and rack frames to the generated reserve plan.
use super::*;
use worldgen::regional::{RetailReserveKind, RetailReservePlan, RetailReserveZone};

pub(super) const PLINTH: f32 = 0.024;

pub(super) fn fit(world: &Sandbox, plan: &BuildingPlan) -> Option<RetailReservePlan> {
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    let floor = plan.resolved_storeys.as_ref()?.floor(0)?;
    region.retail_reserve(plan, floor)
}

pub(super) fn fixtures(out: &mut BuildingGeometry, fit: &RetailReservePlan, chunk: ChunkCoord) {
    let path = match fit.kind {
        RetailReserveKind::Dry => "kits/models/retail125-reserve-dry.glb",
        RetailReserveKind::Produce => "kits/models/retail125-reserve-produce.glb",
        RetailReserveKind::Hardware => "kits/models/retail125-reserve-hardware.glb",
    };
    let origin = ground(chunk.origin());
    for rack in fit.racks.iter().filter(|r| r.slot.point.chunk() == chunk) {
        let at = ground(rack.slot.point) - origin + Vec3::Y * (FLOOR + PLINTH);
        let turn = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(rack.slot.facing));
        out.interior_imports.push(ImportedFixture {
            path,
            pose: Transform::from_translation(at).with_rotation(turn),
        });
        for (sign, joined) in [-1., 1.].into_iter().zip(rack.joins) {
            if !joined {
                out.interior.oriented_box(
                    at + turn * Vec3::new(sign * 0.405, 0.446, -0.291),
                    Vec3::new(0.037, 0.064, 0.009),
                    turn,
                    color([0.86, 0.78, 0.49], 1.),
                );
            }
        }
    }
}

/// Render continuous traffic surfaces and mark only actual stock boundaries.
pub(super) fn floor(
    out: &mut surfaces::SurfaceBatches,
    fit: &RetailReservePlan,
    point: Point,
    at: Vec3,
) -> bool {
    use RetailReserveZone::{Handling, Landing, Stock};
    let Some(zone) = fit.zone_at(point) else {
        return false;
    };
    let (surface, base, stripe) = match fit.kind {
        RetailReserveKind::Dry => (Surface::Terrazzo, [0.61, 0.56, 0.47], [0.75, 0.63, 0.40]),
        RetailReserveKind::Produce => (Surface::Terrazzo, [0.65, 0.72, 0.63], [0.42, 0.61, 0.42]),
        RetailReserveKind::Hardware => (
            Surface::ShopConcrete,
            [0.53, 0.57, 0.59],
            [0.80, 0.64, 0.39],
        ),
    };
    let shade = match zone {
        Landing => 0.84,
        Handling => 1.05,
        Stock => 0.91,
    };
    let shine = 0.95 + 0.08 * unit(visual_sample(0x00be_b20a, point));
    let batch = out.with(surface);
    batch.horizontal(at, Vec2::ONE, color(base, shade * shine));
    for (dx, dz) in SIDES {
        let neighbor = Point::new(point.x + dx, point.y + dz);
        let beside = fit.zone_at(neighbor);
        if !matches!(
            (zone, beside),
            (Landing, Some(Handling | Stock)) | (Handling, Some(Stock))
        ) {
            continue;
        }
        let across = Vec3::new(dx as f32, 0., dz as f32);
        let size = if dx == 0 {
            Vec2::new(0.96, 0.040)
        } else {
            Vec2::new(0.040, 0.96)
        };
        batch.horizontal(
            at + across * 0.463 + Vec3::Y * 0.0015,
            size,
            color(stripe, 0.96),
        );
    }
    true
}
