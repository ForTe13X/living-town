//! Shell and finishes for the signed upper plate of a neighborhood hall.

use super::*;

pub(in crate::assembly_view) fn exterior(
    hall: &HallView<'_>,
    floor: &FloorPlan,
    levels: &mut ExteriorLevels,
    roof: &RoofProfile<'_>,
    coord: ChunkCoord,
    lod: Lod,
) {
    let origin = ground(coord.origin());
    let height = storeys::storey_elevation(BuildingKind::Civic, floor.level);
    for cell in floor
        .cells
        .iter()
        .filter(|cell| cell.point.chunk() == coord)
    {
        let point = cell.point;
        let base = ground(point) - origin + Vec3::Y * (height + FLOOR);
        let outer =
            SIDES.map(|(dx, dy)| floor.cell(Point::new(point.x + dx, point.y + dy)).is_none());
        for (side, edge) in outer.into_iter().enumerate() {
            if edge {
                wall(
                    hall,
                    levels.at(floor.level as u8),
                    floor,
                    cell,
                    base,
                    side,
                    lod,
                );
            }
        }
        // A stair opening omits the occupied floor slab. It still lies inside the roof.
        roof.tile(levels.at(floor.level as u8 + 1), point, base, outer, lod);
    }
}

fn wall(
    hall: &HallView<'_>,
    batch: &mut Batch,
    floor: &FloorPlan,
    cell: &worldgen::storeys::FloorCell,
    base: Vec3,
    side: usize,
    lod: Lod,
) {
    let face = FacadeFace {
        base,
        rotation: Quat::from_rotation_y(-FRAC_PI_2 * side as f32),
    };
    let point = cell.point;
    let [x, y] = [
        point.x - hall.site.entrance.x,
        point.y - hall.site.entrance.y,
    ];
    let axis = if side.is_multiple_of(2) { x } else { y };
    let (dx, dy) = SIDES[side];
    let room = floor.cell(Point::new(point.x - dx, point.y - dy));
    let continuous = [1, -1].iter().all(|&along| {
        floor
            .cell(Point::new(point.x - dy * along, point.y + dx * along))
            .is_some()
    });
    let glazed = cell.kind == FloorCellKind::Wall
        && continuous
        && matches!(
            room,
            Some(FloorCellKind::Room(RoomKind::Reading | RoomKind::Meeting))
        )
        && (side == hall.outward || axis.rem_euclid(2) == 0);
    let masonry = color(hall.wall, if side == hall.outward { 1.17 } else { 1.08 });
    let height = storeys::storey_elevation(BuildingKind::Civic, 1);
    if glazed {
        let meeting = room == Some(FloorCellKind::Room(RoomKind::Meeting));
        let opening = Opening::new(
            Sash::Steel,
            if meeting { 0.82 } else { 0.77 },
            if meeting { 1.45 } else { 1.27 },
            1.83,
        );
        opening.wall(batch, &face, 0., height, masonry, hall.skin);
        opening.fit(
            batch,
            &face,
            point,
            lod,
            color(hall.enamel, 0.96),
            color([0.37, 0.48, 0.51], 1.),
        );
    } else {
        face.wall_finish(batch, 0., height, masonry, hall.skin);
    }
    let trim = face.outward_detail(batch);
    face.panel(
        trim,
        Vec3::new(0., 0.24, -0.507),
        Vec2::new(1., 0.13),
        color(hall.stone, 0.94),
    );
    face.panel(
        trim,
        Vec3::new(0., height - 0.14, -0.51),
        Vec2::new(1., 0.13),
        color(hall.stone, 1.03),
    );
}

