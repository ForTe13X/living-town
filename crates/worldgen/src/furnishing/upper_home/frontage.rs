//! Fit upstairs openings to the actual room, its shell and neighboring owners.
mod apartment;
#[cfg(test)]
mod tests;
use super::{CARDINAL, UpperProgram, UpperRoom, UpperWall, WallRelation, step};
use crate::{
    BuildingPlan, Point, PropRole, RoomKind,
    storeys::{
        DwellingPlan, FloorCellKind as Cell, FloorEdgeKind as Edge, FloorPlan, StoreyPosition,
    },
    windows::{CurtainBay, exterior_face},
};
use std::collections::BTreeSet;

type Occupied = BTreeSet<StoreyPosition>;

struct Site<'a> {
    occupied: &'a Occupied,
    street: (i32, i32),
    door: Point,
}
impl Site<'_> {
    fn local(&self, p: Point) -> (i32, i32) {
        let (x, y) = (p.x - self.door.x, p.y - self.door.y);
        let (dx, dy) = self.street;
        (x * dx + y * dy, y * dx - x * dy)
    }
    fn face_order(&self, normal: (i32, i32)) -> u8 {
        let (x, y) = self.street;
        if normal == self.street {
            0
        } else if normal == (-x, -y) {
            1
        } else if normal == (-y, x) {
            2
        } else {
            3
        }
    }
}

fn open_face(f: &FloorPlan, p: Point, side: usize, site: &Site<'_>) -> Option<CurtainBay> {
    let bay = exterior_face(f, p, CARDINAL[side])?;
    let outside = if f.cell(bay.wall.point) == Some(Cell::Wall) {
        step(bay.wall.point, side as u8)
    } else {
        bay.wall.point
    };
    (!site.occupied.contains(&StoreyPosition {
        point: outside,
        level: f.level,
    }) && !site.occupied.contains(&bay.wall))
    .then_some(bay)
}

fn available(
    r: &UpperRoom,
    f: &FloorPlan,
    site: &Site<'_>,
    reserved: &BTreeSet<Point>,
) -> [Vec<CurtainBay>; 4] {
    let mut sides: [Vec<_>; 4] = Default::default();
    for &p in &r.cells {
        if reserved.contains(&p) || r.shelves.iter().any(|s| s.anchor == p || s.approach == p) {
            continue;
        }
        for (side, slots) in sides.iter_mut().enumerate() {
            if r.program == UpperProgram::StairLanding && site.face_order(CARDINAL[side]) >= 2 {
                continue;
            }
            if let Some(bay) = open_face(f, p, side, site) {
                slots.push(bay)
            }
        }
    }
    sides
}

fn fits_together(a: CurtainBay, b: CurtainBay) -> bool {
    a.inside != b.inside && a.wall != b.wall
}

fn pairs(side: &[CurtainBay]) -> Vec<[CurtainBay; 2]> {
    side.iter()
        .enumerate()
        .flat_map(|(i, &a)| {
            side[i + 1..].iter().filter_map(move |&b| {
                let (d, e) = a.outward;
                (a.inside.x.abs_diff(b.inside.x) == e.unsigned_abs()
                    && a.inside.y.abs_diff(b.inside.y) == d.unsigned_abs())
                .then_some([a, b])
            })
        })
        .collect()
}

fn select(
    f: &FloorPlan,
    room: &UpperRoom,
    site: &Site<'_>,
    reserved: &BTreeSet<Point>,
    used: &Occupied,
) -> Vec<CurtainBay> {
    let mut sides = available(room, f, site, reserved);
    for side in &mut sides {
        side.sort_unstable_by_key(|b| site.local(b.inside));
        side.retain(|b| !used.contains(&b.wall));
    }
    if room.program == UpperProgram::StairLanding {
        return sides
            .into_iter()
            .flatten()
            .min_by_key(|b| {
                let existing = f
                    .edge_between(b.inside, b.wall.point)
                    .is_some_and(|e| e.kind == Edge::Window);
                (
                    site.face_order(b.outward),
                    !existing,
                    site.local(b.inside).1.unsigned_abs(),
                    site.local(b.inside),
                )
            })
            .into_iter()
            .collect();
    }
    let groups = sides.each_ref().map(|s| pairs(s));
    let rank = |a: CurtainBay, b: CurtainBay| {
        let d = |x: Point, y: Point| x.x.abs_diff(y.x) + x.y.abs_diff(y.y);
        (
            d(a.inside, b.inside),
            std::cmp::Reverse(d(a.inside, room.entrance.point) + d(b.inside, room.entrance.point)),
            std::cmp::Reverse((
                site.face_order(a.outward),
                site.local(a.inside),
                site.local(b.inside),
            )),
        )
    };
    let mut best = None;
    for side in 0..4 {
        for &a in &groups[side] {
            for &b in &groups[(side + 1) % 4] {
                if a.iter().all(|&x| b.iter().all(|&y| fits_together(x, y))) {
                    let score = rank(a[0], b[0]);
                    if best.as_ref().is_none_or(|(old, _)| score > *old) {
                        best = Some((score, [a[0], a[1], b[0], b[1]]))
                    }
                }
            }
        }
    }
    if let Some((_, bays)) = best {
        return bays.into();
    }
    if let Some(pair) = groups
        .into_iter()
        .flatten()
        .max_by_key(|p| rank(p[0], p[1]))
    {
        return pair.into();
    }
    sides
        .into_iter()
        .flatten()
        .min_by_key(|b| {
            (
                site.face_order(b.outward),
                site.local(b.inside).1.unsigned_abs(),
                site.local(b.inside),
            )
        })
        .into_iter()
        .collect()
}

