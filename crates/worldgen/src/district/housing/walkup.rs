//! Paired walk-up flats with independently gated common vestibules.

use crate::{Point, RoomKind, sample, storeys::FloorCellKind};

use super::{
    FLAT_LEFT, Flat, HousingLayout, MIN_INFILL_AREA, MIN_INFILL_WIDTH, Program, private_area,
};

const WALKUP_VESTIBULES: u64 = 0x91a7_120d_84b2_a079;
const VESTIBULE_PRIVATE_AREA_COST: i32 = 5;

impl HousingLayout {
    pub(in crate::district) fn walkup_vestibule_levels(self, seed: u64) -> Option<u16> {
        let Program::Stack(stack) = self.program else {
            return None;
        };
        if !stack.compact_kitchens || stack.retail.is_some() || stack.tower.is_some() {
            return None;
        }
        let door = self.frame.world(self.entrance);
        if sample(seed, WALKUP_VESTIBULES, door.x, door.y) & 1 != 0 {
            return None;
        }

        let mut levels = 0;
        for level in 1..stack.levels {
            let [Some(front), Some(rear)] = stack.flats(level) else {
                continue;
            };
            let width = self.frame_on(level).width;
            let flat_width = width - FLAT_LEFT - 1;
            // Keep a full sleeping alcove behind the new vestibule wall and
            // enough space to approach the relocated table from the living room.
            if width >= MIN_INFILL_WIDTH
                && [front, rear].into_iter().all(|flat| {
                    private_area(flat_width, flat.back - flat.front) - VESTIBULE_PRIVATE_AREA_COST
                        >= MIN_INFILL_AREA
                })
            {
                levels |= 1 << level;
            }
        }
        Some(levels)
    }

    pub(in crate::district) fn with_walkup_vestibule_levels(mut self, levels: u16) -> Self {
        if let Program::Stack(stack) = &mut self.program {
            stack.vestibule_levels = levels;
        }
        self
    }
}

impl Flat {
    pub(super) fn vestibule_contains(self, local: Point) -> bool {
        local.x == FLAT_LEFT && (self.front..=self.front + 1).contains(&local.y)
    }

    pub(super) fn vestibule_door(self) -> Point {
        Point::new(FLAT_LEFT + 1, self.front + 1)
    }

    pub(super) fn vestibule_cell(self, local: Point) -> Option<FloorCellKind> {
        use FloorCellKind::{Door, Room, Wall};

        if self.vestibule_contains(local) {
            return Some(Room(RoomKind::Circulation));
        }
        if local == self.vestibule_door() {
            return Some(Door);
        }

        // Enclose the two shared cells. Move the old bedroom casing inward
        // one tile so it stays accessible beyond the private threshold.
        match (local.x - FLAT_LEFT, local.y) {
            (0, y) if y == self.front + 2 || y == self.rear_wall() => Some(Wall),
            (1, y) if y == self.front => Some(Wall),
            (1, y) if y == self.rear_wall() => Some(Room(RoomKind::Circulation)),
            _ => None,
        }
    }
}
