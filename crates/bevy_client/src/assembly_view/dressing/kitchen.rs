//! Kitchen finishes and supported accessories follow the compiled work zones.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use surfaces::SurfaceBatches;
use worldgen::furnishing::kitchen::{KitchenAccentKind, KitchenFinishTier, KitchenZoneKind};
use worldgen::storeys::{FloorCellKind, FloorEdgeKind};
use worldgen::windows::{compact_window_bay, upper_window_face};

pub(in crate::assembly_view) fn finishes(
    building: &BuildingPlan,
    level: i8,
) -> BTreeMap<Point, (KitchenFinishTier, KitchenZoneKind)> {
    building
        .kitchen_runs(level)
        .iter()
        .filter_map(|run| run.program.as_ref())
        .flat_map(|program| {
            program
                .zones
                .iter()
                .flat_map(|zone| zone.cells.iter().map(|&p| (p, (program.tier, zone.kind))))
        })
        .collect()
}

pub(in crate::assembly_view) fn floor(
    out: &mut SurfaceBatches,
    at: Vec3,
    (tier, zone): (KitchenFinishTier, KitchenZoneKind),
) {
    let pigment = match tier {
        KitchenFinishTier::Serviceable => [0.81, 0.74, 0.66],
        KitchenFinishTier::Refined => [0.89, 0.93, 0.86],
        KitchenFinishTier::Premium => [1.0, 0.95, 0.79],
    };
    let wear = match zone {
        KitchenZoneKind::Preparation | KitchenZoneKind::Utility => 0.90,
        KitchenZoneKind::Storage => 0.94,
        KitchenZoneKind::Circulation | KitchenZoneKind::Entry => 1.0,
    };
    out.with(Surface::KitchenQuarry)
        .horizontal(at, Vec2::ONE, color(pigment, wear));
}

pub(super) fn accents(
    cmd: &mut Commands,
    (root, section): (Entity, inhabited::Section),
    (plan, floor, seed): (&BuildingPlan, &FloorPlan, u64),
    (assets, meshes, server): (&ViewAssets, &mut Assets<Mesh>, &AssetServer),
    items: &mut Vec<(Point, Entity)>,
) {
    for program in plan
        .kitchen_runs(floor.level)
        .iter()
        .filter_map(|run| run.program.as_ref())
    {
        let mut lined = BTreeSet::new();
        let (paint, trim) = match program.tier {
            KitchenFinishTier::Serviceable => ([0.76, 0.72, 0.63], [0.49, 0.39, 0.27]),
            KitchenFinishTier::Refined => ([0.72, 0.77, 0.71], [0.31, 0.43, 0.39]),
            KitchenFinishTier::Premium => ([0.81, 0.77, 0.65], [0.42, 0.30, 0.20]),
        };
        for accent in &program.accents {
            let at = section.base(
                StoreyPosition {
                    point: accent.inside,
                    level: floor.level,
                },
                plan.kind,
            );
            let depth = if floor.edge_between(accent.inside, accent.wall).is_some() {
                0.409
            } else {
                0.463
            };
            let turn = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(accent.facing));
            let bay = cmd
                .spawn((
                    Transform::from_translation(at).with_rotation(turn),
                    Visibility::Hidden,
                    ChildOf(root),
                ))
                .id();
            let support = cmd
                .spawn((
                    Transform::IDENTITY,
                    ExteriorDetailFacing(turn * Vec3::NEG_Z),
                    ChildOf(bay),
                ))
                .id();
            let span = opaque_span(plan, floor, seed, accent.inside, accent.facing);
            if lined.insert((accent.facing, span.0, span.1)) {
                let mut frame = Batch::default();
                let centre = span.2;
                let width = span.3;
                frame.box_at(
                    Vec3::new(centre, 1.165, depth + 0.024),
                    Vec3::new(width, 2.33, 0.044),
                    color(paint, 1.),
                );
                frame.box_at(
                    Vec3::new(centre, 0.112, depth - 0.004),
                    Vec3::new(width, 0.155, 0.027),
                    color(trim, 1.),
                );
                frame.box_at(
                    Vec3::new(centre, 2.31, depth - 0.005),
                    Vec3::new(width, 0.044, 0.023),
                    color(trim, 0.96),
                );
                frame.spawn(cmd, meshes, assets, support);
            }
            let model = match accent.kind {
                KitchenAccentKind::UtensilRail => "kitchen129-wall-utensil-rail.glb",
                KitchenAccentKind::Ceramics => "kitchen129-wall-ceramics.glb",
                KitchenAccentKind::HerbLedge => "kitchen129-wall-herb-ledge.glb",
            };
            cmd.spawn((
                Transform::from_xyz(0., f32::from(accent.height_mm) * 0.001, depth),
                WorldAssetRoot(
                    server
                        .load(GltfAssetLabel::Scene(0).from_asset(format!("kits/models/{model}"))),
                ),
                ChildOf(support),
            ));
            items.push((accent.inside, bay));
        }
    }
}

/// Retain the contiguous opaque wall run through the mount, ending at corners, doors or glazing.
fn opaque_span(
    plan: &BuildingPlan,
    floor: &FloorPlan,
    seed: u64,
    inside: Point,
    facing: u8,
) -> (Point, Point, f32, f32) {
    let side = usize::from((facing + 2) % 4);
    let (dx, dz) = SIDES[side];
    let at = |offset| Point::new(inside.x + dz * offset, inside.y - dx * offset);
    let behind = |p: Point| Point::new(p.x + dx, p.y + dz);
    let edge_backed = floor.edge_between(inside, behind(inside)).is_some();
    let solid = |p| {
        if floor.cell(p) != Some(FloorCellKind::Room(RoomKind::Kitchen)) {
            return false;
        }
        let wall = behind(p);
        let backed = match floor.edge_between(p, wall).map(|e| e.kind) {
            Some(FloorEdgeKind::Wall) => edge_backed,
            None => !edge_backed && floor.cell(wall) == Some(FloorCellKind::Wall),
            _ => false,
        };
        backed
            && !upper_window_face(plan, floor.level, p, (dx, dz)).map_or_else(
                || {
                    floor.cell(behind(wall)).is_none()
                        && (compact_window_bay(floor, wall, side).is_some()
                            || plan.domestic_window_side(seed, floor, wall) == Some((dx, dz)))
                },
                |window| window.is_some(),
            )
    };
    let reach = |sign| {
        (1..)
            .take_while(|distance| {
                let here = at(sign * distance);
                solid(here)
                    && floor
                        .edge_between(here, at(sign * (distance - 1)))
                        .is_none()
            })
            .count() as i32
    };
    let left = -reach(-1);
    let right = reach(1);
    (
        at(left),
        at(right),
        0.5 * (left + right) as f32,
        (right - left) as f32 + 0.997,
    )
}
