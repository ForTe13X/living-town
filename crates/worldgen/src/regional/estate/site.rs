//! Original employment plots and detached building programs.

mod mezzanine;

use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind, sample,
    storeys::{BuildingStoreys, FloorCell, FloorCellKind, FloorPlan},
};

use super::{EstateBand, EstateRoadSource};

const CAMPUS: u64 = 0x3b2e_b1ab_942c_58a7;
const NEIGHBORS: [(i32, i32); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
const YARD_FRONT: i32 = 10;
pub(super) const DRIVE_WIDTH: i32 = 2;

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum EstateBuildingKind {
    Warehouse,
    Workshop,
    Office,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EstateTile {
    Drive,
    Yard,
    Parking,
    Walk,
    Lawn,
    Planting,
    Wall,
    Door,
    Room(RoomKind),
}

/// A detached workplace with an independently usable personnel entrance.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct EstateBuilding {
    pub id: Point,
    pub kind: EstateBuildingKind,
    pub loading_door: Option<Point>,
    pub stockroom_door: Option<Point>,
    origin: Point,
    pub forward: [i32; 2],
    width: i32,
    depth: i32,
    notch: bool,
    mezzanine: bool,
}

impl EstateBuilding {
    pub(in crate::regional) fn new(
        kind: EstateBuildingKind,
        origin: Point,
        forward: [i32; 2],
        width: i32,
        depth: i32,
        notch: bool,
    ) -> Self {
        let mut building = Self {
            id: origin,
            kind,
            loading_door: None,
            stockroom_door: None,
            origin,
            forward,
            width,
            depth,
            notch,
            mezzanine: false,
        };
        building.id = building.world(building.door_x(), 0);
        match kind {
            EstateBuildingKind::Warehouse => {
                building.loading_door = Some(building.world(4, 0));
                building.stockroom_door = Some(building.world(width / 2, depth - 8));
            }
            EstateBuildingKind::Workshop if width > 10 => {
                building.stockroom_door = Some(building.world(width - 6, depth / 2));
            }
            _ => {}
        }
        building
    }

    fn door_x(self) -> i32 {
        match self.kind {
            EstateBuildingKind::Warehouse => self.width - 4,
            EstateBuildingKind::Workshop => self.width / 2 - 1,
            EstateBuildingKind::Office => self.width / 2,
        }
    }

    fn world(self, x: i32, y: i32) -> Point {
        orient(self.origin, self.forward, x, y)
    }

    fn local(self, point: Point) -> (i32, i32) {
        relative(self.origin, self.forward, point)
    }

    fn contains_local(self, x: i32, y: i32) -> bool {
        (0..self.width).contains(&x)
            && (0..self.depth).contains(&y)
            && !(self.notch && x >= self.width - 3 && y >= self.depth - 4)
    }

    pub fn contains(self, point: Point) -> bool {
        let (x, y) = self.local(point);
        self.contains_local(x, y)
    }

    pub const fn has_mezzanine(self) -> bool {
        self.mezzanine
    }

    fn grade(self, x: i32, y: i32) -> FloorCellKind {
        use FloorCellKind::{Door, Room, Wall};
        use RoomKind::{Bath, Circulation, Meeting, Staff, Storage, Workshop};

        if y == 0 && (x == self.door_x() || (self.kind == EstateBuildingKind::Warehouse && x == 4))
        {
            return Door;
        }
        if NEIGHBORS
            .into_iter()
            .any(|(dx, dy)| !self.contains_local(x + dx, y + dy))
        {
            return Wall;
        }
        match self.kind {
            EstateBuildingKind::Warehouse => {
                let partition = self.depth - 8;
                if y == partition {
                    if x == self.width / 2 { Door } else { Wall }
                } else if y < partition {
                    Room(Workshop)
                } else {
                    Room(Storage)
                }
            }
            EstateBuildingKind::Workshop => {
                if self.stockroom_door.is_none() {
                    return Room(Storage);
                }
                let partition = self.width - 6;
                if x == partition {
                    if y == self.depth / 2 { Door } else { Wall }
                } else if x < partition {
                    Room(Workshop)
                } else {
                    Room(Storage)
                }
            }
            EstateBuildingKind::Office => {
                let hall = self.door_x();
                let wet_wall = self.depth - 4;
                if x == hall {
                    Room(Circulation)
                } else if x == hall - 1 {
                    if y == 3 || y == wet_wall + 1 {
                        Door
                    } else {
                        Wall
                    }
                } else if x == hall + 1 {
                    if y == 3 { Door } else { Wall }
                } else if x > hall {
                    Room(Meeting)
                } else if y == wet_wall {
                    Wall
                } else if y < wet_wall {
                    Room(Staff)
                } else {
                    Room(Bath)
                }
            }
        }
    }

    fn fixture(self, x: i32, y: i32) -> Option<PropSlot> {
        let last_x = self.width - 2;
        let back = self.depth - 2;
        let role = match self.grade(x, y) {
            FloorCellKind::Room(RoomKind::Workshop)
                if x == 1 && (3..back).contains(&y) && y % 5 <= 1 =>
            {
                PropRole::Counter
            }
            FloorCellKind::Room(RoomKind::Workshop)
                if self.kind == EstateBuildingKind::Warehouse
                    && x == last_x
                    && matches!(y, 5 | 8) =>
            {
                PropRole::Table
            }
            FloorCellKind::Room(RoomKind::Storage)
                if y == back && (x % 5 != 0 || self.kind == EstateBuildingKind::Workshop) =>
            {
                PropRole::Shelf
            }
            FloorCellKind::Room(RoomKind::Staff) if (x, y) == (1, 3) => PropRole::Counter,
            FloorCellKind::Room(RoomKind::Staff) if (x, y) == (1, 4) => PropRole::Shelf,
            FloorCellKind::Room(RoomKind::Meeting) if (x, y) == (last_x, 4) => PropRole::Table,
            FloorCellKind::Room(RoomKind::Meeting) if x == last_x && matches!(y, 3 | 5) => {
                PropRole::Chair
            }
            FloorCellKind::Room(RoomKind::Bath) if (x, y) == (1, back) => PropRole::Counter,
            FloorCellKind::Room(RoomKind::Bath) if (x, y) == (2, back) => PropRole::Chair,
            _ => return None,
        };
        Some(PropSlot {
            point: self.world(x, y),
            role,
            facing: self.facing(),
        })
    }

    fn facing(self) -> u8 {
        match self.forward {
            [0, 1] => 0,
            [-1, 0] => 1,
            [0, -1] => 2,
            _ => 3,
        }
    }

    fn blocks_ground(self, point: Point) -> bool {
        let (x, y) = self.local(point);
        self.fixture(x, y).is_some()
    }

    pub fn plan(self) -> BuildingPlan {
        let mut cells = Vec::new();
        let mut props = Vec::new();
        for y in 0..self.depth {
            for x in 0..self.width {
                if !self.contains_local(x, y) {
                    continue;
                }
                cells.push(FloorCell {
                    point: self.world(x, y),
                    kind: self.grade(x, y),
                });
                props.extend(self.fixture(x, y));
            }
        }
        cells.sort_unstable_by_key(|cell| cell.point);
        let mut tiles: Vec<_> = cells.iter().map(|cell| cell.point).collect();
        tiles.sort_unstable_by_key(|p| (p.y, p.x));
        let mut room_tiles: Vec<_> = cells
            .iter()
            .filter_map(|cell| {
                let kind = match cell.kind {
                    FloorCellKind::Room(kind) => kind,
                    FloorCellKind::Door => RoomKind::Circulation,
                    _ => return None,
                };
                Some((cell.point, kind))
            })
            .collect();
        room_tiles.sort_unstable_by_key(|(p, _)| (p.y, p.x));
        let mut floors = vec![FloorPlan {
            edges: Vec::new(),
            level: 0,
            cells,
            props: props.clone(),
        }];
        let mut stairs = Vec::new();
        if self.has_mezzanine() {
            let (upper, stair) = self.mezzanine();
            floors.push(upper);
            stairs.push(stair);
        }
        BuildingPlan {
            id: self.id,
            kind: BuildingKind::Workshop,
            door: self.id,
            supply: self.world(self.door_x(), 1),
            storeys: floors.len() as u8,
            tiles,
            room_tiles,
            props,
            resolved_storeys: Some(Box::new(BuildingStoreys {
                upper_home: Default::default(),
                lodging: Default::default(),
                kitchen_runs: Default::default(),
                domestic_rooms: Default::default(),
                seating: Default::default(),
                id: self.id,
                floors,
                stairs,
            })),
            dwellings: Vec::new(),
            detached_family: None,
            storefront: None,
        }
    }

    pub fn bounds(self) -> (Point, Point) {
        bounds(
            self.origin,
            self.forward,
            (0, 0),
            (self.width - 1, self.depth - 1),
        )
    }
}

/// A group of workplaces sharing one publicly connected yard and parking area.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct EmploymentEstate {
    pub id: Point,
    pub junction: Point,
    pub access: Point,
    pub apron: Point,
    pub parking: Point,
    pub forward: [i32; 2],
    pub min: Point,
    /// Exclusive upper bound for the estate, including its drive.
    pub max: Point,
    pub settlement: u32,
    pub source: EstateRoadSource,
    pub band: EstateBand,
    pub buildings: [EstateBuilding; 3],
    half_width: i32,
    back: i32,
    yard_back: i32,
    shoulder: [i32; 5],
    road_center: Point,
}