pub(in crate::assembly_view) fn support(
    hall: &HallView<'_>,
    facade: &mut RegionalFacade,
    batch: &mut Batch,
    view: &StoreyView<'_>,
    world: &Sandbox,
    kit: &Kit,
) {
    let (Some(grade), Some(upper)) = (view.storeys.floor(0), view.storeys.floor(1)) else {
        return;
    };
    hall.facade(facade);
    facade.storeys = 1;
    let roof = RoofProfile::from_plan(view.building, kit, Some(facade));
    let origin = ground(view.building.id);
    let wall = kit.style(Role::Wall);
    let door = kit.style(Role::Door);
    let plinth = color(kit.style(Role::Floor).color, 0.74);
    let chamber = |point| match grade.cell(point) {
        Some(FloorCellKind::Room(RoomKind::Meeting)) => true,
        Some(FloorCellKind::Opening) => upper.cell(point) == Some(FloorCellKind::Opening),
        _ => false,
    };
    let (chamber_surface, chamber_tint) = hall.floor_finish(RoomKind::Meeting);
    for cell in &grade.cells {
        let point = cell.point;
        let outer =
            SIDES.map(|(dx, dy)| grade.cell(Point::new(point.x + dx, point.y + dy)).is_none());
        let base = ground(point) - origin + Vec3::Y * FLOOR;
        if chamber(point) {
            batch.surface_top(
                base + Vec3::Y * room_floors::FINISH_HEIGHT,
                Vec2::ONE,
                chamber_tint,
                chamber_surface,
            );
        } else if cell.kind == FloorCellKind::Wall {
            // The room side of the retained grade wall closes the oblique view
            // through the stairwell without filling the upper slab opening.
            for (side, (dx, dy)) in SIDES.into_iter().enumerate() {
                if chamber(Point::new(point.x + dx, point.y + dy)) {
                    let face = FacadeFace {
                        base,
                        rotation: Quat::from_rotation_y(-FRAC_PI_2 * side as f32),
                    };
                    face.wall_finish(
                        batch,
                        0.,
                        facade.storey_height,
                        color(hall.stone, 0.92),
                        Surface::UpperLimewash,
                    );
                }
            }
        }
        if upper.cell(point).is_none() {
            roof.tile(batch, point, base, outer, Lod::Mid);
        }
        if let Some(facing) = hall.door_side(point, outer) {
            let entry = Entry {
                base,
                facing,
                exterior: true,
                wall,
                door,
                open: world.door_open(point),
            };
            hall.entry_exterior(batch, &entry, facade.storey_height, Lod::Mid);
        } else if cell.kind == FloorCellKind::Wall {
            facade.tile(batch, point, base, outer, Lod::Mid, false);
            hall.street_wall(batch, point, base, outer);
        }
        tile_foundation(batch, base, outer, plinth);
    }
}

pub(in crate::assembly_view) fn room_finishes(
    hall: &HallView<'_>,
    out: &mut SurfaceBatches,
    floor: &FloorPlan,
    origin: Point,
    elevation: f32,
) {
    for cell in floor.cells.iter().filter(|cell| cell.kind.walkable()) {
        let (material, tint) = match cell.kind {
            FloorCellKind::Room(RoomKind::Meeting) => {
                (Surface::LivingParquet, color(hall.timber, 1.54))
            }
            FloorCellKind::Room(RoomKind::Reading) => {
                (Surface::LibraryReadingOak, color(hall.stone, 1.15))
            }
            _ => (Surface::LibraryStairLinoleum, color(hall.stone, 1.05)),
        };
        let at = ground(cell.point) - ground(origin)
            + Vec3::Y * (elevation + room_floors::FINISH_HEIGHT);
        let mesh = out.with(material);
        mesh.horizontal(at, Vec2::ONE, tint);
        for (dx, dy) in SIDES {
            let next = Point::new(cell.point.x + dx, cell.point.y + dy);
            if floor.cell(next) == Some(FloorCellKind::Opening) {
                let edge = Vec3::new(dx as f32, 0., dy as f32) * 0.452;
                let trim_size = if dx == 0 {
                    Vec2::new(1., 0.063)
                } else {
                    Vec2::new(0.063, 1.)
                };
                mesh.horizontal(
                    at + edge + Vec3::Y * 0.002,
                    trim_size,
                    color([0.74, 0.54, 0.26], 1.04),
                );
            }
        }
    }
}

pub(in crate::assembly_view) fn chair(
    hall: &HallView<'_>,
    mesh: &mut Batch,
    floor: &FloorPlan,
    slot: &PropSlot,
    at: Vec3,
) -> bool {
    let room = floor.cell(slot.point);
    if slot.role != PropRole::Chair
        || !matches!(
            room,
            Some(FloorCellKind::Room(RoomKind::Meeting | RoomKind::Reading))
        )
    {
        return false;
    }
    hall.chair(
        mesh,
        slot,
        at,
        room == Some(FloorCellKind::Room(RoomKind::Reading)),
    );
    true
}
