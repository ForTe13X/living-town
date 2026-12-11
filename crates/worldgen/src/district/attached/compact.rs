//! Independently fitted room cells and directional boundary segments for narrow homes.
use super::*;
use crate::storeys::{FloorEdge, FloorEdgeKind};

impl BuildingLot {
    pub(crate) fn compact_owner(self, at: Point, level: i8) -> bool {
        let Some(LotProgram::Attached(layout)) = self.program else {
            return false;
        };
        let (x, y) = layout.local(at);
        layout.compact() && layout.compact_contains(x, y, level)
    }

    pub(crate) fn compact_edge(self, at: Point, next: Point, level: i8) -> Option<FloorEdge> {
        let Some(LotProgram::Attached(layout)) = self.program else {
            return None;
        };
        layout
            .compact()
            .then(|| layout.edge_from(at, next, level))
            .flatten()
    }
}

impl AttachedLayout {
    pub(super) fn compact(self) -> bool {
        self.depth <= 11
    }

    fn compact_width(self, y: i32, level: i8) -> i32 {
        i32::from(self.width)
            + if level == 0 && y >= 2 {
                i32::from(self.rear_width_change)
            } else {
                0
            }
    }

    pub(super) fn compact_contains(self, x: i32, y: i32, level: i8) -> bool {
        if !(0..=1).contains(&level)
            || !(0..i32::from(self.depth)).contains(&y)
            || !(0..self.compact_width(y, level)).contains(&x)
        {
            return false;
        }
        // A small recessed frontage; one upper variant also steps back at the yard.
        let upper_rear_recess =
            level == 1 && (self.width == 7 || self.upper == 3) && y == i32::from(self.depth) - 1;
        !((y == 0 || upper_rear_recess) && (3..=5).contains(&x))
    }

    fn kitchen_start(self, x: i32) -> i32 {
        if self.width == 6 {
            return 6 + i32::from(self.grade % 2 == 1 && x < 3);
        }
        match self.rear_width_change {
            -1 | 1 => 6 + i32::from(x < 5),
            _ => 6 + i32::from(self.grade % 2 == 1 && x < 2),
        }
    }

    fn kitchen_passage(self) -> i32 {
        if self.width == 6 {
            if self.grade % 2 == 1 { 0 } else { 5 }
        } else if self.rear_width_change > 0 && self.grade.is_multiple_of(2) {
            6
        } else {
            4
        }
    }

    fn bath_front(self) -> i32 {
        4 + i32::from(self.width == 7 && self.upper % 2 == 1)
    }

    fn hall_width(self, y: i32) -> i32 {
        let depth = i32::from(self.depth);
        let nibs = i32::from(self.upper != 3);
        // The two-cell stair passage loses three upper squares to the flight.
        // Step the dividing wall locally to recover the 22-square landing.
        let extra = 22 - (2 * depth - 3 + 2 * nibs);
        2 + i32::from(self.upper != 3 && (y == 0 || y == depth - 3))
            + i32::from(self.shelf_landing && (1..=extra).contains(&y))
    }

    pub(super) fn compact_room(self, x: i32, y: i32, level: i8) -> RoomKind {
        if level == 0 {
            if (3..=4).contains(&x) && (2..=3).contains(&y) {
                RoomKind::Bath
            } else if y >= self.kitchen_start(x) {
                RoomKind::Kitchen
            } else {
                RoomKind::Living
            }
        } else if x < self.hall_width(y) {
            RoomKind::Circulation
        } else if y == 2 && x >= i32::from(self.width) - 2 {
            RoomKind::Storage
        } else if (self.bath_front()..self.bath_front() + 2).contains(&y)
            || (y == self.bath_front() + 2 && self.grade % 2 == 1 && x >= 5)
        {
            RoomKind::Bath
        } else {
            RoomKind::Rest
        }
    }

    fn stair(self) -> StairFlight {
        let (lower, direction) = if self.width == 6 && self.grade % 2 == 1 {
            (7, -1)
        } else if self.width == 7 && self.kitchen_start(0) > 6 {
            (6, -1)
        } else if self.grade >= 2 {
            if self.width == 7 { (3, 1) } else { (4, -1) }
        } else {
            (2, 1)
        };
        StairFlight {
            lower: StoreyPosition {
                point: self.world(0, lower),
                level: 0,
            },
            upper: StoreyPosition {
                point: self.world(0, lower + 4 * direction),
                level: 1,
            },
            treads: [1, 2, 3].map(|n| self.world(0, lower + n * direction)),
        }
    }

    fn rear_x(self) -> i32 {
        if self.width == 6 { 2 } else { 5 }
    }

