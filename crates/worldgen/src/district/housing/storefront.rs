//! A street shop sharing the shell of an otherwise residential stack.

use crate::{Point, PropRole, PropSlot, RoomKind, StorefrontPlan, sample, storeys::FloorCellKind};

use super::{
    FLAT_LEFT, Flat, Frame, HALL_WALL_X, MIN_FLAT_DEPTH, MIN_INFILL_AREA, Stack, private_area,
};

const RETAIL: u64 = 0x7a1f_a6c1_07b2_b51e;
const MIN_SALES_DEPTH: i32 = 2;
const MIN_STOCK_DEPTH: i32 = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Retail {
    pub(super) entrance: Point,
    lobby_wall: i32,
    stockroom_door: Point,
    division: i32,
    replacement: Option<(u8, i32)>,
}

impl Retail {
    pub(super) fn fit(frame: Frame, entrance: Point, stack: Stack, seed: u64) -> Option<Self> {
        if frame.width < 10 || stack.retail.is_some() {
            return None;
        }
        // Give the original entrance a clear route to the stair. The shop
        // gets its own bay on the farther side of the entrance.
        let lobby_wall = entrance.x + 1;
        let street_min = lobby_wall + 1;
        let street_max = frame.width - 2;
        if street_max <= street_min {
            return None;
        }
        let grade_front = stack.flats_front();
        let flat_width = frame.width - FLAT_LEFT - 1;
        let private_depth = (MIN_FLAT_DEPTH..stack.flats_back - grade_front)
            .find(|&depth| private_area(flat_width, depth) >= MIN_INFILL_AREA)?;
        let grade_min = grade_front + MIN_SALES_DEPTH + 1 + MIN_STOCK_DEPTH;
        let grade_max = stack.flats_back - private_depth - 1;
        if grade_min > grade_max {
            return None;
        }

        let world_door = frame.world(entrance);
        let roll = sample(seed, RETAIL, world_door.x, world_door.y);
        let paired_grade = stack.paired_levels & 1 != 0;
        // Keep the rear flat as-is if the old division has space for both
        // of the new retail rooms and an appropriately sized dwelling.
        let division = if paired_grade && (grade_min..=grade_max).contains(&stack.split) {
            stack.split
        } else {
            choose(grade_min, grade_max, roll >> 12)
        };
        let replacement = if paired_grade {
            let upper_min = grade_front + private_depth;
            if upper_min > grade_max {
                return None;
            }
            let available =
                || (1..stack.levels).filter(|&level| stack.paired_levels & (1 << level) == 0);
            let count = available().count() as u64;
            let level = available().nth((roll >> 24).checked_rem(count)? as usize)?;
            let split = if (upper_min..=grade_max).contains(&stack.split) {
                stack.split
            } else {
                choose(upper_min, grade_max, roll >> 28)
            };
            Some((level, split))
        } else {
            None
        };
        let stockroom_door = Point::new(
            choose(FLAT_LEFT + 1, frame.width - 3, roll >> 32),
            choose(
                grade_front + MIN_SALES_DEPTH,
                division - MIN_STOCK_DEPTH - 1,
                roll >> 40,
            ),
        );
        Some(Self {
            entrance: Point::new(choose(street_min, street_max, roll), 0),
            lobby_wall,
            stockroom_door,
            division,
            replacement,
        })
    }

    pub(super) fn plan(self, frame: Frame) -> StorefrontPlan {
        let a = frame.world(Point::new(self.lobby_wall + 1, 0)).x;
        let b = frame.world(Point::new(frame.width - 1, 0)).x;
        StorefrontPlan {
            entrance: frame.world(self.entrance),
            stockroom_door: frame.world(self.stockroom_door),
            frontage_min_x: a.min(b),
            frontage_max_x: a.max(b),
        }
    }

    pub(super) fn compensating_split(self, level: u8) -> Option<i32> {
        self.replacement
            .filter(|&(floor, _)| floor == level)
            .map(|(_, split)| split)
    }

    pub(super) fn rear_flat(self, back: i32) -> Flat {
        Flat {
            front: self.division + 1,
            back,
        }
    }

    pub(super) fn cell(self, local: Point, grade_front: i32) -> Option<FloorCellKind> {
        use FloorCellKind::{Door, Room, Wall};

        if local.y < grade_front {
            if local.x > self.lobby_wall {
                return Some(Room(RoomKind::Retail));
            }
            return (local.x == self.lobby_wall
                || (local.y == grade_front - 1 && local.x >= HALL_WALL_X))
                .then_some(Wall);
        }
        if local.y >= self.division || local.x < HALL_WALL_X {
            return None;
        }
        Some(if local.x == HALL_WALL_X {
            Wall
        } else if local.y < self.stockroom_door.y {
            Room(RoomKind::Retail)
        } else if local.y > self.stockroom_door.y {
            Room(RoomKind::Storage)
        } else if local == self.stockroom_door {
            Door
        } else {
            Wall
        })
    }

    pub(super) fn fixtures(self, frame: Frame, grade_front: i32) -> [PropSlot; 3] {
        [
            frame.fixture(Point::new(frame.width - 2, grade_front), PropRole::Counter),
            frame.fixture(
                Point::new(FLAT_LEFT, self.stockroom_door.y - 1),
                PropRole::Table,
            ),
            frame.fixture(
                Point::new(frame.width - 2, self.division - 1),
                PropRole::Shelf,
            ),
        ]
    }
}

fn choose(first: i32, last: i32, roll: u64) -> i32 {
    first + (roll % (last - first + 1) as u64) as i32
}