// A kitchen with two exposed walls can share its envelope with a corner sitting area.
// The service strip, counter, storage and their operating squares stay together. Loose
// dining furniture is replaced by the sitting fitter; the former parlor becomes a study.
fn corner_room(f: &FloorPlan, unit: &DwellingPlan, site: &Site<'_>) -> Option<BTreeSet<Point>> {
    let mut visited = BTreeSet::<Point>::new();
    for &start in &unit.cells {
        if f.cell(start) != Some(Cell::Room(RoomKind::Kitchen)) || visited.contains(&start) {
            continue;
        }
        let kitchen = f.room_region(start, |_| true);
        visited.extend(&kitchen);
        if kitchen.len() < 28 || !kitchen.iter().all(|p| unit.cells.binary_search(p).is_ok()) {
            continue;
        }
        let work: Vec<_> = f
            .props
            .iter()
            .filter(|s| {
                kitchen.contains(&s.point) && !matches!(s.role, PropRole::Chair | PropRole::Table)
            })
            .collect();
        if !work.iter().any(|s| s.role == PropRole::Counter) {
            continue;
        }
        for &corner in &kitchen {
            for (xdir, ydir) in [(1i32, 1i32), (-1, 1), (1, -1), (-1, -1)] {
                let xside = if xdir == 1 { 3 } else { 1 };
                let yside = if ydir == 1 { 0 } else { 2 };
                if open_face(f, corner, xside, site).is_none()
                    || open_face(f, corner, yside, site).is_none()
                {
                    continue;
                }
                for (width, depth) in [(5, 5), (5, 4), (4, 5), (4, 4)] {
                    let area = (0..width)
                        .flat_map(|x| {
                            (0..depth)
                                .map(move |y| Point::new(corner.x + xdir * x, corner.y + ydir * y))
                        })
                        .collect::<BTreeSet<_>>();
                    if !area.is_subset(&kitchen)
                        || kitchen.len() - area.len() < 10
                        || work.iter().any(|s| {
                            area.contains(&s.point) || area.contains(&step(s.point, s.facing))
                        })
                    {
                        continue;
                    }
                    let remaining = f.room_region(work[0].point, |p| !area.contains(&p));
                    if remaining.len() != kitchen.len() - area.len() {
                        continue;
                    }
                    return Some(area);
                }
            }
        }
    }
    None
}

fn boundaries(
    r: &UpperRoom,
    f: &FloorPlan,
    units: &[DwellingPlan],
    site: &Site<'_>,
) -> Vec<UpperWall> {
    let mut walls = Vec::new();
    for &p in &r.cells {
        for (side, &outward) in CARDINAL.iter().enumerate() {
            let wall = step(p, side as u8);
            if r.cells.binary_search(&wall).is_ok() {
                continue;
            }
            let cell_wall = f.cell(wall) == Some(Cell::Wall);
            if !cell_wall
                && !f
                    .edge_between(p, wall)
                    .is_some_and(|edge| matches!(edge.kind, Edge::Wall | Edge::Window))
            {
                continue;
            }
            let far = if cell_wall {
                step(wall, side as u8)
            } else {
                wall
            };
            let there = StoreyPosition {
                point: far,
                level: f.level,
            };
            let relation = if site.occupied.contains(&there)
                || site.occupied.contains(&StoreyPosition {
                    point: wall,
                    level: f.level,
                }) {
                WallRelation::NeighboringProperty
            } else if f.cell(far).is_none() {
                match site.face_order(outward) {
                    0 => WallRelation::StreetFacing,
                    1 => WallRelation::RearYard,
                    _ => WallRelation::SideYard,
                }
            } else if let Some(unit) = units
                .iter()
                .find(|u| u.entrance.level == f.level && u.cells.binary_search(&far).is_ok())
            {
                if unit.entrance == r.entrance {
                    WallRelation::OwnInterior
                } else {
                    WallRelation::OtherDwelling
                }
            } else {
                match f.cell(far) {
                    Some(Cell::Opening) => WallRelation::Shaft,
                    Some(Cell::Room(RoomKind::Circulation)) => WallRelation::SharedCirculation,
                    Some(Cell::Room(_)) if r.program == UpperProgram::StairLanding => {
                        WallRelation::OwnInterior
                    }
                    _ => WallRelation::InteriorPartition,
                }
            };
            walls.push(UpperWall {
                inside: p,
                outward,
                relation,
            });
        }
    }
    walls
}
pub(crate) fn describe_walls(
    mut room: UpperRoom,
    floor: &FloorPlan,
    units: &[DwellingPlan],
    street: (i32, i32),
) -> UpperRoom {
    let site = Site {
        occupied: &Occupied::new(),
        street,
        door: room.building,
    };
    room.walls = boundaries(&room, floor, units, &site);
    room
}

