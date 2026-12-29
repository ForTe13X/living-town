//! The display and reach must agree on the exact unit that changes hands.
use bevy::prelude::{Vec2, Vec3};

#[derive(Clone, Copy)]
pub(super) struct Tray {
    pub(super) top: Vec3,
    pub(super) width: f32,
    pub(super) depth: f32,
}

impl Tray {
    pub(super) const fn deck(y: f32, z: f32, width: f32, depth: f32) -> Self {
        Self {
            top: Vec3::new(0., y, z),
            width,
            depth,
        }
    }

    fn usable_width(self) -> f32 {
        self.width - 0.06f32.min(self.width * 0.2)
    }

    fn pocket(self, index: usize, count: usize, single_row: bool) -> (Vec3, Vec2) {
        let usable_w = self.usable_width();
        let usable_d = self.depth - 0.055f32.min(self.depth * 0.2);
        let cols = if single_row {
            count
        } else {
            ((count as f32 * usable_w / usable_d).sqrt().ceil() as usize).clamp(1, count)
        };
        let rows = count.div_ceil(cols);
        let pitch_x = usable_w / cols as f32;
        let pitch_z = usable_d / rows as f32;
        let x = ((index % cols) as f32 + 0.5) * pitch_x - usable_w * 0.5;
        let z = ((index / cols) as f32 + 0.5) * pitch_z - usable_d * 0.5;
        (
            self.top + Vec3::new(x, 0.001, z),
            Vec2::new(pitch_x, pitch_z),
        )
    }
}

pub(super) fn stock_pocket(trays: &[Tray], ordinal: usize, count: usize) -> (Vec3, Vec2) {
    distribute(trays, ordinal, count, false)
}

/// A deep counter supports several rows. On an elevated deck the hand
/// must be able to lift every unit without reaching over another one.
pub(super) fn front_pocket(trays: &[Tray], ordinal: usize, count: usize) -> (Vec3, Vec2) {
    distribute(trays, ordinal, count, true)
}

fn distribute(trays: &[Tray], ordinal: usize, count: usize, single_row: bool) -> (Vec3, Vec2) {
    let tier = ordinal % trays.len();
    let on_tier = (count + trays.len() - 1 - tier) / trays.len();
    trays[tier].pocket(ordinal / trays.len(), on_tier, single_row)
}

pub(crate) const SHELF_DECKS: [f32; 2] = [0.38, 0.86];

pub(super) fn ordinary_shelf([width, height, depth]: [f32; 3]) -> [Tray; 2] {
    SHELF_DECKS.map(|deck| Tray::deck(height * deck + 0.028, 0.0, width * 0.89, depth * 0.93))
}

/// Reserve the normal number of facings even while stock is low. Place loaves
/// from one end, other goods from the other. A sale leaves an actual hole.
/// Above the normal display density, pack all units, never hide the overflow.
pub(super) struct RetailFacings {
    slots: usize,
    low: usize,
    high: usize,
}

impl RetailFacings {
    pub(super) fn new(trays: &[Tray], units: usize, capacity: Option<u16>) -> Self {
        // About 26 cm per normal unit, measured on the narrowest usable deck.
        let columns = trays
            .iter()
            .map(|tray| (tray.usable_width() / 0.26).floor() as usize)
            .min()
            .unwrap_or(1)
            .clamp(1, 12);
        let normal = capacity.map(usize::from).unwrap_or(columns * trays.len());
        let slots = normal.max(units);
        Self {
            slots,
            low: 0,
            high: slots,
        }
    }

    pub(super) fn next(&mut self, loaf: bool) -> (usize, usize) {
        debug_assert!(self.low < self.high);
        let slot = if loaf {
            self.high -= 1;
            self.high
        } else {
            self.low += 1;
            self.low - 1
        };
        (slot, self.slots)
    }
}

/// Mid-height of the baked 0.39-unit bread profile, using the same scale as the mesh.
pub(super) fn bread_grip(position: Vec3, scale: f32) -> Vec3 {
    position + Vec3::Y * (0.195 * scale)
}

