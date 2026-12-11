//! Polished stone, flush inlays and inset cloth on the signed public floor.
use super::*;
use worldgen::regional::{BankHall, BankHallZone, BankProgram};

pub(super) fn cell(
    out: &mut SurfaceBatches,
    at: Vec3,
    point: Point,
    program: BankProgram,
    hall: &BankHall,
) {
    use BankHallZone::{Entry, Queue, SelfService, Teller, Waiting};

    let (field, approach, accent, textile) = match program {
        BankProgram::Compact => (
            [0.79, 0.77, 0.72],
            [0.91, 0.88, 0.79],
            [0.69, 0.51, 0.35],
            [0.45, 0.54, 0.46],
        ),
        BankProgram::OfficeBonsai => (
            [0.84, 0.77, 0.66],
            [0.96, 0.89, 0.75],
            [0.70, 0.49, 0.29],
            [0.58, 0.45, 0.42],
        ),
        BankProgram::TellerTerminal => (
            [0.76, 0.82, 0.82],
            [0.89, 0.95, 0.92],
            [0.40, 0.60, 0.59],
            [0.45, 0.56, 0.62],
        ),
    };
    let material = out.with(Surface::BankAggregate);
    material.horizontal(at, Vec2::ONE, color(field, 0.78));
    let zone = hall.zone(point);
    let variation = 0.96 + 0.08 * unit(visual_sample(0x8f13_27ea, point));
    let tone = match zone {
        Some(Entry | Teller) => accent,
        Some(Queue | SelfService) => approach,
        _ => field,
    };
    let tile = at + Vec3::Y * 0.0015;
    material.horizontal(tile, Vec2::splat(0.989), color(tone, variation));

    let border = match zone {
        Some(Entry | Teller) => approach,
        Some(Queue | SelfService | Waiting) => accent,
        None => return,
    };
    for (dx, dz) in SIDES {
        let neighbor = Point::new(point.x + dx, point.y + dz);
        let beside = hall.zone(neighbor);
        if !hall.contains_public(neighbor)
            || beside == zone
            || matches!(
                (zone, beside),
                (Some(Queue), Some(Entry | Teller | SelfService))
            )
        {
            continue;
        }
        let along = Vec3::new(dx as f32, 0., dz as f32);
        let size = if dx == 0 {
            Vec2::new(0.986, 0.030)
        } else {
            Vec2::new(0.030, 0.986)
        };
        material.horizontal(
            tile + along * 0.474 + Vec3::Y * 0.0015,
            size,
            color(border, 0.96),
        );
    }
    if zone == Some(Waiting) {
        out.with(Surface::BankCarpet).horizontal(
            tile + Vec3::Y * 0.001,
            Vec2::ONE,
            color(textile, variation),
        );
    }
}
