use super::*;
use crate::assembly_view::storeys::storey_elevation;

fn step(p: Point, side: usize) -> Point {
    let (x, y) = SIDES[side];
    Point::new(p.x + x, p.y + y)
}

fn room_cells(floor: &FloorPlan, start: Point, owns: impl Fn(Point) -> bool) -> HashSet<Point> {
    let mut cells = HashSet::new();
    let Some(kind @ FloorCellKind::Room(_)) = floor.cell(start) else {
        return cells;
    };
    let mut pending = vec![start];
    while let Some(p) = pending.pop() {
        if owns(p) && floor.cell(p) == Some(kind) && cells.insert(p) {
            pending.extend((0..4).map(|s| step(p, s)));
        }
    }
    cells
}

// From the public square directly opposite the latch, the jamb limits the view
// to the center line and the first neighboring cell on either side at three metres.
pub(in super::super) fn doorway_glimpse(
    plan: &BuildingPlan,
    floor: &FloorPlan,
    access: &ShopAccess,
    observer: Point,
    opened: &std::collections::BTreeSet<StoreyPosition>,
) -> Option<(usize, [Option<Point>; 5])> {
    if !access.is_gallery_hall_cell(observer, 1) {
        return None;
    }
    for (index, unit) in plan.dwellings.iter().enumerate() {
        if !opened.contains(&unit.entrance) {
            continue;
        }
        let gate = unit.entrance.point;
        let inside = access.gallery_latch_side(unit.entrance)?;
        let (dx, dy) = (inside.x - gate.x, inside.y - gate.y);
        if observer != Point::new(gate.x - dx, gate.y - dy) {
            continue;
        }
        let kind = floor.cell(inside)?;
        if !matches!(kind, FloorCellKind::Room(_)) {
            continue;
        }
        let in_first_room = |p| floor.cell(p) == Some(kind) && unit.cells.binary_search(&p).is_ok();
        let at = |depth, side| {
            Point::new(
                gate.x + dx * depth - dy * side,
                gate.y + dy * depth + dx * side,
            )
        };
        let mut cells = [None; 5];
        for depth in 1..=3 {
            let center = at(depth, 0);
            if !in_first_room(center) {
                break;
            }
            cells[(depth - 1) as usize] = Some(center);
            if depth == 3 {
                for side in [-1, 1] {
                    // The ray to the farther off-axis tile traverses the preceding
                    // lateral tile. A solid or second doorway there occludes it.
                    if in_first_room(at(depth - 1, side)) && in_first_room(at(depth, side)) {
                        cells[if side < 0 { 3 } else { 4 }] = Some(at(depth, side));
                    }
                }
            }
        }
        return Some((index, cells));
    }
    None
}

fn rug_footprint(cells: &HashSet<Point>, to_local: Vec3) -> Option<(Vec3, Vec2)> {
    if cells.is_empty() {
        return None;
    }
    let n = cells.len() as i64;
    let sx = cells.iter().map(|p| i64::from(p.x)).sum::<i64>();
    let sy = cells.iter().map(|p| i64::from(p.y)).sum::<i64>();
    for (width, depth) in [(3, 2), (2, 3), (2, 2), (2, 1), (1, 2)] {
        let anchor = cells
            .iter()
            .copied()
            .filter(|p| {
                (0..width)
                    .all(|x| (0..depth).all(|y| cells.contains(&Point::new(p.x + x, p.y + y))))
            })
            .min_by_key(|p| {
                let x = 2 * (i64::from(p.x) * n - sx) + i64::from(width - 1) * n;
                let y = 2 * (i64::from(p.y) * n - sy) + i64::from(depth - 1) * n;
                (x * x + y * y, *p)
            });
        if let Some(p) = anchor {
            let center = ground(p)
                + to_local
                + Vec3::new((width - 1) as f32 * 0.5, 0.022, (depth - 1) as f32 * 0.5);
            return Some((center, Vec2::new(width as f32 - 0.26, depth as f32 - 0.31)));
        }
    }
    None
}

