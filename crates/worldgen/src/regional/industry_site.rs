//! Original industrial parcels with separate vehicle and personnel circulation.

use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind, sample,
    storeys::{BuildingStoreys, FloorCell, FloorCellKind, FloorPlan, StairFlight, StoreyPosition},
};

mod factory;
pub use factory::{FactoryDepartment, FactoryMachine, FactoryMachineKind, FactorySector};
mod workcells;
pub use workcells::{FactorySupport, FactorySupportKind, FactoryWorkcell};
mod gallery;
pub use gallery::MillGallery;
mod corrugated;
mod warehouse;
pub use warehouse::{StockistEquipment, StockistZone};

const SITE: u64 = 0xaf28_7303_b847_cae1;
const LOAD_X: i32 = -5;
const MEZZANINE_LEFT: i32 = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum IndustryKind {
    Warehouse,
    Fabrication,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IndustryTile {
    Drive,
    Yard,
    Pallets,
    Wall,
    Door,
    Room(RoomKind),
}

/// A shore- and road-agnostic site proposal. The grade mask starts one
/// tile inside the lot from the connecting road and ends at the rear wall.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct IndustrialSite {
    /// Personnel entry and stable building ID.
    pub id: Point,
    pub access: Point,
    pub apron: Point,
    pub loading_door: Point,
    pub stockroom_door: Point,
    pub min: Point,
    pub max: Point,
    /// Cardinal direction from the road into the lot.
    pub forward: [i32; 2],
    pub kind: IndustryKind,
    pub factory: Option<FactorySector>,
    has_mill_gallery: bool,
    pub wide_loading_dock: bool,
    workcell_supports: Option<[[Option<workcells::SupportCell>; 2]; 3]>,
    fitted_warehouse: bool,
    steel_stockist: bool,
    corrugated: Option<corrugated::CorrugatedFit>,
    half_width: i32,
    half_drive: i32,
    lead: i32,
    front: i32,
    back: i32,
    stock_front: i32,
    stock_right: i32,
}

impl IndustrialSite {
    pub(crate) fn new(seed: u64, access: Point, forward: [i32; 2], lead: i32) -> Option<Self> {
        if !(8..=26).contains(&lead) {
            return None;
        }
        Self::fit_drive(seed, access, forward, lead)
    }

    fn fit_drive(seed: u64, access: Point, forward: [i32; 2], lead: i32) -> Option<Self> {
        if !access.in_bounds()
            || !matches!(forward, [1, 0] | [0, 1] | [-1, 0] | [0, -1])
            || !(8..=112).contains(&lead)
        {
            return None;
        }
        let roll = sample(seed, SITE, access.x, access.y);
        let half_width = 13 + ((roll >> 2) % 3) as i32;
        let front = lead + 7 + ((roll >> 7) % 3) as i32;
        let back = front + 17 + ((roll >> 13) % 8) as i32;
        let mut site = Self {
            id: access,
            access,
            apron: access,
            loading_door: access,
            stockroom_door: access,
            min: access,
            max: access,
            forward,
            factory: None,
            has_mill_gallery: false,
            wide_loading_dock: false,
            workcell_supports: None,
            fitted_warehouse: false,
            steel_stockist: false,
            corrugated: None,
            kind: if roll & 1 == 0 {
                IndustryKind::Warehouse
            } else {
                IndustryKind::Fabrication
            },
            half_width,
            half_drive: 1 + ((roll >> 5) & 1) as i32,
            lead,
            front,
            back,
            stock_front: back - 6 - ((roll >> 20) % 3) as i32,
            stock_right: -2 - ((roll >> 24) % 3) as i32,
        };
        site.id = site.world(site.personnel_x(), front);
        site.apron = site.world(0, lead);
        site.loading_door = site.world(LOAD_X, front);
        site.stockroom_door = site.world(site.stock_right - 3, site.stock_front);
        let a = site.world(-half_width, 1);
        let b = site.world(half_width, back);
        site.min = Point::new(a.x.min(b.x), a.y.min(b.y));
        let last = Point::new(a.x.max(b.x), a.y.max(b.y));
        if !site.min.in_bounds() || !last.in_bounds() {
            return None;
        }
        site.max = Point::new(last.x + 1, last.y + 1);
        Some(site)
    }

