//! A party-wall dwelling, fitted in a row-local frame before projection into chunks.
mod compact;
use super::{BuildingLot, LotProgram, Rect};
use crate::{
    BuildingKind, BuildingPlan, Feature, Point, PropRole, PropSlot, RoomKind,
    storeys::{
        BuildingStoreys, DwellingPlan, FloorCell, FloorCellKind, FloorPlan, StairFlight,
        StoreyPosition,
    },
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct AttachedLayout {
    pub origin: Point,
    pub width: u8,
    pub depth: u8,
    pub facing: i32,
    pub mirrored: bool,
    pub grade: u8,
    pub upper: u8,
    rear_width_change: i8,
    shelf_landing: bool,
}

impl BuildingLot {
    pub(crate) fn attached(
        origin: Point,
        size: [u8; 2],
        facing: i32,
        mirrored: bool,
        variants: [u8; 2],
        offsets: [i8; 2],
    ) -> Self {
        let [width, depth] = size;
        let layout = AttachedLayout {
            origin,
            width,
            depth,
            facing,
            mirrored,
            grade: variants[0],
            upper: variants[1],
            rear_width_change: offsets[1] - offsets[0],
            shelf_landing: false,
        };
        let rear = origin.y + facing * (i32::from(depth) - 1);
        let body = Rect {
            min: Point::new(origin.x + i32::from(offsets[0].min(0)), rear.min(origin.y)),
            max: Point::new(
                origin.x + i32::from(width) + i32::from(offsets[1].max(0)),
                rear.max(origin.y) + 1,
            ),
        };
        Self {
            body,
            wing: None,
            door: layout.world(2, 0),
            service: layout.world(2, i32::from(depth) - 3),
            frontage: None,
            facing,
            kind: BuildingKind::House,
            storeys: 2,
            program: Some(LotProgram::Attached(layout)),
        }
    }

    pub(crate) fn fit_shelf_landing(&mut self) {
        if let Some(LotProgram::Attached(ref mut layout)) = self.program {
            layout.shelf_landing = true;
        }
    }

    pub(crate) fn is_attached_row(self) -> bool {
        matches!(self.program, Some(LotProgram::Attached(_)))
    }

    pub(crate) fn attached_fixture(self, at: Point) -> Option<bool> {
        let Some(LotProgram::Attached(layout)) = self.program else {
            return None;
        };
        if layout.compact() {
            return Some(layout.compact_props(0).any(|p| p.point == at));
        }
        Some(layout.fixtures(0).any(|prop| prop.point == at))
    }
}

impl AttachedLayout {
    fn world(self, x: i32, v: i32) -> Point {
        let u = if self.mirrored {
            i32::from(self.width) - 1 - x
        } else {
            x
        };
        Point::new(self.origin.x + u, self.origin.y + self.facing * v)
    }

    fn local(self, p: Point) -> (i32, i32) {
        let u = p.x - self.origin.x;
        (
            if self.mirrored {
                i32::from(self.width) - 1 - u
            } else {
                u
            },
            (p.y - self.origin.y) * self.facing,
        )
    }

    fn width_at(self, y: i32) -> i32 {
        i32::from(self.width)
            + if y >= i32::from(self.depth) - 6 {
                i32::from(self.rear_width_change)
            } else {
                0
            }
    }

    fn occupied(self, x: i32, y: i32) -> bool {
        (0..i32::from(self.depth)).contains(&y) && (0..self.width_at(y)).contains(&x)
    }

    pub(super) fn contains(self, point: Point) -> bool {
        let (x, y) = self.local(point);
        if self.compact() {
            return self.compact_contains(x, y, 0);
        }
        self.occupied(x, y)
    }

    fn cell(self, x: i32, y: i32, level: i8) -> FloorCellKind {
        use FloorCellKind::{Door, Opening, Room, Wall};
        let w = self.width_at(y);
        let d = i32::from(self.depth);
        if level == 0 && ((x, y) == (2, 0) || (x, y) == (w - 3, d - 1)) {
            return Door;
        }
        if x == 0
            || x == w - 1
            || y == 0
            || y == d - 1
            || !self.occupied(x, y - 1)
            || !self.occupied(x, y + 1)
        {
            return Wall;
        }
        if level == 0 {
            let divider = 7 + i32::from(self.grade % 2);
            if y == divider {
                return if x == 2 + i32::from(self.grade / 2) {
                    Door
                } else {
                    Wall
                };
            }
            if x <= 2 && y < divider {
                return Room(RoomKind::Circulation);
            }
            return Room(if y < divider {
                RoomKind::Living
            } else {
                RoomKind::Kitchen
            });
        }
        // Both levels share the stair axis. A continuous landing hall beside the
        // opening reaches all bedroom doors with every other bedroom closed.
        if x == 1 && (3..=5).contains(&y) {
            return Opening;
        }
        if x <= 2 {
            return Room(RoomKind::Circulation);
        }
        let first = 5 + i32::from(self.upper % 2);
        let second = d - 5 - i32::from(self.upper / 2);
        if x == 3 {
            return if [2, first + 2, d - 3].contains(&y) {
                Door
            } else {
                Wall
            };
        }
        if y == first || y == second {
            return Wall;
        }
        Room(if y > first && y < second {
            RoomKind::Bath
        } else {
            RoomKind::Rest
        })
    }

    pub(super) fn feature(self, at: Point) -> Option<Feature> {
        if self.compact() {
            return None;
        }
        let (x, y) = self.local(at);
        match self.cell(x, y, 0) {
            FloorCellKind::Wall => Some(Feature::Wall),
            FloorCellKind::Door => Some(Feature::Door),
            _ => None,
        }
    }

    pub(super) fn room(self, at: Point) -> RoomKind {
        let (x, y) = self.local(at);
        if self.compact() {
            return self.compact_room(x, y, 0);
        }
        match self.cell(x, y, 0) {
            FloorCellKind::Room(room) => room,
            _ => RoomKind::Circulation,
        }
    }

    fn fixtures(self, level: i8) -> impl Iterator<Item = PropSlot> {
        let w = i32::from(self.width);
        let d = i32::from(self.depth);
        // Leave the extra strip in an enlarged rear room available for walking.
        let rear_width = self.width_at(d - 3).min(w);
        let bath_y = 7 + i32::from(self.upper % 2);
        let props = if level == 0 {
            [
                (w - 3, 3, PropRole::Table),
                (w - 2, 3, PropRole::Chair),
                (w - 3, 4, PropRole::Chair),
                (w - 2, 1, PropRole::Lamp),
                (w - 2, 6, PropRole::Shelf),
                (rear_width - 2, d - 3, PropRole::Counter),
                (rear_width - 2, d - 4, PropRole::Counter),
                (rear_width - 2, d - 2, PropRole::Shelf),
                (1, d - 4, PropRole::Table),
            ]
        } else {
            // A longitudinal bed in a short widened room could isolate its
            // borrowed strip. Turn the two bed cells along the rear wall.
            let (bed_head, bed_foot, lamp) = if self.rear_width_change > 0 {
                let end = self.width_at(d - 2) - 2;
                ((end, d - 2), (end - 1, d - 2), (end - 2, d - 2))
            } else {
                (
                    (rear_width - 2, d - 3),
                    (rear_width - 2, d - 4),
                    (rear_width - 2, d - 2),
                )
            };
            [
                (w - 2, 2, PropRole::Cot),
                (w - 2, 3, PropRole::Cot),
                (w - 2, 1, PropRole::Lamp),
                (w - 2, bath_y, PropRole::Counter),
                (w - 2, bath_y - 1, PropRole::Shelf),
                (bed_head.0, bed_head.1, PropRole::Cot),
                (bed_foot.0, bed_foot.1, PropRole::Cot),
                (lamp.0, lamp.1, PropRole::Lamp),
                (1, d - 2, PropRole::Shelf),
            ]
        };
        props.into_iter().map(move |(x, y, role)| PropSlot {
            point: self.world(x, y),
            role,
            facing: if self.mirrored { 1 } else { 3 },
        })
    }

    pub(super) fn finish(self, plan: &mut BuildingPlan) -> (BuildingStoreys, Vec<DwellingPlan>) {
        if self.compact() {
            return self.compact_finish(plan);
        }
        let floors: Vec<_> = [0, 1]
            .into_iter()
            .map(|level| {
                let mut cells: Vec<_> = plan
                    .tiles
                    .iter()
                    .map(|&point| {
                        let (x, y) = self.local(point);
                        FloorCell {
                            point,
                            kind: self.cell(x, y, level),
                        }
                    })
                    .collect();
                cells.sort_unstable_by_key(|c| c.point);
                FloorPlan {
                    edges: Vec::new(),
                    level,
                    cells,
                    props: self.fixtures(level).collect(),
                }
            })
            .collect();
        plan.props.clone_from(&floors[0].props);
        let entrance = StoreyPosition {
            point: plan.door,
            level: 0,
        };
        let cells = floors[0]
            .cells
            .iter()
            .filter(|c| matches!(c.kind, FloorCellKind::Room(_)))
            .map(|c| c.point)
            .collect();
        let stairs = vec![StairFlight {
            lower: StoreyPosition {
                point: self.world(1, 2),
                level: 0,
            },
            upper: StoreyPosition {
                point: self.world(1, 6),
                level: 1,
            },
            treads: [3, 4, 5].map(|y| self.world(1, y)),
        }];
        (
            BuildingStoreys {
                upper_home: Default::default(),
                lodging: Default::default(),
                kitchen_runs: Default::default(),
                domestic_rooms: Default::default(),
                seating: Default::default(),
                id: plan.id,
                floors,
                stairs,
            },
            vec![DwellingPlan { entrance, cells }],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeSet, VecDeque};

    #[test]
    fn every_private_partition_and_party_wall_step_has_furnished_routes() {
        for width in 7..=11 {
            for depth in 16..=18 {
                for grade in 0..4 {
                    for upper in 0..4 {
                        for mirrored in [false, true] {
                            for delta in [-2, 0, 2] {
                                if width < 9 && delta != 0 {
                                    continue;
                                }
                                let offsets = if mirrored { [-delta, 0] } else { [0, delta] };
                                let lot = BuildingLot::attached(
                                    Point::new(-21, 31),
                                    [width, depth],
                                    -1,
                                    mirrored,
                                    [grade, upper],
                                    offsets,
                                );
                                let plan = lot.plan();
                                let structure = plan.resolved_storeys.unwrap();
                                for floor in structure.floors {
                                    let start = if floor.level == 0 {
                                        lot.door
                                    } else {
                                        structure.stairs[0].upper.point
                                    };
                                    let mut walk: BTreeSet<_> = floor
                                        .cells
                                        .iter()
                                        .filter(|c| c.kind.walkable())
                                        .map(|c| c.point)
                                        .collect();
                                    for prop in floor.props {
                                        assert!(matches!(
                                            floor
                                                .cells
                                                .iter()
                                                .find(|c| c.point == prop.point)
                                                .unwrap()
                                                .kind,
                                            FloorCellKind::Room(_)
                                        ));
                                        assert!(walk.remove(&prop.point));
                                    }
                                    assert!(walk.remove(&start));
                                    let mut queue = VecDeque::from([start]);
                                    while let Some(at) = queue.pop_front() {
                                        for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                                            let next = Point::new(at.x + dx, at.y + dy);
                                            if walk.remove(&next) {
                                                queue.push_back(next);
                                            }
                                        }
                                    }
                                    assert!(
                                        walk.is_empty(),
                                        "isolated cells: width {width}, depth {depth}, grade {grade}, upper {upper}, mirrored {mirrored}, delta {delta}, floor {}, remaining {walk:?}",
                                        floor.level
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
