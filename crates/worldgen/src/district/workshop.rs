//! A workshop with an enclosed entry, stockroom, and rear mezzanine.
//!
//! The same fitted cuts classify ground tiles and materialize both floors.
//! The stockroom can open to the work bay or to its own service passage.

use crate::{
    BuildingPlan, Feature, Point, PropRole, PropSlot, RoomKind, sample,
    storeys::{BuildingStoreys, FloorCell, FloorCellKind, FloorPlan, StairFlight, StoreyPosition},
};

use super::Rect;

mod equipment;

const PARTITIONS: u64 = 0xeccf_90bf_4a0d_6181;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
enum StockAccess {
    WorkBay,
    ServicePassage,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct WorkshopLayout {
    /// Local x increases east. Local y increases away from the street.
    front_left: Point,
    facing: i32,
    width: i32,
    depth: i32,
    entry_x: i32,
    entry_wall: i32,
    stock_wall: i32,
    passage_wall: i32,
    stock_door_x: i32,
    stair_start: i32,
    loft_front: i32,
    access: StockAccess,
}

impl WorkshopLayout {
    pub(super) fn fit(
        seed: u64,
        body: Rect,
        door: Point,
        service: Point,
        facing: i32,
    ) -> Option<Self> {
        let width = body.max.x - body.min.x;
        let depth = body.max.y - body.min.y;
        if width < 7
            || depth < 11
            || !matches!(facing, -1 | 1)
            || !body.contains(door)
            || !body.contains(service)
        {
            return None;
        }
        let front = if facing > 0 {
            body.min.y
        } else {
            body.max.y - 1
        };
        let entry_x = door.x - body.min.x;
        if door.y != front || !(1..width - 1).contains(&entry_x) {
            return None;
        }

        let roll = sample(seed, PARTITIONS, door.x, door.y);
        let access = if roll & 1 == 0 {
            StockAccess::WorkBay
        } else {
            StockAccess::ServicePassage
        };
        let entry_wall = 3 + i32::from(depth >= 12 && roll & 2 != 0);

        // Keep a straight five-cell stair run in the left bay. Neither stock
        // partition may cross it. The additional bay depth delays the start
        // in longer shells and leaves a taller portion of the work bay open.
        let stair_start = entry_wall + 1 + (depth - 11) / 4;
        let loft_front = stair_start + 3 + ((roll >> 2) & 1) as i32;

        let service_x = service.x - body.min.x;
        let service_depth = (service.y - front) * facing;
        let rightmost_cut = (width - 4).min(service_x - 1);
        if rightmost_cut < 3 || service_x >= width - 1 {
            return None;
        }
        let offset = ((roll >> 4) % 3) as i32 - 1;
        let passage_wall = (width / 2 + offset).clamp(3, rightmost_cut);
        let stock_wall = (depth - 4 - ((roll >> 8) & 1) as i32).max(entry_wall + 2);
        if !(stock_wall + 1..depth - 1).contains(&service_depth) {
            return None;
        }
        let passage_width = width - passage_wall - 2;
        let stock_door_x = passage_wall + 1 + ((roll >> 12) % passage_width as u64) as i32;
        Some(Self {
            front_left: Point::new(body.min.x, front),
            facing,
            width,
            depth,
            entry_x,
            entry_wall,
            stock_wall,
            passage_wall,
            stock_door_x,
            stair_start,
            loft_front,
            access,
        })
    }

    pub(super) fn feature(self, point: Point) -> Option<Feature> {
        match self.ground_cell(self.local(point)) {
            FloorCellKind::Wall => Some(Feature::Wall),
            FloorCellKind::Door => Some(Feature::Door),
            _ => None,
        }
    }

    pub(super) fn room(self, point: Point) -> RoomKind {
        match self.ground_cell(self.local(point)) {
            FloorCellKind::Room(room) => room,
            _ => RoomKind::Circulation,
        }
    }

    pub(super) fn finish(self, ground: &mut BuildingPlan) -> BuildingStoreys {
        let storeys = self.expand(ground.id, ground.supply, &ground.tiles);
        ground.props.clone_from(&storeys.floors[0].props);
        storeys
    }

    pub(super) fn fit_equipment(self, seed: u64, plan: &mut BuildingPlan) {
        equipment::fit(self, seed, plan);
    }

