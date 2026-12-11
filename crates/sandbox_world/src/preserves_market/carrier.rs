//! The regional road journey, shared reverse-in bay, and dry receiving handoff.
use crate::Sandbox;
use serde::{Deserialize, Serialize};
use worldgen::{
    Feature, Point,
    regional::{GroceryVanPose, PreservesMarket},
};

const ROAD_SPEED: usize = 8;
const ROAD_HOLD_METRES: usize = 6;
const FACTORY_LOAD_TICKS: u64 = 2;
const PICKUP_TICKS: usize = 2;
const SETDOWN_TICKS: usize = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PreservesMarketPhase {
    Outbound,
    Waiting,
    Reversing,
    Unloading,
    Departing,
    Returning,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct PreservesMarketUnloader {
    pub at: Point,
    pub next: Point,
    pub facing: u8,
    pub cargo: u16,
    pub waiting: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct PreservesMarketCarrier {
    pub at: GroceryVanPose,
    pub next: GroceryVanPose,
    pub phase: PreservesMarketPhase,
    pub cargo: u16,
    pub waiting: bool,
    pub unloader: Option<PreservesMarketUnloader>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Stage {
    RoadOut,
    Queued,
    Approach,
    Reverse(usize),
    Unload(usize),
    Depart(usize),
    RoadBack(u64),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Trip {
    departed: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    claimed: Option<u64>,
    stage: Stage,
    loaded: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    waiting: bool,
}

pub(super) struct Update {
    pub receipt: bool,
    pub next: Option<u64>,
}

fn road_ticks(distance: usize) -> u64 {
    distance.div_ceil(ROAD_SPEED) as u64
}

fn holding_index(site: &PreservesMarket) -> usize {
    (site.road.len() - 1).saturating_sub(ROAD_HOLD_METRES)
}

fn approach_ticks(site: &PreservesMarket) -> u64 {
    road_ticks(site.road.len() - 1 - holding_index(site))
}

fn receipt_step(site: &PreservesMarket) -> usize {
    PICKUP_TICKS + (site.receiving.len() - 1) + SETDOWN_TICKS
}

fn finish_handling(site: &PreservesMarket) -> usize {
    receipt_step(site) + site.receiving.len() - 1
}

fn direction(from: Point, to: Point) -> u16 {
    match (to.x.cmp(&from.x), to.y.cmp(&from.y)) {
        (std::cmp::Ordering::Greater, _) => 16384,
        (_, std::cmp::Ordering::Greater) => 32768,
        (std::cmp::Ordering::Less, _) => 49152,
        _ => 0,
    }
}

impl Trip {
    pub(super) fn new(site: &PreservesMarket, tick: u64) -> Option<Self> {
        let door = &site.delivery;
        let anchor = door.route.first()?;
        if site.road.len() <= ROAD_HOLD_METRES
            || site.road.last() != Some(&anchor.point)
            || door.route.last() != Some(anchor)
            || !(1..door.route.len().saturating_sub(1)).contains(&door.bay_index)
            || site.receiving.len() < 2
            || site.receiving.first() != Some(&door.unload_stand)
            || site.receiving.last() != Some(&site.receiver.stand)
        {
            return None;
        }
        tick.checked_add(FACTORY_LOAD_TICKS + road_ticks(site.road.len() - 1))?;
        Some(Self {
            departed: tick,
            claimed: None,
            stage: Stage::RoadOut,
            loaded: true,
            waiting: false,
        })
    }

    pub(super) fn cargo_pending(self) -> bool {
        self.loaded
    }

    pub(super) fn uses_bay(self) -> bool {
        matches!(
            self.stage,
            Stage::Approach | Stage::Reverse(_) | Stage::Unload(_) | Stage::Depart(_)
        )
    }

    fn road_ready(self, site: &PreservesMarket) -> u64 {
        self.departed + FACTORY_LOAD_TICKS + road_ticks(holding_index(site))
    }

    fn vehicle_segment(self) -> Option<usize> {
        match self.stage {
            Stage::Reverse(index) | Stage::Depart(index) => Some(index),
            _ => None,
        }
    }

    fn handler_contact(self, site: &PreservesMarket) -> Option<(Point, Point)> {
        let Stage::Unload(step) = self.stage else {
            return None;
        };
        let end = site.receiving.len() - 1;
        let handoff = receipt_step(site);
        let index = |elapsed| {
            if elapsed < handoff {
                usize::saturating_sub(elapsed, PICKUP_TICKS).min(end)
            } else {
                end.saturating_sub(elapsed - handoff)
            }
        };
        Some((site.receiving[index(step)], site.receiving[index(step + 1)]))
    }

    pub(super) fn active_handler(self, site: &PreservesMarket) -> Option<PreservesMarketUnloader> {
        let Stage::Unload(step) = self.stage else {
            return None;
        };
        if step == 0 && self.waiting {
            return None;
        }
        let (at, next) = self.handler_contact(site)?;
        let face = if at != next {
            direction(at, next)
        } else if self.loaded && step < PICKUP_TICKS {
            site.delivery.route[site.delivery.bay_index].heading
        } else {
            u16::from(site.receiver.facing.wrapping_add(2) % 4) * 16384
        };
        Some(PreservesMarketUnloader {
            at,
            next: if self.waiting { at } else { next },
            facing: (face.wrapping_add(8192) / 16384) as u8,
            cargo: u16::from(self.loaded && step >= PICKUP_TICKS),
            waiting: self.waiting,
        })
    }

    fn vehicle_blocks(site: &PreservesMarket, index: usize, point: Point) -> bool {
        let fit = &site.delivery;
        fit.vehicle_hull_at(index, point)
            || fit.route[index].point == point
            || (index == fit.bay_index && fit.bay_cells.contains(&point))
    }

    fn sweep_blocks(site: &PreservesMarket, index: usize, point: Point) -> bool {
        let fit = &site.delivery;
        fit.vehicle_yield_at(index, point)
            || fit.vehicle_sweep_at(index, point)
            || Self::vehicle_blocks(site, index + 1, point)
    }

    pub(super) fn blocks(self, site: &PreservesMarket, point: Point) -> bool {
        if let Some(index) = self.vehicle_segment() {
            return Self::vehicle_blocks(site, index, point)
                || (!self.waiting && Self::sweep_blocks(site, index, point));
        }
        match self.stage {
            Stage::Approach => Self::vehicle_blocks(site, 0, point),
            Stage::Unload(_) => {
                Self::vehicle_blocks(site, site.delivery.bay_index, point)
                    || self
                        .active_handler(site)
                        .is_some_and(|actor| point == actor.at || point == actor.next)
            }
            _ => false,
        }
    }

    fn worker_wait(self, world: &Sandbox, site: &PreservesMarket) -> bool {
        self.handler_contact(site).is_some_and(|(at, next)| {
            let starting = matches!(self.stage, Stage::Unload(0));
            (starting || at != next)
                && ((world.player_level() == 0 && world.player() == next)
                    || world.resident_at(super::at(next))
                    || world.grocery_handler_blocks_at(site.grocer, next)
                    || (world.tile(next).feature == Some(Feature::Door) && !world.door_open(next)))
        })
    }

    fn blocked(self, world: &Sandbox, site: &PreservesMarket) -> bool {
        self.worker_wait(world, site)
            || ((world.player_level() == 0)
                && self
                    .vehicle_segment()
                    .is_some_and(|index| Self::sweep_blocks(site, index, world.player())))
    }

    fn approach(self, world: &Sandbox, site: &PreservesMarket, tick: u64) -> bool {
        !world.apple_uses_grocery_bay(site.grocer, tick)
            && !world.grocery_clerk_has_transfer(site.grocer)
            && !(world.player_level() == 0 && Self::vehicle_blocks(site, 0, world.player()))
    }

    pub(super) fn advance(
        &mut self,
        world: &mut Sandbox,
        site: &PreservesMarket,
        tick: u64,
    ) -> Update {
        let mut receipt = false;
        let next_tick = tick.saturating_add(1);
        if self.stage == Stage::RoadOut && tick < self.road_ready(site) {
            return Update {
                receipt,
                next: Some(self.road_ready(site)),
            };
        }
        let door = &site.delivery;
        match self.stage {
            Stage::RoadOut | Stage::Queued => {
                if self.approach(world, site, tick) {
                    self.claimed = Some(tick);
                    self.stage = Stage::Approach;
                } else {
                    self.stage = Stage::Queued;
                }
            }
            Stage::Approach => {
                let due = self
                    .claimed
                    .unwrap_or(tick)
                    .saturating_add(approach_ticks(site));
                if tick < due {
                    return Update {
                        receipt,
                        next: Some(due),
                    };
                }
                self.stage = Stage::Reverse(0);
            }
            Stage::Reverse(index) if !self.blocked(world, site) => {
                self.stage = if index + 1 == door.bay_index {
                    Stage::Unload(0)
                } else {
                    Stage::Reverse(index + 1)
                };
            }
            Stage::Unload(step) => {
                if let Some((at, next)) = self.handler_contact(site)
                    && at != next
                    && world.tile(next).feature == Some(Feature::Door)
                    && !world.door_open(next)
                {
                    world.toggle_door_at(super::at(next), true);
                    self.waiting = true;
                    return Update {
                        receipt,
                        next: Some(next_tick),
                    };
                }
                if !self.blocked(world, site) {
                    let elapsed = step + 1;
                    if elapsed == receipt_step(site) {
                        self.loaded = false;
                        receipt = true;
                    }
                    self.stage = if elapsed == finish_handling(site) {
                        Stage::Depart(door.bay_index)
                    } else {
                        Stage::Unload(elapsed)
                    };
                }
            }
            Stage::Depart(index) if !self.blocked(world, site) => {
                self.stage = if index + 2 == door.route.len() {
                    Stage::RoadBack(tick)
                } else {
                    Stage::Depart(index + 1)
                };
            }
            Stage::RoadBack(left) => {
                let due = left.saturating_add(road_ticks(site.road.len() - 1));
                return Update {
                    receipt,
                    next: (tick < due).then_some(due),
                };
            }
            Stage::Reverse(_) | Stage::Depart(_) => {}
        }
        self.waiting = self.stage == Stage::Queued || self.blocked(world, site);
        Update {
            receipt,
            next: Some(next_tick),
        }
    }

    pub(super) fn valid(self, site: &PreservesMarket, clock: u64) -> bool {
        if self.departed > clock || Self::new(site, self.departed).is_none() {
            return false;
        }
        if self.stage == Stage::RoadOut {
            return self.loaded
                && !self.waiting
                && self.claimed.is_none()
                && clock < self.road_ready(site);
        }
        if self.stage == Stage::Queued {
            return self.loaded
                && self.waiting
                && self.claimed.is_none()
                && clock >= self.road_ready(site);
        }
        let Some(claimed) = self
            .claimed
            .filter(|tick| *tick >= self.road_ready(site) && *tick <= clock)
        else {
            return false;
        };
        let approach = claimed.saturating_add(approach_ticks(site));
        let fit = &site.delivery;
        let minimum = |progress: usize| approach.saturating_add(progress as u64);
        match self.stage {
            Stage::Approach => self.loaded && !self.waiting && clock < approach,
            Stage::Reverse(index) => {
                self.loaded && index < fit.bay_index && clock >= minimum(index)
            }
            Stage::Unload(step) => {
                step < finish_handling(site)
                    && self.loaded == (step < receipt_step(site))
                    && clock >= minimum(fit.bay_index + step)
            }
            Stage::Depart(index) => {
                !self.loaded
                    && (fit.bay_index..fit.route.len() - 1).contains(&index)
                    && clock >= minimum(index + finish_handling(site))
            }
            Stage::RoadBack(left) => {
                !self.loaded
                    && !self.waiting
                    && left >= minimum(fit.route.len() - 1 + finish_handling(site))
                    && left <= clock
                    && clock < left.saturating_add(road_ticks(site.road.len() - 1))
            }
            Stage::RoadOut | Stage::Queued => false,
        }
    }

    pub(super) fn pose(
        self,
        site: &PreservesMarket,
        tick: u64,
        fraction: f32,
    ) -> Option<PreservesMarketCarrier> {
        use PreservesMarketPhase as Phase;
        let fit = &site.delivery;
        let max = site.road.len() - 1;
        let hold = holding_index(site);
        let metres = |since| (tick.saturating_sub(since) as f32 + fraction) * ROAD_SPEED as f32;
        let (at, phase) = match self.stage {
            Stage::RoadOut => {
                let loaded_at = self.departed.saturating_add(FACTORY_LOAD_TICKS);
                let travelled = if tick < loaded_at {
                    0.0
                } else {
                    metres(loaded_at)
                };
                (
                    road_pose(site, travelled.min(hold as f32), false),
                    Phase::Outbound,
                )
            }
            Stage::Queued => (road_pose(site, hold as f32, false), Phase::Waiting),
            Stage::Approach => (
                road_pose(site, hold as f32 + metres(self.claimed?), false),
                Phase::Outbound,
            ),
            Stage::Reverse(index) => (fit.route[index], Phase::Reversing),
            Stage::Unload(_) => (fit.route[fit.bay_index], Phase::Unloading),
            Stage::Depart(index) => (fit.route[index], Phase::Departing),
            Stage::RoadBack(left) => (
                road_pose(site, (max as f32 - metres(left)).max(0.0), true),
                Phase::Returning,
            ),
        };
        let unloader = self.active_handler(site);
        let next = self
            .vehicle_segment()
            .filter(|_| !self.waiting)
            .map_or(at, |index| fit.route[index + 1]);
        Some(PreservesMarketCarrier {
            at,
            next,
            phase,
            cargo: u16::from(self.loaded && unloader.is_none_or(|actor| actor.cargo == 0)),
            waiting: self.waiting,
            unloader,
        })
    }
}

/// The road is a sequence of one-metre signed steps. Sample each segment
/// directly so a vehicle never interpolates diagonally across a street corner.
fn road_pose(site: &PreservesMarket, metres: f32, returning: bool) -> GroceryVanPose {
    let last = site.road.len() - 1;
    let metres = metres.clamp(0.0, last as f32);
    if metres >= last as f32 {
        return site.delivery.route[0];
    }
    let head = metres as usize;
    let from = site.road[head];
    let to = site.road[head + 1];
    let fraction = metres - head as f32;
    let target_offset = if head + 1 == last {
        site.delivery.route[0].offset_mm
    } else {
        [0; 2]
    };
    let heading = if returning {
        direction(to, from)
    } else {
        direction(from, to)
    };
    GroceryVanPose {
        point: from,
        offset_mm: [
            (fraction * (1000. * (to.x - from.x) as f32 + f32::from(target_offset[0]))).round()
                as i16,
            (fraction * (1000. * (to.y - from.y) as f32 + f32::from(target_offset[1]))).round()
                as i16,
        ],
        heading,
    }
}