    pub(super) fn frontage(self, lateral: i32, row: i32) -> Point {
        self.world(lateral, self.front + row)
    }

    pub(super) fn half_width(self) -> i32 {
        self.half_width
    }

    pub(super) fn machine_shop_dispatch(self) -> Point {
        self.world(5 - self.half_width, self.back - 3)
    }

    pub(super) fn depot(self) -> bool {
        self.lead > 26
    }

    pub(super) fn deeper(self, seed: u64, extra: i32) -> Option<Self> {
        let mut site = Self::fit_drive(seed, self.access, self.forward, self.lead + extra)?;
        site.factory = self.factory;
        site.wide_loading_dock = self.wide_loading_dock;
        site.fit_mill_gallery();
        site.mill_gallery().is_some().then_some(site)
    }

    pub fn tile(self, point: Point) -> Option<IndustryTile> {
        use IndustryTile::{Door, Drive, Pallets, Room, Wall, Yard};

        if point.x < self.min.x
            || point.x >= self.max.x
            || point.y < self.min.y
            || point.y >= self.max.y
        {
            return None;
        }
        let (x, y) = self.local(point);
        if y >= self.front {
            return Some(match self.grade(x, y) {
                FloorCellKind::Wall => Wall,
                FloorCellKind::Door => Door,
                FloorCellKind::Room(room) => Room(room),
                FloorCellKind::Opening => unreachable!("industrial grade has no openings"),
            });
        }
        if y <= self.lead && x.abs() <= self.half_drive {
            return Some(Drive);
        }
        let bevel = (self.lead + 2 - y).max(0);
        if y < self.lead || x.abs() > self.half_width - bevel {
            return None;
        }
        if x.abs() == self.half_width - 2 && (y == self.lead + 2 || y == self.front - 2) {
            Some(Pallets)
        } else {
            Some(Yard)
        }
    }

    pub fn tiles(self) -> impl Iterator<Item = (Point, IndustryTile)> {
        (self.min.y..self.max.y).flat_map(move |y| {
            (self.min.x..self.max.x).filter_map(move |x| {
                let point = Point::new(x, y);
                self.tile(point).map(|tile| (point, tile))
            })
        })
    }

    pub(crate) fn blocks_ground(self, point: Point) -> bool {
        match self.tile(point) {
            Some(IndustryTile::Room(_)) => {
                let (x, y) = self.local(point);
                self.grade_slot(x, y).is_some()
            }
            Some(IndustryTile::Pallets) => true,
            _ => false,
        }
    }