    fn edge_from(self, at: Point, next: Point, level: i8) -> Option<FloorEdge> {
        use FloorEdgeKind::{Door, Wall, Window};
        let (x, y) = self.local(at);
        let (nx, ny) = self.local(next);
        if !self.compact_contains(x, y, level) {
            return None;
        }
        let last = i32::from(self.depth) - 1;
        let kind = if !self.compact_contains(nx, ny, level) {
            if level == 0 && ((x == 2 && ny == -1) || (x == self.rear_x() && ny == last + 1)) {
                Door { anchor: at }
            } else if nx == x
                && (ny < 0 || ny > last || ny == 0 || ny == last)
                && (x == 1 || x == 4)
            {
                Window
            } else {
                Wall
            }
        } else {
            let left = self.compact_room(x, y, level);
            let right = self.compact_room(nx, ny, level);
            if left == right {
                return None;
            }
            let (lo, hi) = (x.min(nx), x.max(nx));
            let along_x = y == ny;
            if level == 0 {
                if left == RoomKind::Bath || right == RoomKind::Bath {
                    if along_x && (lo, hi, y) == (2, 3, 3) {
                        Door {
                            anchor: self.world(3, 3),
                        }
                    } else {
                        Wall
                    }
                } else if x == nx && x == self.kitchen_passage() {
                    return None;
                } else {
                    Wall
                }
            } else if along_x
                && ((hi == self.hall_width(y) && [1, self.bath_front() + 1, last - 1].contains(&y))
                    || (y == 2 && hi == i32::from(self.width) - 2))
            {
                Door {
                    anchor: self.world(hi, y),
                }
            } else {
                Wall
            }
        };
        Some(FloorEdge::new(at, next, kind))
    }

    pub(super) fn compact_props(self, level: i8) -> impl Iterator<Item = PropSlot> {
        use PropRole::*;
        let w = i32::from(self.width);
        let d = i32::from(self.depth);
        let slots = if level == 0 {
            [
                (1, 1, Lamp),
                (2, 4, Table),
                (3, 4, Chair),
                (4, 2, Counter),
                (1, d - 2, Counter),
                (1, d - 1, Counter),
                (w - 2, d - 2, Shelf),
            ]
        } else {
            [
                (w - 1, if w == 7 { 0 } else { 1 }, Cot),
                (w - 1, 2, Shelf),
                (w - 1, 3, Lamp),
                (w - 1, self.bath_front(), Counter),
                (w - 1, d - 3, Cot),
                (w - 1, if w == 7 { d - 1 } else { d - 2 }, Cot),
                (1, d - 1, Shelf),
            ]
        };
        slots.into_iter().map(move |(x, y, role)| PropSlot {
            point: self.world(x, y),
            role,
            facing: if self.mirrored { 1 } else { 3 },
        })
    }

    pub(super) fn compact_finish(
        self,
        plan: &mut BuildingPlan,
    ) -> (BuildingStoreys, Vec<DwellingPlan>) {
        let stair = self.stair();
        let mut floors = Vec::new();
        for level in [0, 1] {
            let mut cells = Vec::new();
            let mut edges = Vec::new();
            for y in 0..i32::from(self.depth) {
                for x in 0..self.compact_width(y, level) {
                    if !self.compact_contains(x, y, level) {
                        continue;
                    }
                    let point = self.world(x, y);
                    let kind = if level == 1 && stair.treads.contains(&point) {
                        FloorCellKind::Opening
                    } else {
                        FloorCellKind::Room(self.compact_room(x, y, level))
                    };
                    cells.push(FloorCell { point, kind });
                    for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                        if let Some(edge) = self.edge_from(point, self.world(x + dx, y + dy), level)
                        {
                            edges.push(edge);
                        }
                    }
                }
            }
            cells.sort_unstable_by_key(|c| c.point);
            edges.sort_unstable();
            edges.dedup();
            floors.push(FloorPlan {
                level,
                cells,
                edges,
                props: self.compact_props(level).collect(),
            });
        }
        plan.props.clone_from(&floors[0].props);
        let entrance = StoreyPosition {
            point: plan.door,
            level: 0,
        };
        let cells = floors[0]
            .cells
            .iter()
            .map(|c| c.point)
            .filter(|&p| p != plan.door)
            .collect();
        (
            BuildingStoreys {
                upper_home: Default::default(),
                lodging: Default::default(),
                kitchen_runs: Default::default(),
                domestic_rooms: Default::default(),
                seating: Default::default(),
                id: plan.id,
                floors,
                stairs: vec![stair],
            },
            vec![DwellingPlan { entrance, cells }],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet, VecDeque};

