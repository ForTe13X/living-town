//! A vertical residential stack over an existing low-rise plinth.

use crate::{Point, sample};

use super::{
    FLAT_LEFT, Flat, Frame, MIN_FLAT_DEPTH, MIN_INFILL_AREA, MIN_INFILL_WIDTH, Stack, private_area,
};

const TOWER: u64 = 0xb401_be87_294d_c0a3;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Tower {
    pub(super) first_level: u8,
    pub(super) back: i32,
    rear: u8,
    far_side: u8,
    splits: [i32; 2],
    alternate_split: u16,
}

impl Tower {
    pub(super) fn fit(
        frame: Frame,
        entrance: Point,
        stack: Stack,
        seed: u64,
        levels: u8,
    ) -> Option<(Self, u16)> {
        if !(7..=16).contains(&levels)
            || levels <= stack.levels
            || stack.setback.is_some()
            || stack.tower.is_some()
        {
            return None;
        }

        let door = frame.world(entrance);
        let roll = sample(seed, TOWER, door.x, door.y);
        let rear = 2 + ((roll >> 8) & 1) as u8;
        let far_side = 2 + ((roll >> 9) & 1) as u8;
        let clips = [(rear, 0), (0, far_side), (rear, far_side)];
        let start = (roll % clips.len() as u64) as usize;
        let candidates = (0..clips.len()).map(|offset| clips[(start + offset) % clips.len()]);
        let smaller_clips = if roll & 4 == 0 {
            [(1, 1), (1, 0), (0, 1)]
        } else {
            [(1, 1), (0, 1), (1, 0)]
        };
        let prefer_pairs = roll & 8 != 0;
        let mut first_fit = None;
        for (rear, side) in candidates.chain(smaller_clips) {
            let Some(fit) = Self::fit_clip(frame, stack, rear, side, roll, levels) else {
                continue;
            };
            if !prefer_pairs || fit.1 != 0 {
                return Some(fit);
            }
            first_fit.get_or_insert(fit);
        }
        first_fit.or_else(|| Self::fit_clip(frame, stack, 0, 0, roll, levels))
    }

    fn fit_clip(
        frame: Frame,
        stack: Stack,
        rear: u8,
        far_side: u8,
        roll: u64,
        levels: u8,
    ) -> Option<(Self, u16)> {
        let clipped = frame.clipped(rear, far_side);
        let back = clipped.depth - 1;
        if clipped.width < MIN_INFILL_WIDTH || back <= stack.stair_start() + 4 {
            return None;
        }
        let front = stack.flats_front();
        let flat_width = clipped.width - FLAT_LEFT - 1;
        let min_depth = (MIN_FLAT_DEPTH..=back - front)
            .find(|&depth| private_area(flat_width, depth) >= MIN_INFILL_AREA)?;
        let first = front + min_depth;
        let last = back - min_depth - 1;
        let mut tower = Self {
            first_level: stack.levels,
            back,
            rear,
            far_side,
            splits: [first, first],
            alternate_split: (roll >> 48) as u16,
        };
        let mut paired = 0;
        if first <= last {
            let options = (last - first + 1) as u64;
            let pick = u64::from((roll >> 16) as u16) % options;
            tower.splits = [first + pick as i32, first + ((pick + 1) % options) as i32];
            let new_levels = (u16::MAX >> (16 - levels)) & (u16::MAX << tower.first_level);
            paired = (roll >> 32) as u16 & new_levels;
        }
        Some((tower, paired))
    }

    pub(super) fn frame(self, frame: Frame) -> Frame {
        frame.clipped(self.rear, self.far_side)
    }

    pub(super) fn flats(self, front: i32, level: u8, paired: bool) -> [Option<Flat>; 2] {
        let back = self.back;
        if paired {
            let second = self.alternate_split & (1 << level) != 0;
            let split = self.splits[usize::from(second)];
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