impl EmploymentEstate {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        seed: u64,
        junction: Point,
        road_center: Point,
        access: Point,
        forward: [i32; 2],
        shoulder: [i32; 5],
        settlement: u32,
        source: EstateRoadSource,
        band: EstateBand,
    ) -> Self {
        use EstateBuildingKind::{Office, Warehouse, Workshop};

        let roll = sample(seed, CAMPUS, access.x, access.y);
        let half_width = 33 + (roll % 7) as i32;
        let hall_front = 33 + ((roll >> 9) % 5) as i32;
        let workshop_front = hall_front + 2 + ((roll >> 16) % 5) as i32;
        let hall_depth = 24 + ((roll >> 21) % 8) as i32;
        let small = (roll >> 43) % 100 < 36;
        let (workshop_width, workshop_depth) = if small {
            (7 + ((roll >> 25) % 3) as i32, 7 + ((roll >> 28) % 2) as i32)
        } else {
            (half_width - 10, 17 + ((roll >> 28) % 8) as i32)
        };
        let office_depth = 11 + ((roll >> 32) % 3) as i32;
        let world = |x, y| orient(access, forward, x, y);
        let mut warehouse = EstateBuilding::new(
            Warehouse,
            world(-half_width + 5, hall_front),
            forward,
            half_width - 9,
            hall_depth,
            roll & (1 << 40) != 0,
        );
        warehouse.mezzanine = (roll >> 50) % 100 < 62;
        let workshop = EstateBuilding::new(
            Workshop,
            world(5, workshop_front),
            forward,
            workshop_width,
            workshop_depth,
            !small && roll & (1 << 41) != 0,
        );
        let office = EstateBuilding::new(
            Office,
            world(9, YARD_FRONT + 3),
            forward,
            half_width - 15,
            office_depth,
            false,
        );
        let back = (hall_front + hall_depth).max(workshop_front + workshop_depth) + 4;
        let y_min = shoulder.into_iter().min().unwrap_or(0) + 1;
        let (min, max) = bounds(access, forward, (-half_width, y_min), (half_width, back));
        let apron = world(0, 28);
        Self {
            id: apron,
            junction,
            access,
            apron,
            parking: world(-half_width + 9, YARD_FRONT + 7),
            forward,
            min,
            max,
            settlement,
            source,
            band,
            buildings: [warehouse, workshop, office],
            half_width,
            back,
            yard_back: workshop_front + 5,
            shoulder,
            road_center,
        }
    }

    pub fn tile(self, point: Point) -> Option<EstateTile> {
        use EstateTile::{Door, Drive, Lawn, Parking, Planting, Room, Walk, Wall, Yard};
        if !within(point, self.min, self.max) {
            return None;
        }
        let (x, y) = relative(self.access, self.forward, point);
        if let Some(building) = self.building_at(point) {
            let (x, y) = building.local(point);
            return Some(match building.grade(x, y) {
                FloorCellKind::Door => Door,
                FloorCellKind::Wall => Wall,
                FloorCellKind::Room(kind) => Room(kind),
                FloorCellKind::Opening => unreachable!("estate buildings are single storey"),
            });
        }
        if y < YARD_FRONT {
            return (x.abs() <= DRIVE_WIDTH && y > self.shoulder[(x + DRIVE_WIDTH) as usize])
                .then_some(Drive);
        }
        if x < -5 && x > -self.half_width + 3 && (YARD_FRONT + 3..=22).contains(&y) {
            return Some(Parking);
        }
        let office_axis = relative(self.access, self.forward, self.buildings[2].id).0;
        if x >= 3 && x <= office_axis && (11..=12).contains(&y) {
            return Some(Walk);
        }
        if (x.abs() <= 4 && y <= self.yard_back)
            || (x.abs() < self.half_width - 4 && (23..=self.yard_back).contains(&y))
        {
            return Some(Yard);
        }
        if (x.abs() == self.half_width - 2 || y == self.back - 1) && (x + 2 * y).rem_euclid(9) == 0
        {
            return Some(Planting);
        }
        Some(Lawn)
    }

    pub fn tiles(self) -> impl Iterator<Item = (Point, EstateTile)> {
        (self.min.y..self.max.y).flat_map(move |y| {
            (self.min.x..self.max.x).filter_map(move |x| {
                let point = Point::new(x, y);
                self.tile(point).map(|role| (point, role))
            })
        })
    }

    pub fn building_at(self, point: Point) -> Option<EstateBuilding> {
        self.buildings
            .into_iter()
            .find(|building| building.contains(point))
    }

    /// Existing public road from the junction center to the driveway mouth.
    pub fn road_approach(self) -> Vec<Point> {
        let mut route = Vec::new();
        super::append_route(
            [
                (self.junction, self.road_center),
                (self.road_center, self.access),
            ]
            .into_iter(),
            &mut route,
            usize::MAX,
        );
        route
    }

    pub(in crate::regional) fn blocks_ground(self, point: Point) -> bool {
        self.building_at(point)
            .is_some_and(|building| building.blocks_ground(point))
    }
}

fn orient(origin: Point, [dx, dy]: [i32; 2], x: i32, y: i32) -> Point {
    Point::new(origin.x + x * dy + y * dx, origin.y - x * dx + y * dy)
}

fn relative(origin: Point, [dx, dy]: [i32; 2], point: Point) -> (i32, i32) {
    let x = point.x - origin.x;
    let y = point.y - origin.y;
    (x * dy - y * dx, x * dx + y * dy)
}

fn bounds(
    origin: Point,
    forward: [i32; 2],
    (left, front): (i32, i32),
    (right, back): (i32, i32),
) -> (Point, Point) {
    let a = orient(origin, forward, left, front);
    let b = orient(origin, forward, right, back);
    (
        Point::new(a.x.min(b.x), a.y.min(b.y)),
        Point::new(a.x.max(b.x) + 1, a.y.max(b.y) + 1),
    )
}

pub(super) fn within(point: Point, min: Point, max: Point) -> bool {
    (min.x..max.x).contains(&point.x) && (min.y..max.y).contains(&point.y)
}
