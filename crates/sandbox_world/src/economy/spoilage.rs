//! `P5.6` Perishable `expiry_day` spoilage (`4x` slower in powered fridge), household pantry
//! `< 3` day shopping replenishment, and cooking with exact `ItemKind` conservation.

#![warn(clippy::unwrap_used)]

use crate::stock::ItemKind;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use worldgen::Point;

/// Ticks per simulated day (`1440` minutes).
pub const TICKS_PER_DAY: u64 = 1_440;

/// Base shelf life in simulated days at unrefrigerated room temperature (`1x` rate).
/// Inside a powered fridge, decay accumulates `4x` slower (extending shelf life `4x`).
pub const fn room_temp_shelf_life_days(item: ItemKind) -> Option<u32> {
    use ItemKind::*;
    match item {
        Milk | PreparedBreakfast | ConvenienceSandwich | OrangeJuice | FishFillet => Some(2),
        Meat | Ham | Bacon | SaladGreens | Mushrooms | BrewedCoffee | PastryBox => Some(3),
        CutFlowers => Some(4),
        Bread | Egg => Some(5),
        Apple | Orange => Some(7),
        _ => None, // Beans, Preserves, Tea, CoffeeGrounds, PastaPack, OliveOil, CraftSoda are shelf-stable
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PerishableBatch {
    pub site: Point,
    pub item: ItemKind,
    pub qty: u16,
    pub refrigerated: bool,
    /// Accumulated decay units (`4 * TICKS_PER_DAY` per room-temp day, `1 * TICKS_PER_DAY` per fridge day).
    pub decay_units: u64,
    pub limit_units: u64,
}

impl PerishableBatch {
    pub fn new(site: Point, item: ItemKind, qty: u16, refrigerated: bool) -> Option<Self> {
        let days = room_temp_shelf_life_days(item)?;
        Some(Self {
            site,
            item,
            qty,
            refrigerated,
            decay_units: 0,
            limit_units: u64::from(days) * 4 * TICKS_PER_DAY,
        })
    }

    pub fn remaining_fraction_pct(&self) -> u8 {
        if self.limit_units == 0 {
            return 0;
        }
        let rem = self.limit_units.saturating_sub(self.decay_units);
        ((rem * 100) / self.limit_units).min(100) as u8
    }

    pub(super) fn rate(cooled: bool) -> u64 {
        if cooled { 1 } else { 4 }
    }

    pub(super) fn decay_rate(&self, has_power: impl FnOnce(Point) -> bool) -> u64 {
        Self::rate(self.refrigerated && has_power(self.site))
    }

    pub fn is_expired(&self) -> bool {
        self.decay_units >= self.limit_units
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SpoilageLedger {
    pub batches: Vec<PerishableBatch>,
    /// Conserved non-batch / aggregate site stocks (`site -> item -> qty`).
    pub site_stocks: BTreeMap<Point, BTreeMap<ItemKind, u16>>,
    pub initial_seeded: BTreeMap<ItemKind, u64>,
    pub produced_items: BTreeMap<ItemKind, u64>,
    pub consumed_items: BTreeMap<ItemKind, u64>,
    pub spoiled_items: BTreeMap<ItemKind, u64>,
}

impl SpoilageLedger {
    pub fn site_qty(&self, site: Point, item: ItemKind) -> u16 {
        self.site_stocks
            .get(&site)
            .and_then(|m| m.get(&item))
            .copied()
            .unwrap_or(0)
    }

    pub fn site_food_units(&self, site: Point) -> u32 {
        self.site_stocks.get(&site).map_or(0, |m| {
            m.iter()
                .filter(|(k, _)| k.is_food())
                .map(|(_, &q)| u32::from(q))
                .sum()
        })
    }

    pub(crate) fn meal_units(&self, site: Point) -> u32 {
        self.site_stocks.get(&site).map_or(0, |m| {
            m.iter()
                .filter_map(|(item, q)| item.supplies_meal().then_some(u32::from(*q)))
                .sum()
        })
    }

    pub(crate) fn ready_servings(&self, site: Point) -> u32 {
        self.site_stocks.get(&site).map_or(0, |m| {
            m.iter()
                .filter_map(|(item, q)| item.ready_to_eat().then_some(u32::from(*q)))
                .sum()
        })
    }

    pub fn seed_site_item(&mut self, site: Point, item: ItemKind, qty: u16, refrigerated: bool) {
        if qty == 0 {
            return;
        }
        *self
            .site_stocks
            .entry(site)
            .or_default()
            .entry(item)
            .or_default() += qty;
        *self.initial_seeded.entry(item).or_default() += u64::from(qty);
        if let Some(batch) = PerishableBatch::new(site, item, qty, refrigerated) {
            self.batches.push(batch);
        }
    }

    pub fn record_produced(&mut self, site: Point, item: ItemKind, qty: u16, refrigerated: bool) {
        if qty == 0 {
            return;
        }
        *self
            .site_stocks
            .entry(site)
            .or_default()
            .entry(item)
            .or_default() += qty;
        *self.produced_items.entry(item).or_default() += u64::from(qty);
        if let Some(batch) = PerishableBatch::new(site, item, qty, refrigerated) {
            self.batches.push(batch);
        }
    }

    pub fn transfer_site_item(
        &mut self,
        from: Point,
        to: Point,
        item: ItemKind,
        qty: u16,
        to_refrigerated: bool,
    ) -> u16 {
        if qty == 0 || from == to {
            return 0;
        }
        let avail = self.site_qty(from, item);
        let moved = avail.min(qty);
        if moved == 0 {
            return 0;
        }
        if let Some(m) = self.site_stocks.get_mut(&from)
            && let Some(q) = m.get_mut(&item)
        {
            *q -= moved;
            if *q == 0 {
                m.remove(&item);
            }
        }
        *self
            .site_stocks
            .entry(to)
            .or_default()
            .entry(item)
            .or_default() += moved;

        // Move perishable batch custody proportionally.
        let mut rem = moved;
        let mut new_batches = Vec::new();
        for b in &mut self.batches {
            if rem == 0 {
                break;
            }
            if b.site == from && b.item == item && b.qty > 0 {
                let take = b.qty.min(rem);
                b.qty -= take;
                rem -= take;
                let mut moved_batch = *b;
                moved_batch.site = to;
                moved_batch.qty = take;
                moved_batch.refrigerated = to_refrigerated;
                new_batches.push(moved_batch);
            }
        }
        self.batches.retain(|b| b.qty > 0);
        self.batches.extend(new_batches);
        moved
    }

    pub fn consume_from_site(&mut self, site: Point, item: ItemKind, qty: u16) -> u16 {
        let avail = self.site_qty(site, item);
        let taken = avail.min(qty);
        if taken == 0 {
            return 0;
        }
        if let Some(m) = self.site_stocks.get_mut(&site)
            && let Some(q) = m.get_mut(&item)
        {
            *q -= taken;
            if *q == 0 {
                m.remove(&item);
            }
        }
        let mut rem = taken;
        for b in &mut self.batches {
            if rem == 0 {
                break;
            }
            if b.site == site && b.item == item && b.qty > 0 {
                let take = b.qty.min(rem);
                b.qty -= take;
                rem -= take;
            }
        }
        self.batches.retain(|b| b.qty > 0);
        *self.consumed_items.entry(item).or_default() += u64::from(taken);
        taken
    }

    /// Advance spoilage by `ticks` across all tracked perishable batches (`4x` slower in powered fridge).
    /// Returns `(site, item, spoiled_qty)` for downstream waste generation.
    pub fn advance_spoilage(
        &mut self,
        ticks: u64,
        has_power: impl Fn(Point) -> bool,
    ) -> Vec<(Point, ItemKind, u16)> {
        if ticks == 0 || self.batches.is_empty() {
            return Vec::new();
        }
        let mut expired_events = Vec::new();
        for b in &mut self.batches {
            if b.qty == 0 {
                continue;
            }
            let rate = b.decay_rate(&has_power);
            b.decay_units = b.decay_units.saturating_add(ticks.saturating_mul(rate));
            if b.is_expired() {
                let spoiled = b.qty;
                b.qty = 0;
                expired_events.push((b.site, b.item, spoiled));
            }
        }
        self.batches.retain(|b| b.qty > 0);
        for &(site, item, qty) in &expired_events {
            if let Some(m) = self.site_stocks.get_mut(&site)
                && let Some(q) = m.get_mut(&item)
            {
                let deduct = (*q).min(qty);
                *q -= deduct;
                if *q == 0 {
                    m.remove(&item);
                }
                *self.spoiled_items.entry(item).or_default() += u64::from(deduct);
            }
        }
        expired_events
    }

    pub fn current_site_totals(&self) -> BTreeMap<ItemKind, u64> {
        let mut out = BTreeMap::new();
        for m in self.site_stocks.values() {
            for (&item, &qty) in m {
                *out.entry(item).or_default() += u64::from(qty);
            }
        }
        out
    }

    /// Verify exact item conservation: `initial + produced == current + consumed + spoiled`.
    pub fn check_item_conservation(&self) -> Result<(), (ItemKind, u64, u64)> {
        let current = self.current_site_totals();
        let mut keys: Vec<ItemKind> = self
            .initial_seeded
            .keys()
            .chain(self.produced_items.keys())
            .chain(current.keys())
            .chain(self.consumed_items.keys())
            .chain(self.spoiled_items.keys())
            .copied()
            .collect();
        keys.sort();
        keys.dedup();
        for item in keys {
            let lhs = self.initial_seeded.get(&item).copied().unwrap_or(0)
                + self.produced_items.get(&item).copied().unwrap_or(0);
            let rhs = current.get(&item).copied().unwrap_or(0)
                + self.consumed_items.get(&item).copied().unwrap_or(0)
                + self.spoiled_items.get(&item).copied().unwrap_or(0);
            if lhs != rhs {
                return Err((item, lhs, rhs));
            }
        }
        Ok(())
    }
}
