//! A regular town center and three-block frontage groups beyond it.

use crate::{region::SettlementKind, sample};

const FRONTAGE_GROUP: u64 = 0x23f4_5612_6c91_8bd7;
const GROUP_BLOCKS: i32 = 3;

#[derive(Clone, Copy)]
pub(super) struct FrontageBands {
    core_lines: i32,
    short_pitch: i32,
    long_pitch: i32,
}

impl FrontageBands {
    pub(super) fn for_kind(kind: SettlementKind) -> Option<Self> {
        let (core_lines, short_pitch, long_pitch) = match kind {
            SettlementKind::Metro => (8, 94, 156),
            SettlementKind::Regional => (7, 100, 178),
            SettlementKind::Town => (3, 114, 176),
            SettlementKind::Village => return None,
        };
        Some(Self {
            core_lines,
            short_pitch,
            long_pitch,
        })
    }

    pub(super) fn line_offset(self, index: i32, pitch: i32, seed: u64) -> i32 {
        let outer = index.abs() - self.core_lines;
        if outer <= 0 {
            return index * pitch;
        }
        let group = outer / GROUP_BLOCKS;
        let tail = outer % GROUP_BLOCKS;
        let short_slot = short_slot(seed, group, index < 0);
        index.signum()
            * (self.core_lines * pitch + group * self.group_width() + self.prefix(tail, short_slot))
    }

    /// Owning block before the caller applies the small street-line jitter.
    pub(super) fn estimate(self, delta: i32, pitch: i32, seed: u64) -> i32 {
        if delta < 0 {
            // Reflect integer tiles around the boundary between -1 and 0.
            -1 - self.estimate_side(-1 - delta, pitch, seed, true)
        } else {
            self.estimate_side(delta, pitch, seed, false)
        }
    }

    fn estimate_side(self, delta: i32, pitch: i32, seed: u64, negative: bool) -> i32 {
        let outer = delta - self.core_lines * pitch;
        if outer < 0 {
            return delta / pitch;
        }
        let group = outer / self.group_width();
        let within = outer % self.group_width();
        let short_slot = short_slot(seed, group, negative);
        let slot = if within < self.prefix(1, short_slot) {
            0
        } else if within < self.prefix(2, short_slot) {
            1
        } else {
            2
        };
        self.core_lines + group * GROUP_BLOCKS + slot
    }

    fn prefix(self, count: i32, short_slot: i32) -> i32 {
        count * self.long_pitch
            - i32::from(short_slot < count) * (self.long_pitch - self.short_pitch)
    }

    fn group_width(self) -> i32 {
        self.short_pitch + (GROUP_BLOCKS - 1) * self.long_pitch
    }
}

fn short_slot(seed: u64, group: i32, negative: bool) -> i32 {
    let side = if negative { -1 } else { 1 };
    (sample(seed, FRONTAGE_GROUP, group, side) % GROUP_BLOCKS as u64) as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Point,
        district::{District, Ground},
        region::Settlement,
        regional::{
            FRONTAGE_BANDS_REGION_GENERATOR_VERSION, STREET_SHOP_SALES_REGION_GENERATOR_VERSION,
        },
    };

    #[test]
    fn frontage_groups_keep_the_core_and_invert_both_sides() {
        for (kind, pitch, core, short, long) in [
            (SettlementKind::Metro, 76, 8, 94, 156),
            (SettlementKind::Regional, 90, 7, 100, 178),
            (SettlementKind::Town, 110, 3, 114, 176),
        ] {
            let bands = FrontageBands::for_kind(kind).unwrap();
            for seed in [42, 731, 20261117] {
                let offset = |index| bands.line_offset(index, pitch, seed);
                for index in -core..=core {
                    assert_eq!(offset(index), index * pitch);
                }
                for side in [-1, 1] {
                    for group in 0..25 {
                        let from = core + group * GROUP_BLOCKS;
                        let mut widths: [u32; 3] = std::array::from_fn(|slot| {
                            let line = side * (from + slot as i32);
                            offset(line).abs_diff(offset(line + side))
                        });
                        widths.sort_unstable();
                        assert_eq!(widths, [short, long, long]);
                    }
                }
                for index in -100..100 {
                    let low = offset(index);
                    let high = offset(index + 1);
                    for delta in [low, low + 1, (low + high) / 2, high - 1] {
                        assert_eq!(bands.estimate(delta, pitch, seed), index);
                    }
                    assert_eq!(bands.estimate(high, pitch, seed), index + 1);
                }
            }
        }
        assert!(FrontageBands::for_kind(SettlementKind::Village).is_none());
    }

    #[test]
    fn shifted_streets_and_sidewalks_share_block_boundaries() {
        for (kind, core) in [
            (SettlementKind::Metro, 8),
            (SettlementKind::Regional, 7),
            (SettlementKind::Town, 3),
        ] {
            let anchor = Settlement {
                id: 17,
                center: Point::new(-8167, 3229),
                kind,
                radius: 4000,
            };
            let archive =
                District::for_version(42, anchor, STREET_SHOP_SALES_REGION_GENERATOR_VERSION);
            let current =
                District::for_version(42, anchor, FRONTAGE_BANDS_REGION_GENERATOR_VERSION);
            let row = -2;
            let mut more_frontages = false;
            for column in -15..15 {
                let key = Point::new(column, row);
                let old = archive.block(key);
                let block = current.block(key);
                if (-core..core).contains(&column) {
                    assert_eq!(old.rect, block.rect);
                }
                assert_eq!(old.rect.min.y, block.rect.min.y);
                assert_eq!(old.rect.max.y, block.rect.max.y);
                more_frontages |= current.frontages(block).len() > archive.frontages(old).len();

                let y = (block.rect.min.y + block.rect.max.y) / 2;
                let boundary = Point::new(block.rect.max.x, y);
                let across = current.block_at(boundary);
                assert_eq!(across.rect.min.x, boundary.x);
                assert_eq!(across.key, Point::new(column + 1, row));
                let left = Point::new(boundary.x - 1, y);
                assert_eq!(current.block_at(left).key, key);
                assert!(current.ground(block, left) == Ground::Street);
                assert!(current.ground(across, boundary) == Ground::Street);
                for sign in [-1, 1] {
                    let walk = Point::new(boundary.x + sign * current.sidewalk_offset(), y);
                    assert!(current.ground(current.block_at(walk), walk) == Ground::Sidewalk);
                }
            }
            assert!(more_frontages);
        }
    }
}
