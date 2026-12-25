use crate::{Point, sample};

use super::{
    FLAT_LEFT, Flat, Frame, MIN_FLAT_DEPTH, MIN_INFILL_AREA, MIN_INFILL_WIDTH, Stack, private_area,
};

const UPPER_SETBACK: u64 = 0x46fe_6b49_e061_a702;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Edge {
    Rear,
    FarSide,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct TopSetback {
    rear: u8,
    far_side: u8,
    split: Option<i32>,
}

impl TopSetback {
    pub(super) fn fit(frame: Frame, entrance: Point, stack: Stack, seed: u64) -> Option<Self> {
        if stack.levels < 2 || stack.setback.is_some() {
            return None;
        }
        let door = frame.world(entrance);
        let roll = sample(seed, UPPER_SETBACK, door.x, door.y);
        let [preferred, alternate] = if roll & 1 == 0 {
            [Edge::Rear, Edge::FarSide]
        } else {
            [Edge::FarSide, Edge::Rear]
        };
        let two_edges = Self {
            rear: 1 + ((roll >> 3) & 1) as u8,
            far_side: 1 + ((roll >> 4) & 1) as u8,
            split: None,
        };
        if roll & 4 != 0
            && let Some(setback) = two_edges.refit(frame, stack)
        {
            return Some(setback);
        }
        let inset = 2 + ((roll >> 1) & 1) as u8;
        for (edge, inset) in [
            (preferred, inset),
            (preferred, 5 - inset),
            (alternate, inset),
            (alternate, 5 - inset),
            (preferred, 1),
            (alternate, 1),
        ] {
            let (rear, far_side) = match edge {
                Edge::Rear => (inset, 0),
                Edge::FarSide => (0, inset),
            };
            let shape = Self {
                rear,
                far_side,
                split: None,
            };
            if let Some(setback) = shape.refit(frame, stack) {
                return Some(setback);
            }
        }
        None
    }

    pub(super) fn refit(mut self, frame: Frame, stack: Stack) -> Option<Self> {
        let top = stack.levels - 1;
        let shortened = self.frame(stack.frame_before_setback(frame, top));
        let keep_compact_minimum = stack.compact_kitchens
            || stack.tower_at(top).is_some()
            || stack
                .retail
                .is_some_and(|retail| retail.compensating_split(top).is_some());
        let min_width = if keep_compact_minimum {
            MIN_INFILL_WIDTH
        } else {
            9
        };
        let back = shortened.depth - 1;
        if shortened.width < min_width || back <= stack.stair_start() + 4 {
            return None;
        }

        let front_y = stack.flats_front();
        let flat_width = shortened.width - FLAT_LEFT - 1;
        let min_depth = (MIN_FLAT_DEPTH..=back - front_y).find(|&depth| {
            !keep_compact_minimum || private_area(flat_width, depth) >= MIN_INFILL_AREA
        })?;
        let [Some(front), rear] = stack.full_flats(top) else {
            return None;
        };
        self.split = if rear.is_some() {
            let first_split = front_y + min_depth;
            let last_split = back - min_depth - 1;
            if first_split > last_split {
                return None;
            }
            Some(front.back.clamp(first_split, last_split))
        } else {
            None
        };
        Some(self)
    }

    pub(super) fn frame(self, frame: Frame) -> Frame {
        frame.clipped(self.rear, self.far_side)
    }

    pub(super) fn flats(self, front: i32, full_back: i32) -> [Option<Flat>; 2] {
        let back = full_back - i32::from(self.rear);
        if let Some(split) = self.split {
            [
                Some(Flat { front, back: split }),
                Some(Flat {
                    front: split + 1,
                    back,
                }),
            ]
        } else {
            [Some(Flat { front, back }), None]
        }
    }
}