    pub fn plan(self) -> BuildingPlan {
        let ground = self.floor(0);
        let mut tiles = ground
            .cells
            .iter()
            .map(|cell| cell.point)
            .collect::<Vec<_>>();
        tiles.sort_unstable_by_key(|point| (point.y, point.x));
        let mut room_tiles = ground
            .cells
            .iter()
            .filter_map(|cell| {
                let room = match cell.kind {
                    FloorCellKind::Room(room) => room,
                    FloorCellKind::Door => RoomKind::Circulation,
                    _ => return None,
                };
                Some((cell.point, room))
            })
            .collect::<Vec<_>>();
        room_tiles.sort_unstable_by_key(|(point, _)| (point.y, point.x));
        let props = ground.props.clone();
        let mut floors = vec![ground];
        let mut stairs = Vec::new();
        if let Some(gallery) = self.mill_gallery() {
            floors.extend([gallery.floor(1), gallery.floor(2)]);
            stairs.extend(gallery.stairs());
        } else if self.kind == IndustryKind::Fabrication {
            floors.push(self.floor(1));
            stairs.push(self.stair());
        }
        let storeys = floors.len() as u8;
        BuildingPlan {
            id: self.id,
            kind: BuildingKind::Workshop,
            storeys,
            door: self.id,
            supply: self.world(self.stock_right - 2, self.back - 2),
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

    fn local(self, point: Point) -> (i32, i32) {
        let dx = point.x - self.access.x;
        let dy = point.y - self.access.y;
        let [forward_x, forward_y] = self.forward;
        (
            dx * forward_y - dy * forward_x,
            dx * forward_x + dy * forward_y,
        )
    }

    fn world(self, x: i32, y: i32) -> Point {
        let [forward_x, forward_y] = self.forward;
        Point::new(
            self.access.x + x * forward_y + y * forward_x,
            self.access.y - x * forward_x + y * forward_y,
        )
    }

    fn personnel_x(self) -> i32 {
        self.half_width - 4
    }

    fn break_edge(self) -> (i32, i32) {
        (self.half_width - 8, self.back - 5)
    }

    fn is_loading_local_x(self, x: i32) -> bool {
        if self.wide_loading_dock {
            (x - LOAD_X).abs() <= 1
        } else {
            x == LOAD_X
        }
    }

    pub fn is_loading_door(self, point: Point) -> bool {
        if !self.wide_loading_dock {
            return point == self.loading_door;
        }
        let (x, y) = self.local(point);
        y == self.front && (x - LOAD_X).abs() <= 1
    }

    fn grade(self, x: i32, y: i32) -> FloorCellKind {
        use FloorCellKind::{Door, Room, Wall};

        if y == self.front && (x == self.personnel_x() || self.is_loading_local_x(x)) {
            return Door;
        }
        if x.abs() == self.half_width || y == self.front || y == self.back {
            return Wall;
        }
        if y >= self.stock_front && x <= self.stock_right {
            return if y == self.stock_front && x == self.stock_right - 3 {
                Door
            } else if y == self.stock_front || x == self.stock_right {
                Wall
            } else {
                Room(RoomKind::Storage)
            };
        }
        if self.kind == IndustryKind::Fabrication {
            let (left, front) = self.break_edge();
            if y >= front && x >= left {
                return if y == front && x == self.personnel_x() {
                    Room(RoomKind::Circulation)
                } else if y == front || x == left {
                    Wall
                } else if x - left >= 5 && y - front >= 3 {
                    Room(RoomKind::Bath)
                } else {
                    Room(RoomKind::Rest)
                };
            }
        }
        if self.corrugated_room(x, y) {
            return Room(RoomKind::Workshop);
        }
        if self.fitted_warehouse {
            return Room(if self.stockist_lane(x, y - self.front) {
                RoomKind::Circulation
            } else {
                RoomKind::Storage
            });
        }
        if y <= self.front + 2 || x == self.personnel_x() || x == LOAD_X {
            return Room(RoomKind::Circulation);
        }
        if let Some(sector) = self.factory {
            return self.factory_grade(sector, x, y);
        }
        Room(match self.kind {
            IndustryKind::Warehouse => RoomKind::Storage,
            IndustryKind::Fabrication => RoomKind::Workshop,
        })
    }

    fn grade_slot(self, x: i32, y: i32) -> Option<PropRole> {
        use PropRole::{Chair, Counter, Lamp, Shelf, Table};

        if self.corrugated_slot(x, y).is_some() || self.local_support(x, y).is_some() {
            return Some(PropRole::MachineFrame);
        }
        if y > self.stock_front && x < self.stock_right {
            return match (x + self.half_width, self.back - y) {
                (1 | 3 | 5, 1 | 3) => Some(Shelf),
                (6, 2) => Some(Lamp),
                _ => None,
            };
        }
        if self.fitted_warehouse {
            return self.stockist_slot(x, y - self.front).map(|(role, _)| role);
        }
        if self.kind == IndustryKind::Fabrication {
            let (left, front) = self.break_edge();
            if x > left && y > front {
                return match (x - left, y - front) {
                    (1, 2) => Some(Table),
                    (2, 2) => Some(Chair),
                    (5, 4) => Some(Counter),
                    (6, 4) => Some(Shelf),
                    (7, 4) => Some(Lamp),
                    _ => None,
                };
            }
        }
        if x == LOAD_X || x == self.personnel_x() {
            return None;
        }
        if let Some(sector) = self.factory {
            return self.factory_slot(sector, x, y);
        }
        match (self.kind, x, y - self.front) {
            (IndustryKind::Warehouse, -10 | -7 | -2 | 3 | 7 | 11, 4 | 6 | 8) => Some(Shelf),
            (IndustryKind::Warehouse, -11 | 11, 11) => Some(Table),
            (IndustryKind::Fabrication, -9 | -3 | 3, 4 | 7 | 10) => Some(Counter),
            (IndustryKind::Fabrication, -8 | -2 | 4, 4 | 7 | 10) => Some(Table),
            _ => None,
        }
    }

    fn mezzanine(self, x: i32, y: i32) -> FloorCellKind {
        use FloorCellKind::{Opening, Room, Wall};

        if x == MEZZANINE_LEFT || x == self.half_width || y == self.front + 6 || y == self.back {
            Wall
        } else if x == self.personnel_x() && (self.front + 9..=self.front + 11).contains(&y) {
            Opening
        } else if x == self.personnel_x() || y == self.front + 12 {
            Room(RoomKind::Circulation)
        } else if y >= self.back - 3 {
            Room(RoomKind::Storage)
        } else {
            Room(RoomKind::Workshop)
        }
    }

    fn floor(self, level: i8) -> FloorPlan {
        let (left, front) = if level == 0 {
            (-self.half_width, self.front)
        } else {
            (MEZZANINE_LEFT, self.front + 6)
        };
        let mut cells = Vec::new();
        let mut props = Vec::new();
        for y in front..=self.back {
            for x in left..=self.half_width {
                let point = self.world(x, y);
                let kind = if level == 0 {
                    self.grade(x, y)
                } else {
                    self.mezzanine(x, y)
                };
                cells.push(FloorCell { point, kind });
                if !matches!(kind, FloorCellKind::Room(_)) {
                    continue;
                }
                let role = if level == 0 {
                    self.grade_slot(x, y)
                } else {
                    match (x, y - self.front, self.back - y) {
                        (3, 7 | 9, _) => Some(PropRole::Counter),
                        (4 | 6, _, 1) => Some(PropRole::Shelf),
                        _ => None,
                    }
                };
                if let Some(role) = role {
                    let facing = match self.forward {
                        [0, 1] => 0,
                        [-1, 0] => 1,
                        [0, -1] => 2,
                        _ => 3,
                    };
                    let facing = if level == 0 {
                        if let Some(corrugated) = self.corrugated_slot(x, y) {
                            corrugated
                        } else if self.fitted_warehouse && !self.stockist_reserve(x, y - self.front)
                        {
                            self.stockist_slot(x, y - self.front)
                                .map_or(facing, |(_, offset)| (facing + offset) % 4)
                        } else {
                            self.local_support(x, y)
                                .map_or(facing, |(_, support)| support.facing)
                        }
                    } else {
                        facing
                    };
                    props.push(PropSlot {
                        point,
                        role,
                        facing,
                    });
                }
            }
        }
        cells.sort_unstable_by_key(|cell| cell.point);
        props.sort_unstable_by_key(|prop| prop.point);
        FloorPlan {
            edges: Vec::new(),
            level,
            cells,
            props,
        }
    }

    fn stair(self) -> StairFlight {
        let x = self.personnel_x();
        StairFlight {
            lower: StoreyPosition {
                point: self.world(x, self.front + 8),
                level: 0,
            },
            upper: StoreyPosition {
                point: self.world(x, self.front + 12),
                level: 1,
            },
            treads: [9, 10, 11].map(|offset| self.world(x, self.front + offset)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, VecDeque};

    use crate::{WORLD_LIMIT, storeys::plan_building};

    use super::*;

    #[test]
    fn industrial_sites_have_an_unbroken_drive_and_independent_stockroom() {
        let access = Point::new(-3, -2);
        for forward in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
            let mut warehouse = false;
            let mut fabrication = false;
            for seed in 0..48 {
                let lead = if seed % 2 == 0 { 8 } else { 26 };
                let site = IndustrialSite::new(seed, access, forward, lead).unwrap();
                assert_eq!(IndustrialSite::new(seed, access, forward, lead), Some(site));
                assert_eq!(site.tile(access), None);
                assert_eq!(site.tile(site.apron), Some(IndustryTile::Drive));
                assert_eq!(site.local(site.apron), (0, lead));
                assert_eq!(site.tile(site.max), None);
                let tiles = site.tiles().collect::<Vec<_>>();
                assert!(tiles.windows(2).all(|pair| {
                    let [(a, _), (b, _)] = pair else {
                        unreachable!()
                    };
                    (a.y, a.x) < (b.y, b.x)
                }));
                assert!(
                    tiles
                        .iter()
                        .any(|(point, _)| point.chunk() != site.id.chunk())
                );
                assert_eq!(
                    tiles
                        .iter()
                        .filter(|(_, tile)| *tile == IndustryTile::Pallets)
                        .count(),
                    4
                );
                for y in 1..=lead {
                    for x in -1..=1 {
                        assert_eq!(site.tile(site.world(x, y)), Some(IndustryTile::Drive));
                    }
                }
                let start = site.world(0, 1);
                let outdoor = reachable(start, |point| {
                    matches!(
                        site.tile(point),
                        Some(IndustryTile::Drive | IndustryTile::Yard)
                    )
                });
                assert!(outdoor.contains(&site.apron));
                let approach = |door: Point| Point::new(door.x - forward[0], door.y - forward[1]);
                assert!(outdoor.contains(&approach(site.id)));
                assert!(outdoor.contains(&approach(site.loading_door)));
                assert_ne!(site.id, site.loading_door);

                let plan = site.plan();
                let structure = plan_building(&plan);
                assert_eq!(plan.door, site.id);
                assert_eq!(plan.kind, BuildingKind::Workshop);
                assert_eq!(usize::from(plan.storeys), structure.floors.len());
                let grade = structure.floor(0).unwrap();
                let props = grade
                    .props
                    .iter()
                    .map(|prop| prop.point)
                    .collect::<BTreeSet<_>>();
                assert_eq!(plan.props, grade.props);
                assert!(props.len() >= 16);
                for (point, tile) in &tiles {
                    let expected = match tile {
                        IndustryTile::Door => Some(FloorCellKind::Door),
                        IndustryTile::Wall => Some(FloorCellKind::Wall),
                        IndustryTile::Room(room) => Some(FloorCellKind::Room(*room)),
                        _ => None,
                    };
                    assert_eq!(grade.cell(*point), expected);
                    assert_eq!(
                        site.blocks_ground(*point),
                        *tile == IndustryTile::Pallets || props.contains(point)
                    );
                }
                for door in [site.id, site.loading_door, site.stockroom_door] {
                    assert_eq!(site.tile(door), Some(IndustryTile::Door));
                    assert_eq!(grade.cell(door), Some(FloorCellKind::Door));
                    assert!(!props.contains(&door));
                }
                let from_load = floor_route(grade, site.loading_door, &[site.loading_door]);
                let from_personnel = floor_route(grade, site.id, &[site.id]);
                assert!(from_load.contains(&site.world(0, site.front + 2)));
                assert!(from_personnel.contains(&site.world(0, site.front + 2)));
                assert!(!from_load.contains(&site.stockroom_door));
                assert!(!from_load.contains(&plan.supply));
                assert!(!from_load.contains(&site.id));
                let open_stock = floor_route(
                    grade,
                    site.loading_door,
                    &[site.loading_door, site.stockroom_door],
                );
                assert!(open_stock.contains(&plan.supply));
                assert!(open_stock.difference(&from_load).all(|&point| {
                    point == site.stockroom_door
                        || grade.cell(point) == Some(FloorCellKind::Room(RoomKind::Storage))
                }));
                assert!(grade.cells.iter().all(|cell| {
                    !matches!(cell.kind, FloorCellKind::Room(_))
                        || props.contains(&cell.point)
                        || open_stock.contains(&cell.point)
                }));
                if site.kind == IndustryKind::Fabrication {
                    fabrication = true;
                    let stair = structure.stairs[0];
                    assert!(from_load.contains(&stair.lower.point));
                    assert!(from_personnel.contains(&stair.lower.point));
                    assert_eq!(structure.stair_at(stair.lower, true), Some(stair.upper));
                    assert_eq!(structure.stair_at(stair.upper, false), Some(stair.lower));
                    let upper = structure.floor(1).unwrap();
                    assert!(upper.cells.len() * 2 < grade.cells.len());
                    assert!(
                        upper
                            .cells
                            .iter()
                            .all(|cell| grade.cell(cell.point).is_some())
                    );
                    assert!(
                        stair
                            .treads
                            .iter()
                            .all(|&point| upper.cell(point) == Some(FloorCellKind::Opening))
                    );
                    let upper_walk = floor_route(upper, stair.upper.point, &[]);
                    assert!(upper_walk.len() >= 50);
                    assert!(upper.cells.iter().all(|cell| {
                        !matches!(cell.kind, FloorCellKind::Room(_))
                            || upper.props.iter().any(|prop| prop.point == cell.point)
                            || upper_walk.contains(&cell.point)
                    }));
                    assert!(
                        upper_walk.iter().any(|&point| upper.cell(point)
                            == Some(FloorCellKind::Room(RoomKind::Workshop)))
                    );
                    assert!(
                        upper_walk.iter().any(|&point| upper.cell(point)
                            == Some(FloorCellKind::Room(RoomKind::Storage)))
                    );
                } else {
                    warehouse = true;
                    assert!(structure.floor(1).is_none());
                    assert!(structure.stairs.is_empty());
                }
            }
            assert!(warehouse && fabrication);
        }
    }

    #[test]
    fn industrial_sites_reject_non_cardinal_access_tight_leads_and_world_edge_spill() {
        let access = Point::new(-3, -2);
        assert!(IndustrialSite::new(42, access, [1, 1], 8).is_none());
        assert!(IndustrialSite::new(42, access, [1, 0], 7).is_none());
        assert!(IndustrialSite::new(42, access, [1, 0], 27).is_none());
        assert!(IndustrialSite::new(42, Point::new(WORLD_LIMIT, 0), [1, 0], 8).is_none());
        assert!(IndustrialSite::new(42, Point::new(-WORLD_LIMIT, 0), [1, 0], 8).is_some());
    }

    fn floor_route(floor: &FloorPlan, start: Point, open: &[Point]) -> BTreeSet<Point> {
        reachable(start, |point| {
            if floor.props.iter().any(|prop| prop.point == point) {
                return false;
            }
            match floor.cell(point) {
                Some(FloorCellKind::Room(_)) => true,
                Some(FloorCellKind::Door) => open.contains(&point),
                _ => false,
            }
        })
    }

    fn reachable(start: Point, open: impl Fn(Point) -> bool) -> BTreeSet<Point> {
        let mut frontier = VecDeque::from([start]);
        let mut seen = BTreeSet::new();
        while let Some(point) = frontier.pop_front() {
            if open(point) && seen.insert(point) {
                frontier.extend(
                    [(-1, 0), (1, 0), (0, -1), (0, 1)]
                        .map(|(dx, dy)| Point::new(point.x + dx, point.y + dy)),
                );
            }
        }
        seen
    }
}