    fn distances(
        floor: &FloorPlan,
        start: Point,
        furnished: bool,
        doors: bool,
    ) -> BTreeMap<Point, u32> {
        let mut dist = BTreeMap::from([(start, 0)]);
        let mut pending = VecDeque::from([start]);
        while let Some(at) = pending.pop_front() {
            for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                let next = Point::new(at.x + dx, at.y + dy);
                if !floor.cell(next).is_some_and(FloorCellKind::walkable)
                    || (furnished && floor.props.iter().any(|p| p.point == next))
                    || floor
                        .edge_between(at, next)
                        .is_some_and(|e| !doors || !matches!(e.kind, FloorEdgeKind::Door { .. }))
                    || dist.contains_key(&next)
                {
                    continue;
                }
                dist.insert(next, dist[&at] + 1);
                pending.push_back(next);
            }
        }
        dist
    }

    #[test]
    fn compact_rooms_preserve_private_routes_with_every_furnishing_installed() {
        for (w, d, delta) in [(6, 10, 0), (7, 11, -1), (7, 11, 0), (7, 11, 1)] {
            for grade in 0..4 {
                for upper in 0..4 {
                    for mirrored in [true, false] {
                        for facing in [-1, 1] {
                            let offsets = if mirrored { [-delta, 0] } else { [0, delta] };
                            let lot = BuildingLot::attached(
                                Point::new(-25, 31),
                                [w, d],
                                facing,
                                mirrored,
                                [grade, upper],
                                offsets,
                            );
                            let Some(LotProgram::Attached(layout)) = lot.program else {
                                unreachable!()
                            };
                            let plan = lot.plan();
                            let floors = plan.resolved_storeys.unwrap();
                            let flight = floors.stairs[0];
                            let mut doors = BTreeSet::new();
                            for floor in &floors.floors {
                                let entry = if floor.level == 0 {
                                    lot.door
                                } else {
                                    flight.upper.point
                                };
                                let routes = distances(floor, entry, true, true);
                                let clear = distances(floor, entry, true, false);
                                let supported =
                                    floor.cells.iter().filter(|c| c.kind.walkable()).count() as i32;
                                let expected = if floor.level == 1 {
                                    if w == 7 {
                                        68
                                    } else if upper == 3 {
                                        51
                                    } else {
                                        54
                                    }
                                } else if w == 7 {
                                    74 + 9 * i32::from(delta)
                                } else {
                                    57
                                };
                                assert_eq!(supported, expected);
                                for p in &floor.props {
                                    assert!(
                                        floor.cell(p.point).is_some_and(FloorCellKind::walkable)
                                    );
                                }
                                for c in floor.cells.iter().filter(|c| {
                                    c.kind.walkable()
                                        && floor.props.iter().all(|p| p.point != c.point)
                                }) {
                                    assert!(
                                        routes.contains_key(&c.point),
                                        "{layout:?} floor {} unreachable {:?} local {:?}",
                                        floor.level,
                                        c.kind,
                                        layout.local(c.point)
                                    );
                                    let common = matches!(
                                        c.kind,
                                        FloorCellKind::Room(
                                            RoomKind::Living
                                                | RoomKind::Kitchen
                                                | RoomKind::Circulation
                                        )
                                    );
                                    assert_eq!(
                                        clear.contains_key(&c.point),
                                        common,
                                        "{layout:?} {:?}",
                                        c
                                    );
                                }
                                for e in &floor.edges {
                                    if let FloorEdgeKind::Door { anchor } = e.kind {
                                        assert!(doors.insert((floor.level, anchor)));
                                        assert!(
                                            floor
                                                .props
                                                .iter()
                                                .all(|p| p.point != e.a && p.point != e.b),
                                            "{layout:?} blocked threshold {e:?}"
                                        );
                                    }
                                }
                                let count = |kind| {
                                    floor
                                        .cells
                                        .iter()
                                        .filter(|c| c.kind == FloorCellKind::Room(kind))
                                        .count()
                                };
                                if floor.level == 0 {
                                    assert_eq!(count(RoomKind::Bath), 4);
                                    let shapes = distances(floor, entry, false, false);
                                    let exit = layout.world(layout.rear_x(), i32::from(d) - 1);
                                    assert!(matches!(shapes[&exit], 13 | 15));
                                    assert!(matches!(
                                        shapes[&flight.lower.point],
                                        4 | 5 | 6 | 8 | 9 | 10
                                    ));
                                    if w == 6 {
                                        assert!(matches!(count(RoomKind::Living), 29 | 32));
                                        assert!(matches!(count(RoomKind::Kitchen), 21 | 24));
                                    }
                                } else {
                                    assert_eq!(count(RoomKind::Storage), 2);
                                    if w == 6 {
                                        assert!(matches!(count(RoomKind::Bath), 8 | 9));
                                        assert!(matches!(count(RoomKind::Circulation), 17 | 19));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
