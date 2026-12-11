//! Turn a private apartment around inside its own rectangular structural bay.
//! Both arrangements share the existing public hallway and perimeter walls.
use super::*;
use crate::storeys::FloorCell;

pub(super) fn turn_corner(
    floor: &FloorPlan,
    unit: &DwellingPlan,
    room: &UpperRoom,
    site: &Site<'_>,
    reserved: &BTreeSet<Point>,
    used: &Occupied,
) -> Option<(FloorPlan, DwellingPlan, UpperRoom, Vec<CurtainBay>)> {
    if !floor.edges.is_empty() {
        return None;
    }
    let door = unit.entrance.point;
    let private = unit
        .cells
        .iter()
        .copied()
        .filter(|&p| p != door)
        .collect::<BTreeSet<_>>();
    let &first = private.first()?;
    let (lo, hi) = private.iter().fold((first, first), |(lo, hi), p| {
        (
            Point::new(lo.x.min(p.x), lo.y.min(p.y)),
            Point::new(hi.x.max(p.x), hi.y.max(p.y)),
        )
    });
    let contains = |p: Point| (lo.x..=hi.x).contains(&p.x) && (lo.y..=hi.y).contains(&p.y);
    if contains(door) {
        return None;
    }
    // The rectangle can include its own thin partitions, never a neighbor, a shaft
    // or common circulation. Only these internal squares and two thresholds change.
    for x in lo.x..=hi.x {
        for y in lo.y..=hi.y {
            let p = Point::new(x, y);
            if !private.contains(&p) && floor.cell(p) != Some(Cell::Wall) {
                return None;
            }
        }
    }
    let facing = (0..4u8).find(|&s| private.contains(&step(door, s)))?;
    let rotated = |p: Point| Point::new(lo.x + (hi.x - p.x), lo.y + (hi.y - p.y));
    let end = rotated(door);
    let next = if facing % 2 == 0 {
        Point::new(end.x, door.y)
    } else {
        Point::new(door.x, end.y)
    };
    if next == door
        || floor.cell(next) != Some(Cell::Wall)
        || floor.cell(step(next, facing + 2)) != Some(Cell::Room(RoomKind::Circulation))
        || !matches!(
            floor.cell(rotated(step(next, facing))),
            Some(Cell::Room(RoomKind::Kitchen | RoomKind::Living))
        )
    {
        return None;
    }
    let old_hall = step(door, facing + 2);
    let new_hall = step(next, facing + 2);
    let hall = floor.room_region(old_hall, |p| !floor.props.iter().any(|s| s.point == p));
    if !hall.contains(&new_hall) {
        return None;
    }
    let mut turned = floor.clone();
    for FloorCell { point, kind } in &mut turned.cells {
        if contains(*point) {
            *kind = floor.cell(rotated(*point))?;
        } else if *point == door {
            *kind = Cell::Wall
        } else if *point == next {
            *kind = Cell::Door
        }
    }
    for prop in &mut turned.props {
        if contains(prop.point) {
            prop.point = rotated(prop.point);
            prop.facing = (prop.facing + 2) % 4
        }
    }
    turned.props.sort_unstable_by_key(|p| p.point);
    let mut unit = unit.clone();
    unit.entrance.point = next;
    unit.cells = unit
        .cells
        .iter()
        .map(|&p| if p == door { next } else { rotated(p) })
        .collect();
    unit.cells.sort_unstable();
    let mut room = room.clone();
    room.entrance = unit.entrance;
    room.cells = room.cells.iter().copied().map(rotated).collect();
    room.cells.sort_unstable();
    let mut clear = reserved.clone();
    for prop in &floor.props {
        if contains(prop.point) {
            clear.remove(&prop.point);
        }
    }
    clear.extend(turned.props.iter().map(|s| s.point));
    let bays = select(&turned, &room, site, &clear, used);
    if bays.len() != 4 {
        return None;
    }
    let occupied = turned
        .props
        .iter()
        .map(|p| p.point)
        .collect::<BTreeSet<_>>();
    let mut reach = BTreeSet::from([next]);
    let mut queue = std::collections::VecDeque::from([next]);
    while let Some(p) = queue.pop_front() {
        for side in 0..4 {
            let q = step(p, side);
            if unit.cells.binary_search(&q).is_ok()
                && !occupied.contains(&q)
                && turned.cell(q).is_some_and(Cell::walkable)
                && reach.insert(q)
            {
                queue.push_back(q);
            }
        }
    }
    if bays.iter().any(|b| !reach.contains(&b.inside))
        || turned
            .props
            .iter()
            .filter(|p| contains(p.point))
            .any(|p| !(0..4).any(|s| reach.contains(&step(p.point, s))))
    {
        return None;
    }
    Some((turned, unit, room, bays))
}
