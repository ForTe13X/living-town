//! Timber public circulation and fabric aisle markers on the approved floor.
use super::*;
use std::collections::BTreeSet;
use worldgen::regional::venue::{CinemaPublicPlan, CinemaPublicZone};

pub(in crate::assembly_view) fn floor(
    out: &mut surfaces::SurfaceBatches,
    at: Vec3,
    point: Point,
    plan: &CinemaPublicPlan,
) -> bool {
    use CinemaPublicZone::{Aisle, Concession, Entry, Foyer, Landing, RowAccess};

    let zone = plan.zone(point);
    let twin = plan.screens.len() > 1;
    let warm = [0.94, 0.76, 0.53];
    let jade = [0.59, 0.77, 0.67];
    let lobby = plan.contains_foyer(point);
    let auditorium = matches!(zone, Some(Aisle | RowAccess)) || zone == Some(Landing) && !lobby;
    let tone = match zone {
        Some(Aisle) if twin => [0.47, 0.36, 0.40],
        Some(RowAccess) if twin => [0.55, 0.41, 0.44],
        Some(Aisle) => [0.35, 0.48, 0.45],
        Some(RowAccess) => [0.44, 0.55, 0.51],
        Some(Landing) if auditorium && twin => [0.57, 0.42, 0.43],
        Some(Landing) if auditorium => [0.46, 0.59, 0.52],
        _ if !lobby => return false,
        Some(Entry | Landing) if twin => [0.65, 0.44, 0.43],
        Some(Entry | Landing) => [0.51, 0.68, 0.62],
        Some(Concession) => [0.82, 0.79, 0.65],
        Some(Foyer) => [1.00, 0.95, 0.84],
        _ => [0.86, 0.84, 0.81],
    };
    let variation = 0.973 + 0.054 * unit(visual_sample(0xf615_d10b, point));
    let batch = out.with(if auditorium {
        Surface::CinemaAisleCarpet
    } else {
        Surface::CinemaBlockParquet
    });
    batch.horizontal(at, Vec2::ONE, color(tone, variation));
    if zone.is_some() {
        let mark = if twin || auditorium { warm } else { jade };
        for (dx, dz) in SIDES {
            let neighbor = Point::new(point.x + dx, point.y + dz);
            let next = plan.zone(neighbor);
            if next == zone || auditorium && matches!(next, Some(Aisle | RowAccess | Landing)) {
                continue;
            }
            if auditorium || plan.contains_foyer(neighbor) {
                let along = Vec3::new(dx as f32, 0., dz as f32);
                let across = Vec2::new(dx.abs() as f32, dz.abs() as f32);
                let size = Vec2::splat(0.98) - across * 0.945;
                batch.horizontal(
                    at + along * 0.459 + Vec3::Y * 0.0018,
                    size,
                    color(mark, 0.84),
                );
            }
        }
    }
    if zone == Some(RowAccess) {
        // Flush stair-nosing style markers are visible in a dark hall and leave legroom free.
        let [dx, dz] = plan.inward;
        let forward = Vec3::new(dx as f32, 0., dz as f32);
        let lateral = Vec3::new(dz as f32, 0., -dx as f32);
        let size = if dx == 0 {
            Vec2::new(0.12, 0.044)
        } else {
            Vec2::new(0.044, 0.12)
        };
        for offset in [-0.24, 0.24] {
            batch.horizontal(
                at + lateral * offset - forward * 0.29 + Vec3::Y * 0.002,
                size,
                color([0.97, 0.81, 0.52], 1.31),
            );
        }
    }
    true
}

pub(super) fn programs(
    commands: &mut Commands,
    server: &AssetServer,
    root: Entity,
    origin: Point,
    room: &BTreeSet<Point>,
    plan: &CinemaPublicPlan,
) {
    for screen in &plan.screens {
        let Some(wall) = screen.program_wall else {
            continue;
        };
        let [dx, dz] = wall.facing;
        if !room.contains(&Point::new(wall.wall.x + dx, wall.wall.y + dz)) {
            continue;
        }
        let normal = Vec3::new(dx as f32, 0., dz as f32);
        let at = ground(wall.wall) - ground(origin) + Vec3::Y * (FLOOR + 1.56) + normal * 0.527;
        let rotation = Quat::from_rotation_y(normal.x.atan2(normal.z));
        let path = if screen.number == 1 {
            "kits/models/cinema150-screen-1.glb"
        } else {
            "kits/models/cinema150-screen-2.glb"
        };
        commands.spawn((
            WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(path))),
            Transform::from_translation(at).with_rotation(rotation),
            Visibility::Inherited,
            ExteriorDetailFacing(normal),
            NotShadowCaster,
            ChildOf(root),
        ));
    }
}
