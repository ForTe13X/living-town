//! Residential programs fitted to a street-facing lot.
//!
//! Apartment stairs and shared circulation stay aligned through the stack.
//! Each floor can independently contain a long flat or two shorter flats.

mod belt;
mod setback;
mod storefront;
mod tower;
mod urban;
mod walkup;

use crate::{
    BuildingKind, BuildingPlan, Feature, Point, PropRole, PropSlot, RoomKind, StorefrontPlan,
    sample,
    storeys::{
        BuildingStoreys, DwellingPlan, FloorCell, FloorCellKind, FloorPlan, StairFlight,
        StoreyPosition,
    },
};

use super::BuildingLot;
use setback::TopSetback;
use storefront::Retail;
use tower::Tower;

const LOBBY: u64 = 0xcb5d_c6cc_5a17_8e19;
const PARTITIONS: u64 = 0x52bb_8174_ffe1_0a21;
const INFILL: u64 = 0x8d73_a0bc_81e6_524f;
const HALL_WALL_X: i32 = 3;
const FLAT_LEFT: i32 = HALL_WALL_X + 1;
const MIN_FLAT_DEPTH: i32 = 5;
const MIN_INFILL_WIDTH: i32 = 10;
const MIN_INFILL_AREA: i32 = 30;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct HousingLayout {
    frame: Frame,
    entrance: Point,
    service: Point,
    program: Program,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
enum Program {
    Row(RowHouse),
    Stack(Stack),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
struct Frame {
    /// Interior x starts at the side of the stairwell in an apartment.
    corner: Point,
    cross: i32,
    inward: i32,
    transposed: bool,
    width: i32,
    depth: i32,
}

impl Frame {
    fn local(self, point: Point) -> Point {
        let (x, y) = (point.x - self.corner.x, point.y - self.corner.y);
        let (across, inward) = if self.transposed { (y, x) } else { (x, y) };
        Point::new(across * self.cross, inward * self.inward)
    }

    fn world(self, local: Point) -> Point {
        let (across, inward) = (local.x * self.cross, local.y * self.inward);
        let (x, y) = if self.transposed {
            (inward, across)
        } else {
            (across, inward)
        };
        Point::new(self.corner.x + x, self.corner.y + y)
    }

    fn outer(self, local: Point) -> bool {
        local.x == 0 || local.y == 0 || local.x == self.width - 1 || local.y == self.depth - 1
    }

    fn contains(self, local: Point) -> bool {
        (0..self.width).contains(&local.x) && (0..self.depth).contains(&local.y)
    }

    fn clipped(mut self, rear: u8, far_side: u8) -> Self {
        self.depth -= i32::from(rear);
        self.width -= i32::from(far_side);
        self
    }

    fn fixture(self, local: Point, role: PropRole) -> PropSlot {
        PropSlot {
            point: self.world(local),
            role,
            facing: match (self.transposed, self.inward > 0) {
                (false, true) => 0,
                (true, false) => 1,
                (false, false) => 2,
                (true, true) => 3,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
struct RowHouse {
    rear_wall: i32,
    wet_wall: i32,
}

impl RowHouse {
    fn cell(self, local: Point) -> FloorCellKind {
        if local.y < self.rear_wall && local.x > self.wet_wall && local.y >= self.rear_wall - 2 {
            return FloorCellKind::Room(RoomKind::Kitchen);
        }
        living_and_rear(local, self.rear_wall, self.wet_wall, self.wet_wall - 1)
    }

    fn fixtures(self, frame: Frame) -> [PropSlot; 4] {
        [
            frame.fixture(Point::new(1, 1), PropRole::Table),
            frame.fixture(
                Point::new(frame.width - 2, self.rear_wall - 1),
                PropRole::Counter,
            ),
            frame.fixture(Point::new(1, frame.depth - 2), PropRole::Cot),
            frame.fixture(
                Point::new(frame.width - 2, frame.depth - 2),
                PropRole::Shelf,
            ),
        ]
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
struct Stack {
    levels: u8,
    lobby_back: i32,
    flats_back: i32,
    split: i32,
    paired_levels: u16,
    vestibule_levels: u16,
    compact_kitchens: bool,
    retail: Option<Retail>,
    setback: Option<TopSetback>,
    tower: Option<Tower>,
    belt_variant: Option<u8>,
}

impl Stack {
    fn flats(self, level: u8) -> [Option<Flat>; 2] {
        if let Some(setback) = self.setback_at(level) {
            let back = self
                .tower_at(level)
                .map_or(self.flats_back, |tower| tower.back);
            return setback.flats(self.flats_front(), back);
        }
        self.full_flats(level)
    }

    fn full_flats(self, level: u8) -> [Option<Flat>; 2] {
        let paired = self.paired_levels & (1 << level) != 0;
        if let Some(tower) = self.tower_at(level) {
            return tower.flats(self.flats_front(), level, paired);
        }
        if let Some(retail) = self.retail {
            if level == 0 {
                return [Some(retail.rear_flat(self.flats_back)), None];
            }
            if let Some(split) = retail.compensating_split(level) {
                return self.pair(split);
            }
        }
        // Leave a full wall between the street lobby and the nearest unit.
        if paired {
            self.pair(self.split)
        } else {
            [
                Some(Flat {
                    front: self.flats_front(),
                    back: self.flats_back,
                }),
                None,
            ]
        }
    }

    fn setback_at(self, level: u8) -> Option<TopSetback> {
        self.setback
            .filter(|_| level > 0 && level == self.levels - 1)
    }

    fn tower_at(self, level: u8) -> Option<Tower> {
        self.tower.filter(|tower| level >= tower.first_level)
    }

    fn frame_before_setback(self, frame: Frame, level: u8) -> Frame {
        self.tower_at(level)
            .map_or(frame, |tower| tower.frame(frame))
    }

    fn pair(self, split: i32) -> [Option<Flat>; 2] {
        [
            Some(Flat {
                front: self.flats_front(),
                back: split,
            }),
            Some(Flat {
                front: split + 1,
                back: self.flats_back,
            }),
        ]
    }

    fn flats_front(self) -> i32 {
        self.lobby_back + 2
    }

    fn stair_start(self) -> i32 {
        self.lobby_back + 1
    }

    fn cell(self, frame: Frame, local: Point, level: u8, service: Point) -> FloorCellKind {
        use FloorCellKind::{Door, Opening, Room, Wall};

        if level == 0
            && let Some(kind) = self
                .retail
                .and_then(|retail| retail.cell(local, self.flats_front()))
        {
            return kind;
        }
        if local.y <= self.lobby_back || local.x < HALL_WALL_X {
            if level > 0
                && local.x == 1
                && (self.stair_start() + 1..self.stair_start() + 4).contains(&local.y)
            {
                return Opening;
            }
            return Room(RoomKind::Circulation);
        }
        let Some(flat) = self
            .flats(level)
            .into_iter()
            .flatten()
            .find(|flat| flat.contains(local))
        else {
            return Wall;
        };
        if local.x == HALL_WALL_X {
            return if local == flat.entrance() { Door } else { Wall };
        }
        if let Some(variant) = self.belt_variant {
            return belt::FlatLayout::new(frame, flat, variant, level).cell(local);
        }
        if self.has_vestibules(level)
            && let Some(kind) = flat.vestibule_cell(local)
        {
            return kind;
        }
        flat.cell(
            frame.width,
            local,
            (level == 0).then_some(service),
            self.compact_kitchens || self.tower_at(level).is_some(),
        )
    }

    fn has_vestibules(self, level: u8) -> bool {
        self.vestibule_levels & (1 << level) != 0
    }
}

#[derive(Clone, Copy)]
struct Flat {
    /// First interior row and first row beyond the unit.
    front: i32,
    back: i32,
}

impl Flat {
    fn contains(self, local: Point) -> bool {
        (self.front..self.back).contains(&local.y)
    }

    fn entrance(self) -> Point {
        Point::new(HALL_WALL_X, self.front + 1)
    }

    fn rear_wall(self) -> i32 {
        (self.front + self.back) / 2
    }

    fn cell(
        self,
        width: i32,
        local: Point,
        service: Option<Point>,
        compact_kitchen: bool,
    ) -> FloorCellKind {
        let wet_width = if width > 9 { 2 } else { 1 };
        let wet_wall = width - 2 - wet_width;
        let in_kitchen = local.x == width - 2 || (compact_kitchen && local.x == width - 3);
        if local.y < self.rear_wall() && in_kitchen {
            return FloorCellKind::Room(RoomKind::Kitchen);
        }
        let cell = living_and_rear(local, self.rear_wall(), wet_wall, FLAT_LEFT);
        // A legal reserve marker can land on the bathroom divider. Leave a
        // private opening there; the exterior and shared hall stay unchanged.
        if cell == FloorCellKind::Wall && service == Some(local) && local.x == wet_wall {
            FloorCellKind::Room(RoomKind::Circulation)
        } else {
            cell
        }
    }

    fn fixtures(self, frame: Frame, vestibule: bool) -> [PropSlot; 4] {
        let right = frame.width - 2;
        let table_x = if vestibule { FLAT_LEFT + 2 } else { FLAT_LEFT };
        [
            frame.fixture(Point::new(table_x, self.front), PropRole::Table),
            frame.fixture(Point::new(right, self.front), PropRole::Counter),
            frame.fixture(Point::new(FLAT_LEFT, self.back - 1), PropRole::Cot),
            frame.fixture(Point::new(right, self.back - 1), PropRole::Shelf),
        ]
    }
}

fn living_and_rear(
    local: Point,
    rear_wall: i32,
    wet_wall: i32,
    bedroom_casing: i32,
) -> FloorCellKind {
    use FloorCellKind::{Room, Wall};

    if local.y < rear_wall {
        Room(RoomKind::Living)
    } else if local.y == rear_wall {
        if local.x == bedroom_casing || local.x == wet_wall + 1 {
            Room(RoomKind::Circulation)
        } else {
            Wall
        }
    } else if local.x < wet_wall {
        Room(RoomKind::Rest)
    } else if local.x > wet_wall {
        Room(RoomKind::Bath)
    } else {
        Wall
    }
}

impl HousingLayout {
    pub(super) fn transpose(mut self) -> Self {
        let corner = self.frame.corner;
        self.frame.corner = Point::new(corner.y, corner.x);
        self.frame.transposed = true;
        self
    }

    pub(super) fn faces_side_street(self) -> bool {
        self.frame.transposed
    }

    pub(super) fn fit(seed: u64, lot: BuildingLot) -> Option<Self> {
        let body = lot.body;
        let width = body.max.x - body.min.x;
        let depth = body.max.y - body.min.y;
        let stack = lot.kind == BuildingKind::Apartment;
        if lot.wing.is_some()
            || !matches!(lot.kind, BuildingKind::House | BuildingKind::Apartment)
            || width < if stack { 9 } else { 7 }
            || depth < 11
            || !matches!(lot.facing, 1 | -1)
            || !body.contains(lot.door)
            || !body.contains(lot.service)
        {
            return None;
        }
        let front_y = if lot.facing > 0 {
            body.min.y
        } else {
            body.max.y - 1
        };
        let lobby_roll = sample(seed, LOBBY, lot.door.x, lot.door.y);
        let partition_roll = sample(seed, PARTITIONS, lot.door.x, lot.door.y);
        // Mirror the side hall on wider lots where the existing interior
        // service marker still lands within a private flat.
        let mirror = stack && lobby_roll & 1 != 0 && body.max.x - 1 - lot.service.x >= FLAT_LEFT;
        let frame = Frame {
            corner: Point::new(if mirror { body.max.x - 1 } else { body.min.x }, front_y),
            cross: if mirror { -1 } else { 1 },
            inward: lot.facing,
            transposed: false,
            width,
            depth,
        };
        let entrance = frame.local(lot.door);
        let service = frame.local(lot.service);
        if entrance.y != 0 || frame.outer(service) || !(2..width - 2).contains(&entrance.x) {
            return None;
        }

        let program = if stack {
            let levels = lot.storeys;
            if !(2..=5).contains(&levels) || service.x < FLAT_LEFT {
                return None;
            }
            let lobby_back = 1 + ((lobby_roll >> 1) & 1) as i32;
            let flats_back = depth - 1;
            let split_min = lobby_back + 2 + MIN_FLAT_DEPTH;
            let split_max = flats_back - MIN_FLAT_DEPTH - 1;
            let (split, paired_levels) = if split_min <= split_max {
                let options = u64::try_from(split_max - split_min + 1).ok()?;
                (
                    split_min + ((partition_roll >> 8) % options) as i32,
                    partition_roll as u16 & ((1 << levels) - 1),
                )
            } else {
                (0, 0)
            };
            Program::Stack(Stack {
                levels,
                lobby_back,
                flats_back,
                split,
                paired_levels,
                vestibule_levels: 0,
                compact_kitchens: false,
                retail: None,
                setback: None,
                tower: None,
                belt_variant: None,
            })
        } else {
            Program::Row(RowHouse {
                rear_wall: ((depth / 2) + (partition_roll % 3) as i32 - 1).clamp(4, depth - 4),
                wet_wall: (width / 2).clamp(3, width - 4),
            })
        };
        let layout = Self {
            frame,
            entrance,
            service,
            program,
        };
        matches!(layout.ground_cell(service), FloorCellKind::Room(_)).then_some(layout)
    }

    pub(super) fn urban_apartments(
        seed: u64,
        id: Point,
        forward: [i32; 2],
        [width, depth]: [i32; 2],
        levels: u8,
    ) -> BuildingPlan {
        let roll = sample(seed, PARTITIONS, id.x, id.y);
        let transposed = forward[0] != 0;
        let inward = forward[if transposed { 0 } else { 1 }];
        let cross = if roll & 1 == 0 { 1 } else { -1 };
        let entrance = Point::new(width / 2, 0);
        let corner = if transposed {
            Point::new(id.x, id.y - entrance.x * cross)
        } else {
            Point::new(id.x - entrance.x * cross, id.y)
        };
        let lobby_back = 1 + ((roll >> 1) & 1) as i32;
        let split = (lobby_back + 2 + depth - 1) / 2 + ((roll >> 2) % 5) as i32 - 2;
        let mut paired_levels = (1 << levels) - 1;
        if levels > 2 && roll & 0x20 != 0 {
            paired_levels &= !(1 << (levels - 1));
        }
        let frame = Frame {
            corner,
            inward,
            cross,
            transposed,
            width,
            depth,
        };
        let layout = Self {
            frame,
            entrance,
            service: Point::new(entrance.x, lobby_back + 2),
            program: Program::Stack(Stack {
                levels,
                lobby_back,
                flats_back: depth - 1,
                split,
                paired_levels,
                vestibule_levels: 0,
                compact_kitchens: true,
                retail: None,
                setback: None,
                tower: None,
                belt_variant: None,
            }),
        };
        let mut tiles: Vec<_> = (0..depth)
            .flat_map(|y| (0..width).map(move |x| frame.world(Point::new(x, y))))
            .collect();
        tiles.sort_unstable_by_key(|point| (point.y, point.x));
        let (mut structure, mut dwellings) = layout.expand(id, &tiles);
        let Program::Stack(stack) = layout.program else {
            unreachable!("urban apartment stack");
        };
        urban::fit_interiors(seed, frame, stack, &mut structure, &mut dwellings);
        let grade = &structure.floors[0];
        let room_tiles = grade
            .cells
            .iter()
            .filter_map(|cell| match cell.kind {
                FloorCellKind::Room(kind) => Some((cell.point, kind)),
                FloorCellKind::Door => Some((cell.point, RoomKind::Circulation)),
                _ => None,
            })
            .collect();
        BuildingPlan {
            id,
            door: id,
            supply: frame.world(layout.service),
            kind: BuildingKind::Apartment,
            storeys: levels,
            tiles,
            room_tiles,
            props: grade.props.clone(),
            dwellings,
            resolved_storeys: Some(Box::new(structure)),
            detached_family: None,
            storefront: None,
        }
    }

    /// Fills a deeper urban envelope with smaller flats on the upper levels.
    /// An infill proposal only fits if both flats can keep their minimum
    /// usable area as well as the shared hall, landing and stairwell.
    pub(super) fn fit_infill(seed: u64, lot: BuildingLot) -> Option<Self> {
        let mut layout = Self::fit(seed, lot)?;
        let Program::Stack(mut stack) = layout.program else {
            return None;
        };
        if stack.levels < 4 || layout.frame.width < MIN_INFILL_WIDTH {
            return None;
        }

        let flat_width = layout.frame.width - FLAT_LEFT - 1;
        let min_depth = (MIN_FLAT_DEPTH..=layout.frame.depth / 2)
            .find(|&depth| private_area(flat_width, depth) >= MIN_INFILL_AREA)?;
        let latest_lobby = stack.flats_back - 2 * min_depth - 3;
        if latest_lobby < 1 {
            return None;
        }
        stack.lobby_back = stack.lobby_back.min(latest_lobby);
        let split_min = stack.lobby_back + 2 + min_depth;
        let split_max = stack.flats_back - min_depth - 1;
        let roll = sample(seed, INFILL, lot.door.x, lot.door.y);
        let split_count = (split_max - split_min + 1) as u64;
        stack.split = split_min + ((roll >> 8) % split_count) as i32;

        // The street lobby serves one ground flat. Every upper floor has
        // two flats, except for occasional larger flats on the top floor.
        stack.paired_levels = (1 << stack.levels) - 2;
        if roll & 3 == 0 {
            stack.paired_levels &= !(1 << (stack.levels - 1));
        }
        stack.compact_kitchens = true;
        layout.program = Program::Stack(stack);
        matches!(layout.ground_cell(layout.service), FloorCellKind::Room(_)).then_some(layout)
    }

    pub(super) fn storeys(self) -> u8 {
        match self.program {
            Program::Row(_) => 1,
            Program::Stack(stack) => stack.levels,
        }
    }

    pub(super) fn dwelling_count(self) -> u8 {
        match self.program {
            Program::Row(_) => 1,
            Program::Stack(stack) => (0..stack.levels)
                .map(|z| stack.flats(z).into_iter().flatten().count() as u8)
                .sum(),
        }
    }

    /// The original belt compensation counts the admitted flats after setbacks.
    pub(super) fn belt_units(self) -> Option<u8> {
        let Program::Stack(stack) = self.program else {
            return None;
        };
        if stack.retail.is_some() || stack.tower.is_some() || stack.belt_variant.is_some() {
            return None;
        }
        Some(
            (0..stack.levels)
                .map(|z| stack.flats(z).iter().flatten().count() as u8)
                .sum(),
        )
    }

    pub(super) fn fit_belt_mix(mut self, seed: u64, units: u8) -> Option<(Self, Point)> {
        let Program::Stack(mut stack) = self.program else {
            return None;
        };
        self.belt_units()?;
        if !matches!(units, 1 | 2 | 10..=17)
            || self.frame.width - FLAT_LEFT - 1 < 5
            || stack
                .full_flats(0)
                .into_iter()
                .flatten()
                .any(|flat| flat.back - flat.front < 5)
        {
            return None;
        }
        if units >= 10
            && (stack.split - stack.flats_front() < 5 || stack.flats_back - stack.split - 1 < 5)
        {
            return None;
        }
        stack.levels = if units <= 2 { units } else { units.div_ceil(2) };
        stack.paired_levels = if units <= 2 {
            0
        } else {
            (1 << (units / 2)) - 1
        };
        stack.vestibule_levels = 0;
        stack.setback = None;
        let door = self.frame.world(self.entrance);
        stack.belt_variant = Some(sample(seed, INFILL.rotate_right(11), door.x, door.y) as u8);
        self.service = Point::new(1, 1);
        self.program = Program::Stack(stack);
        Some((self, self.frame.world(self.service)))
    }

    pub(super) fn belt_ground_fixture(self, point: Point) -> Option<bool> {
        let Program::Stack(stack) = self.program else {
            return None;
        };
        let variant = stack.belt_variant?;
        let local = self.frame.local(point);
        Some(stack.flats(0).into_iter().flatten().any(|flat| {
            local.x >= FLAT_LEFT
                && flat.contains(local)
                && belt::FlatLayout::new(self.frame, flat, variant, 0)
                    .fixtures()
                    .any(|fixture| fixture.point == point)
        }))
    }

    /// Exchanges a front grade flat for a shop, keeping the residential
    /// entrance, stairs, footprint, and total number of private homes.
    pub(super) fn fit_storefront(self, seed: u64) -> Option<Self> {
        let Program::Stack(stack) = self.program else {
            return None;
        };
        if stack.tower.is_some() {
            return None;
        }
        let retail = Retail::fit(self.frame, self.entrance, stack, seed)?;
        let mut revised = Stack {
            retail: Some(retail),
            ..stack
        };
        if let Some(setback) = stack.setback {
            revised.setback = Some(setback.refit(self.frame, revised)?);
        }
        let layout = Self {
            program: Program::Stack(revised),
            ..self
        };
        matches!(layout.ground_cell(layout.service), FloorCellKind::Room(_)).then_some(layout)
    }

    pub(super) fn storefront(self) -> Option<StorefrontPlan> {
        let Program::Stack(stack) = self.program else {
            return None;
        };
        stack.retail.map(|retail| retail.plan(self.frame))
    }

    /// Extends a completed low-rise program above its original levels.
    pub(super) fn fit_downtown_tower(self, seed: u64, requested_storeys: u8) -> Option<Self> {
        let Program::Stack(stack) = self.program else {
            return None;
        };
        let (tower, paired_levels) =
            Tower::fit(self.frame, self.entrance, stack, seed, requested_storeys)?;
        Some(Self {
            program: Program::Stack(Stack {
                levels: requested_storeys,
                paired_levels: stack.paired_levels | paired_levels,
                tower: Some(tower),
                ..stack
            }),
            ..self
        })
    }

    /// Fits a smaller occupied top floor while retaining the core and every
    /// dwelling. The footprint and all floors below the top stay intact.
    pub(super) fn fit_upper_setback(self, seed: u64) -> Option<Self> {
        let Program::Stack(stack) = self.program else {
            return None;
        };
        let setback = TopSetback::fit(self.frame, self.entrance, stack, seed)?;
        Some(Self {
            program: Program::Stack(Stack {
                setback: Some(setback),
                ..stack
            }),
            ..self
        })
    }

    pub(super) fn feature(self, point: Point) -> Option<Feature> {
        match self.ground_cell(self.frame.local(point)) {
            FloorCellKind::Wall => Some(Feature::Wall),
            FloorCellKind::Door => Some(Feature::Door),
            _ => None,
        }
    }

    pub(super) fn room(self, point: Point) -> RoomKind {
        match self.ground_cell(self.frame.local(point)) {
            FloorCellKind::Room(kind) => kind,
            _ => RoomKind::Circulation,
        }
    }

    fn ground_cell(self, local: Point) -> FloorCellKind {
        self.cell(self.frame, local, 0)
    }

    fn frame_on(self, level: u8) -> Frame {
        let Program::Stack(stack) = self.program else {
            return self.frame;
        };
        let frame = stack.frame_before_setback(self.frame, level);
        stack
            .setback_at(level)
            .map_or(frame, |setback| setback.frame(frame))
    }

    fn cell(self, frame: Frame, local: Point, level: u8) -> FloorCellKind {
        if level == 0
            && (local == self.entrance
                || matches!(self.program, Program::Stack(stack) if stack.retail.is_some_and(|retail| retail.entrance == local)))
        {
            FloorCellKind::Door
        } else if frame.outer(local) {
            FloorCellKind::Wall
        } else {
            match self.program {
                Program::Row(row) => row.cell(local),
                Program::Stack(stack) => stack.cell(frame, local, level, self.service),
            }
        }
    }

    pub(super) fn finish(self, ground: &mut BuildingPlan) -> (BuildingStoreys, Vec<DwellingPlan>) {
        let (storeys, dwellings) = self.expand(ground.id, &ground.tiles);
        ground.props.clone_from(&storeys.floors[0].props);
        (storeys, dwellings)
    }

    fn expand(self, id: Point, points: &[Point]) -> (BuildingStoreys, Vec<DwellingPlan>) {
        let mut floors = Vec::new();
        let mut dwellings = Vec::new();
        for level in 0..self.storeys() {
            let frame = self.frame_on(level);
            let mut cells = points
                .iter()
                .filter_map(|&point| {
                    let local = frame.local(point);
                    frame.contains(local).then(|| FloorCell {
                        point,
                        kind: self.cell(frame, local, level),
                    })
                })
                .collect::<Vec<_>>();
            cells.sort_unstable_by_key(|cell| cell.point);
            let props = match self.program {
                Program::Row(row) => {
                    dwellings.push(DwellingPlan {
                        entrance: StoreyPosition {
                            point: id,
                            level: 0,
                        },
                        cells: cells.iter().filter_map(room_point).collect(),
                    });
                    row.fixtures(self.frame).to_vec()
                }
                Program::Stack(stack) => {
                    let vestibules = stack.has_vestibules(level);
                    let mut props = if level == 0 {
                        stack.retail.map_or_else(Vec::new, |retail| {
                            retail.fixtures(self.frame, stack.flats_front()).to_vec()
                        })
                    } else {
                        Vec::new()
                    };
                    for flat in stack.flats(level).into_iter().flatten() {
                        let entrance = if vestibules {
                            flat.vestibule_door()
                        } else {
                            flat.entrance()
                        };
                        dwellings.push(DwellingPlan {
                            entrance: StoreyPosition {
                                point: self.frame.world(entrance),
                                level: level as i8,
                            },
                            cells: cells
                                .iter()
                                .filter_map(room_point)
                                .filter(|&point| {
                                    let local = self.frame.local(point);
                                    local.x >= FLAT_LEFT
                                        && flat.contains(local)
                                        && !(vestibules && flat.vestibule_contains(local))
                                })
                                .collect(),
                        });
                        if let Some(variant) = stack.belt_variant {
                            props.extend(
                                belt::FlatLayout::new(frame, flat, variant, level).fixtures(),
                            );
                        } else {
                            props.extend(flat.fixtures(frame, vestibules));
                        }
                    }
                    props
                }
            };
            let props = props
                .into_iter()
                .filter(|prop| level != 0 || self.frame.local(prop.point) != self.service)
                .collect();
            floors.push(FloorPlan {
                edges: Vec::new(),
                level: level as i8,
                cells,
                props,
            });
        }

        let stairs = if let Program::Stack(stack) = self.program {
            let run = std::array::from_fn::<_, 5, _>(|offset| {
                self.frame
                    .world(Point::new(1, stack.stair_start() + offset as i32))
            });
            let [lower, first, middle, last, upper] = run;
            (1..stack.levels as i8)
                .map(|level| StairFlight {
                    lower: StoreyPosition {
                        point: lower,
                        level: level - 1,
                    },
                    upper: StoreyPosition {
                        point: upper,
                        level,
                    },
                    treads: [first, middle, last],
                })
                .collect()
        } else {
            Vec::new()
        };
        (
            BuildingStoreys {
                upper_home: Default::default(),
                lodging: Default::default(),
                kitchen_runs: Default::default(),
                domestic_rooms: Default::default(),
                seating: Default::default(),
                id,
                floors,
                stairs,
            },
            dwellings,
        )
    }
}

fn private_area(width: i32, depth: i32) -> i32 {
    // Two open casings interrupt the transverse wall. The bathroom
    // divider continues for each interior row behind it.
    let rear_rows = depth - depth / 2 - 1;
    width * (depth - 1) + 2 - rear_rows
}

fn room_point(cell: &FloorCell) -> Option<Point> {
    matches!(cell.kind, FloorCellKind::Room(_)).then_some(cell.point)
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, VecDeque};

    use crate::{
        district::{District, Rect},
        region::{Settlement, SettlementKind},
    };

    use super::*;

    #[test]
    fn paired_walkups_preserve_the_shell_and_gate_every_private_room() {
        use crate::district::LotProgram;

        let mut fitted = 0;
        let mut retained = 0;
        let mut too_tight = 0;
        let mut mirrored = BTreeSet::new();
        let mut fitted_setbacks = 0;
        for (width, depth, facing, levels) in [
            (10, 21, 1, 4),
            (11, 17, -1, 4),
            (11, 24, -1, 5),
            (14, 21, 1, 5),
            (16, 24, -1, 4),
        ] {
            for seed in 0..32 {
                let template = lot(BuildingKind::Apartment, width, depth, facing, levels);
                let Some(infill) = HousingLayout::fit_infill(seed, template) else {
                    continue;
                };
                for baseline in [Some(infill), infill.fit_upper_setback(seed)]
                    .into_iter()
                    .flatten()
                {
                    let lot = BuildingLot {
                        program: Some(LotProgram::Housing(baseline)),
                        ..template
                    };
                    let levels_mask = lot.walkup_vestibule_levels(seed);
                    let revised = lot.with_walkup_vestibules(seed);
                    assert_eq!(revised, lot.with_walkup_vestibules(seed));
                    assert_eq!(revised, revised.with_walkup_vestibules(seed));
                    let fitted_floors = levels_mask.unwrap_or_default();
                    if fitted_floors == 0 {
                        assert_eq!(revised, lot);
                        too_tight += usize::from(levels_mask.is_some());
                        retained += 1;
                        continue;
                    }
                    fitted += 1;
                    mirrored.insert((baseline.frame.cross, baseline.frame.inward));
                    fitted_setbacks += usize::from(baseline.frame_on(levels - 1) != baseline.frame);
                    check_walkup(lot.plan(), revised.plan(), fitted_floors);
                }
            }
        }
        assert!(fitted > 50 && retained > 50 && fitted_setbacks > 0 && too_tight > 0);
        assert_eq!(
            mirrored,
            BTreeSet::from([(-1, -1), (-1, 1), (1, -1), (1, 1)])
        );
    }

    fn check_walkup(before: BuildingPlan, after: BuildingPlan, fitted_floors: u16) {
        let old_structure = before.resolved_storeys.as_ref().unwrap();
        let new_structure = after.resolved_storeys.as_ref().unwrap();
        assert_eq!(before.id, after.id);
        assert_eq!(before.tiles, after.tiles);
        assert_eq!(before.room_tiles, after.room_tiles);
        assert_eq!(before.props, after.props);
        assert_eq!(before.dwellings.len(), after.dwellings.len());
        assert_eq!(old_structure.stairs, new_structure.stairs);
        assert_eq!(old_structure.floors.len(), new_structure.floors.len());
        assert_eq!(old_structure.floor(0), new_structure.floor(0));

        for (old_floor, floor) in old_structure.floors.iter().zip(&new_structure.floors) {
            let old_units = before
                .dwellings
                .iter()
                .filter(|unit| unit.entrance.level == floor.level);
            let units = after
                .dwellings
                .iter()
                .filter(|unit| unit.entrance.level == floor.level);
            if fitted_floors & (1 << floor.level) == 0 {
                assert_eq!(old_floor, floor);
                assert!(units.eq(old_units));
                continue;
            }
            assert!(floor.level > 0);
            assert!(
                floor
                    .cells
                    .iter()
                    .map(|cell| cell.point)
                    .eq(old_floor.cells.iter().map(|cell| cell.point))
            );
            assert_eq!(floor.props.len(), old_floor.props.len());
            assert!(
                floor
                    .props
                    .iter()
                    .all(|prop| matches!(floor.cell(prop.point), Some(FloorCellKind::Room(_))))
            );
            assert_eq!(units.clone().count(), 2);
            let entry = new_structure.stairs[(floor.level - 1) as usize].upper.point;
            let public_hall = reachable(floor, entry, &[]);
            assert_eq!(public_hall, reachable(old_floor, entry, &[]));
            if let Some(next) = new_structure.stairs.get(floor.level as usize) {
                assert!(public_hall.contains(&next.lower.point));
            }

            let doors: Vec<_> = floor
                .cells
                .iter()
                .filter_map(|cell| (cell.kind == FloorCellKind::Door).then_some(cell.point))
                .collect();
            assert_eq!(doors.len(), 4);
            let all_open = reachable(floor, entry, &doors);
            assert!(floor.cells.iter().all(|cell| !cell.kind.walkable()
                || furnished(floor, cell.point)
                || all_open.contains(&cell.point)));
            for (old_unit, unit) in old_units.zip(units) {
                let shared_door = old_unit.entrance.point;
                let private_door = unit.entrance.point;
                assert_eq!(floor.cell(shared_door), Some(FloorCellKind::Door));
                assert_eq!(floor.cell(private_door), Some(FloorCellKind::Door));
                assert!(unit.cells.len() >= MIN_INFILL_AREA as usize);
                assert!(
                    unit.cells
                        .iter()
                        .all(|point| old_unit.cells.binary_search(point).is_ok()
                            || old_floor.cell(*point) == Some(FloorCellKind::Wall))
                );
                assert_room_roles(floor, &unit.cells);

                let vestibule = reachable(floor, entry, &[shared_door]);
                let new_tiles: Vec<_> = vestibule.difference(&public_hall).copied().collect();
                assert_eq!(new_tiles.len(), 3);
                assert!(new_tiles.iter().all(|&point| {
                    point == shared_door
                        || floor.cell(point) == Some(FloorCellKind::Room(RoomKind::Circulation))
                }));
                assert!(new_tiles.iter().any(|point| {
                    point.x.abs_diff(private_door.x) + point.y.abs_diff(private_door.y) == 1
                }));
                assert_eq!(reachable(floor, entry, &[private_door]), public_hall);

                let open_unit = reachable(floor, entry, &[shared_door, private_door]);
                let walkable_private: BTreeSet<_> = unit
                    .cells
                    .iter()
                    .copied()
                    .filter(|&point| !furnished(floor, point))
                    .chain([private_door])
                    .collect();
                assert_eq!(
                    open_unit
                        .difference(&vestibule)
                        .copied()
                        .collect::<BTreeSet<_>>(),
                    walkable_private
                );
                let others: Vec<_> = doors
                    .iter()
                    .copied()
                    .filter(|&point| point != private_door)
                    .collect();
                assert!(reachable(floor, entry, &others).is_disjoint(&walkable_private));
            }
        }
    }

    #[test]
    fn downtown_towers_add_furnished_apartments_on_a_connected_stair_core() {
        let mut top_masks = BTreeSet::new();
        let mut unit_counts = BTreeSet::new();
        let mut faces = BTreeSet::new();
        let mut extreme_pairs = false;
        let mut mixed_use = 0;
        let mut nested_cap = 0;
        for (width, depth, facing, old_levels, height) in
            [(13, 18, 1, 3, 7), (17, 24, -1, 5, 16), (28, 21, 1, 4, 12)]
        {
            let lot = lot(BuildingKind::Apartment, width, depth, facing, old_levels);
            for seed in 0..16 {
                let plain = HousingLayout::fit(seed, lot).unwrap();
                for baseline in [
                    Some(plain),
                    plain.fit_storefront(seed),
                    HousingLayout::fit_infill(seed, lot),
                ]
                .into_iter()
                .flatten()
                {
                    let tower = baseline.fit_downtown_tower(seed, height).unwrap();
                    assert_eq!(baseline.fit_downtown_tower(seed, height), Some(tower));
                    assert_eq!(tower.fit_downtown_tower(seed, height), None);
                    assert_eq!(tower.storefront(), baseline.storefront());
                    faces.insert((tower.frame.cross, tower.frame.inward));
                    let upper = tower.frame_on(old_levels);
                    top_masks.insert((upper.width < width, upper.depth < depth));
                    for (level, count) in check_tower(lot, baseline, tower, height) {
                        unit_counts.insert(count);
                        extreme_pairs |= level == 15 && count == 2;
                    }
                    if let Some(cap) = tower.fit_upper_setback(seed) {
                        check_upper_setback(lot, tower, cap);
                        let cap_frame = cap.frame_on(height - 1);
                        assert!(cap_frame.width <= upper.width && cap_frame.depth <= upper.depth);
                        assert!(cap_frame.width < upper.width || cap_frame.depth < upper.depth);
                        nested_cap += 1;
                    }
                    mixed_use += usize::from(baseline.storefront().is_some());
                }
            }
        }
        assert_eq!(
            top_masks,
            BTreeSet::from([(true, false), (false, true), (true, true)])
        );
        assert_eq!(faces, BTreeSet::from([(-1, -1), (-1, 1), (1, -1), (1, 1)]));
        assert_eq!(unit_counts, BTreeSet::from([1, 2]));
        assert!(extreme_pairs && mixed_use > 0 && nested_cap > 0);
    }

    #[test]
    fn downtown_towers_preserve_a_viable_narrow_shape_or_refuse_it() {
        let narrow = HousingLayout::fit(42, lot(BuildingKind::Apartment, 9, 14, 1, 3)).unwrap();
        let narrow_tall = narrow.fit_downtown_tower(42, 7);
        assert!(narrow_tall.is_none());
        let mut flat_mask_fit = 0;
        for seed in 0..16 {
            let lot = lot(BuildingKind::Apartment, 10, 13, 1, 3);
            let baseline = HousingLayout::fit(seed, lot).unwrap();
            assert!(baseline.fit_downtown_tower(seed, 6).is_none());
            assert!(baseline.fit_downtown_tower(seed, 17).is_none());
            let tower = baseline.fit_downtown_tower(seed, 7).unwrap();
            if tower.frame_on(3) == tower.frame {
                flat_mask_fit += 1;
                assert_eq!(tower.fit_upper_setback(seed), None);
                check_tower(lot, baseline, tower, 7);
            }
        }
        assert!(flat_mask_fit > 0);
    }

    fn check_tower(
        lot: BuildingLot,
        baseline: HousingLayout,
        tower: HousingLayout,
        height: u8,
    ) -> Vec<(i8, usize)> {
        let mut old_ground = lot.plan();
        let mut ground = old_ground.clone();
        let (low, old_units) = baseline.finish(&mut old_ground);
        let (tall, all_units) = tower.finish(&mut ground);
        let plinth = usize::from(baseline.storeys());
        assert_eq!(tall.id, low.id);
        assert_eq!(tall.above_ground_floors(), usize::from(height));
        assert_eq!(&tall.floors[..plinth], &low.floors);
        assert_eq!(tall.stairs.len(), usize::from(height - 1));
        assert_eq!(&tall.stairs[..plinth - 1], &low.stairs);
        assert_eq!(&all_units[..old_units.len()], &old_units);
        assert_eq!(ground.tiles, old_ground.tiles);
        assert_eq!(ground.props, old_ground.props);
        check_ground(tower, tall.floor(0).unwrap(), lot.service);
        let last_plinth = &tall.floors[plinth - 1];
        let last_plinth_up = tall.stairs[plinth - 2].upper.point;
        let tower_entry = tall.stairs[plinth - 1].lower.point;
        assert!(reachable(last_plinth, last_plinth_up, &[]).contains(&tower_entry));

        let mut counts = Vec::new();
        for index in plinth..tall.floors.len() {
            let floor = &tall.floors[index];
            let below = &tall.floors[index - 1];
            assert!(
                floor
                    .cells
                    .iter()
                    .all(|cell| below.cell(cell.point).is_some())
            );
            assert!(
                floor
                    .cells
                    .iter()
                    .any(|cell| cell.point.chunk() != lot.door.chunk())
            );
            assert!(
                floor
                    .props
                    .iter()
                    .all(|prop| matches!(floor.cell(prop.point), Some(FloorCellKind::Room(_))))
            );
            let incoming = tall.stairs[index - 1];
            assert_eq!(incoming.treads, low.stairs[0].treads);
            assert_eq!(incoming.lower.point, low.stairs[0].lower.point);
            assert_eq!(incoming.upper.point, low.stairs[0].upper.point);
            assert_eq!(tall.stair_at(incoming.lower, true), Some(incoming.upper));
            assert_eq!(tall.stair_at(incoming.upper, false), Some(incoming.lower));
            assert!(matches!(
                below.cell(incoming.lower.point),
                Some(FloorCellKind::Room(RoomKind::Circulation))
            ));
            assert!(
                incoming
                    .treads
                    .iter()
                    .all(|&point| floor.cell(point) == Some(FloorCellKind::Opening))
            );
            let shared = reachable(floor, incoming.upper.point, &[]);
            assert!(shared.contains(&incoming.upper.point));
            if let Some(outgoing) = tall.stairs.get(index) {
                assert!(shared.contains(&outgoing.lower.point));
            }
            let mut occupied = BTreeSet::new();
            let mut count = 0;
            for unit in all_units
                .iter()
                .filter(|unit| unit.entrance.level == floor.level)
            {
                count += 1;
                assert_eq!(floor.cell(unit.entrance.point), Some(FloorCellKind::Door));
                assert!(unit.cells.len() >= MIN_INFILL_AREA as usize);
                assert!(
                    unit.cells
                        .iter()
                        .all(|&cell| occupied.insert(cell) && !shared.contains(&cell))
                );
                assert_room_roles(floor, &unit.cells);
                let reached = reachable(floor, incoming.upper.point, &[unit.entrance.point]);
                let traversable: BTreeSet<_> = unit
                    .cells
                    .iter()
                    .copied()
                    .filter(|&cell| !furnished(floor, cell))
                    .chain([unit.entrance.point])
                    .collect();
                assert!(shared.is_disjoint(&traversable));
                assert_eq!(
                    reached
                        .difference(&shared)
                        .copied()
                        .collect::<BTreeSet<_>>(),
                    traversable
                );
            }
            assert!((1..=2).contains(&count));
            counts.push((floor.level, count));
        }
        counts
    }

    #[test]
    fn apartment_setbacks_keep_private_rooms_and_stair_core_on_the_reduced_floor() {
        let mut edges = BTreeSet::new();
        let mut directions = BTreeSet::new();
        let mut levels = BTreeSet::new();
        let mut unit_counts = BTreeSet::new();
        let mut mixed_use = 0;
        let mut compact = 0;
        let mut compact_pairs = 0;
        for (width, depth, facing, height) in [(9, 11, 1, 2), (12, 18, -1, 3), (16, 22, 1, 5)] {
            let lot = lot(BuildingKind::Apartment, width, depth, facing, height);
            for seed in 0..24 {
                let plain = HousingLayout::fit(seed, lot).unwrap();
                for baseline in [
                    Some(plain),
                    HousingLayout::fit_infill(seed, lot),
                    plain.fit_storefront(seed),
                ]
                .into_iter()
                .flatten()
                {
                    let Some(fitted) = baseline.fit_upper_setback(seed) else {
                        continue;
                    };
                    let top = fitted.frame_on(height - 1);
                    let units = check_upper_setback(lot, baseline, fitted);
                    assert_eq!(baseline.fit_upper_setback(seed), Some(fitted));
                    assert_eq!(fitted.fit_upper_setback(seed), None);
                    assert!(top.width < width || top.depth < depth);
                    if width == 9 {
                        assert_eq!(top.width, width);
                    }
                    edges.insert((top.width < width, top.depth < depth));
                    directions.insert((top.cross, top.inward));
                    levels.insert(height);
                    unit_counts.insert(units);
                    mixed_use += usize::from(baseline.storefront().is_some());
                    if matches!(baseline.program, Program::Stack(stack) if stack.compact_kitchens) {
                        compact += 1;
                        compact_pairs += usize::from(units == 2);
                    }
                }
            }
        }
        assert_eq!(
            edges,
            BTreeSet::from([(false, true), (true, false), (true, true)])
        );
        assert_eq!(
            directions,
            BTreeSet::from([(-1, -1), (-1, 1), (1, -1), (1, 1)])
        );
        assert_eq!(levels, BTreeSet::from([2, 3, 5]));
        assert_eq!(unit_counts, BTreeSet::from([1, 2]));
        assert!(mixed_use > 0 && compact > 0 && compact_pairs > 0);
    }

    #[test]
    fn upper_setbacks_are_feasible_across_seeded_district_parcels() {
        use crate::district::LotProgram;

        let anchor = Settlement {
            id: 43,
            center: Point::new(-12, -52),
            kind: SettlementKind::Metro,
            radius: 1_000,
        };
        let mut proposed = 0;
        let mut rear = 0;
        let mut side = 0;
        let mut both = 0;
        for seed in [42, 731, 20261117] {
            let district = District::new(seed, anchor).with_urban_programs(Some(anchor.center));
            for y in -5..=5 {
                for x in -5..=5 {
                    for lot in district.lots(district.block(Point::new(x, y))) {
                        let Some(LotProgram::Housing(baseline)) = lot.program else {
                            continue;
                        };
                        if lot.kind != BuildingKind::Apartment {
                            continue;
                        }
                        proposed += 1;
                        if let Some(layout) = baseline.fit_upper_setback(seed) {
                            let frame = layout.frame_on(layout.storeys() - 1);
                            match (
                                frame.width < layout.frame.width,
                                frame.depth < layout.frame.depth,
                            ) {
                                (false, true) => rear += 1,
                                (true, false) => side += 1,
                                (true, true) => both += 1,
                                (false, false) => panic!("fitted without a setback"),
                            }
                        }
                    }
                }
            }
        }
        assert!(rear + side + both >= proposed / 2 && rear > 100 && side > 100 && both > 100);
        eprintln!(
            "{proposed} apartments, {rear} rear setbacks, {side} side setbacks, {both} two-edge setbacks"
        );
    }

    fn check_upper_setback(
        lot: BuildingLot,
        baseline: HousingLayout,
        fitted: HousingLayout,
    ) -> usize {
        let mut old_ground = lot.plan();
        let mut ground = old_ground.clone();
        let (before, old_units) = baseline.finish(&mut old_ground);
        let (after, units) = fitted.finish(&mut ground);
        assert_eq!(after.id, before.id);
        assert_eq!(after.stairs, before.stairs);
        assert_eq!(after.floors.len(), before.floors.len());
        assert_eq!(ground.tiles, old_ground.tiles);
        assert_eq!(ground.props, old_ground.props);
        assert_eq!(fitted.storefront(), baseline.storefront());
        assert_eq!(units.len(), old_units.len());

        let (top, lower) = after.floors.split_last().unwrap();
        let (old_top, old_lower) = before.floors.split_last().unwrap();
        assert_eq!(lower, old_lower);
        let below_top = |unit: &&DwellingPlan| unit.entrance.level < top.level;
        assert!(
            units
                .iter()
                .filter(below_top)
                .eq(old_units.iter().filter(below_top))
        );
        assert!(top.cells.len() < old_top.cells.len());
        let below = lower.last().unwrap();
        assert!(
            top.cells
                .iter()
                .all(|cell| below.cell(cell.point).is_some())
        );
        assert!(
            top.cells
                .iter()
                .any(|cell| cell.point.chunk() != lot.door.chunk())
        );
        for cell in &top.cells {
            let boundary = [(0, -1), (-1, 0), (1, 0), (0, 1)]
                .into_iter()
                .any(|(dx, dy)| {
                    top.cell(Point::new(cell.point.x + dx, cell.point.y + dy))
                        .is_none()
                });
            if boundary {
                assert_eq!(cell.kind, FloorCellKind::Wall);
            }
        }

        let flight = after.stairs.last().unwrap();
        assert_eq!(after.stair_at(flight.upper, false), Some(flight.lower));
        assert!(
            flight
                .treads
                .iter()
                .all(|&point| top.cell(point) == Some(FloorCellKind::Opening))
        );
        let steps = reachable(top, flight.upper.point, &[]);
        assert!(steps.contains(&flight.upper.point));
        assert!(
            top.props
                .iter()
                .all(|prop| matches!(top.cell(prop.point), Some(FloorCellKind::Room(_))))
        );
        let top_units = units.iter().filter(|unit| unit.entrance.level == top.level);
        let mut private = BTreeSet::new();
        let mut unit_count = 0;
        for unit in top_units {
            unit_count += 1;
            assert_eq!(top.cell(unit.entrance.point), Some(FloorCellKind::Door));
            assert!(!steps.contains(&unit.entrance.point));
            assert!(
                unit.cells
                    .iter()
                    .all(|&point| private.insert(point) && !steps.contains(&point))
            );
            let visited = reachable(top, flight.upper.point, &[unit.entrance.point]);
            let expected = unit
                .cells
                .iter()
                .copied()
                .filter(|&point| !furnished(top, point))
                .chain([unit.entrance.point])
                .collect::<BTreeSet<_>>();
            assert_eq!(
                visited.difference(&steps).copied().collect::<BTreeSet<_>>(),
                expected
            );
            assert_room_roles(top, &unit.cells);
            if matches!(fitted.program, Program::Stack(stack) if stack.compact_kitchens
                || stack.retail.is_some_and(|retail| retail.compensating_split(top.level as u8).is_some()))
            {
                assert!(unit.cells.len() >= MIN_INFILL_AREA as usize);
            }
        }
        assert!(unit_count > 0);
        unit_count
    }

    #[test]
    fn apartment_stacks_keep_private_units_separate_from_shared_stairs() {
        let mut pair_counts = BTreeSet::new();
        let mut lobby_depths = BTreeSet::new();
        let mut hall_sides = BTreeSet::new();
        let mut found_mixed_stack = false;
        for (width, depth, facing, height) in [(9, 11, 1, 3), (13, 16, -1, 4), (17, 21, 1, 5)] {
            let lot = lot(BuildingKind::Apartment, width, depth, facing, height);
            for seed in 0..24 {
                let layout = HousingLayout::fit(seed, lot).unwrap();
                let Program::Stack(stack) = layout.program else {
                    panic!("apartment fell back");
                };
                let mut ground = lot.plan();
                let (building, dwellings) = layout.finish(&mut ground);
                let mut counts = BTreeSet::new();
                assert_eq!(building.id, lot.door);
                assert_eq!(layout.storeys(), height);
                assert_eq!(building.floors.len(), usize::from(height));
                assert_eq!(building.stairs.len(), usize::from(height) - 1);
                assert!(
                    ground
                        .tiles
                        .iter()
                        .any(|point| point.chunk() != lot.door.chunk())
                );
                check_ground(layout, building.floor(0).unwrap(), lot.service);
                for floor in &building.floors {
                    let start = if floor.level == 0 {
                        lot.door
                    } else {
                        building.stairs[floor.level as usize - 1].upper.point
                    };
                    let shared = reachable(floor, start, &[lot.door]);
                    let units = dwellings
                        .iter()
                        .filter(|unit| unit.entrance.level == floor.level)
                        .collect::<Vec<_>>();
                    counts.insert(units.len());
                    let mut private = BTreeSet::new();
                    for unit in units {
                        assert_eq!(floor.cell(unit.entrance.point), Some(FloorCellKind::Door));
                        assert!(!shared.contains(&unit.entrance.point));
                        let entry_open = reachable(floor, start, &[lot.door, unit.entrance.point]);
                        let opened = entry_open
                            .difference(&shared)
                            .copied()
                            .collect::<BTreeSet<_>>();
                        let expected = unit
                            .cells
                            .iter()
                            .copied()
                            .filter(|&point| !furnished(floor, point))
                            .chain([unit.entrance.point])
                            .collect();
                        assert_eq!(opened, expected);
                        assert!(unit.cells.windows(2).all(|points| points[0] < points[1]));
                        assert!(unit.cells.iter().all(|&cell| private.insert(cell)));
                        assert!(unit.cells.iter().all(|cell| !shared.contains(cell)));
                        assert_room_roles(floor, &unit.cells);
                    }
                    if let Some(flight) = building.stairs.get(floor.level as usize) {
                        assert!(shared.contains(&flight.lower.point));
                        assert_eq!(building.stair_at(flight.lower, true), Some(flight.upper));
                        assert_eq!(building.stair_at(flight.upper, false), Some(flight.lower));
                        let above = building.floor(flight.upper.level).unwrap();
                        assert!(
                            flight.treads.iter().all(|&point| {
                                above.cell(point) == Some(FloorCellKind::Opening)
                            })
                        );
                    }
                }
                found_mixed_stack |= counts.len() == 2;
                pair_counts.extend(counts);
                lobby_depths.insert(stack.lobby_back);
                hall_sides.insert(layout.frame.cross);
                assert_eq!(HousingLayout::fit(seed, lot), Some(layout));
            }
        }
        assert_eq!(pair_counts, BTreeSet::from([1, 2]));
        assert_eq!(lobby_depths, BTreeSet::from([1, 2]));
        assert_eq!(hall_sides, BTreeSet::from([-1, 1]));
        assert!(found_mixed_stack);
    }

    #[test]
    fn a_row_house_has_one_dwelling_and_keeps_the_ground_service_tile_clear() {
        for seed in 0..16 {
            let lot = lot(
                BuildingKind::House,
                7,
                11,
                if seed % 2 == 0 { 1 } else { -1 },
                2,
            );
            let layout = HousingLayout::fit(seed, lot).unwrap();
            let (building, dwellings) = layout.finish(&mut lot.plan());
            let floor = building.floor(0).unwrap();
            assert_eq!(layout.storeys(), 1);
            assert!(building.stairs.is_empty());
            assert_eq!(dwellings.len(), 1);
            let unit = &dwellings[0];
            assert_eq!(
                unit.entrance,
                StoreyPosition {
                    point: lot.door,
                    level: 0
                }
            );
            let expected = unit
                .cells
                .iter()
                .copied()
                .filter(|&point| !furnished(floor, point))
                .chain([lot.door])
                .collect();
            assert_eq!(reachable(floor, lot.door, &[lot.door]), expected);
            check_ground(layout, floor, lot.service);
            assert_room_roles(floor, &unit.cells);
        }
        let lot = lot(BuildingKind::Apartment, 8, 14, 1, 3);
        assert!(HousingLayout::fit(0, lot).is_none());
    }

    #[test]
    fn infill_refuses_lots_without_two_viable_upper_flats() {
        for width in 9..=15 {
            for depth in 15..=22 {
                let fits = match width {
                    9 => false,
                    10 => depth >= 21,
                    11 | 12 => depth >= 17,
                    _ => true,
                };
                for seed in 0..8 {
                    let proposed = lot(BuildingKind::Apartment, width, depth, 1, 4);
                    assert_eq!(
                        HousingLayout::fit_infill(seed, proposed).is_some(),
                        fits,
                        "{width} × {depth} metres, seed {seed}",
                    );
                }
            }
        }
        let low_rise = lot(BuildingKind::Apartment, 15, 22, 1, 3);
        assert!(HousingLayout::fit_infill(42, low_rise).is_none());
        assert!(HousingLayout::fit(42, low_rise).is_some());
    }

    #[test]
    fn compact_stacks_keep_spacious_private_rooms_and_a_shared_stair_route() {
        let mut wider_lobbies = false;
        let mut large_top_flat = false;
        for (width, depth, facing, height) in [
            (10, 21, 1, 4),
            (11, 17, -1, 4),
            (12, 18, 1, 5),
            (13, 15, -1, 5),
            (15, 22, 1, 5),
        ] {
            let proposed = lot(BuildingKind::Apartment, width, depth, facing, height);
            for seed in 0..16 {
                let layout = HousingLayout::fit_infill(seed, proposed).unwrap();
                assert_eq!(HousingLayout::fit_infill(seed, proposed), Some(layout));
                let Program::Stack(stack) = layout.program else {
                    panic!("missing apartment stack");
                };
                wider_lobbies |= stack.lobby_back == 2;
                let mut ground = proposed.plan();
                let (building, dwellings) = layout.finish(&mut ground);
                assert_eq!(building.id, proposed.door);
                assert_eq!(building.floors.len(), usize::from(height));
                assert_eq!(building.stairs.len(), usize::from(height) - 1);
                assert!(
                    ground
                        .tiles
                        .iter()
                        .any(|point| point.chunk() != proposed.door.chunk())
                );
                check_ground(layout, building.floor(0).unwrap(), proposed.service);
                for floor in &building.floors {
                    let units: Vec<_> = dwellings
                        .iter()
                        .filter(|unit| unit.entrance.level == floor.level)
                        .collect();
                    if floor.level == 0 {
                        assert_eq!(units.len(), 1);
                    } else if floor.level < height as i8 - 1 {
                        assert_eq!(units.len(), 2);
                    } else {
                        large_top_flat |= units.len() == 1;
                    }
                    let start = if floor.level == 0 {
                        proposed.door
                    } else {
                        building.stairs[floor.level as usize - 1].upper.point
                    };
                    let shared = reachable(floor, start, &[proposed.door]);
                    let mut used = BTreeSet::new();
                    for unit in units {
                        let door = unit.entrance.point;
                        assert_eq!(floor.cell(door), Some(FloorCellKind::Door));
                        assert!(!shared.contains(&door));
                        assert!(unit.cells.len() >= MIN_INFILL_AREA as usize);
                        for (room, minimum) in [
                            (RoomKind::Bath, 4),
                            (RoomKind::Kitchen, 4),
                            (RoomKind::Rest, 6),
                            (RoomKind::Living, 6),
                        ] {
                            let area = unit
                                .cells
                                .iter()
                                .filter(|&&point| {
                                    floor.cell(point) == Some(FloorCellKind::Room(room))
                                })
                                .count();
                            assert!(area >= minimum, "{width} × {depth}, {room:?}: {area}");
                        }
                        assert!(
                            unit.cells
                                .iter()
                                .all(|&point| !shared.contains(&point) && used.insert(point))
                        );
                        let entered = reachable(floor, start, &[proposed.door, door]);
                        let newly_reached: BTreeSet<_> =
                            entered.difference(&shared).copied().collect();
                        assert_eq!(
                            newly_reached,
                            unit.cells
                                .iter()
                                .copied()
                                .filter(|&point| !furnished(floor, point))
                                .chain([door])
                                .collect(),
                        );
                    }
                    if let Some(stair) = building.stairs.get(floor.level as usize) {
                        assert!(shared.contains(&stair.lower.point));
                        assert_eq!(building.stair_at(stair.lower, true), Some(stair.upper));
                        assert_eq!(building.stair_at(stair.upper, false), Some(stair.lower));
                    }
                }
            }
        }
        assert!(wider_lobbies && large_top_flat);
    }

    #[test]
    fn storefronts_preserve_units_and_stairs_for_single_and_paired_grade_plans() {
        let mut paired_grade = 0;
        let mut single_grade = 0;
        let mut infill = 0;
        for (width, depth, facing, levels) in [(10, 21, -1, 4), (12, 18, 1, 4), (14, 21, -1, 5)] {
            let proposed = lot(BuildingKind::Apartment, width, depth, facing, levels);
            for seed in 0..48 {
                let layouts = [
                    HousingLayout::fit(seed, proposed),
                    HousingLayout::fit_infill(seed, proposed),
                ];
                for (index, baseline) in layouts.into_iter().enumerate() {
                    let Some(baseline) = baseline else { continue };
                    let Some(layout) = baseline.fit_storefront(seed) else {
                        continue;
                    };
                    assert!(baseline.storefront().is_none());
                    assert_eq!(baseline.fit_storefront(seed), Some(layout));
                    assert!(layout.fit_storefront(seed).is_none());
                    let replaced = check_storefront(proposed, baseline, layout);
                    if replaced {
                        paired_grade += 1;
                    } else {
                        single_grade += 1;
                    }
                    infill += usize::from(index == 1);
                }
            }
        }
        assert!(paired_grade > 10 && single_grade > 10 && infill > 10);
        let narrow = HousingLayout::fit(42, lot(BuildingKind::Apartment, 9, 21, 1, 4)).unwrap();
        let short = HousingLayout::fit(42, lot(BuildingKind::Apartment, 12, 13, 1, 4)).unwrap();
        assert!(narrow.fit_storefront(42).is_none());
        assert!(short.fit_storefront(42).is_none());
    }

    #[test]
    fn some_generated_metro_apartments_can_keep_all_homes_with_retail() {
        use crate::district::LotProgram;

        let anchor = Settlement {
            id: 43,
            center: Point::new(-12, -52),
            kind: SettlementKind::Metro,
            radius: 4_000,
        };
        let mut proposed = 0;
        let mut fitted = 0;
        for seed in [42, 731, 20261117] {
            let district = District::new(seed, anchor).with_urban_programs(Some(anchor.center));
            for y in -5..=5 {
                for x in -5..=5 {
                    for lot in district.lots(district.block(Point::new(x, y))) {
                        let Some(LotProgram::Housing(baseline)) = lot.program else {
                            continue;
                        };
                        if lot.kind != BuildingKind::Apartment {
                            continue;
                        }
                        proposed += 1;
                        if let Some(layout) = baseline.fit_storefront(seed) {
                            fitted += 1;
                            check_storefront(lot, baseline, layout);
                        }
                    }
                }
            }
        }
        assert!(
            fitted >= 20 && fitted * 10 >= proposed,
            "{fitted} of {proposed}"
        );
    }

    fn check_storefront(lot: BuildingLot, baseline: HousingLayout, fitted: HousingLayout) -> bool {
        let grade = lot.plan();
        let (before, old_units) = baseline.finish(&mut grade.clone());
        let mut modified = grade.clone();
        let (after, units) = fitted.finish(&mut modified);
        let shop = fitted.storefront().unwrap();
        assert_eq!(after.id, before.id);
        assert_eq!(after.stairs, before.stairs);
        assert_eq!(after.floors.len(), before.floors.len());
        assert_eq!(grade.tiles, modified.tiles);
        assert_eq!(grade.storeys, modified.storeys);
        assert_eq!(grade.door, modified.door);
        assert_eq!(grade.supply, modified.supply);
        assert_ne!(shop.entrance, lot.door);
        assert_eq!(shop.entrance.y, lot.door.y);
        let frontage = shop.frontage_min_x..=shop.frontage_max_x;
        assert!(frontage.contains(&shop.entrance.x));
        assert!(!frontage.contains(&lot.door.x));
        assert!(
            frontage
                .into_iter()
                .all(|x| grade.tiles.contains(&Point::new(x, lot.door.y)))
        );
        assert_eq!(units.len(), old_units.len());
        let grade_before = old_units
            .iter()
            .filter(|unit| unit.entrance.level == 0)
            .count();
        let mut replacement = 0;
        for (old, current) in before.floors.iter().zip(&after.floors) {
            assert_eq!(
                old.cells.iter().map(|cell| cell.point).collect::<Vec<_>>(),
                current
                    .cells
                    .iter()
                    .map(|cell| cell.point)
                    .collect::<Vec<_>>(),
            );
            let grade = current.level == 0;
            let floor_units: Vec<_> = units
                .iter()
                .filter(|unit| unit.entrance.level == current.level)
                .collect();
            if grade {
                assert_eq!(floor_units.len(), 1);
                assert!(floor_units[0].cells.len() >= MIN_INFILL_AREA as usize);
            } else if old != current {
                replacement += 1;
                assert_eq!(floor_units.len(), 2);
                assert!(
                    floor_units
                        .iter()
                        .all(|unit| unit.cells.len() >= MIN_INFILL_AREA as usize)
                );
            }
            let start = if grade {
                lot.door
            } else {
                after.stairs[(current.level - 1) as usize].upper.point
            };
            let open = [lot.door];
            let shared = reachable(current, start, &open);
            for unit in floor_units {
                assert!(unit.cells.iter().all(|cell| !shared.contains(cell)));
                let opened = reachable(current, start, &[lot.door, unit.entrance.point]);
                assert_eq!(
                    opened.difference(&shared).copied().collect::<BTreeSet<_>>(),
                    unit.cells
                        .iter()
                        .copied()
                        .filter(|&cell| !furnished(current, cell))
                        .chain([unit.entrance.point])
                        .collect(),
                );
            }
            if let Some(flight) = after.stairs.get(current.level as usize) {
                assert!(shared.contains(&flight.lower.point));
            }
        }
        assert_eq!(replacement, grade_before - 1);

        let ground = after.floor(0).unwrap();
        assert_eq!(ground.cell(lot.door), Some(FloorCellKind::Door));
        assert_eq!(ground.cell(shop.entrance), Some(FloorCellKind::Door));
        assert_eq!(ground.cell(shop.stockroom_door), Some(FloorCellKind::Door));
        check_ground(fitted, ground, lot.service);
        let retail = reachable(ground, shop.entrance, &[shop.entrance]);
        assert!(retail.len() >= 10);
        assert!(retail.iter().all(|&point| point == shop.entrance
            || ground.cell(point) == Some(FloorCellKind::Room(RoomKind::Retail))));
        let sheltered = reachable(ground, shop.entrance, &[shop.entrance, shop.stockroom_door]);
        assert!(sheltered.contains(&shop.stockroom_door));
        let stock: Vec<_> = sheltered
            .difference(&retail)
            .copied()
            .filter(|&point| point != shop.stockroom_door)
            .collect();
        assert!(stock.len() >= 7 && stock.into_iter().all(|point| ground.cell(point) == Some(FloorCellKind::Room(RoomKind::Storage))));
        let all_doors: Vec<_> = ground
            .cells
            .iter()
            .filter_map(|cell| (cell.kind == FloorCellKind::Door).then_some(cell.point))
            .collect();
        let all_retail = reachable(ground, shop.entrance, &all_doors);
        let all_housing = reachable(ground, lot.door, &all_doors);
        assert_eq!(all_retail, sheltered);
        assert!(all_retail.is_disjoint(&all_housing));
        assert!(ground.cells.iter().all(|cell| {
            !cell.kind.walkable()
                || furnished(ground, cell.point)
                || all_retail.contains(&cell.point)
                || all_housing.contains(&cell.point)
        }));
        replacement > 0
    }

    fn lot(kind: BuildingKind, width: i32, depth: i32, facing: i32, height: u8) -> BuildingLot {
        let anchor = Settlement {
            id: 43,
            center: Point::new(0, 0),
            kind: SettlementKind::Metro,
            radius: 1_000,
        };
        let district = District::new(42, anchor);
        let mut lot = district.lots(district.block(Point::new(0, 0)))[0];
        lot.body = Rect {
            min: Point::new(-4, -30),
            max: Point::new(width - 4, depth - 30),
        };
        lot.wing = None;
        lot.kind = kind;
        lot.facing = facing;
        lot.storeys = height;
        let front = if facing > 0 {
            lot.body.min.y
        } else {
            lot.body.max.y - 1
        };
        lot.door = Point::new(lot.body.center().x, front);
        lot.service = Point::new(lot.door.x + 1, front + facing * (depth - 3));
        lot
    }

    fn check_ground(layout: HousingLayout, floor: &FloorPlan, service: Point) {
        assert!(matches!(floor.cell(service), Some(FloorCellKind::Room(_))));
        assert!(!furnished(floor, service));
        for &FloorCell { point, kind } in &floor.cells {
            let expected = match kind {
                FloorCellKind::Door => Some(Feature::Door),
                FloorCellKind::Wall => Some(Feature::Wall),
                FloorCellKind::Room(room) => {
                    assert_eq!(layout.room(point), room);
                    None
                }
                FloorCellKind::Opening => panic!("opening on the ground floor"),
            };
            assert_eq!(layout.feature(point), expected);
        }
    }

    fn assert_room_roles(floor: &FloorPlan, cells: &[Point]) {
        for use_kind in [
            RoomKind::Living,
            RoomKind::Kitchen,
            RoomKind::Rest,
            RoomKind::Bath,
        ] {
            assert!(
                cells
                    .iter()
                    .any(|&point| floor.cell(point) == Some(FloorCellKind::Room(use_kind)))
            );
        }
    }

    fn furnished(floor: &FloorPlan, point: Point) -> bool {
        floor.props.iter().any(|prop| prop.point == point)
    }

    fn reachable(floor: &FloorPlan, start: Point, open: &[Point]) -> BTreeSet<Point> {
        let mut seen = BTreeSet::new();
        let mut frontier = VecDeque::from([start]);
        while let Some(point) = frontier.pop_front() {
            let permitted = floor.cell(point).is_some_and(|kind| {
                matches!(kind, FloorCellKind::Room(_))
                    || (kind == FloorCellKind::Door && open.contains(&point))
            });
            if !permitted || furnished(floor, point) || !seen.insert(point) {
                continue;
            }
            for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
                frontier.push_back(Point::new(point.x + dx, point.y + dy));
            }
        }
        seen
    }
}
