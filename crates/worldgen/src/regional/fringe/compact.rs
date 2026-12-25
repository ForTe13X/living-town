//! Original compact house programs fitted inside an existing fringe parcel.

use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind, sample,
    storeys::{
        BuildingStoreys, DwellingPlan, FloorCell, FloorCellKind, FloorPlan, StairFlight,
        StoreyPosition,
    },
};

const COMPACT_PROGRAM: u64 = 0xf2cb_72c0_01bd_62e5;
const KITCHEN_EXIT: u64 = 0xd4cc_ff2f_9ce3_71bd;
const NEIGHBORS: [(i32, i32); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum CompactHouseFamily {
    /// Front hall with separate doors into the living room and kitchen.
    EntryHall,
    /// Front living room with an open threshold into the rear passage.
    LivingEntry,
    /// Two-level house with an internal stair and an inset bedroom floor.
    TwoStorey,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
enum StackProgram {
    OpenHall,
    Standard,
    FamilyRooms,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
struct KitchenExit {
    door: (i32, i32),
    outside: (i32, i32),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(in crate::regional) struct CompactHouse {
    pub(in crate::regional) family: CompactHouseFamily,
    stack: StackProgram,
    mirror: i32,
    left: i32,
    right: i32,
    back: i32,
    rear_notch: bool,
    extra_room: bool,
    upper_setback: i32,
    kitchen_exit: Option<KitchenExit>,
}

impl CompactHouse {
    pub(in crate::regional) fn new(seed: u64, entry: Point, available_depth: i32) -> Self {
        use CompactHouseFamily::{EntryHall, LivingEntry, TwoStorey};

        let roll = sample(seed, COMPACT_PROGRAM, entry.x, entry.y);
        let width_step = ((roll >> 10) % 3) as i32;
        let depth_step = ((roll >> 17) % 4) as i32;
        let family = match roll % 100 {
            0..=44 => TwoStorey,
            45..=71 => EntryHall,
            _ => LivingEntry,
        };
        let scale = (roll >> 48) % 100;
        let stack = match scale {
            0..=22 => StackProgram::OpenHall,
            23..=76 => StackProgram::Standard,
            _ => StackProgram::FamilyRooms,
        };
        let bias = width_step % 2;
        let (left, right, back) = match (family, stack) {
            (TwoStorey, StackProgram::OpenHall) => (-5, 5 + width_step, 11 + depth_step.min(2)),
            (TwoStorey, StackProgram::Standard) => {
                (-6 - bias, 6 + width_step - bias, 13 + depth_step.min(2))
            }
            (TwoStorey, StackProgram::FamilyRooms) => {
                (-7 - bias, 7 + width_step - bias, 18 + depth_step)
            }
            (EntryHall, StackProgram::OpenHall) => {
                (-4, 4 + (width_step % 2), 11 + (depth_step % 2))
            }
            (LivingEntry, StackProgram::OpenHall) => {
                (-4, 5 + (width_step % 2), 11 + (depth_step % 2))
            }
            (_, StackProgram::Standard) => (-5, 5 + width_step, 11 + depth_step),
            (_, StackProgram::FamilyRooms) => (-6, 6 + width_step, 15 + depth_step),
        };
        let back = back.min(available_depth);
        let setback = 1 + ((roll >> 42) & 1) as i32;
        Self {
            family,
            stack,
            mirror: if roll & 0x100 == 0 { 1 } else { -1 },
            left,
            right,
            back,
            rear_notch: (roll >> 28) % 100 < 58,
            extra_room: (roll >> 35) % 100 < 67,
            upper_setback: if family == TwoStorey && stack == StackProgram::FamilyRooms {
                (setback + 1).min(back - 16)
            } else {
                setback
            },
            kitchen_exit: None,
        }
    }

    pub(super) fn with_kitchen_exit(
        mut self,
        seed: u64,
        id: Point,
        forward: [i32; 2],
        lawn: impl Fn(Point) -> bool,
    ) -> Self {
        use FloorCellKind::{Room, Wall};

        let roll = sample(seed, KITCHEN_EXIT, id.x, id.y);
        let chance = if self.family == CompactHouseFamily::TwoStorey {
            50
        } else {
            39
        };
        if roll % 100 >= chance {
            return self;
        }

        let props = self.fixtures(0);
        let mut candidates = Vec::new();
        // No new front opening. The door span must have both wall jambs and
        // connect one clear kitchen tile to the existing lawn across the wall.
        for y in 1..=self.back {
            for x in self.left..=self.right {
                if self.cell(0, x, y) != Some(Wall) {
                    continue;
                }
                for (dx, dy) in NEIGHBORS {
                    let inside = (x - dx, y - dy);
                    let outside = (x + dx, y + dy);
                    if self.occupied(0, outside.0, outside.1)
                        || self.cell(0, inside.0, inside.1) != Some(Room(RoomKind::Kitchen))
                        || self.cell(0, x - dy, y + dx) != Some(Wall)
                        || self.cell(0, x + dy, y - dx) != Some(Wall)
                        || props.iter().any(|&(px, py, _)| (px, py) == inside)
                        || !lawn(self.world(id, forward, outside))
                    {
                        continue;
                    }
                    candidates.push(KitchenExit {
                        door: (x, y),
                        outside,
                    });
                }
            }
        }
        if !candidates.is_empty() {
            self.kitchen_exit = Some(candidates[((roll >> 32) % candidates.len() as u64) as usize]);
        }
        self
    }

    /// Change the program while retaining the same grade envelope and entrance.
    pub(in crate::regional) fn neighbor_variant(
        mut self,
        change_grade: bool,
        change_upper: bool,
    ) -> Self {
        if change_grade {
            if self.family != CompactHouseFamily::TwoStorey {
                self.extra_room = !self.extra_room;
            } else if self.stack != StackProgram::OpenHall {
                self.stack = StackProgram::OpenHall;
            } else if self.right >= 6 && self.back >= 13 {
                self.stack = StackProgram::Standard;
            }
        }
        if change_upper && self.family == CompactHouseFamily::TwoStorey {
            self.upper_setback = if self.stack == StackProgram::FamilyRooms {
                if self.upper_setback == 2 && self.back >= 19 {
                    3
                } else {
                    2
                }
            } else if self.upper_setback == 1 {
                2
            } else {
                1
            };
        }
        self
    }

    pub(super) fn kitchen_exit(self, id: Point, forward: [i32; 2]) -> Option<(Point, Point)> {
        self.kitchen_exit.map(|exit| {
            (
                self.world(id, forward, exit.door),
                self.world(id, forward, exit.outside),
            )
        })
    }

    fn world(self, id: Point, [fx, fy]: [i32; 2], (x, y): (i32, i32)) -> Point {
        let across = x * self.mirror;
        Point::new(id.x + across * fy + y * fx, id.y - across * fx + y * fy)
    }

    pub(super) fn ground_cell(self, across: i32, inward: i32) -> Option<FloorCellKind> {
        self.cell(0, across * self.mirror, inward)
    }

    pub(in crate::regional) fn plan(self, id: Point, forward: [i32; 2]) -> BuildingPlan {
        let world = |x, y| self.world(id, forward, (x, y));
        let levels = if self.family == CompactHouseFamily::TwoStorey {
            2
        } else {
            1
        };
        let facing = match forward {
            [0, 1] => 0,
            [-1, 0] => 1,
            [0, -1] => 2,
            _ => 3,
        };
        let mut floors = Vec::new();
        for level in 0..levels {
            let (left, right, back) = self.bounds(level);
            let mut cells = Vec::new();
            for y in 0..=back {
                for x in left..=right {
                    if let Some(kind) = self.cell(level, x, y) {
                        cells.push(FloorCell {
                            point: world(x, y),
                            kind,
                        });
                    }
                }
            }
            cells.sort_unstable_by_key(|cell| cell.point);
            let props = self
                .fixtures(level)
                .into_iter()
                .filter_map(|(x, y, role)| {
                    matches!(self.cell(level, x, y), Some(FloorCellKind::Room(_))).then_some(
                        PropSlot {
                            point: world(x, y),
                            role,
                            facing,
                        },
                    )
                })
                .collect();
            floors.push(FloorPlan {
                edges: Vec::new(),
                level,
                cells,
                props,
            });
        }

        let grade = &floors[0];
        let mut tiles: Vec<_> = grade.cells.iter().map(|cell| cell.point).collect();
        tiles.sort_unstable_by_key(|point| (point.y, point.x));
        let dwelling_cells = grade
            .cells
            .iter()
            .filter_map(|cell| matches!(cell.kind, FloorCellKind::Room(_)).then_some(cell.point))
            .collect();
        let mut room_tiles: Vec<_> = grade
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
            .collect();
        room_tiles.sort_unstable_by_key(|(point, _)| (point.y, point.x));
        let entrance = StoreyPosition {
            point: id,
            level: 0,
        };
        let stairs = if levels == 2 {
            vec![StairFlight {
                lower: StoreyPosition {
                    point: world(0, 3),
                    level: 0,
                },
                upper: StoreyPosition {
                    point: world(0, 7),
                    level: 1,
                },
                treads: [4, 5, 6].map(|y| world(0, y)),
            }]
        } else {
            Vec::new()
        };
        BuildingPlan {
            id,
            kind: BuildingKind::House,
            storeys: levels as u8,
            door: id,
            supply: world(0, 1),
            tiles,
            room_tiles,
            props: grade.props.clone(),
            resolved_storeys: Some(Box::new(BuildingStoreys {
                upper_home: Default::default(),
                lodging: Default::default(),
                kitchen_runs: Default::default(),
                domestic_rooms: Default::default(),
                seating: Default::default(),
                id,
                floors,
                stairs,
            })),
            dwellings: vec![DwellingPlan {
                entrance,
                cells: dwelling_cells,
            }],
            detached_family: None,
            storefront: None,
        }
    }

    fn bounds(self, level: i8) -> (i32, i32, i32) {
        if level == 0 {
            (self.left, self.right, self.back)
        } else {
            (
                self.left + 1,
                self.right - i32::from(self.stack != StackProgram::OpenHall),
                self.back - self.upper_setback,
            )
        }
    }

    // All programs use metres from the street door, with positive y inward.
    // The inset upper plate and its notch remain inside the occupied grade plate.
    fn occupied(self, level: i8, x: i32, y: i32) -> bool {
        let (left, right, back) = self.bounds(level);
        (left..=right).contains(&x)
            && (0..=back).contains(&y)
            && !(self.rear_notch && x <= self.left + 1 && y >= self.back - 2)
    }

    fn cell(self, level: i8, x: i32, y: i32) -> Option<FloorCellKind> {
        use FloorCellKind::{Door, Wall};

        if !self.occupied(level, x, y) {
            return None;
        }
        if level == 0
            && ((x, y) == (0, 0) || self.kitchen_exit.is_some_and(|exit| exit.door == (x, y)))
        {
            return Some(Door);
        }
        if NEIGHBORS
            .into_iter()
            .any(|(dx, dy)| !self.occupied(level, x + dx, y + dy))
        {
            return Some(Wall);
        }
        Some(match self.family {
            CompactHouseFamily::EntryHall => self.entry_hall(x, y),
            CompactHouseFamily::LivingEntry => self.living_entry(x, y),
            CompactHouseFamily::TwoStorey => self.stack_cell(level, x, y),
        })
    }

    fn entry_hall(self, x: i32, y: i32) -> FloorCellKind {
        use FloorCellKind::{Door, Room, Wall};
        use RoomKind::{Bath, Circulation, Kitchen, Living, Rest};

        let service_wall = self.back / 2;
        let bath_wall = self.back - 3;
        if matches!((x, y), (-1, 2) | (1, 3))
            || (x, y) == (1, self.back - 2)
            || (x, y) == (-1, self.back - 4)
            || (self.extra_room && (x, y) == (1, 6))
        {
            Door
        } else if x.abs() == 1
            || (x < -1 && y == service_wall)
            || (x > 1 && (y == bath_wall || (self.extra_room && y == 4)))
        {
            Wall
        } else if x == 0 {
            Room(Circulation)
        } else if x < 0 {
            if y < service_wall {
                Room(Living)
            } else {
                Room(Kitchen)
            }
        } else if y < bath_wall {
            Room(Rest)
        } else {
            Room(Bath)
        }
    }

    fn living_entry(self, x: i32, y: i32) -> FloorCellKind {
        use FloorCellKind::{Door, Room, Wall};
        use RoomKind::{Bath, Circulation, Kitchen, Living, Rest, Storage};

        let division = self.back / 2;
        let bath_wall = division + 3;
        if y < division {
            match (x, y) {
                (2, 2) => Door,
                (2, _) => Wall,
                (3.., _) => Room(Kitchen),
                _ => Room(Living),
            }
        } else if x == 0 {
            Room(Circulation)
        } else if y == division || (x > 0 && y == bath_wall) {
            Wall
        } else if x > 0 && y > bath_wall {
            match (self.extra_room, x) {
                (false, _) => Room(Circulation),
                (true, 1) if y == bath_wall + 1 => Door,
                (true, 1) => Wall,
                (true, _) => Room(Storage),
            }
        } else if x.abs() == 1 {
            if y == division + 1 { Door } else { Wall }
        } else if x < 0 {
            Room(Rest)
        } else {
            Room(Bath)
        }
    }

    fn stack_cell(self, level: i8, x: i32, y: i32) -> FloorCellKind {
        use FloorCellKind::{Door, Opening, Room, Wall};
        use RoomKind::{Bath, Circulation, Kitchen, Living, Rest, Storage, Workshop};

        let upper = level > 0;
        if x == 0 && upper && (4..=6).contains(&y) {
            return Opening;
        }
        if self.stack == StackProgram::OpenHall {
            return Self::open_stack_cell(upper, x, y);
        }

        let (_, _, back) = self.bounds(level);
        let family_rooms = self.stack == StackProgram::FamilyRooms;
        let living_wall = if family_rooms { 7 } else { 6 };
        if (0..=1).contains(&x) {
            Room(Circulation)
        } else if x == -1 {
            if matches!(y, 2 | 8) || (family_rooms && y == 13) {
                Door
            } else {
                Wall
            }
        } else if x == 2 {
            if matches!(y, 2 | 5)
                || (family_rooms && matches!(y, 10 | 14))
                || (!family_rooms && y == back - 1)
            {
                Door
            } else {
                Wall
            }
        } else if x < -1 {
            match y {
                _ if y == living_wall => Wall,
                11 if family_rooms => Wall,
                _ if upper => Room(Rest),
                _ if y < living_wall => Room(Living),
                12.. if family_rooms => Room(Workshop),
                _ => Room(Kitchen),
            }
        } else {
            match y {
                4 | 7 => Wall,
                1..=3 if upper => Room(Rest),
                1..=3 => Room(Workshop),
                5..=6 => Room(Bath),
                13 if family_rooms => Wall,
                14.. if family_rooms => Room(Rest),
                8..=12 if family_rooms && upper => Room(Workshop),
                _ => Room(Storage),
            }
        }
    }

    fn open_stack_cell(upper: bool, x: i32, y: i32) -> FloorCellKind {
        use FloorCellKind::{Door, Room, Wall};
        use RoomKind::{Bath, Circulation, Kitchen, Living, Rest};

        // The open ground-floor living room and wider hall alcoves remove
        // two enclosed rooms from the deeper household program.
        match (x, y) {
            (0..=1, _) => Room(Circulation),
            (-1, 2) if upper => Door,
            (-1, 8) => Door,
            (-1, 1..=5) if !upper => Room(Living),
            (-1, _) | (..=-2, 6) => Wall,
            (..=-2, _) if upper => Room(Rest),
            (..=-2, 1..=5) => Room(Living),
            (..=-2, _) => Room(Kitchen),
            (2, 5) => Door,
            (2.., 4 | 7) | (2, 6) => Wall,
            (3.., 5..=6) => Room(Bath),
            _ => Room(Circulation),
        }
    }

    fn fixtures(self, level: i8) -> Vec<(i32, i32, PropRole)> {
        use CompactHouseFamily::{EntryHall, LivingEntry, TwoStorey};
        use PropRole::{Chair, Cot, Counter, Shelf, Table};

        let (left, right, back) = self.bounds(level);
        match self.family {
            EntryHall => {
                let fridge = if self.rear_notch && left == -4 {
                    (left + 2, back - 3, Shelf)
                } else {
                    (left + 1, back - 5, Shelf)
                };
                let mut props = vec![
                    (left + 1, 3, Table),
                    fridge,
                    (left + 1, back - 4, Counter),
                    (left + 1, 1, Chair),
                    (left + 2, 1, Chair),
                    (right - 1, 2, Cot),
                    (right - 1, 3, Cot),
                    (right - 1, back - 1, Chair),
                    (2, back - 1, Counter),
                ];
                if self.extra_room {
                    props.push((right - 1, 6, Cot));
                }
                props
            }
            LivingEntry => {
                let bath_end = back / 2 + 2;
                let mut props = vec![
                    (left + 1, 3, Table),
                    (right - 1, 1, Shelf),
                    (right - 1, 2, Counter),
                    (left + 1, 1, Chair),
                    (left + 2, 1, Chair),
                    (left + 1, back / 2 + 1, Cot),
                    (right - 1, bath_end, Chair),
                    (2, bath_end, Counter),
                ];
                if self.extra_room {
                    props.push((right - 1, back - 1, Shelf));
                }
                props
            }
            TwoStorey => self.stack_fixtures(level),
        }
    }

    fn stack_fixtures(self, level: i8) -> Vec<(i32, i32, PropRole)> {
        use PropRole::{Chair, Cot, Counter, Shelf, Table};

        let (left, right, back) = self.bounds(level);
        let mut props = if level == 0 {
            let cooking_start = if self.stack == StackProgram::FamilyRooms {
                8
            } else {
                7
            };
            let range_x = if self.rear_notch && back == 11 {
                left + 2
            } else {
                left + 1
            };
            vec![
                (left + 1, 3, Table),
                (left + 1, cooking_start, Shelf),
                (range_x, cooking_start + 1, Counter),
            ]
        } else {
            vec![(left + 1, 2, Cot), (left + 1, 3, Cot), (left + 1, 8, Cot)]
        };
        props.extend([(right - 1, 6, Chair), (3, 6, Counter)]);
        if self.stack != StackProgram::OpenHall {
            let front = if level == 0 { Counter } else { Cot };
            props.push((right - 1, 2, front));
            if self.stack == StackProgram::FamilyRooms {
                let rear = if level == 0 { Table } else { Cot };
                props.extend([
                    (left + 1, 13, rear),
                    (right - 1, 10, Shelf),
                    (right - 1, back - 1, Cot),
                ]);
            } else {
                props.push((right - 1, back - 1, Shelf));
            }
        }
        props
    }
}