    fn expand(self, id: Point, supply: Point, tiles: &[Point]) -> BuildingStoreys {
        let run = std::array::from_fn::<_, 5, _>(|offset| {
            self.world(Point::new(1, self.stair_start + offset as i32))
        });
        let [lower, first, middle, last, upper] = run;
        let flight = StairFlight {
            lower: StoreyPosition {
                point: lower,
                level: 0,
            },
            upper: StoreyPosition {
                point: upper,
                level: 1,
            },
            treads: [first, middle, last],
        };

        let back = self.depth - 2;
        // Put furniture against the rear wall, with the full row in front of
        // it available for circulation. Keep landings and the service tile clear.
        let ground_fixtures = [
            (Point::new(2, back), PropRole::Counter),
            (Point::new(self.passage_wall + 1, back), PropRole::Shelf),
            (Point::new(self.width - 2, back), PropRole::Shelf),
        ]
        .into_iter()
        .map(|(local, role)| self.fixture(local, role))
        .filter(|prop| prop.point != supply && !run.contains(&prop.point))
        .collect();
        let ground_floor = self.floor(tiles, 0, ground_fixtures, |local| self.ground_cell(local));
        let loft_fixtures = [
            self.fixture(Point::new(self.width - 2, back), PropRole::Shelf),
            self.fixture(Point::new(2, back), PropRole::Table),
        ]
        .to_vec();
        let loft = self.floor(tiles, 1, loft_fixtures, |local| self.loft_cell(local));
        BuildingStoreys {
            upper_home: Default::default(),
            lodging: Default::default(),
            kitchen_runs: Default::default(),
            domestic_rooms: Default::default(),
            seating: Default::default(),
            id,
            floors: vec![ground_floor, loft],
            stairs: vec![flight],
        }
    }

    fn floor(
        self,
        points: &[Point],
        level: i8,
        props: Vec<PropSlot>,
        cell: impl Fn(Point) -> FloorCellKind,
    ) -> FloorPlan {
        let mut cells = points
            .iter()
            .map(|&point| FloorCell {
                point,
                kind: cell(self.local(point)),
            })
            .collect::<Vec<_>>();
        cells.sort_unstable_by_key(|cell| cell.point);
        FloorPlan {
            edges: Vec::new(),
            level,
            cells,
            props,
        }
    }

    fn outer(self, local: Point) -> bool {
        local.x == 0 || local.x == self.width - 1 || local.y == 0 || local.y == self.depth - 1
    }

    fn local(self, point: Point) -> Point {
        Point::new(
            point.x - self.front_left.x,
            (point.y - self.front_left.y) * self.facing,
        )
    }

    fn world(self, local: Point) -> Point {
        Point::new(
            self.front_left.x + local.x,
            self.front_left.y + local.y * self.facing,
        )
    }

    fn ground_cell(self, local: Point) -> FloorCellKind {
        use FloorCellKind::{Door, Room, Wall};

        let passage = self.access == StockAccess::ServicePassage;
        if local == Point::new(self.entry_x, 0) {
            Door
        } else if self.outer(local) {
            Wall
        } else if local.y < self.entry_wall {
            Room(RoomKind::Circulation)
        } else if local.y == self.entry_wall {
            if local.x == self.passage_wall - 1 || (passage && local.x == self.passage_wall + 1) {
                Door
            } else {
                Wall
            }
        } else if local.x == self.passage_wall && (passage || local.y >= self.stock_wall) {
            Wall
        } else if local.x > self.passage_wall && local.y == self.stock_wall {
            if local.x == self.stock_door_x {
                Door
            } else {
                Wall
            }
        } else if local.x > self.passage_wall && local.y > self.stock_wall {
            Room(RoomKind::Storage)
        } else if local.x == 1 || (passage && local.x > self.passage_wall) {
            Room(RoomKind::Circulation)
        } else {
            Room(RoomKind::Workshop)
        }
    }

    fn loft_cell(self, local: Point) -> FloorCellKind {
        use FloorCellKind::{Opening, Room, Wall};

        if self.outer(local) {
            return Wall;
        }
        // The rear slab bears on the side and rear walls. The last tread can
        // cut into it, while the upper landing stays on the continuous slab.
        if local.y < self.loft_front
            || (local.x == 1 && (self.stair_start + 1..self.stair_start + 4).contains(&local.y))
        {
            Opening
        } else if local.x == 1 && local.y == self.stair_start + 4 {
            Room(RoomKind::Circulation)
        } else if local.y == self.depth - 2 && local.x > self.passage_wall {
            Room(RoomKind::Storage)
        } else {
            Room(RoomKind::Workshop)
        }
    }