fn fitted_rug(center: Vec3, space: Vec2, style: &Style, entrance: Vec3) -> ModelPlacement {
    let width = style.size[0];
    let depth = style.size[2];
    let straight = (space.x / width).min(space.y / depth);
    let turned = (space.y / width).min(space.x / depth);
    let mut rotation = if turned > straight {
        Quat::from_rotation_y(FRAC_PI_2)
    } else {
        Quat::IDENTITY
    };
    // The bound edge below the cranes is at +Z in the asset. Face it toward arrival.
    if (rotation * Vec3::Z).dot(entrance - center) < 0.0 {
        rotation *= Quat::from_rotation_y(std::f32::consts::PI);
    }
    ModelPlacement {
        role: Role::ParlorRug,
        origin: center,
        rotation,
        scale: straight.max(turned).min(1.0),
    }
}

fn print_wall(
    floor: &FloorPlan,
    house: &GalleryHouse,
    cells: &HashSet<Point>,
    anchor: Point,
    preferred: Point,
) -> Option<(Point, usize)> {
    cells
        .iter()
        .flat_map(|&inside| (0..4).map(move |side| (step(inside, (side + 2) % 4), side)))
        .filter(|&(wall, side)| {
            floor.cell(wall) == Some(FloorCellKind::Wall)
                && !house.windows.contains(&(wall, (side + 2) % 4))
                && [step(wall, (side + 1) % 4), step(wall, (side + 3) % 4)]
                    .iter()
                    .all(|&p| {
                        floor.cell(p) != Some(FloorCellKind::Door)
                            && !house.windows.contains(&(p, (side + 2) % 4))
                    })
        })
        .min_by_key(|&(wall, side)| {
            let (dx, dy) = SIDES[side];
            (
                dx * preferred.x + dy * preferred.y <= 0,
                (wall.x - anchor.x).abs() + (wall.y - anchor.y).abs(),
                wall,
                side,
            )
        })
}

