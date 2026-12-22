//! Only a rectangular upper nursing bay with a single existing public hall entrance
//! can give up floorspace. Patient beds, stair aisles and the exterior shell remain
//! the existing building's. The extra depth in a larger bay becomes a public lobby.
use super::ClinicalAlcove;
use crate::{
    Point, PropRole, PropSlot, RoomKind, sample,
    storeys::{FloorCellKind, FloorPlan},
};
use std::collections::BTreeSet;

const CHOICE: u64 = 0x2b48_c16b_f063_ab5c;
const DIR: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
type Axis = (i32, i32);

fn offset(p: Point, d: Axis, n: i32) -> Point {
    Point::new(p.x + d.0 * n, p.y + d.1 * n)
}
fn dot(p: Point, origin: Point, d: Axis) -> i32 {
    (p.x - origin.x) * d.0 + (p.y - origin.y) * d.1
}
fn neighbors(p: Point) -> [Point; 4] {
    DIR.map(|d| offset(p, d, 1))
}

#[derive(Clone, Copy)]
struct Frame {
    corner: Point,
    across: Axis,
    toward_hall: Axis,
}
impl Frame {
    fn at(self, u: i32, v: i32) -> Point {
        offset(offset(self.corner, self.across, u), self.toward_hall, v)
    }
    fn slot(self, u: i32, v: i32, du: i32, dv: i32, role: PropRole) -> PropSlot {
        let point = self.at(u, v);
        let face = self.at(u + du, v + dv);
        let facing = DIR
            .iter()
            .position(|&d| offset(point, d, 1) == face)
            .unwrap_or(0) as u8;
        PropSlot {
            point,
            role,
            facing,
        }
    }
}

struct Bay {
    points: BTreeSet<Point>,
    door: Point,
    frame: Frame,
}
impl Bay {
    fn survey(f: &FloorPlan, points: BTreeSet<Point>, reflect: bool) -> Option<Self> {
        use FloorCellKind::{Door, Room};
        let doors: BTreeSet<_> = points
            .iter()
            .flat_map(|&p| neighbors(p))
            .filter(|&p| f.cell(p) == Some(Door))
            .collect();
        if doors.len() != 1 {
            return None;
        }
        let door = *doors.first()?;
        let normal = DIR
            .into_iter()
            .find(|&d| points.contains(&offset(door, d, 1)))?;
        if f.cell(offset(door, normal, -1)) != Some(Room(RoomKind::Circulation)) {
            return None;
        }
        let near = offset(door, normal, 1);
        let along = if reflect {
            (normal.1, -normal.0)
        } else {
            (-normal.1, normal.0)
        };
        let left = points.iter().map(|&p| dot(p, near, along)).min()?;
        let right = points.iter().map(|&p| dot(p, near, along)).max()?;
        let deep = points.iter().map(|&p| dot(p, near, normal)).max()?;
        let width = right - left + 1;
        if points.len() != (width * (deep + 1)) as usize || width < 9 || deep < 5 {
            return None;
        }
        let corner = offset(offset(near, along, left + (width - 9) / 2), normal, deep);
        let frame = Frame {
            corner,
            across: along,
            toward_hall: (-normal.0, -normal.1),
        };
        Some(Self {
            points,
            door,
            frame,
        })
    }

