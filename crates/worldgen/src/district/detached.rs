//! Room plans for three detached-house families on existing regional lots.

use crate::{
    BuildingKind, BuildingPlan, Feature, Point, PropRole, PropSlot, RoomKind, sample,
    storeys::{
        BuildingStoreys, DwellingPlan, FloorCell, FloorCellKind, FloorEdge, FloorEdgeKind,
        FloorPlan, StairFlight, StoreyPosition,
    },
};

use super::{BuildingLot, Rect};

const FAMILY: u64 = 0x7d5d_4d97_19aa_e8f9;
const PARTITIONS: u64 = 0xf921_a394_0fa1_117b;
const FURNISHINGS: u64 = 0x3405_16ae_91e7_d84f;

/// The floorplate and circulation family of a fitted detached house.
#[derive(
    Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum DetachedHouseFamily {
    CenterHall,
    SideHallWing,
    RearStair,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct DetachedLayout {
    origin: Point,
    facing: i32,
    shape: Shape,
    upper: Shape,
    entry: Point,
    service: Point,
    stair: Point,
    ground: Ground,
    furnishing_key: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
enum Ground {
    Center {
        hall: i32,
        living_door: i32,
        kitchen_door: i32,
        #[serde(default)]
        guarded: bool,
    },
    Side {
        division: i32,
    },
    Rear {
        cross_wall: i32,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
struct Shape {
    body: Rect,
    wing: Option<Rect>,
}

impl Shape {
    fn contains(self, point: Point) -> bool {
        self.body.contains(point) || self.wing.is_some_and(|wing| wing.contains(point))
    }

    fn exterior(self, point: Point) -> bool {
        SIDES
            .into_iter()
            .any(|(dx, dy)| !self.contains(offset(point, dx, dy)))
    }

    fn wing_portal(self) -> Option<Point> {
        self.wing.map(|wing| Point::new(wing.min.x + 1, wing.min.y))
    }
}

const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

impl DetachedLayout {
    pub(super) fn fit(
        seed: u64,
        version: u32,
        lot: BuildingLot,
        preferred: Option<DetachedHouseFamily>,
    ) -> Option<Self> {
        let width = lot.body.max.x - lot.body.min.x;
        let depth = lot.body.max.y - lot.body.min.y;
        if lot.kind != BuildingKind::House
            || lot.storeys != 2
            || !matches!(lot.facing, -1 | 1)
            || width < 7
            || depth < 11
            || !lot.body.contains(lot.door)
            || !lot.body.contains(lot.service)
        {
            return None;
        }
        let front = if lot.facing > 0 {
            lot.body.min.y
        } else {
            lot.body.max.y - 1
        };
        let origin = Point::new(lot.body.min.x, front);
        let entry = local(origin, lot.facing, lot.door);
        let service = local(origin, lot.facing, lot.service);
        if entry.y != 0
            || !(2..width - 2).contains(&entry.x)
            || !(1..width - 1).contains(&service.x)
            || !(1..depth - 1).contains(&service.y)
        {
            return None;
        }

        let wing = lot.wing.map(|wing| {
            let a = local(origin, lot.facing, wing.min);
            let b = local(origin, lot.facing, offset(wing.max, -1, -1));
            rect(a.x, a.y.min(b.y), b.x + 1, a.y.max(b.y) + 1)
        });
        if wing.is_some_and(|wing| {
            // An existing rear wing overlaps the last row of the body. It
            // needs a one-cell portal flanked by its two exterior walls.
            wing.min.y != depth - 1
                || wing.max.y < depth + 2
                || wing.max.x - wing.min.x < 3
                || wing.min.x != 1
                || wing.max.x > width - 1
        }) {
            return None;
        }
        let shape = Shape {
            body: rect(0, 0, width, depth),
            wing,
        };
        let partition = sample(seed, PARTITIONS, lot.door.x, lot.door.y);
        let families = [
            DetachedHouseFamily::CenterHall,
            DetachedHouseFamily::SideHallWing,
            DetachedHouseFamily::RearStair,
        ];
        let start = preferred.map_or_else(
            || (sample(seed, FAMILY, lot.door.x, lot.door.y) % families.len() as u64) as usize,
            |family| family as usize,
        );
        for index in 0..families.len() {
            let family = families[(start + index) % families.len()];
            let (ground, upper, stair) = match family {
                DetachedHouseFamily::CenterHall => {
                    let hall = entry.x;
                    if !(4..=width - 6).contains(&hall) {
                        continue;
                    }
                    (
                        Ground::Center {
                            hall,
                            living_door: 2 + (partition & 1) as i32,
                            kitchen_door: 3 + ((partition >> 1) & 1) as i32,
                            guarded: crate::regional::fit_stair_guards(version),
                        },
                        shape,
                        Point::new(hall, 2),
                    )
                }
                DetachedHouseFamily::SideHallWing => {
                    let division = (depth / 2 + (partition % 3) as i32 - 1).clamp(5, depth - 4);
                    let back = if wing.is_some() {
                        depth
                    } else {
                        depth - (1 + i32::from(depth >= 14))
                    };
                    (
                        Ground::Side { division },
                        Shape {
                            body: rect(0, 0, width, back),
                            wing: None,
                        },
                        Point::new(1, 3 + i32::from(depth >= 14 && partition & 4 != 0)),
                    )
                }
                DetachedHouseFamily::RearStair => {
                    let cross_wall =
                        (depth / 2 - 2 + ((partition >> 4) & 1) as i32).clamp(3, depth - 8);
                    (
                        Ground::Rear { cross_wall },
                        Shape {
                            body: rect(0, cross_wall - 1, width, depth),
                            wing: None,
                        },
                        Point::new(1, cross_wall + 2),
                    )
                }
            };
            let layout = Self {
                origin,
                facing: lot.facing,
                shape,
                upper,
                entry,
                service,
                stair,
                ground,
                furnishing_key: seed ^ FURNISHINGS,
            };
            if matches!(layout.ground_cell(service), FloorCellKind::Room(_)) {
                return Some(layout);
            }
        }
        None
    }

    pub(super) fn family(self) -> DetachedHouseFamily {
        match self.ground {
            Ground::Center { .. } => DetachedHouseFamily::CenterHall,
            Ground::Side { .. } => DetachedHouseFamily::SideHallWing,
            Ground::Rear { .. } => DetachedHouseFamily::RearStair,
        }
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

    pub(super) fn finish(self, ground: &mut BuildingPlan) -> (BuildingStoreys, Vec<DwellingPlan>) {
        let mut lower = self.floor(&ground.tiles, 0);
        let mut upper = self.floor(&ground.tiles, 1);
        self.furnish(&mut lower);
        self.furnish(&mut upper);
        ground.props.clone_from(&lower.props);
        let dwelling = DwellingPlan {
            entrance: StoreyPosition {
                point: ground.door,
                level: 0,
            },
            cells: lower
                .cells
                .iter()
                .filter_map(|cell| {
                    matches!(cell.kind, FloorCellKind::Room(_)).then_some(cell.point)
                })
                .collect(),
        };
        let [from, a, b, c, to] =
            std::array::from_fn(|step| self.world(offset(self.stair, 0, step as i32)));
        let plan = BuildingStoreys {
            upper_home: Default::default(),
            lodging: Default::default(),
            kitchen_runs: Default::default(),
            domestic_rooms: Default::default(),
            seating: Default::default(),
            id: ground.id,
            floors: vec![lower, upper],
            stairs: vec![StairFlight {
                lower: StoreyPosition {
                    point: from,
                    level: 0,
                },
                upper: StoreyPosition {
                    point: to,
                    level: 1,
                },
                treads: [a, b, c],
            }],
        };
        (plan, vec![dwelling])
    }

    fn local(self, point: Point) -> Point {
        local(self.origin, self.facing, point)
    }

    fn world(self, point: Point) -> Point {
        Point::new(
            self.origin.x + point.x,
            self.origin.y + point.y * self.facing,
        )
    }

    /// When a threshold opens onto the guard of the first tread, return
    /// the wall beside it to form a level approach from the stair foot.
    /// Keep the door and both landings at their original addresses.
    fn stair_return(self) -> Option<Point> {
        let Ground::Center {
            hall,
            living_door,
            guarded: true,
            ..
        } = self.ground
        else {
            return None;
        };
        (living_door == self.stair.y + 1).then(|| Point::new(hall - 1, self.stair.y))
    }

    fn ground_cell(self, p: Point) -> FloorCellKind {
        use FloorCellKind::{Door, Room, Wall};

        if p == self.entry {
            return Door;
        }
        if self.shape.exterior(p) {
            return Wall;
        }
        let depth = self.shape.body.max.y;
        let kitchen_in_wing = matches!(self.ground, Ground::Side { .. })
            && self
                .shape
                .wing
                .is_some_and(|wing| wing.max.x - wing.min.x >= 4);
        if p.y >= depth - 1 {
            let use_kind = if kitchen_in_wing {
                RoomKind::Kitchen
            } else {
                RoomKind::Storage
            };
            return wing_cell(self.shape, p, use_kind);
        }
        match self.ground {
            Ground::Center {
                hall,
                living_door,
                kitchen_door,
                ..
            } => {
                if p.x < hall - 1 {
                    Room(RoomKind::Living)
                } else if p.x == hall - 1 {
                    if self.stair_return() == Some(p) {
                        Room(RoomKind::Circulation)
                    } else {
                        portal(p.y == living_door)
                    }
                } else if p.x < hall + 2 {
                    Room(RoomKind::Circulation)
                } else if p.y == depth - 4 {
                    Wall
                } else if p.y > depth - 4 {
                    if p.x == hall + 2 {
                        portal(p.y == depth - 3)
                    } else {
                        Room(RoomKind::Bath)
                    }
                } else if p.x == hall + 2 {
                    portal(p.y == kitchen_door)
                } else {
                    Room(RoomKind::Kitchen)
                }
            }
            Ground::Side { division } => {
                if p.y == 1 {
                    Room(RoomKind::Circulation)
                } else if p.y == 2 {
                    portal(p.x == 1)
                } else if p.x <= 2 {
                    Room(RoomKind::Circulation)
                } else if p.x == 3 {
                    portal(p.y == 3 || p.y == division + 1)
                } else if p.y == division {
                    Wall
                } else if p.y < division {
                    Room(RoomKind::Living)
                } else if kitchen_in_wing {
                    Room(RoomKind::Bath)
                } else {
                    Room(RoomKind::Kitchen)
                }
            }
            Ground::Rear { cross_wall } => {
                if p.y == cross_wall {
                    portal(p.x == self.entry.x)
                } else if p.y < cross_wall {
                    Room(RoomKind::Living)
                } else if p.y == cross_wall + 1 || p.x <= 2 {
                    Room(RoomKind::Circulation)
                } else if p.x == 3 {
                    portal(p.y == cross_wall + 2 || p.y == depth - 3)
                } else if p.y == depth - 4 {
                    Wall
                } else if p.y < depth - 4 {
                    Room(RoomKind::Kitchen)
                } else {
                    Room(RoomKind::Bath)
                }
            }
        }
    }

    fn upper_cell(self, p: Point) -> FloorCellKind {
        use FloorCellKind::{Opening, Room, Wall};

        if self.upper.exterior(p) {
            return Wall;
        }
        if p.x == self.stair.x && (self.stair.y + 1..self.stair.y + 4).contains(&p.y) {
            return Opening;
        }
        if p.y >= self.shape.body.max.y - 1 && self.upper.wing.is_some() {
            return wing_cell(self.upper, p, RoomKind::Rest);
        }
        let landing = self.stair.y + 4;
        let division = (self.upper.body.min.y + self.upper.body.max.y) / 2;
        let partition = match self.ground {
            Ground::Center { hall, .. } => {
                if p.x < hall - 1 {
                    return Room(RoomKind::Rest);
                }
                if p.x == hall - 1 {
                    return portal(p.y == landing);
                }
                hall + 2
            }
            _ => 3,
        };
        if p.x < partition {
            Room(RoomKind::Circulation)
        } else if p.x == partition {
            portal(p.y == division - 1 || p.y == landing.max(division + 1))
        } else if p.y == division {
            Wall
        } else if p.y < division {
            Room(RoomKind::Bath)
        } else {
            Room(RoomKind::Rest)
        }
    }

    fn floor(self, footprint: &[Point], level: i8) -> FloorPlan {
        let mut cells = footprint
            .iter()
            .filter_map(|&point| {
                let p = self.local(point);
                let kind = if level == 0 {
                    self.ground_cell(p)
                } else if self.upper.contains(p) {
                    self.upper_cell(p)
                } else {
                    return None;
                };
                Some(FloorCell { point, kind })
            })
            .collect::<Vec<_>>();
        cells.sort_unstable_by_key(|cell| cell.point);
        FloorPlan {
            edges: self
                .stair_return()
                .filter(|_| level == 0)
                .map(|p| {
                    FloorEdge::new(
                        self.world(p),
                        self.world(offset(p, -1, 0)),
                        FloorEdgeKind::Wall,
                    )
                })
                .into_iter()
                .collect(),
            level,
            cells,
            props: Vec::new(),
        }
    }

    fn furnish(self, floor: &mut FloorPlan) {
        for (room, role) in [
            (RoomKind::Living, PropRole::Table),
            (RoomKind::Kitchen, PropRole::Counter),
            (RoomKind::Rest, PropRole::Cot),
            (RoomKind::Bath, PropRole::Shelf),
            (RoomKind::Storage, PropRole::Shelf),
        ] {
            let role_key = (role as u64).wrapping_mul(0x67eb_16f1_d906_325b);
            let point = floor
                .cells
                .iter()
                .filter_map(|cell| {
                    (cell.kind == FloorCellKind::Room(room)
                        && self.local(cell.point) != self.service
                        && fixture_fits(floor, cell.point))
                    .then_some(cell.point)
                })
                .min_by_key(|point| {
                    (
                        sample(self.furnishing_key, role_key, point.x, point.y),
                        *point,
                    )
                });
            if let Some(point) = point {
                floor.props.push(PropSlot {
                    point,
                    role,
                    facing: if self.facing > 0 { 0 } else { 2 },
                });
            }
        }
    }
}

fn local(origin: Point, facing: i32, point: Point) -> Point {
    Point::new(point.x - origin.x, (point.y - origin.y) * facing)
}

fn rect(left: i32, front: i32, right: i32, back: i32) -> Rect {
    Rect {
        min: Point::new(left, front),
        max: Point::new(right, back),
    }
}

fn offset(point: Point, x: i32, y: i32) -> Point {
    Point::new(point.x + x, point.y + y)
}

fn portal(opening: bool) -> FloorCellKind {
    if opening {
        FloorCellKind::Door
    } else {
        FloorCellKind::Wall
    }
}

fn wing_cell(shape: Shape, local: Point, room: RoomKind) -> FloorCellKind {
    if local.y == shape.body.max.y - 1 {
        portal(shape.wing_portal() == Some(local))
    } else {
        FloorCellKind::Room(room)
    }
}

fn fixture_fits(floor: &FloorPlan, point: Point) -> bool {
    let occupied = |p| floor.props.iter().any(|prop| prop.point == p);
    let mut exit = None;
    if occupied(point) {
        return false;
    }
    for (dx, dy) in SIDES {
        let next = offset(point, dx, dy);
        match floor.cell(next) {
            // Leave the immediate door approaches free.
            Some(FloorCellKind::Door) => return false,
            Some(FloorCellKind::Room(_))
                if !occupied(next) && floor.edge_between(point, next).is_none() =>
            {
                let Some((px, py)) = exit.replace((dx, dy)) else {
                    continue;
                };
                // A corner fixture is safe only if both adjoining tiles
                // retain the walkable diagonal around it.
                let around = offset(point, dx + px, dy + py);
                if px * dx + py * dy != 0
                    || occupied(around)
                    || !matches!(floor.cell(around), Some(FloorCellKind::Room(_)))
                    || floor.edge_between(around, next).is_some()
                    || floor.edge_between(around, offset(point, px, py)).is_some()
                {
                    return false;
                }
            }
            _ => {}
        }
    }
    // At least one entrance remains to interact with the fixture.
    exit.is_some()
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, VecDeque};

    use crate::regional::{
        PCG_V2_REGION_GENERATOR_VERSION as V2, REGION_GENERATOR_VERSION as ARCHIVE,
    };
    use crate::{
        district::District,
        region::{Settlement, SettlementKind},
    };

    use super::*;

    #[test]
    fn three_families_keep_their_entrance_and_differ_in_rooms_and_upper_coverage() {
        for facing in [-1, 1] {
            for wing in [false, true] {
                let lot = lot(12, 17, facing, wing);
                let mut families = BTreeSet::new();
                let mut masks = BTreeSet::new();
                let mut closed_regions = BTreeSet::new();
                for seed in 0..24 {
                    let layout = DetachedLayout::fit(seed, V2, lot, None).unwrap();
                    assert_eq!(DetachedLayout::fit(seed, V2, lot, None), Some(layout));
                    let (building, dwelling) = verify_layout(lot, layout);
                    if families.insert(layout.family()) {
                        let lower = building.floor(0).unwrap();
                        let upper = building.floor(1).unwrap();
                        assert!(
                            lower
                                .cells
                                .iter()
                                .any(|cell| cell.point.chunk() != lot.door.chunk())
                        );
                        assert!(
                            masks.insert(
                                upper
                                    .cells
                                    .iter()
                                    .map(|cell| cell.point)
                                    .collect::<Vec<_>>()
                            )
                        );
                        let common = walk(&building, lower, lot.door, |door| door == lot.door);
                        let reaches_living = common.iter().any(|&point| {
                            lower.cell(point) == Some(FloorCellKind::Room(RoomKind::Living))
                        });
                        let reaches_stair = common.contains(&building.stairs[0].lower.point);
                        assert!(closed_regions.insert((reaches_living, reaches_stair)));
                        assert_eq!(
                            dwelling[0].entrance,
                            StoreyPosition {
                                point: lot.door,
                                level: 0
                            }
                        );
                    }
                }
                assert_eq!(families.len(), 3);
            }
        }
    }

    #[test]
    fn a_lounge_door_beside_a_flight_has_a_level_approach_and_still_closes() {
        for facing in [-1, 1] {
            for depth in [11, 14, 17] {
                let lot = lot(12, depth, facing, true);
                let mut returns = BTreeSet::new();
                for seed in 0..16 {
                    let layout =
                        DetachedLayout::fit(seed, V2, lot, Some(DetachedHouseFamily::CenterHall))
                            .unwrap();
                    let Ground::Center {
                        hall, living_door, ..
                    } = layout.ground
                    else {
                        panic!("center hall fits the lot");
                    };
                    returns.insert(layout.stair_return().is_some());
                    let door = layout.world(Point::new(hall - 1, living_door));
                    let (storeys, _) = verify_layout(lot, layout);
                    for plan in [&storeys, &storeys.to_thin_edge_topology()] {
                        let floor = plan.floor(0).unwrap();
                        let step = plan.stairs[0].treads[0];
                        let landing = plan.stairs[0].lower.point;
                        let lounge = layout.world(Point::new(hall - 2, living_door));
                        assert_eq!(floor.cell(door), Some(FloorCellKind::Door));
                        let closed = walk(plan, floor, lot.door, |p| p != door);
                        assert!(closed.contains(&landing));
                        assert!(!closed.contains(&lounge));
                        let open = walk(plan, floor, landing, |_| true);
                        assert!(open.contains(&lounge));
                        if let Some(p) = layout.stair_return() {
                            let p = layout.world(p);
                            let archived = DetachedLayout::fit(
                                seed,
                                ARCHIVE,
                                lot,
                                Some(DetachedHouseFamily::CenterHall),
                            )
                            .unwrap();
                            assert_eq!(archived.feature(p), Some(Feature::Wall));
                            assert_eq!(archived.feature(door), Some(Feature::Door));
                            assert!(closed.contains(&p));
                            assert!(plan.connected_on(floor, landing, p));
                            assert!(plan.connected_on(floor, p, door));
                            assert!(plan.stair_side_blocks(step, door, 0));
                        }
                    }
                }
                assert_eq!(returns.len(), 2);
            }
        }
    }

    #[test]
    fn narrow_signed_lots_fit_a_side_passage_or_rear_stair_and_leave_small_lots_to_fallback() {
        for facing in [-1, 1] {
            for wing in [false, true] {
                let lot = lot(7, 11, facing, wing);
                for seed in 0..16 {
                    let layout = DetachedLayout::fit(seed, V2, lot, None).unwrap();
                    assert_ne!(layout.family(), DetachedHouseFamily::CenterHall);
                    verify_layout(lot, layout);
                }
                assert_eq!(
                    DetachedLayout::fit(42, V2, lot, Some(DetachedHouseFamily::CenterHall))
                        .unwrap()
                        .family(),
                    DetachedHouseFamily::SideHallWing,
                );
            }
        }
        assert!(DetachedLayout::fit(42, V2, lot(6, 12, 1, false), None).is_none());
        assert!(DetachedLayout::fit(42, V2, lot(10, 10, -1, false), None).is_none());
    }

    #[test]
    fn fitted_families_cover_most_sampled_two_storey_metro_parcels() {
        let mut proposals = 0;
        let mut fitted = 0;
        let mut families = BTreeSet::new();
        for seed in [42, 731, 20261117] {
            let district = District::new(seed, anchor());
            for y in -5..=5 {
                for x in -5..=5 {
                    for lot in district.lots(district.block(Point::new(x, y))) {
                        if lot.kind != BuildingKind::House || lot.storeys != 2 {
                            continue;
                        }
                        proposals += 1;
                        if let Some(layout) = DetachedLayout::fit(seed, V2, lot, None) {
                            fitted += 1;
                            families.insert(layout.family());
                            if fitted % 21 == 0 {
                                verify_layout(lot, layout);
                            }
                        }
                    }
                }
            }
        }
        assert!(proposals >= 100);
        assert!(fitted * 10 >= proposals * 8, "{fitted} of {proposals}");
        assert_eq!(families.len(), 3);
    }

    fn verify_layout(
        lot: BuildingLot,
        layout: DetachedLayout,
    ) -> (BuildingStoreys, Vec<DwellingPlan>) {
        let mut ground = lot.plan();
        let (building, dwellings) = layout.finish(&mut ground);
        let lower = building.floor(0).unwrap();
        let upper = building.floor(1).unwrap();
        let stair = building.stairs[0];
        assert_eq!(building.id, ground.id);
        assert_eq!(lower.cells.len(), ground.tiles.len());
        assert!(
            lower
                .cells
                .iter()
                .all(|cell| ground.tiles.contains(&cell.point))
        );
        assert!(
            upper
                .cells
                .iter()
                .all(|cell| lower.cell(cell.point).is_some())
        );
        assert_eq!(layout.feature(lot.door), Some(Feature::Door));
        assert!(matches!(
            lower.cell(lot.service),
            Some(FloorCellKind::Room(_))
        ));
        assert!(lower.props.iter().all(|slot| slot.point != lot.service));
        assert!(lower.cells.iter().all(|&cell| match cell.kind {
            FloorCellKind::Wall => layout.feature(cell.point) == Some(Feature::Wall),
            FloorCellKind::Door => layout.feature(cell.point) == Some(Feature::Door),
            FloorCellKind::Room(kind) =>
                layout.feature(cell.point).is_none() && layout.room(cell.point) == kind,
            FloorCellKind::Opening => false,
        }));
        assert_eq!(building.stair_at(stair.lower, true), Some(stair.upper));
        assert_eq!(building.stair_at(stair.upper, false), Some(stair.lower));
        for floor in [lower, upper] {
            for cell in floor
                .cells
                .iter()
                .filter(|cell| cell.kind == FloorCellKind::Room(RoomKind::Bath))
            {
                assert!(
                    walk(&building, floor, cell.point, |_| false)
                        .iter()
                        .all(|&point| {
                            floor.cell(point) == Some(FloorCellKind::Room(RoomKind::Bath))
                        })
                );
            }
        }
        assert!(
            stair
                .treads
                .iter()
                .all(|&point| upper.cell(point) == Some(FloorCellKind::Opening))
        );
        let lower_walk = check_walk(&building, lower, lot.door);
        assert!(lower_walk.contains(&stair.lower.point));
        check_walk(&building, upper, stair.upper.point);
        let landing = walk(&building, upper, stair.upper.point, |_| false);
        assert!(upper.cells.iter().any(|&cell| {
            cell.kind == FloorCellKind::Door
                && SIDES
                    .iter()
                    .any(|&(dx, dy)| landing.contains(&offset(cell.point, dx, dy)))
                && SIDES.iter().any(|&(dx, dy)| {
                    upper.cell(offset(cell.point, dx, dy))
                        == Some(FloorCellKind::Room(RoomKind::Rest))
                })
        }));
        assert!(lower.props.iter().any(|slot| slot.role == PropRole::Table));
        assert!(
            lower
                .props
                .iter()
                .any(|slot| slot.role == PropRole::Counter)
        );
        assert!(upper.props.iter().any(|slot| slot.role == PropRole::Cot));
        (building, dwellings)
    }

    fn check_walk(plan: &BuildingStoreys, floor: &FloorPlan, start: Point) -> BTreeSet<Point> {
        let reached = walk(plan, floor, start, |_| true);
        let walkable = floor
            .cells
            .iter()
            .filter_map(|cell| {
                (cell.kind.walkable() && !floor.props.iter().any(|prop| prop.point == cell.point))
                    .then_some(cell.point)
            })
            .collect();
        assert_eq!(reached, walkable);
        reached
    }

    fn walk(
        plan: &BuildingStoreys,
        floor: &FloorPlan,
        start: Point,
        door_open: impl Fn(Point) -> bool,
    ) -> BTreeSet<Point> {
        let mut seen = BTreeSet::new();
        let mut queue = VecDeque::from([start]);
        while let Some(point) = queue.pop_front() {
            let walkable = floor.cell(point).is_some_and(|kind| {
                matches!(kind, FloorCellKind::Room(_))
                    || (kind == FloorCellKind::Door && door_open(point))
            });
            if walkable && !floor.props.iter().any(|prop| prop.point == point) && seen.insert(point)
            {
                queue.extend(
                    SIDES
                        .map(|(dx, dy)| offset(point, dx, dy))
                        .into_iter()
                        .filter(|&q| plan.connected_on(floor, point, q)),
                );
            }
        }
        seen
    }

    fn anchor() -> Settlement {
        Settlement {
            id: 43,
            center: Point::new(0, 0),
            kind: SettlementKind::Metro,
            radius: 4_000,
        }
    }

    fn lot(width: i32, depth: i32, facing: i32, wing: bool) -> BuildingLot {
        let district = District::new(42, anchor());
        let mut lot = district.lots(district.block(Point::new(0, 0)))[0];
        let min = Point::new(-4, -30);
        let max = Point::new(min.x + width, min.y + depth);
        lot.body = Rect { min, max };
        lot.kind = BuildingKind::House;
        lot.storeys = 2;
        lot.facing = facing;
        let (front, rear) = if facing > 0 {
            (min.y, max.y - 1)
        } else {
            (max.y - 1, min.y)
        };
        lot.door = Point::new(lot.body.center().x, front);
        lot.service = Point::new(lot.door.x + 1, rear - facing * 2);
        lot.wing = wing.then(|| {
            let back = rear + facing * 4;
            rect(
                min.x + 1,
                rear.min(back),
                lot.door.x + 1,
                rear.max(back) + 1,
            )
        });
        lot
    }
}