fn reserve(f: &FloorPlan) -> BTreeSet<Point> {
    let mut reserved = BTreeSet::new();
    for slot in &f.props {
        reserved.insert(slot.point);
    }
    reserved
}

pub(crate) fn fit(b: &mut BuildingPlan, occupied: &Occupied, street: (i32, i32)) {
    let site = &Site {
        occupied,
        street,
        door: b.door,
    };
    let Some(levels) = b.resolved_storeys.as_deref_mut() else {
        return;
    };
    let stacked = b.storefront.is_some() && b.dwellings.iter().any(|u| u.entrance.level > 1);
    for f in &mut levels.floors {
        let Some(rooms) = levels.upper_home.get_mut(&f.level) else {
            continue;
        };
        let mut used = Occupied::new();
        for r in rooms {
            let mut reserved = reserve(f);
            for s in &levels.stairs {
                if s.lower.level == f.level || s.upper.level == f.level {
                    reserved.extend(s.treads);
                    reserved.extend([s.lower.point, s.upper.point]);
                }
            }
            let mut bays = select(f, r, site, &reserved, &used);
            if stacked
                && f.level == 1
                && r.program == UpperProgram::ShopSitting
                && bays.is_empty()
                && let Some(unit) = b.dwellings.iter_mut().find(|u| u.entrance == r.entrance)
                && let Some((turned, dwelling, room, windows)) =
                    apartment::turn_corner(f, unit, r, site, &reserved, &used)
            {
                *f = turned;
                *unit = dwelling;
                *r = room;
                bays = windows;
            }
            if r.program == UpperProgram::ShopSitting
                && bays.len() < 4
                && let Some(unit) = b.dwellings.iter().find(|d| d.entrance == r.entrance)
                && let Some(area) = corner_room(f, unit, site)
            {
                let mut corner = r.clone();
                corner.cells = area.iter().copied().collect();
                let mut clear = reserved.clone();
                for slot in &f.props {
                    if area.contains(&slot.point)
                        && matches!(slot.role, PropRole::Chair | PropRole::Table)
                    {
                        clear.remove(&slot.point);
                    }
                }
                let corner_bays = select(f, &corner, site, &clear, &used);
                if corner_bays.len() == 4 {
                    for c in &mut f.cells {
                        if area.contains(&c.point) {
                            c.kind = Cell::Room(RoomKind::Living)
                        } else if r.cells.binary_search(&c.point).is_ok() {
                            c.kind = Cell::Room(RoomKind::Reading)
                        }
                    }
                    f.props.retain(|s| {
                        !area.contains(&s.point)
                            || !matches!(s.role, PropRole::Chair | PropRole::Table)
                    });
                    r.cells = corner.cells;
                    bays = corner_bays;
                }
            }
            for e in &mut f.edges {
                if !matches!(e.kind, Edge::Wall | Edge::Window) {
                    continue;
                }
                let inside = if r.cells.binary_search(&e.a).is_ok() {
                    e.a
                } else if r.cells.binary_search(&e.b).is_ok() {
                    e.b
                } else {
                    continue;
                };
                let outside = if inside == e.a { e.b } else { e.a };
                if f.cells.binary_search_by_key(&outside, |c| c.point).is_ok() {
                    continue;
                }
                e.kind = if bays
                    .iter()
                    .any(|bay| bay.inside == inside && bay.wall.point == outside)
                {
                    Edge::Window
                } else {
                    Edge::Wall
                };
            }
            used.extend(bays.iter().map(|b| b.wall));
            r.walls = boundaries(r, f, &b.dwellings, site);
            r.frontage = Some(bays);
        }
    }
}