    fn place(self, f: &mut FloorPlan, desk: bool) -> ClinicalAlcove {
        use FloorCellKind::{Door, Room, Wall};
        let frame = self.frame;
        let public_door = frame.at(2, 4);
        let store_door = frame.at(4, 2);
        let mut work_cells = Vec::new();
        let mut store_cells = Vec::new();
        for cell in &mut f.cells {
            if cell.point == self.door {
                cell.kind = Room(RoomKind::Circulation);
            } else if self.points.contains(&cell.point) {
                let x = dot(cell.point, frame.corner, frame.across);
                let y = dot(cell.point, frame.corner, frame.toward_hall);
                cell.kind = match (x, y) {
                    (0..=3, 0..=3) => {
                        work_cells.push(cell.point);
                        Room(RoomKind::Nursing)
                    }
                    (5..=8, 0..=3) => {
                        store_cells.push(cell.point);
                        Room(RoomKind::Storage)
                    }
                    _ if cell.point == public_door || cell.point == store_door => Door,
                    (-1..=9, 0..=4) => Wall,
                    _ => Room(RoomKind::Circulation),
                };
            }
        }
        f.props.retain(|p| !self.points.contains(&p.point));
        use PropRole::*;
        let counters = [
            frame.slot(0, 0, 0, 1, Counter),
            frame.slot(1, 0, 0, 1, Counter),
            frame.slot(2, 0, 1, 0, Counter),
            frame.slot(2, 1, 1, 0, Counter),
            frame.slot(2, 2, 0, 1, Counter),
        ];
        let chair = frame.slot(0, 2, 1, 0, Chair);
        let work_cart = frame.slot(0, 3, 1, 0, Table);
        let shelves = [
            frame.slot(5, 0, 0, 1, Shelf),
            frame.slot(6, 0, 0, 1, Shelf),
            frame.slot(8, 2, -1, 0, Shelf),
            frame.slot(8, 3, -1, 0, Shelf),
        ];
        let store_cart = frame.slot(7, 0, 0, 1, Table);
        let iv_stand = frame.slot(8, 0, 0, 1, Lamp);
        f.props.extend(counters);
        f.props.extend(shelves);
        f.props.extend([chair, work_cart, store_cart, iv_stand]);
        // A rear wall and a free working square are required at these separate
        // lobby tables. Keep the direct approaches to both public openings clear.
        let table = |u| {
            let point = frame.at(u, 5);
            let work = frame.at(u, 6);
            (self.points.contains(&point)
                && self.points.contains(&work)
                && !neighbors(self.door).contains(&point)
                && f.cell(frame.at(u, 4)) == Some(Wall))
            .then(|| frame.slot(u, 5, 0, 1, Table))
        };
        let notice_table = table(7);
        let desk_computer = desk.then(|| table(0)).flatten();
        f.props.extend(notice_table);
        f.props.extend(desk_computer);
        f.props.sort_unstable_by_key(|p| p.point);
        ClinicalAlcove {
            level: f.level,
            public_door,
            store_door,
            counters,
            chair,
            shelves,
            work_cart,
            store_cart,
            iv_stand,
            work_cells,
            store_cells,
            notice_table,
            desk_computer,
            waiting: None,
            hall_plant: None,
        }
    }
}

pub(super) fn into_nursing_bay(
    seed: u64,
    building: Point,
    floor: &mut FloorPlan,
) -> Option<ClinicalAlcove> {
    let roomsalt = sample(seed, CHOICE, building.x, building.y);
    let mut seen = BTreeSet::new();
    let mut candidates = Vec::new();
    let wards: Vec<_> = floor
        .cells
        .iter()
        .filter(|c| c.kind == FloorCellKind::Room(RoomKind::Ward))
        .map(|c| c.point)
        .collect();
    if wards.is_empty() {
        return None;
    }
    for c in &floor.cells {
        if c.kind != FloorCellKind::Room(RoomKind::Nursing) || seen.contains(&c.point) {
            continue;
        }
        let points = floor.room_region(c.point, |_| true);
        seen.extend(points.iter().copied());
        let rank = sample(roomsalt, CHOICE ^ floor.level as u64, c.point.x, c.point.y);
        if let Some(bay) = Bay::survey(floor, points, rank & 1 == 0) {
            let ward_distance = wards
                .iter()
                .map(|p| p.x.abs_diff(bay.door.x) + p.y.abs_diff(bay.door.y))
                .min()?;
            candidates.push(((ward_distance / 12, rank), bay));
        }
    }
    let (_, bay) = candidates.into_iter().min_by_key(|(key, _)| *key)?;
    Some(bay.place(floor, floor.level == 1 && roomsalt & 1 == 0))
}
