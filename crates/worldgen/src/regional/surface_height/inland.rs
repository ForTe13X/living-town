//! Compact, asymmetric ridge profiles on a signed regional grid.
use crate::{CHUNK_SIZE, ChunkCoord, Point, region::RegionAtlas, sample};

use super::{INLAND_RELIEF_REGION_GENERATOR_VERSION, RegionalWorld};

const CELL: i32 = 384;
const RIDGE: u64 = 0x6056_dada_0d19_e7d5;
const HALF_LENGTH: i32 = 138;
const MAX_CROSS: i32 = 76;
const HALF_CHUNK: i32 = CHUNK_SIZE / 2;

#[derive(Clone, Copy)]
pub(super) struct Ridge {
    center: Point,
    north_south: bool,
    reverse: bool,
    bend: f32,
    peak_cm: f32,
}

impl Ridge {
    pub(super) fn near(world: &RegionalWorld, coord: ChunkCoord) -> Option<Self> {
        if world.version() < INLAND_RELIEF_REGION_GENERATOR_VERSION {
            return None;
        }
        let origin = coord.origin();
        let middle = Point::new(
            origin.x.saturating_add(HALF_CHUNK),
            origin.y.saturating_add(HALF_CHUNK),
        );
        if !RegionAtlas::contains(middle) {
            return None;
        }
        let ridge = Self::in_cell(world.atlas().seed(), middle)?;
        let (along, across) = ridge.axes(middle);
        // The profile ends well inside its cell, including the normal halo.
        (along.abs() <= HALF_LENGTH + HALF_CHUNK + 2
            && across.abs() <= MAX_CROSS + HALF_CHUNK + 2
            && !world.atlas().coastal_strip_near(ridge.center, 220))
        .then_some(ridge)
    }

    fn in_cell(seed: u64, point: Point) -> Option<Self> {
        let x = point.x.div_euclid(CELL);
        let y = point.y.div_euclid(CELL);
        let draw = sample(seed, RIDGE, x, y);
        if draw & 3 == 0 {
            return None;
        }
        let offset = |bits| (bits % 33u64) as i32 - 16;
        Some(Self {
            center: Point::new(
                x * CELL + CELL / 2 + offset(draw >> 8),
                y * CELL + CELL / 2 + offset(draw >> 16),
            ),
            north_south: draw & 4 != 0,
            reverse: draw & 8 != 0,
            bend: (4 + ((draw >> 24) & 7)) as f32,
            peak_cm: (460 + ((draw >> 32) % 141)) as f32,
        })
    }

    fn axes(self, point: Point) -> (i32, i32) {
        let x = point.x - self.center.x;
        let y = point.y - self.center.y;
        let (along, across) = if self.north_south { (y, x) } else { (x, y) };
        (along, if self.reverse { -across } else { across })
    }

    pub(super) fn height_cm(self, point: Point) -> u16 {
        let (along, across) = self.axes(point);
        let run = along as f32 / HALF_LENGTH as f32;
        let across = across as f32 - self.bend * run * run;
        let span = if across < 0.0 { 38.0 } else { 63.0 };
        let flank = across / span;
        let profile = (1.0 - run * run - flank * flank).max(0.0);
        (self.peak_cm * profile * profile).round() as u16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_ridge_has_a_shorter_flank_and_fades_before_its_cell_edge() {
        for point in [Point::new(-817, -965), Point::new(6_244, -9_271)] {
            let ridge = (0..32)
                .find_map(|seed| Ridge::in_cell(seed, point))
                .unwrap();
            let cross = |offset: i32| {
                let offset = if ridge.reverse { -offset } else { offset };
                let (dx, dy) = if ridge.north_south {
                    (offset, 0)
                } else {
                    (0, offset)
                };
                ridge.height_cm(Point::new(ridge.center.x + dx, ridge.center.y + dy))
            };
            assert!((460..=600).contains(&cross(0)));
            assert!(cross(-20) < cross(20));
            assert_eq!(cross(-38), 0);
            assert_eq!(cross(63), 0);
            let cell = Point::new(
                point.x.div_euclid(CELL) * CELL,
                point.y.div_euclid(CELL) * CELL,
            );
            for step in 0..CELL {
                for p in [
                    Point::new(cell.x, cell.y + step),
                    Point::new(cell.x + CELL - 1, cell.y + step),
                    Point::new(cell.x + step, cell.y),
                    Point::new(cell.x + step, cell.y + CELL - 1),
                ] {
                    assert_eq!(ridge.height_cm(p), 0);
                }
            }
        }
    }
}
