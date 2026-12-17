//! A real stair head, edge guards and maintenance fittings at the signed roof level.
use super::*;
use worldgen::storeys::roof_service::{RoofService, RoofUnitKind, fit};

pub(super) fn for_plan(plan: &BuildingPlan) -> Option<RoofService> {
    let level = i8::try_from(plan.storeys).ok()?;
    plan.resolved_storeys.as_ref()?.floor(level)?;
    fit(plan)
}

pub(super) fn dress(
    cap: &mut Batch,
    imports: &mut Vec<ImportedFixture>,
    service: &RoofService,
    point: Point,
    deck: Vec3,
    (origin, kit): (Vec3, &Kit),
) {
    if service.walk.binary_search(&point).is_ok() {
        maintenance_pad(cap, service, point, deck);
    }
    if point == service.stair.upper.point {
        stair_head(cap, service, deck);
        storeys::roof_service_flight(cap, &service.stair, origin, kit);
    }
    if service
        .deck
        .cell(point)
        .is_some_and(FloorCellKind::walkable)
    {
        deck_guard(cap, service, point, deck);
    }
    if service.drain == point {
        cap.surface_top(
            deck + Vec3::Y * 0.004,
            Vec2::splat(0.63),
            color([0.34, 0.35, 0.32], 1.),
            Surface::Felt,
        );
        imports.push(ImportedFixture {
            path: "kits/models/roof-service-drain.glb",
            pose: Transform::from_translation(deck + Vec3::Y * 0.005),
        });
    }
    if let Some(unit) = service.units.iter().find(|unit| unit.point == point) {
        let path = match unit.kind {
            RoofUnitKind::Exhaust => "kits/models/feed159-exhaust.glb",
            RoofUnitKind::Stack => "kits/models/roof-service-bath-stack.glb",
        };
        let facing = ground(unit.service) - ground(unit.point);
        let rotation = Quat::from_rotation_y(facing.x.atan2(facing.z));
        imports.push(ImportedFixture {
            path,
            pose: Transform::from_translation(deck).with_rotation(rotation),
        });
    }
}

fn maintenance_pad(mesh: &mut Batch, service: &RoofService, point: Point, deck: Vec3) {
    let adjacent = SIDES.map(|(x, z)| {
        let next = Point::new(point.x + x, point.y + z);
        if service.walk.binary_search(&next).is_ok() {
            0.486
        } else {
            0.339
        }
    });
    let [north, east, south, west] = adjacent;
    let paving = color([0.59, 0.58, 0.53], 1.);
    let top = deck + Vec3::new((east - west) * 0.5, 0.013, (south - north) * 0.5);
    mesh.surface_top(
        top,
        Vec2::new(east + west, north + south),
        paving,
        Surface::TowerDressedStone,
    );
}

fn stair_head(mesh: &mut Batch, service: &RoofService, arrival: Vec3) {
    let [x, z] = service.head.axis;
    let rotation = Quat::from_rotation_y((x as f32).atan2(z as f32));
    let at = |p: [f32; 3]| arrival + rotation * Vec3::from_array(p);
    let shell = color([0.60, 0.60, 0.55], 1.);
    let flash = color([0.36, 0.39, 0.38], 1.);
    let post = color([0.25, 0.28, 0.28], 1.);
    for x in [-0.47, 0.47] {
        mesh.surface_oriented_box(
            at([x, 1.033, -1.50]),
            Vec3::new(0.10, 2.066, 4.036),
            rotation,
            shell,
            Surface::Concrete,
        );
        mesh.surface_oriented_box(
            at([x, 0.115, -1.50]),
            Vec3::new(0.139, 0.23, 4.058),
            rotation,
            flash,
            Surface::Concrete,
        );
        mesh.surface_oriented_box(
            at([x, 1.025, 0.527]),
            Vec3::new(0.10, 2.05, 0.095),
            rotation,
            post,
            Surface::Oak,
        );
    }
    mesh.surface_oriented_box(
        at([0., 1.033, -3.54]),
        Vec3::new(1.04, 2.066, 0.092),
        rotation,
        shell,
        Surface::Concrete,
    );
    mesh.surface_oriented_box(
        at([0., 2.054, 0.519]),
        Vec3::new(1.04, 0.125, 0.109),
        rotation,
        post,
        Surface::Oak,
    );
    mesh.surface_oriented_box(
        at([0., 2.137, -1.50]),
        Vec3::new(1.185, 0.112, 4.251),
        rotation,
        flash,
        Surface::Concrete,
    );
    mesh.surface_face(
        [
            at([-0.568, 2.194, -3.60]),
            at([-0.568, 2.194, 0.60]),
            at([0.568, 2.194, 0.60]),
            at([0.568, 2.194, -3.60]),
        ],
        color([0.38, 0.40, 0.39], 1.),
        Surface::Felt,
    );
    mesh.surface_oriented_box(
        at([0., 1.82, 0.607]),
        Vec3::new(0.255, 0.084, 0.074),
        rotation,
        flash,
        Surface::Concrete,
    );
    mesh.face(
        [
            at([-0.094, 1.785, 0.646]),
            at([0.094, 1.785, 0.646]),
            at([0.094, 1.827, 0.646]),
            at([-0.094, 1.827, 0.646]),
        ],
        color([0.81, 0.75, 0.61], 1.),
    );
}

fn deck_guard(mesh: &mut Batch, service: &RoofService, point: Point, deck: Vec3) {
    let rail = color([0.37, 0.40, 0.39], 1.);
    for (dx, dz) in SIDES {
        let next = Point::new(point.x + dx, point.y + dz);
        if service.deck.cell(next) != Some(FloorCellKind::Wall)
            || !SIDES.iter().any(|&(x, z)| {
                service
                    .deck
                    .cell(Point::new(next.x + x, next.y + z))
                    .is_none()
            })
        {
            continue;
        }
        let axis = Vec3::new(dx as f32, 0., dz as f32);
        let along = Vec3::new(-dz as f32, 0., dx as f32);
        let edge = deck + axis * 0.49;
        let width = along.abs() * 0.958 + axis.abs() * 0.037;
        for y in [0.565, 1.075] {
            mesh.surface_box(
                edge + Vec3::Y * y,
                width + Vec3::Y * 0.043,
                rail,
                Surface::Sheet,
            );
        }
        mesh.surface_box(
            edge + Vec3::Y * 0.545,
            Vec3::new(0.046, 1.09, 0.046),
            rail,
            Surface::Sheet,
        );
        mesh.surface_box(
            edge + Vec3::Y * 0.009,
            Vec3::new(0.137, 0.018, 0.137),
            rail,
            Surface::Sheet,
        );
    }
}