/// Validate the pre-sale mesh independently of the economic transaction. A missing
/// display has no power to change inventory or redirect a reach to the next shelf.
pub(crate) fn current_grip(
    displayed: &sandbox_world::stock::StockContainer,
    display_epoch: u64,
    offset: Vec3,
    before: &sandbox_world::stock::StockContainer,
    epoch: u64,
    player: worldgen::storeys::StoreyPosition,
) -> Option<Vec3> {
    if display_epoch != epoch
        || displayed != before
        || before.at.level != player.level
        || !offset.is_finite()
    {
        return None;
    }
    let p = before.at.point;
    // Convert only after subtraction, even in regions far from the world origin.
    let dx = i64::from(p.x) - i64::from(player.point.x);
    let dz = i64::from(p.y) - i64::from(player.point.y);
    Some(Vec3::new(dx as f32, 0.0, dz as f32) + offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KITS: [[f32; 3]; 2] = [[0.79, 1.07, 0.32], [0.70, 1.17, 0.38]];

    #[test]
    fn real_mixed_stack_keeps_its_jars_and_the_other_loaf_in_place() {
        for kit in KITS {
            let trays = ordinary_shelf(kit);
            // Recorded shop mix. The previous compact layout moved the upper jar.
            let was = stock_pocket(&trays, 3, 4).0;
            let moved = stock_pocket(&trays, 1, 3).0;
            let drift = was.distance(moved);
            assert!((0.14..0.17).contains(&drift));
            let mut reference = None;
            let mut first_loaf = None;
            for n in [2usize, 1, 0, 1, 2] {
                let mut layout = RetailFacings::new(&trays, n + 2, None);
                let mut loaves = Vec::new();
                for _ in 0..n {
                    let (slot, slots) = layout.next(true);
                    loaves.push(stock_pocket(&trays, slot, slots));
                }
                let jars = [0, 1].map(|_| {
                    let (slot, slots) = layout.next(false);
                    stock_pocket(&trays, slot, slots)
                });
                assert_eq!(jars, *reference.get_or_insert(jars));
                if let Some(&first) = loaves.first() {
                    assert_eq!(first, *first_loaf.get_or_insert(first));
                }
                if loaves.len() == 2 {
                    let (unit, pitch) = loaves[1];
                    let scale = (pitch.x * 0.95 / 0.97).min(pitch.y * 0.95 / 0.80).min(0.30);
                    let target = bread_grip(unit, scale);
                    assert_eq!(target.x, unit.x);
                    assert_eq!(target.z, unit.z);
                    assert!((target.y - unit.y - 0.195 * scale).abs() < 1e-6);
                    assert_ne!(unit, loaves[0].0);
                }
            }
            eprintln!(
                "shelf {kit:?}: compacted upper jar drift {drift:.6} m. Stable positions and pitches at 2,1,0,1,2 loaves."
            );
        }
    }

    #[test]
    fn only_the_visible_pre_sale_unit_can_supply_the_reach() {
        use sandbox_world::stock::{ItemKind, ItemStack, StockContainer};
        use worldgen::{Point, PropRole, RoomKind, storeys::StoreyPosition};
        let player = StoreyPosition {
            point: Point::new(62909, -207761),
            level: 0,
        };
        let bin = StockContainer {
            at: StoreyPosition {
                point: Point::new(62908, -207761),
                level: 0,
            },
            room: RoomKind::Retail,
            role: PropRole::Shelf,
            facing: 1,
            stacks: vec![ItemStack {
                item: ItemKind::Bread,
                quantity: 2,
            }],
            display_capacity: None,
            weight_limit: None,
            wall_mounted: false,
        };
        let offset = Vec3::new(0.11, 0.62, 0.18);
        let grip = |current: &StockContainer, epoch, here| {
            current_grip(&bin, 3, offset, current, epoch, here)
        };
        assert_eq!(grip(&bin, 3, player), Some(offset - Vec3::X));
        assert!(grip(&bin, 4, player).is_none());
        assert!(grip(&bin, 3, StoreyPosition { level: 1, ..player }).is_none());
        let mut other = bin.clone();
        other.at.point.y += 1;
        assert!(grip(&other, 3, player).is_none());
        other.at = bin.at;
        other.stacks[0].quantity -= 1;
        assert!(grip(&other, 3, player).is_none());
        assert!(current_grip(&bin, 3, Vec3::NAN, &bin, 3, player).is_none());
    }

    #[test]
    fn packed_and_declared_shelves_keep_every_unit_separate() {
        for size in KITS {
            let trays = ordinary_shelf(size);
            for cap in [None, Some(6)] {
                for total in 1..=24 {
                    for loaves in 0..=total {
                        let mut layout = RetailFacings::new(&trays, total, cap);
                        let mut occupied = Vec::new();
                        for i in 0..total {
                            let (slot, slots) = layout.next(i < loaves);
                            let (center, pitch) = stock_pocket(&trays, slot, slots);
                            assert!(center.is_finite() && pitch.min_element() > 0.0);
                            assert!(
                                center.x.abs() < size[0] * 0.5 && center.z.abs() < size[2] * 0.5
                            );
                            assert!(!occupied.contains(&center));
                            occupied.push(center);
                        }
                        assert_eq!(occupied.len(), total);
                    }
                }
            }
        }
    }
}
