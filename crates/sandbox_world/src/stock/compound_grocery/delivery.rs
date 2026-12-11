//! The local stop and its handling leg for a real orchard consignment.
use super::{
    CompoundGroceryLoad, GroceryHandlingPhase, GroceryLedger, Sandbox, at,
    handling::{GroceryTrip, WorkerMovement},
    worker_blocked,
};
use crate::inhabitants::grocery_unloader_identity;
use serde::{Deserialize, Serialize};
use worldgen::{
    Point,
    regional::{CompoundGroceryDelivery, GroceryVanPose},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum GroceryDeliveryPhase {
    Approaching,
    Waiting,
    Unloading,
    Departing,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct GroceryUnloaderPose {
    pub id: u64,
    pub at: Point,
    pub next: Point,
    /// North, east, south, west.
    pub facing: u8,
    pub phase: GroceryHandlingPhase,
    pub phase_elapsed: u8,
    pub cargo: u16,
    pub destination: Point,
    pub walked_metres: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CompoundGroceryVanPose {
    pub at: GroceryVanPose,
    pub next: GroceryVanPose,
    pub phase: GroceryDeliveryPhase,
    /// The driver is holding for the player during a driving leg.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub vehicle_waiting: bool,
    /// Quantity still physically on the van.
    pub cargo: u16,
    pub phase_elapsed: u8,
    pub unloader: Option<GroceryUnloaderPose>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct GroceryVanTrip {
    elapsed: u64,
    pub(super) waiting: bool,
    // The scheduled road entry is still occupied. The loaded van stays off-screen.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    entry_waiting: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    vehicle_waiting: bool,
    #[serde(default, skip_serializing_if = "is_zero")]
    departure_waited: u64,
}

fn is_zero(value: &u64) -> bool {
    *value == 0
}

pub(super) fn unload_end(fit: &CompoundGroceryDelivery) -> u64 {
    fit.bay_index as u64 + GroceryTrip::duration(&fit.unload_route)
}

pub(super) fn departure_edges(fit: &CompoundGroceryDelivery) -> u64 {
    (fit.route.len() - 1 - fit.bay_index) as u64
}

impl GroceryVanTrip {
    fn advance(&mut self, fit: &CompoundGroceryDelivery, onsite: u64, tick: u64) {
        if tick <= onsite {
            return;
        }
        if self.vehicle_waiting {
            // The delivery already owns its receipt when the empty van yields.
            self.departure_waited += u64::from(self.elapsed >= unload_end(fit));
        } else if !self.waiting && !self.entry_waiting {
            self.elapsed += 1;
        }
    }

    fn drive_segment(self, fit: &CompoundGroceryDelivery) -> Option<usize> {
        if self.elapsed < fit.bay_index as u64 {
            Some(self.elapsed as usize)
        } else {
            let index = fit.bay_index + self.elapsed.checked_sub(unload_end(fit))? as usize;
            (index + 1 < fit.route.len()).then_some(index)
        }
    }

    fn vehicle_occupies(self, fit: &CompoundGroceryDelivery, point: Point) -> bool {
        if self.entry_waiting || fit.crossing.is_empty() {
            return false;
        }
        let segment = self.drive_segment(fit);
        fit.vehicle_hull_at(segment.unwrap_or(fit.bay_index), point)
            || (!self.vehicle_waiting
                && segment.is_some_and(|index| traffic_blocks(fit, index, point)))
    }

    pub(super) fn ready_to_credit(self, fit: &CompoundGroceryDelivery) -> bool {
        self.elapsed == unload_end(fit)
    }

    pub(super) fn offsite(self, fit: &CompoundGroceryDelivery) -> bool {
        self.elapsed == unload_end(fit) + departure_edges(fit)
    }

    fn handling_elapsed(self, fit: &CompoundGroceryDelivery) -> Option<u64> {
        let elapsed = self.elapsed.checked_sub(fit.bay_index as u64)?;
        (self.elapsed < unload_end(fit)).then_some(elapsed)
    }

    pub(super) fn unloader(self, fit: &CompoundGroceryDelivery) -> Option<GroceryTrip> {
        let elapsed = self.handling_elapsed(fit)?;
        (elapsed != 0 || !self.waiting).then(|| GroceryTrip::at_elapsed(elapsed, self.waiting))
    }

    /// Worker movement for this interval, or the stand still holding the load in the van.
    pub(super) fn unload_contact(self, fit: &CompoundGroceryDelivery) -> Option<(Point, Point)> {
        let elapsed = self.handling_elapsed(fit)?;
        Some(GroceryTrip::at_elapsed(elapsed, self.waiting).intended(&fit.unload_route))
    }

    pub(super) fn awaiting_pickup(self, fit: &CompoundGroceryDelivery) -> bool {
        self.elapsed == fit.bay_index as u64
    }

    pub(super) fn valid(
        self,
        fit: &CompoundGroceryDelivery,
        load: CompoundGroceryLoad,
        clock: u64,
        incoming: bool,
        shared_bay: bool,
    ) -> bool {
        let Some(onsite) = load.onsite else {
            return false;
        };
        let handoff = unload_end(fit);
        if clock < onsite {
            return incoming
                && self == Self::default()
                && load.due == onsite.saturating_add(handoff);
        }
        if self.elapsed > clock - onsite || self.elapsed >= handoff + departure_edges(fit) {
            return false;
        }
        if (fit.crossing.is_empty()
            && ((!shared_bay && self.entry_waiting)
                || self.vehicle_waiting
                || self.departure_waited != 0))
            || (self.entry_waiting && (!incoming || self.elapsed != 0 || self.vehicle_waiting))
            || (self.vehicle_waiting && self.drive_segment(fit).is_none())
        {
            return false;
        }
        if incoming {
            self.departure_waited == 0
                && self.elapsed < handoff
                && (!self.waiting
                    || self.awaiting_pickup(fit)
                    || self
                        .unload_contact(fit)
                        .is_some_and(|(at, next)| at != next))
                && load.due
                    == clock.saturating_add(
                        handoff - self.elapsed
                            + u64::from(self.waiting || self.vehicle_waiting || self.entry_waiting),
                    )
        } else {
            !self.waiting
                && self.elapsed >= handoff
                && (self.departure_waited == 0 || self.drive_segment(fit).is_some())
                && clock
                    .checked_sub(load.due)
                    .and_then(|since| since.checked_sub(self.departure_waited))
                    == Some(self.elapsed - handoff)
        }
    }

    pub(super) fn pose(
        self,
        fit: &CompoundGroceryDelivery,
        load: CompoundGroceryLoad,
        clock: u64,
        id: u64,
        destination: Point,
    ) -> Option<CompoundGroceryVanPose> {
        if self.entry_waiting || clock < load.onsite? {
            return None;
        }
        let bay = fit.route[fit.bay_index];
        let finish = unload_end(fit);
        let (at, next, phase, cargo) = if self.elapsed < fit.bay_index as u64 {
            let index = self.elapsed as usize;
            (
                fit.route[index],
                fit.route[index + 1],
                GroceryDeliveryPhase::Approaching,
                load.quantity,
            )
        } else if self.elapsed < finish {
            (
                bay,
                bay,
                if self.waiting {
                    GroceryDeliveryPhase::Waiting
                } else {
                    GroceryDeliveryPhase::Unloading
                },
                if self.awaiting_pickup(fit) && self.waiting {
                    load.quantity
                } else {
                    0
                },
            )
        } else {
            let at = fit.bay_index + (self.elapsed - finish) as usize;
            (
                fit.route[at],
                fit.route[at + 1],
                GroceryDeliveryPhase::Departing,
                0,
            )
        };
        let unloader = self.unloader(fit).map(|trip| {
            let source = pickup_facing_point(fit.unload_stand, bay);
            let WorkerMovement {
                at,
                next,
                facing,
                phase,
                phase_elapsed,
                walked_metres,
            } = trip.movement(&fit.unload_route, source, destination);
            GroceryUnloaderPose {
                id,
                at,
                next,
                facing,
                phase,
                phase_elapsed,
                cargo: load.quantity,
                destination,
                walked_metres,
            }
        });
        Some(CompoundGroceryVanPose {
            at,
            next: if self.vehicle_waiting { at } else { next },
            phase,
            vehicle_waiting: self.vehicle_waiting,
            cargo,
            phase_elapsed: unloader.map_or(0, |actor| actor.phase_elapsed),
            unloader,
        })
    }
}

impl GroceryLedger {
    fn van_load(&self) -> Option<CompoundGroceryLoad> {
        self.incoming.or_else(|| self.receipts.last().copied())
    }

    pub(super) fn uses_bay(&self, clock: u64) -> bool {
        self.van.is_some_and(|van| !van.entry_waiting)
            && self
                .van_load()
                .and_then(|load| load.onsite)
                .is_some_and(|onsite| clock >= onsite)
    }

    pub(super) fn advance_delivery(&mut self, tick: u64) -> bool {
        let load = self.van_load();
        let (Some(van), Some(fit), Some(onsite)) = (
            &mut self.van,
            &self.delivery,
            load.and_then(|load| load.onsite),
        ) else {
            return self.incoming.is_some_and(|load| load.due == tick);
        };
        van.advance(fit, onsite, tick);
        let credit = self.incoming.is_some() && van.ready_to_credit(fit);
        if van.offsite(fit) {
            self.van = None;
        }
        credit
    }

    pub(super) fn plan_vehicle(&mut self, world: &Sandbox, tick: u64) {
        let onsite = self.van_load().and_then(|load| load.onsite);
        let preserves_has_bay = world.preserves_uses_grocery_bay(self.shop);
        let (Some(van), Some(fit), Some(onsite)) = (&mut self.van, &self.delivery, onsite) else {
            return;
        };
        if tick < onsite || (fit.crossing.is_empty() && !preserves_has_bay && !van.entry_waiting) {
            return;
        }
        let player = (world.player_level() == 0).then(|| world.player());
        van.entry_waiting = (tick == onsite || van.entry_waiting)
            && (preserves_has_bay || player.is_some_and(|point| fit.vehicle_hull_at(0, point)));
        van.vehicle_waiting = !van.entry_waiting
            && player.is_some_and(|point| {
                van.drive_segment(fit)
                    .is_some_and(|index| traffic_blocks(fit, index, point))
            });
        if (van.entry_waiting || van.vehicle_waiting)
            && let Some(incoming) = &mut self.incoming
        {
            incoming.due = incoming.due.saturating_add(1);
        }
    }

    pub(super) fn vehicle_occupies(&self, point: Point, clock: u64) -> bool {
        let (Some(van), Some(fit), Some(onsite)) = (
            self.van,
            &self.delivery,
            self.van_load().and_then(|load| load.onsite),
        ) else {
            return false;
        };
        clock >= onsite && van.vehicle_occupies(fit, point)
    }

    pub(super) fn plan_unloader(&mut self, world: &mut Sandbox) {
        let (Some(van), Some(fit), Some(routes)) = (self.van, &self.delivery, &self.routes) else {
            return;
        };
        let Some((current, next)) = van.unload_contact(fit) else {
            return;
        };
        let overlaps_clerk = self
            .motion()
            .is_some_and(|(clerk, route)| clerk.occupies(route, next));
        let blocked = worker_blocked(world, next) || overlaps_clerk;
        let needs_door = current != next && next == routes.rear_door && !world.door_open(next);
        if needs_door && !blocked {
            world.toggle_door_at(at(next), true);
        }
        let waiting = (current != next || van.awaiting_pickup(fit)) && (blocked || needs_door);
        self.van.as_mut().expect("active grocery van").waiting = waiting;
        if waiting {
            let incoming = self.incoming.as_mut().expect("laden grocery van");
            incoming.due = incoming.due.saturating_add(1);
        }
    }

    pub(super) fn delivery_wake(&self, tick: u64) -> Option<u64> {
        self.van?;
        Some(self.van_load()?.onsite?.max(tick.saturating_add(1)))
    }

    pub(super) fn unloader_motion(&self) -> Option<(GroceryTrip, &[Point])> {
        let fit = self.delivery.as_ref()?;
        Some((self.van?.unloader(fit)?, &fit.unload_route))
    }

    pub(super) fn unloader_occupies(&self, point: Point) -> bool {
        self.unloader_motion()
            .is_some_and(|(worker, route)| worker.occupies(route, point))
    }

    pub(super) fn valid_delivery(
        &self,
        clock: u64,
        player: Option<Point>,
        rear_door_open: bool,
        shared_bay: bool,
    ) -> bool {
        let Some(fit) = &self.delivery else {
            return self.van.is_none();
        };
        let Some(van) = self.van else {
            return self.incoming.is_none()
                && self
                    .receipts
                    .last()
                    .is_none_or(|load| clock >= load.due.saturating_add(departure_edges(fit)));
        };
        self.van_load()
            .is_some_and(|load| van.valid(fit, load, clock, self.incoming.is_some(), shared_bay))
            && player.is_none_or(|point| {
                !self.unloader_occupies(point) && !self.vehicle_occupies(point, clock)
            })
            && (rear_door_open
                || self
                    .routes
                    .as_ref()
                    .is_none_or(|routes| !self.unloader_occupies(routes.rear_door)))
            && self.motion().is_none_or(|(clerk, route)| {
                let (at, next) = clerk.intended(route);
                !self.unloader_occupies(at) && (clerk.waiting || !self.unloader_occupies(next))
            })
    }

    pub(super) fn van_pose(&self, seed: u64, clock: u64) -> Option<CompoundGroceryVanPose> {
        self.van?.pose(
            self.delivery.as_ref()?,
            self.van_load()?,
            clock,
            grocery_unloader_identity(seed, self.shop),
            self.stations.receiving,
        )
    }
}

fn traffic_blocks(fit: &CompoundGroceryDelivery, index: usize, point: Point) -> bool {
    fit.vehicle_yield_at(index, point) || fit.vehicle_sweep_at(index, point)
}

/// The signed unloading stand is centered aft of the van.
fn pickup_facing_point(stand: Point, bay: GroceryVanPose) -> Point {
    let direction = usize::from(bay.heading.wrapping_add(8192) / 16384);
    let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][direction];
    Point::new(stand.x + dx, stand.y + dy)
}