pub(in super::super) fn interior(
    (mesh, models, surfaces): (
        &mut Batch,
        &mut Vec<ModelPlacement>,
        &mut surfaces::SurfaceBatches,
    ),
    view: &StoreyView,
    floor: &FloorPlan,
    house: &GalleryHouse,
    access: &ShopAccess,
    furnishings: crate::assembly_view::Furnishings,
) {
    let kit = furnishings.kit;
    let living_tiers = dressing::living::floor_tiers(furnishings.dressing);
    let kitchen_finishes = dressing::kitchen::finishes(view.building, floor.level);
    let to_local =
        Vec3::Y * (storey_elevation(BuildingKind::Shop, 1) + FLOOR) - ground(view.building.id);
    let eye = view.flat_room.map_or(view.view_sign, |(_, eye)| eye);
    let visible = view
        .building
        .dwellings
        .iter()
        .enumerate()
        .find(|(_, unit)| Some(unit.entrance.point) == view.gallery_unit);
    let glimpse = if visible.is_none() {
        doorway_glimpse(view.building, floor, access, view.room_focus, view.opened)
    } else {
        None
    };
    let active = |p: Point| {
        visible.is_some_and(|(_, unit)| unit.cells.binary_search(&p).is_ok())
            || glimpse
                .as_ref()
                .is_some_and(|(_, cells)| cells.contains(&Some(p)))
    };
    let fitted_rooms: std::collections::BTreeMap<_, _> = view
        .storeys
        .upper_home
        .get(&view.level)
        .into_iter()
        .flatten()
        .filter(|r| r.frontage.is_some())
        .flat_map(|r| {
            r.cells
                .iter()
                .copied()
                .filter(|&p| active(p))
                .map(move |p| (p, r))
        })
        .collect();
    let hall = |p: Point| access.is_gallery_hall_cell(p, 1);
    let common = access.gallery_hall_door.map(|s| s.point);
    let f = house.finish;
    let unit_index = visible
        .map(|(i, _)| i)
        .or_else(|| glimpse.as_ref().map(|(i, _)| *i));
    let scheme = unit_index.map_or(f.paint, |i| f.doors[i]);
    let finishes = compact::Finishes::gallery(kit, scheme);
    let index = unit_index.unwrap_or(0);
    let focus = if active(view.room_focus)
        && matches!(floor.cell(view.room_focus), Some(FloorCellKind::Room(_)))
    {
        view.room_focus
    } else {
        (0..4)
            .map(|s| step(view.room_focus, s))
            .find(|&q| active(q) && matches!(floor.cell(q), Some(FloorCellKind::Room(_))))
            .unwrap_or(view.room_focus)
    };
    let focused = room_cells(floor, focus, active);
    let mut print = None;
    let mut entry_room = HashSet::new();
    if let Some((_, unit)) = visible {
        let preferred = Point::new(
            (unit.entrance.point.x - view.building.door.x).signum(),
            (view.building.door.y - unit.entrance.point.y).signum(),
        );
        let mut decorated = HashSet::new();
        for slot in floor
            .props
            .iter()
            .filter(|p| active(p.point) && matches!(p.role, PropRole::Cot | PropRole::Table))
        {
            if fitted_rooms.contains_key(&slot.point)
                || decorated.contains(&slot.point)
                || !matches!(
                    floor.cell(slot.point),
                    Some(FloorCellKind::Room(RoomKind::Rest | RoomKind::Living))
                )
            {
                continue;
            }
            let cells = room_cells(floor, slot.point, active);
            let entry_living_room = access.gallery_hall_door.is_none()
                && floor.cell(slot.point) == Some(FloorCellKind::Room(RoomKind::Living))
                && access
                    .gallery_latch_side(unit.entrance)
                    .is_some_and(|p| cells.contains(&p));
            if entry_living_room {
                entry_room.extend(cells.iter().copied());
            }
            if let Some((center, space)) = rug_footprint(&cells, to_local) {
                let style = kit.style(Role::ParlorRug);
                if entry_living_room && style.model.is_some() {
                    let entrance = ground(unit.entrance.point) + to_local;
                    models.push(fitted_rug(center, space, style, entrance));
                } else {
                    furnishings::rug(mesh, center, space, scheme);
                }
            }
            if slot.role == PropRole::Cot && (print.is_none() || cells.contains(&focus)) {
                print = print_wall(floor, house, &cells, slot.point, preferred);
            }
            decorated.extend(cells);
        }
    }
    let roof = color([0.39, 0.42, 0.41], 1.);
    for &(p, side) in &house.hall_windows {
        let (dx, dy) = SIDES[side];
        house.hall_sash(
            mesh,
            ground(p) + to_local,
            side,
            dx * eye.x + dy * eye.y < 0,
        );
    }
    let cover = |mesh: &mut Batch, p| {
        let at = ground(p) + to_local;
        // Thin dark section-cut cover concealing the unopened neighbor unit to its perimeter.
        mesh.horizontal(at, Vec2::ONE, roof);
        mesh.box_at(
            at + Vec3::Y * 0.36,
            Vec3::new(1., 0.045, 1.),
            color([0.19, 0.20, 0.22], 1.),
        );
    };
    for c in &floor.cells {
        let p = c.point;
        let at = ground(p) + to_local;
        if access.is_exterior_stair_cell(p, 1) || c.kind == FloorCellKind::Opening {
            continue;
        }
        let private_gate = access.dwelling_doors().position(|d| d.point == p);
        if common == Some(p) || private_gate.is_some() {
            let inside = private_gate
                .and_then(|i| access.gallery_latch_side(view.building.dwellings[i].entrance));
            let side = SIDES.iter().enumerate().find_map(|(side, _)| {
                let q = step(p, side);
                if inside.is_some_and(|i| step(i, side) == p)
                    || (common == Some(p) && access.is_exterior_stair_cell(q, 1))
                {
                    Some(side)
                } else {
                    None
                }
            });
            if let Some(side) = side {
                mesh.horizontal(at, Vec2::ONE, f.stone);
                house.portal(
                    mesh,
                    at,
                    side,
                    private_gate,
                    view.opened.contains(&StoreyPosition { point: p, level: 1 }),
                );
            }
            continue;
        }
        if c.kind == FloorCellKind::Wall {
            let exposed: Vec<_> = (0..4)
                .filter(|&s| {
                    let q = step(p, s);
                    (active(q) || hall(q))
                        && !matches!(
                            floor.cell(q),
                            Some(FloorCellKind::Wall | FloorCellKind::Door)
                        )
                })
                .collect();
            if exposed.is_empty() {
                cover(mesh, p);
                continue;
            }
            mesh.horizontal(at, Vec2::ONE, f.stone);
            let poche = color([0.17, 0.18, 0.20], 1.);
            mesh.box_at(at + Vec3::Y * 0.15, Vec3::new(0.11, 0.30, 0.11), f.stone);
            mesh.box_at(at + Vec3::Y * 0.32, Vec3::new(0.124, 0.04, 0.124), poche);
            for (sdx, sdy) in SIDES {
                if matches!(
                    floor.cell(Point::new(p.x + sdx, p.y + sdy)),
                    Some(FloorCellKind::Wall | FloorCellKind::Door)
                ) {
                    let axis = Vec3::new(sdx as f32, 0., sdy as f32);
                    let arm_sz = Vec3::new(0.11, 0.30, 0.11) + axis.abs() * 0.39;
                    mesh.box_at(at + axis * 0.25 + Vec3::Y * 0.15, arm_sz, f.stone);
                    mesh.box_at(
                        at + axis * 0.25 + Vec3::Y * 0.32,
                        Vec3::new(arm_sz.x + 0.014, 0.04, arm_sz.z + 0.014),
                        poche,
                    );
                }
            }
            for side in exposed {
                let (dx, dy) = SIDES[side];
                let inward = step(p, side);
                if fitted_rooms.contains_key(&inward) {
                    continue;
                }
                // Show the tall face behind a room and a low section in front of it.
                let tall = dx * eye.x + dy * eye.y > 0
                    && (if visible.is_some() {
                        focused.contains(&inward)
                    } else {
                        hall(inward)
                    });
                let length = if tall { 2.08 } else { 0.43 };
                let mut b = Face {
                    mesh,
                    at: at + ground(Point::new(dx, dy)) * 0.48,
                    turn: Quat::from_rotation_y(-FRAC_PI_2 * side as f32),
                };
                let paint = if hall(inward) {
                    color([0.86, 0.82, 0.66], 1.07)
                } else {
                    color([0.89, 0.86, 0.77], 1.08)
                };
                b.block([0., length / 2., 0.], [1.005, length, 0.09], paint);
                let trim = if hall(inward) { f.paint } else { scheme };
                b.block([0., 0.12, -0.065], [1., 0.24, 0.075], trim);
                if !tall {
                    continue;
                }
                b.block([0., length, -0.015], [1., 0.066, 0.16], f.stone);
                let pane = house.windows.contains(&(p, (side + 2) % 4));
                if pane {
                    b.block([0., 1.34, -0.066], [0.89, 1.20, 0.065], f.metal);
                    b.block([0., 1.34, -0.105], [0.75, 1.06, 0.025], f.glass);
                    b.block([0., 1.34, -0.125], [0.79, 0.042, 0.038], f.stone);
                    b.block([0., 0.74, -0.11], [0.96, 0.085, 0.22], f.stone);
                    for x in [-0.38, 0.38] {
                        b.block([x, 1.36, -0.14], [0.13, 1.14, 0.035], trim);
                    }
                } else if hall(inward) {
                    b.block([0., 0.70, -0.056], [1., 0.90, 0.042], f.paint);
                    b.block([0., 1.16, -0.083], [1., 0.065, 0.075], f.stone);
                    if (p.x + p.y).rem_euclid(4) == 1 {
                        b.block([0., 1.73, -0.11], [0.27, 0.33, 0.14], f.metal);
                        b.block(
                            [0., 1.73, -0.205],
                            [0.19, 0.21, 0.075],
                            color([1., 0.88, 0.57], 1.35),
                        );
                    }
                } else if print == Some((p, side)) {
                    let placement = ModelPlacement {
                        role: Role::WallPrint,
                        origin: at + ground(Point::new(dx, dy)) * 0.565 + Vec3::Y * 1.04,
                        rotation: Quat::from_rotation_y((dx as f32).atan2(dy as f32)),
                        scale: if index == 2 { 1.0 } else { 0.74 },
                    };
                    if index == 2 && kit.style(Role::WallPrint).model.is_some() {
                        models.push(placement);
                    } else {
                        fixture(b.mesh, placement, kit.style(Role::WallPrint));
                    }
                }
            }
            continue;
        }
        if let Some(room) = fitted_rooms.get(&p) {
            room_floors::upper_room_cell(
                surfaces,
                view.building,
                floor,
                room,
                p,
                (
                    view.building.id,
                    storey_elevation(BuildingKind::Shop, view.level) + FLOOR,
                ),
                living_tiers.get(&p).copied(),
            );
            continue;
        }
        if !active(p) && !hall(p) {
            cover(mesh, p);
            continue;
        }
        if hall(p) {
            mesh.horizontal(at, Vec2::ONE, f.stone);
            let shade = if (p.x + p.y).rem_euclid(2) == 0 {
                [0.45, 0.55, 0.50]
            } else {
                [0.61, 0.67, 0.60]
            };
            for x in [-0.25, 0.25] {
                for z in [-0.25, 0.25] {
                    mesh.horizontal(
                        at + Vec3::new(x, 0.005, z),
                        Vec2::splat(0.486),
                        color(shade, 1.),
                    );
                }
            }
        } else if let FloorCellKind::Room(room) = c.kind {
            if let Some(&tier) = living_tiers.get(&p) {
                dressing::living::floor(surfaces, at + Vec3::Y * 0.012, tier);
            } else if let Some(&finish) = kitchen_finishes.get(&p) {
                dressing::kitchen::floor(
                    surfaces,
                    at + Vec3::Y * room_floors::FINISH_HEIGHT,
                    finish,
                );
            } else {
                furnishings::floor(mesh, at, p, room, index);
            }
        } else if c.kind == FloorCellKind::Door {
            mesh.horizontal(at, Vec2::ONE, f.stone);
            Entry {
                base: at,
                facing: partition_door_face(floor, p),
                exterior: false,
                wall: kit.style(Role::Wall),
                door: kit.style(Role::Door),
                open: view.opened.contains(&StoreyPosition { point: p, level: 1 }),
            }
            .draw(mesh, 0.54, Lod::Near);
        }
    }
    for s in floor.props.iter().filter(|s| active(s.point)) {
        let at = ground(s.point) + to_local;
        let room = floor.cell(s.point);
        let bedding = room == Some(FloorCellKind::Room(RoomKind::Rest))
            && s.role == PropRole::Cot
            && kit.style(Role::Cot).model.is_none();
        let entry_chair = s.role == PropRole::Chair && entry_room.contains(&s.point);
        let single = entry_chair
            && [1, 3].into_iter().all(|turn| {
                let adjacent = step(s.point, (usize::from(s.facing) + turn) % 4);
                !floor.props.iter().any(|p| {
                    p.point == adjacent
                        && p.role == s.role
                        && p.facing == s.facing
                        && floor.cell(adjacent) == room
                })
            });
        let reading_chair = single && kit.style(Role::Chair).model.is_none();
        if !bedding && !reading_chair {
            compact::place_fixture(mesh, models, floor, s, at, &finishes, furnishings);
        }
        if fitted_rooms.contains_key(&s.point) {
            continue;
        }
        let mut b = Face {
            mesh,
            at,
            turn: Quat::from_rotation_y(-FRAC_PI_2 * f32::from(s.facing)),
        };
        match (room, s.role) {
            (Some(FloorCellKind::Room(RoomKind::Living)), PropRole::Table) => {
                let aisle = step(s.point, usize::from(s.facing));
                let work_side = floor.cell(aisle) == room
                    && !floor.props.iter().any(|p| p.point == aisle)
                    && floor.edge_between(s.point, aisle).is_none();
                furnishings::tabletop(
                    &mut b,
                    kit.style(Role::Table),
                    work_side,
                    visual_sample(view.seed ^ 0x0074_6162_6c65, s.point),
                    scheme,
                );
            }
            (Some(FloorCellKind::Room(RoomKind::Living)), PropRole::Chair) => {
                if reading_chair {
                    furnishings::reading_chair(&mut b, scheme);
                } else if !single {
                    b.block([0., 0.608, 0.19], [0.31, 0.29, 0.12], f.stone);
                }
            }
            (Some(FloorCellKind::Room(RoomKind::Rest)), PropRole::Cot) if bedding => {
                let clear = |side| {
                    let q = step(s.point, side);
                    floor.cell(q) == room
                        && active(q)
                        && !floor.props.iter().any(|other| other.point == q)
                };
                let side = usize::from(s.facing);
                furnishings::bed(&mut b, clear(side), clear((side + 2) % 4), scheme);
            }
            (Some(FloorCellKind::Room(RoomKind::Kitchen | RoomKind::Bath)), PropRole::Counter) => {
                let back = (usize::from(s.facing) + 2) % 4;
                let kitchen = room == Some(FloorCellKind::Room(RoomKind::Kitchen));
                if kitchen {
                    furnishings::cookware(&mut b);
                }
                if let Some(wall) = (0..4).map(|i| (back + i) % 4).find(|&side| {
                    floor.cell(step(s.point, side)) == Some(FloorCellKind::Wall)
                        && !house.windows.contains(&(step(s.point, side), side))
                }) {
                    let (dx, dy) = SIDES[wall];
                    // Face storage into the room; retain it only where the cutaway retains the backing wall.
                    if dx * eye.x + dy * eye.y >= 0 || !focused.contains(&s.point) {
                        continue;
                    }
                    b.turn = Quat::from_rotation_y((dx as f32).atan2(dy as f32));
                    furnishings::wall_storage(&mut b, kitchen, scheme);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use worldgen::regional::{RegionalWorld, THREE_FLAT_SHOP_REGION_GENERATOR_VERSION};

    #[test]
    fn hall_and_private_sections_mask_furnished_neighbors() {
        let world =
            RegionalWorld::with_version(42, THREE_FLAT_SHOP_REGION_GENERATOR_VERSION).unwrap();
        let p = Point::new(80105, -99107);
        let plan = world
            .buildings_in_chunk(p.chunk())
            .into_iter()
            .find(|b| b.door == p)
            .unwrap();
        let stack = plan.resolved_storeys.as_deref().unwrap();
        let floor = stack.floor(1).unwrap();
        let access = world.shop_access_at(p).unwrap();
        let house = GalleryHouse::new(&plan, 42).unwrap();
        assert!(house.hall_windows.len() >= 2);
        let kit = Kit::builtin("survey").unwrap();
        let opened = BTreeSet::new();
        let active = &plan.dwellings[2];
        let gate = active.entrance;
        let inside = access.gallery_latch_side(gate).unwrap();
        let observer = Point::new(2 * gate.point.x - inside.x, 2 * gate.point.y - inside.y);
        let other = plan.dwellings[1].entrance;
        assert!(doorway_glimpse(&plan, floor, &access, observer, &opened).is_none());
        assert!(
            doorway_glimpse(&plan, floor, &access, observer, &BTreeSet::from([other])).is_none()
        );
        let (owner, seen) = doorway_glimpse(
            &plan,
            floor,
            &access,
            observer,
            &BTreeSet::from([other, gate]),
        )
        .unwrap();
        assert_eq!(owner, 2);
        assert!(seen.contains(&Some(inside)));
        assert!(seen.iter().flatten().any(|p| *p != inside));
        assert!(
            seen.iter()
                .flatten()
                .all(|p| active.cells.contains(p) && floor.cell(*p) == floor.cell(inside))
        );
        for p in floor
            .cells
            .iter()
            .map(|c| c.point)
            .filter(|&p| access.is_gallery_hall_cell(p, 1) && p != observer)
        {
            assert!(doorway_glimpse(&plan, floor, &access, p, &BTreeSet::from([gate])).is_none());
        }
        let y = storey_elevation(BuildingKind::Shop, 1) + FLOOR;
        for selected in [None, Some(active.entrance.point)] {
            let view = StoreyView {
                building: &plan,
                storeys: stack,
                level: 1,
                studio: None,
                hotel: None,
                render_origin: p,
                seed: 42,
                opened: &opened,
                industry: None,
                fringe: None,
                attached: None,
                fringe_doors: [false; 2],
                shop_access: Some(&access),
                shop_doors: [false; 2],
                flat_room: Some((RoomKind::Circulation, Point::new(1, 1))),
                view_sign: Point::new(1, 1),
                gallery_unit: selected,
                room_focus: selected.unwrap_or(access.gallery_hall_door.unwrap().point),
                clinical_view: None,
                estate: None,
                tract: None,
                industry_doors: [false; 2],
                pad_y: 0.0,
            };
            let mut batch = Batch::default();
            interior(
                (&mut batch, &mut Vec::new(), &mut Default::default()),
                &view,
                floor,
                &house,
                &access,
                crate::assembly_view::Furnishings {
                    clinical: None,
                    dressing: None,
                    workshop: false,
                    venue: None,
                    kit: &kit,
                    live: false,
                    school: None,
                },
            );
            for unit in &plan.dwellings {
                let furniture: Vec<_> = floor
                    .props
                    .iter()
                    .filter(|s| unit.cells.binary_search(&s.point).is_ok())
                    .collect();
                assert!(!furniture.is_empty());
                let has_furnishing_height = furniture.iter().any(|s| {
                    let anchor = ground(s.point) - ground(p);
                    batch.positions.iter().any(|v| {
                        (anchor.x - v[0]).abs() < 0.33
                            && (anchor.z - v[2]).abs() < 0.33
                            && v[1] > y + 0.45
                    })
                });
                assert_eq!(has_furnishing_height, selected == Some(unit.entrance.point));
            }
        }
    }
}
