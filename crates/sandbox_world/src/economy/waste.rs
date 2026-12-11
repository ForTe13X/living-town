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

    /// Municipal collection sweeps bins that are >= 50% full or unemptied for > 1 day.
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
