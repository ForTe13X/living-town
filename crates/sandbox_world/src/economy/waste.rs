//! `P5.6` `LitterBin` waste accumulation and municipal collection.

#![warn(clippy::unwrap_used)]

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use worldgen::{Point, storeys::StoreyPosition};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LitterBinState {
    pub at: StoreyPosition,
    pub site: Point,
    pub units: u16,
    pub capacity: u16,
    pub last_emptied_tick: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WasteLedger {
    pub bins: BTreeMap<StoreyPosition, LitterBinState>,
    pub total_collected: u64,
    #[serde(default)]
    pub sanitation_collections_total: u64,
}

impl WasteLedger {
    pub fn register_bin(&mut self, at: StoreyPosition, site: Point, capacity: u16) {
        self.bins.entry(at).or_insert(LitterBinState {
            at,
            site,
            units: 0,
            capacity: capacity.max(4),
            last_emptied_tick: 0,
        });
    }

    pub fn deposit_waste(&mut self, at: StoreyPosition, site: Point, units: u16) -> u16 {
        let bin = self.bins.entry(at).or_insert(LitterBinState {
            at,
            site,
            units: 0,
            capacity: 24,
            last_emptied_tick: 0,
        });
        let room = bin.capacity.saturating_sub(bin.units);
        let added = room.min(units);
        bin.units = bin.units.saturating_add(added);
        added
    }

    pub fn empty_bin(&mut self, at: StoreyPosition, tick: u64) -> u16 {
        let Some(bin) = self.bins.get_mut(&at) else {
            return 0;
        };
        let cleared = bin.units;
        bin.units = 0;
        bin.last_emptied_tick = tick;
        self.total_collected = self.total_collected.saturating_add(u64::from(cleared));
        cleared
    }

    pub fn unemptied_bins(&self) -> impl Iterator<Item = &LitterBinState> {
        self.bins.values().filter(|b| b.units > 0)
    }

    /// Count bins currently at or above 50% capacity (used as live sanitation demand pressure).
    pub fn full_bins_count(&self) -> u32 {
        self.bins
            .values()
            .filter(|b| b.units > 0 && b.units.saturating_mul(2) >= b.capacity)
            .count() as u32
    }

    /// Empty every `LitterBin` within Manhattan `radius` tiles of `center`, returning total units cleared.
    pub fn empty_bins_near(&mut self, center: Point, radius: u32, tick: u64) -> u32 {
        let mut cleared_total = 0u32;
        for bin in self.bins.values_mut() {
            if bin.units == 0 {
                continue;
            }
            let dist = bin
                .site
                .x
                .abs_diff(center.x)
                .saturating_add(bin.site.y.abs_diff(center.y));
            if dist <= radius {
                let c = bin.units;
                bin.units = 0;
                bin.last_emptied_tick = tick;
                self.total_collected = self.total_collected.saturating_add(u64::from(c));
                cleared_total = cleared_total.saturating_add(u32::from(c));
            }
        }
        if cleared_total > 0 {
            self.sanitation_collections_total = self.sanitation_collections_total.saturating_add(1);
        }
        cleared_total
    }

    /// Active sanitation-worker bin collection: clears bins within `24 m` of `worker_site` first,
    /// falling back to the single fullest unemptied bin on the route if none are adjacent.
    pub fn collect_by_sanitation_worker(&mut self, worker_site: Point, tick: u64) -> u32 {
        let near = self.empty_bins_near(worker_site, 24, tick);
        if near > 0 {
            return near;
        }
        let fullest_pos = self
            .bins
            .values()
            .filter(|b| b.units > 0)
            .max_by_key(|b| (b.units, b.site.x, b.site.y))
            .map(|b| b.at);
        if let Some(pos) = fullest_pos {
            let cleared = u32::from(self.empty_bin(pos, tick));
            if cleared > 0 {
                self.sanitation_collections_total =
                    self.sanitation_collections_total.saturating_add(1);
            }
            return cleared;
        }
        0
    }

    /// Legacy fallback municipal sweep used ONLY when zero sanitation workers exist in the world.
    pub fn collect_municipal_waste(&mut self, tick: u64) -> u32 {
        let mut cleared_total = 0u32;
        for bin in self.bins.values_mut() {
            if bin.units == 0 {
                continue;
            }
            if bin.units * 2 >= bin.capacity || tick.saturating_sub(bin.last_emptied_tick) >= 1_440
            {
                let c = bin.units;
                bin.units = 0;
                bin.last_emptied_tick = tick;
                self.total_collected = self.total_collected.saturating_add(u64::from(c));
                cleared_total += u32::from(c);
            }
        }
        cleared_total
    }
}
