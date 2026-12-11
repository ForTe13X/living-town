use super::{AGGREGATE, CRUSH_TICKS};
use serde::{Deserialize, Serialize};
use worldgen::{Point, regional::ConstructionPair};

const METRES_PER_TICK: u64 = 2;
const HANDOFF_TICKS: u64 = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConstructionShipment {
    pub quantity: u16,
    pub departed: u64,
    pub onsite: u64,
    pub due: u64,
}

impl ConstructionShipment {
    pub(super) fn new(haul: Haul<'_>, departed: u64) -> Option<Self> {
        let onsite = departed.checked_add(haul.county_ticks())?;
        let due = onsite.checked_add(haul.unload_ticks())?;
        due.checked_add(haul.return_ticks())?;
        Some(Self {
            quantity: AGGREGATE,
            departed,
            onsite,
            due,
        })
    }
}

#[derive(Clone, Copy)]
pub(super) struct Haul<'a> {
    source_out: &'a [Point],
    road: &'a [Point],
    receiver_in: &'a [Point],
    receiver_out: &'a [Point],
}

impl<'a> Haul<'a> {
    pub(super) fn new(pair: &'a ConstructionPair) -> Option<Self> {
        let source = &pair.reclamation;
        let receiver = &pair.precast;
        let source_dock = source.truck_route.iter().position(|&p| p == source.dock)?;
        let receiver_dock = receiver
            .truck_route
            .iter()
            .position(|&p| p == receiver.dock)?;
        if source.truck_route.last() != pair.haul_route.first()
            || receiver.truck_route.first() != pair.haul_route.last()
        {
            return None;
        }
        Some(Self {
            source_out: &source.truck_route[source_dock..],
            road: &pair.haul_route,
            receiver_in: &receiver.truck_route[..=receiver_dock],
            receiver_out: &receiver.truck_route[receiver_dock..],
        })
    }

    fn county_ticks(self) -> u64 {
        HANDOFF_TICKS + (metres(self.source_out) + metres(self.road)).div_ceil(METRES_PER_TICK)
    }

    fn unload_ticks(self) -> u64 {
        HANDOFF_TICKS + metres(self.receiver_in).div_ceil(METRES_PER_TICK)
    }

    fn return_ticks(self) -> u64 {
        1 + metres(self.receiver_out).div_ceil(METRES_PER_TICK)
    }

    pub(super) fn min_departure(self, prior_lots: u64) -> u64 {
        let trip = self.county_ticks() + self.unload_ticks() + self.return_ticks();
        CRUSH_TICKS.saturating_add(prior_lots.saturating_mul(trip))
    }

    pub(super) fn min_receipt(self, lots: u64) -> u64 {
        if lots == 0 {
            return 0;
        }
        self.min_departure(lots - 1)
            .saturating_add(self.county_ticks() + self.unload_ticks())
    }

    pub(super) fn loaded_truck(self, load: ConstructionShipment, tick: u64) -> Option<Point> {
        if tick < load.onsite {
            let travel = tick
                .checked_sub(load.departed)?
                .saturating_sub(HANDOFF_TICKS);
            let offset = travel.saturating_mul(METRES_PER_TICK);
            if offset <= metres(self.source_out) {
                at_distance(self.source_out, offset)
            } else {
                at_distance(self.road, offset - metres(self.source_out))
            }
        } else {
            let offset = (tick - load.onsite).saturating_mul(METRES_PER_TICK);
            at_distance(self.receiver_in, offset)
        }
    }

    pub(super) fn exit_tick(self, unloaded: u64) -> u64 {
        unloaded.saturating_add(self.return_ticks())
    }

    pub(super) fn returning_truck(self, unloaded: u64, tick: u64) -> Option<Point> {
        let offset = tick.checked_sub(unloaded)?.saturating_mul(METRES_PER_TICK);
        at_distance(self.receiver_out, offset)
    }
}

fn metres(path: &[Point]) -> u64 {
    path.len().saturating_sub(1) as u64
}

fn at_distance(path: &[Point], distance: u64) -> Option<Point> {
    path.get(distance.min(metres(path)) as usize).copied()
}