    fn fixture(self, local: Point, role: PropRole) -> PropSlot {
        let facing = if self.facing > 0 { 0 } else { 2 };
        PropSlot {
            point: self.world(local),
            role,
            facing,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, VecDeque};

    use super::*;

    #[test]
    fn both_portal_graphs_fit_and_support_walkable_lofts_across_signed_chunks() {
        let mut saw_bay = false;
        let mut saw_passage = false;
        for (width, depth, facing) in [(7, 11, 1), (8, 12, -1), (15, 19, 1), (22, 21, -1)] {
            let (body, door, supply) = site(width, depth, facing);
            let tiles: Vec<_> = (body.min.x..body.max.x)
                .flat_map(|x| (body.min.y..body.max.y).map(move |y| Point::new(x, y)))
                .collect();
            assert!(tiles.iter().any(|point| point.chunk() != door.chunk()));
            for seed in 0..32 {
                let layout = WorkshopLayout::fit(seed, body, door, supply, facing).unwrap();
                assert_eq!(
                    WorkshopLayout::fit(seed, body, door, supply, facing),
                    Some(layout)
                );
                let building = layout.expand(door, supply, &tiles);
                let ground = building.floor(0).unwrap();
                let loft = building.floor(1).unwrap();
                for cell in &ground.cells {
                    let feature = layout.feature(cell.point);
                    assert_eq!(
                        feature == Some(Feature::Door),
                        cell.kind == FloorCellKind::Door
                    );
                    assert_eq!(
                        feature == Some(Feature::Wall),
                        cell.kind == FloorCellKind::Wall
                    );
                    if let FloorCellKind::Room(room) = cell.kind {
                        assert_eq!(layout.room(cell.point), room);
                    }
                }
                assert_eq!(
                    ground.cell(supply),
                    Some(FloorCellKind::Room(RoomKind::Storage))
                );
                assert!(ground.props.iter().all(|prop| prop.point != supply));
                let work = layout.world(Point::new(layout.passage_wall - 1, layout.entry_wall + 1));
                let stock_approach =
                    layout.world(Point::new(layout.stock_door_x, layout.stock_wall - 1));
                let hall_door =
                    layout.world(Point::new(layout.passage_wall + 1, layout.entry_wall));
                let bay = layout.access == StockAccess::WorkBay;
                saw_bay |= bay;
                saw_passage |= !bay;
                // Remove the portal cells to determine which spaces actually
                // share the stockroom approach.
                assert_eq!(
                    reachable(ground, work, false).contains(&stock_approach),
                    bay
                );
                assert_eq!(ground.cell(hall_door) == Some(FloorCellKind::Door), !bay);
                assert!(!reachable(ground, stock_approach, false).contains(&supply));
                assert!(reachable(ground, door, true).contains(&supply));
                let stair = building.stairs[0];
                let ground_area = check_reachable(ground, door);
                let loft_area = check_reachable(loft, stair.upper.point);
                assert!(loft_area * 5 > ground_area && loft_area < ground_area);
                assert!(loft.cells.iter().any(|cell| {
                    cell.kind == FloorCellKind::Room(RoomKind::Workshop)
                        && cell.point.x.abs_diff(stair.upper.point.x) >= 4
                        && !loft.props.iter().any(|prop| prop.point == cell.point)
                }));
                assert_eq!(building.stair_at(stair.lower, true), Some(stair.upper));
                assert_eq!(building.stair_at(stair.upper, false), Some(stair.lower));
                assert_eq!(
                    ground.cell(stair.lower.point),
                    Some(FloorCellKind::Room(RoomKind::Circulation))
                );
                assert_eq!(
                    loft.cell(stair.upper.point),
                    Some(FloorCellKind::Room(RoomKind::Circulation))
                );
                assert!(stair.treads.iter().all(|&point| {
                    loft.cell(point) == Some(FloorCellKind::Opening)
                        && ground.cell(point).is_some_and(FloorCellKind::walkable)
                }));
                assert!(
                    loft.cells
                        .iter()
                        .all(|cell| ground.cell(cell.point).is_some())
                );
            }
        }
        assert!(saw_bay && saw_passage);
    }

    #[test]
    fn small_parcels_and_missing_stockroom_clearance_decline_the_program() {
        for (width, depth) in [(6, 11), (7, 10)] {
            let (body, door, service) = site(width, depth, 1);
            assert!(WorkshopLayout::fit(731, body, door, service, 1).is_none());
        }
        let (body, door, _) = site(12, 15, 1);
        let service_in_outer_wall = Point::new(body.max.x - 1, body.max.y - 3);
        assert!(WorkshopLayout::fit(731, body, door, service_in_outer_wall, 1).is_none());
    }

    fn site(width: i32, depth: i32, facing: i32) -> (Rect, Point, Point) {
        let body = Rect {
            min: Point::new(-4, -30),
            max: Point::new(width - 4, depth - 30),
        };
        let front = if facing > 0 {
            body.min.y
        } else {
            body.max.y - 1
        };
        let door = Point::new(body.center().x, front);
        let supply = Point::new(door.x + 1, front + facing * (depth - 3));
        (body, door, supply)
    }

    fn check_reachable(floor: &FloorPlan, start: Point) -> usize {
        let mut available: BTreeSet<_> = floor
            .cells
            .iter()
            .filter_map(|cell| cell.kind.walkable().then_some(cell.point))
            .collect();
        for fixture in &floor.props {
            assert!(available.remove(&fixture.point));
        }
        assert_eq!(available, reachable(floor, start, true));
        available.len()
    }

    fn reachable(floor: &FloorPlan, start: Point, doors_open: bool) -> BTreeSet<Point> {
        let mut seen = BTreeSet::new();
        let mut frontier = VecDeque::from([start]);
        while let Some(point) = frontier.pop_front() {
            let permitted = floor.cell(point).is_some_and(|kind| {
                matches!(kind, FloorCellKind::Room(_))
                    || (doors_open && kind == FloorCellKind::Door)
            });
            if !permitted
                || floor.props.iter().any(|prop| prop.point == point)
                || !seen.insert(point)
            {
                continue;
            }
            for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
                frontier.push_back(Point::new(point.x + dx, point.y + dy));
            }
        }
        seen
    }
}
