//! Passenger and bag custody between fitted county airports.
use crate::{PlayerActivity, Sandbox, WorldSource};
use serde::{Deserialize, Serialize};
use worldgen::{
    Point,
    regional::{AirportTerminal, RegionalWorld},
    storeys::StoreyPosition,
};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AirportAction {
    CheckedIn,
    Boarded,
    Arrived,
    Claimed,
    NotAtContact,
    NoDestination,
    AlreadyBooked,
    NoBooking,
    WrongTerminal,
    InFlight,
    WaitingForArrival,
    ArrivalOccupied,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AirportContactKind {
    CheckIn,
    Gate,
    Claim,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum AirportTripPhase {
    CheckedIn,
    Flying {
        departed_tick: u64,
    },
    Arrived {
        departed_tick: u64,
        arrived_tick: u64,
    },
    Claimed {
        departed_tick: u64,
        arrived_tick: u64,
        claimed_tick: u64,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AirportTrip {
    pub origin: Point,
    pub destination: Point,
    pub bag_tag: u64,
    pub checked_tick: u64,
    pub phase: AirportTripPhase,
}

impl AirportTrip {
    fn new(seed: u64, origin: Point, destination: Point, checked_tick: u64) -> Self {
        Self {
            origin,
            destination,
            bag_tag: baggage_tag(seed, origin, destination, checked_tick),
            checked_tick,
            phase: AirportTripPhase::CheckedIn,
        }
    }

    /// The trip clock uses compressed travel time within the regional atlas.
    pub fn travel_ticks(self) -> u64 {
        let metres = distance_squared(self.origin, self.destination).isqrt() as u64;
        24 + (metres / 6000).min(24)
    }

    fn arrival_due(self, departed_tick: u64) -> Option<u64> {
        departed_tick.checked_add(self.travel_ticks())
    }

    fn valid_clock(self, clock: u64) -> bool {
        let booked = self.checked_tick <= clock;
        let arrival = |departed_tick, arrived_tick| {
            self.checked_tick <= departed_tick
                && self
                    .arrival_due(departed_tick)
                    .is_some_and(|due| due <= arrived_tick)
                && arrived_tick <= clock
        };
        booked
            && match self.phase {
                AirportTripPhase::CheckedIn => true,
                AirportTripPhase::Flying { departed_tick } => {
                    (self.checked_tick..=clock).contains(&departed_tick)
                        && self.arrival_due(departed_tick).is_some()
                }
                AirportTripPhase::Arrived {
                    departed_tick,
                    arrived_tick,
                } => arrival(departed_tick, arrived_tick),
                AirportTripPhase::Claimed {
                    departed_tick,
                    arrived_tick,
                    claimed_tick,
                } => {
                    arrival(departed_tick, arrived_tick)
                        && (arrived_tick..=clock).contains(&claimed_tick)
                }
            }
    }
}

fn distance_squared(a: Point, b: Point) -> u128 {
    let x = u128::from(a.x.abs_diff(b.x));
    let y = u128::from(a.y.abs_diff(b.y));
    x * x + y * y
}

fn baggage_tag(seed: u64, origin: Point, destination: Point, checked_tick: u64) -> u64 {
    let coordinates = |at: Point| (u64::from(at.x as u32) << 32) | u64::from(at.y as u32);
    let key = seed.wrapping_add(checked_tick)
        ^ coordinates(origin).rotate_left(21)
        ^ coordinates(destination).rotate_left(43);
    let key = (key ^ key >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let key = (key ^ key >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
    key ^ key >> 31
}

fn nearest_destination(region: &RegionalWorld, origin: Point) -> Option<Point> {
    region
        .airports()
        .iter()
        .map(|terminal| terminal.id)
        .filter(|&id| id != origin)
        .min_by_key(|&id| (distance_squared(origin, id), id))
}

fn contact(terminal: &AirportTerminal, at: Point) -> Option<AirportContactKind> {
    [
        (terminal.check_in.stand, AirportContactKind::CheckIn),
        (terminal.gate.stand, AirportContactKind::Gate),
        (terminal.claim.stand, AirportContactKind::Claim),
    ]
    .into_iter()
    .find_map(|(stand, action)| (stand == at).then_some(action))
}

impl Sandbox {
    fn airport_region(&self) -> Option<&RegionalWorld> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        Some(region)
    }

    pub(super) fn airport_blocks_ground(&self, point: Point) -> bool {
        self.airport_region().is_some_and(|region| {
            region.airport_link_blocks_at(point)
                || (region.airport_at(point).is_some() && region.ground_detail_blocks_at(point))
        })
    }

    pub fn airport_contact(&self) -> Option<(Point, AirportContactKind)> {
        if self.player_level() != 0 || !self.activity.is_free() {
            return None;
        }
        let (terminal, _) = self.airport_region()?.airport_at(self.player())?;
        Some((terminal.id, contact(terminal, self.player())?))
    }

    pub fn airport_trip(&self) -> Option<AirportTrip> {
        self.airport_trip
    }

    pub fn flying(&self) -> bool {
        matches!(self.activity, PlayerActivity::Flying)
    }

    pub fn airport_ticks_to_arrival(&self) -> Option<u64> {
        let trip = self.airport_trip?;
        let AirportTripPhase::Flying { departed_tick } = trip.phase else {
            return None;
        };
        Some(
            trip.arrival_due(departed_tick)?
                .saturating_sub(self.inhabitant_tick()),
        )
    }

    pub fn airport_check_in(&mut self) -> AirportAction {
        if self.flying() {
            return AirportAction::InFlight;
        }
        let Some((origin, AirportContactKind::CheckIn)) = self.airport_contact() else {
            return AirportAction::NotAtContact;
        };
        if self
            .airport_trip
            .is_some_and(|trip| !matches!(trip.phase, AirportTripPhase::Claimed { .. }))
        {
            return AirportAction::AlreadyBooked;
        }
        let Some(destination) = self
            .airport_region()
            .and_then(|region| nearest_destination(region, origin))
        else {
            return AirportAction::NoDestination;
        };
        self.airport_trip = Some(AirportTrip::new(
            self.seed(),
            origin,
            destination,
            self.inhabitant_tick(),
        ));
        AirportAction::CheckedIn
    }

    pub fn board_airport_flight(&mut self) -> AirportAction {
        if self.flying() {
            return AirportAction::InFlight;
        }
        let Some(mut trip) = self
            .airport_trip
            .filter(|trip| trip.phase == AirportTripPhase::CheckedIn)
        else {
            return AirportAction::NoBooking;
        };
        let Some((terminal, AirportContactKind::Gate)) = self.airport_contact() else {
            return AirportAction::NotAtContact;
        };
        if terminal != trip.origin {
            return AirportAction::WrongTerminal;
        }
        if !self.activity.is_free() {
            return AirportAction::NotAtContact;
        }
        let departed_tick = self.inhabitant_tick();
        if trip.arrival_due(departed_tick).is_none() {
            return AirportAction::WaitingForArrival;
        }
        trip.phase = AirportTripPhase::Flying { departed_tick };
        self.airport_trip = Some(trip);
        self.activity = PlayerActivity::Flying;
        self.interior = None;
        self.update_hall_sight(true);
        AirportAction::Boarded
    }

    pub fn arrive_airport_flight(&mut self) -> AirportAction {
        if !self.flying() {
            return AirportAction::NoBooking;
        }
        let Some(mut trip) = self.airport_trip else {
            return AirportAction::NoBooking;
        };
        let AirportTripPhase::Flying { departed_tick } = trip.phase else {
            return AirportAction::NoBooking;
        };
        if self.airport_ticks_to_arrival() != Some(0) {
            return AirportAction::WaitingForArrival;
        }
        let Some(destination) = self
            .airport_region()
            .and_then(|region| region.airport(trip.destination))
        else {
            return AirportAction::NoDestination;
        };
        let target = StoreyPosition {
            point: destination.arrival,
            level: 0,
        };
        if !self.is_walkable(target.point) || self.resident_at(target) {
            return AirportAction::ArrivalOccupied;
        }
        trip.phase = AirportTripPhase::Arrived {
            departed_tick,
            arrived_tick: self.inhabitant_tick(),
        };
        self.airport_trip = Some(trip);
        self.activity = PlayerActivity::Free;
        self.move_player_to(target.point);
        AirportAction::Arrived
    }

    pub fn claim_airport_bag(&mut self) -> AirportAction {
        if self.flying() {
            return AirportAction::InFlight;
        }
        let Some(mut trip) = self.airport_trip else {
            return AirportAction::NoBooking;
        };
        let AirportTripPhase::Arrived {
            departed_tick,
            arrived_tick,
        } = trip.phase
        else {
            return AirportAction::NoBooking;
        };
        let Some((terminal, AirportContactKind::Claim)) = self.airport_contact() else {
            return AirportAction::NotAtContact;
        };
        if terminal != trip.destination {
            return AirportAction::WrongTerminal;
        }
        trip.phase = AirportTripPhase::Claimed {
            departed_tick,
            arrived_tick,
            claimed_tick: self.inhabitant_tick(),
        };
        self.airport_trip = Some(trip);
        AirportAction::Claimed
    }

    pub fn airport_check_in_for(
        &mut self,
        agent: crate::agents::AgentId,
        terminal: Point,
    ) -> AirportAction {
        if agent == crate::agents::AgentId(0) {
            return self.airport_check_in();
        }
        let Some(k) = self.agents.get_kinematic(agent) else {
            return AirportAction::NotAtContact;
        };
        if k.level != 0 {
            return AirportAction::NotAtContact;
        }
        if self
            .npc_custody
            .airport_trips
            .get(&agent)
            .is_some_and(|t| !matches!(t.phase, AirportTripPhase::Claimed { .. }))
        {
            return AirportAction::AlreadyBooked;
        }
        let pt = Point::new(k.pos_x, k.pos_y);
        let Some(region) = self.airport_region() else {
            return AirportAction::NotAtContact;
        };
        let Some(term) = region.airport(terminal) else {
            return AirportAction::NotAtContact;
        };
        if term.check_in.stand != pt {
            return AirportAction::NotAtContact;
        }
        let Some(destination) = nearest_destination(region, terminal) else {
            return AirportAction::NoDestination;
        };
        let checked_tick = self.inhabitant_tick();
        let trip = AirportTrip::new(
            self.seed() ^ u64::from(agent.0),
            terminal,
            destination,
            checked_tick,
        );
        self.npc_custody.airport_trips.insert(agent, trip);
        AirportAction::CheckedIn
    }

    pub fn board_airport_flight_for(
        &mut self,
        agent: crate::agents::AgentId,
        terminal: Point,
    ) -> AirportAction {
        if agent == crate::agents::AgentId(0) {
            return self.board_airport_flight();
        }
        let Some(mut trip) = self
            .npc_custody
            .airport_trips
            .get(&agent)
            .copied()
            .filter(|t| t.phase == AirportTripPhase::CheckedIn)
        else {
            return AirportAction::NoBooking;
        };
        if trip.origin != terminal {
            return AirportAction::WrongTerminal;
        }
        let Some(k) = self.agents.get_kinematic(agent) else {
            return AirportAction::NotAtContact;
        };
        let pt = Point::new(k.pos_x, k.pos_y);
        let Some(term) = self.airport_region().and_then(|r| r.airport(terminal)) else {
            return AirportAction::NotAtContact;
        };
        if term.gate.stand != pt {
            return AirportAction::NotAtContact;
        }
        let departed_tick = self.inhabitant_tick();
        if trip.arrival_due(departed_tick).is_none() {
            return AirportAction::WaitingForArrival;
        }
        trip.phase = AirportTripPhase::Flying { departed_tick };
        self.npc_custody.airport_trips.insert(agent, trip);
        if let Some(km) = self.agents.get_kinematic_mut(agent) {
            km.flags |= crate::agents::FLAG_IN_TRANSIT;
        }
        AirportAction::Boarded
    }

    pub fn arrive_airport_flight_for(&mut self, agent: crate::agents::AgentId) -> AirportAction {
        if agent == crate::agents::AgentId(0) {
            return self.arrive_airport_flight();
        }
        let Some(mut trip) = self.npc_custody.airport_trips.get(&agent).copied() else {
            return AirportAction::NoBooking;
        };
        let AirportTripPhase::Flying { departed_tick } = trip.phase else {
            return AirportAction::NoBooking;
        };
        let Some(due) = trip.arrival_due(departed_tick) else {
            return AirportAction::WaitingForArrival;
        };
        if self.inhabitant_tick() < due {
            return AirportAction::WaitingForArrival;
        }
        let Some(dest) = self
            .airport_region()
            .and_then(|r| r.airport(trip.destination))
        else {
            return AirportAction::NoDestination;
        };
        let arrival = dest.arrival;
        trip.phase = AirportTripPhase::Arrived {
            departed_tick,
            arrived_tick: self.inhabitant_tick(),
        };
        self.npc_custody.airport_trips.insert(agent, trip);
        if let Some(km) = self.agents.get_kinematic_mut(agent) {
            km.pos_x = arrival.x;
            km.pos_y = arrival.y;
            km.level = 0;
            km.flags &= !crate::agents::FLAG_IN_TRANSIT;
        }
        AirportAction::Arrived
    }

    pub fn claim_airport_bag_for(
        &mut self,
        agent: crate::agents::AgentId,
        terminal: Point,
    ) -> AirportAction {
        if agent == crate::agents::AgentId(0) {
            return self.claim_airport_bag();
        }
        let Some(mut trip) = self.npc_custody.airport_trips.get(&agent).copied() else {
            return AirportAction::NoBooking;
        };
        let AirportTripPhase::Arrived {
            departed_tick,
            arrived_tick,
        } = trip.phase
        else {
            return AirportAction::NoBooking;
        };
        if terminal != trip.destination {
            return AirportAction::WrongTerminal;
        }
        let Some(k) = self.agents.get_kinematic(agent) else {
            return AirportAction::NotAtContact;
        };
        let pt = Point::new(k.pos_x, k.pos_y);
        let Some(term) = self.airport_region().and_then(|r| r.airport(terminal)) else {
            return AirportAction::NotAtContact;
        };
        if term.claim.stand != pt {
            return AirportAction::NotAtContact;
        }
        trip.phase = AirportTripPhase::Claimed {
            departed_tick,
            arrived_tick,
            claimed_tick: self.inhabitant_tick(),
        };
        self.npc_custody.airport_trips.insert(agent, trip);
        AirportAction::Claimed
    }

    pub(super) fn restore_airport_trip(
        &mut self,
        trip: AirportTrip,
        position: StoreyPosition,
        clock: u64,
    ) -> bool {
        let Some(region) = self.airport_region() else {
            return false;
        };
        let Some(origin) = region.airport(trip.origin) else {
            return false;
        };
        if nearest_destination(region, origin.id) != Some(trip.destination)
            || trip.bag_tag
                != baggage_tag(
                    self.seed(),
                    trip.origin,
                    trip.destination,
                    trip.checked_tick,
                )
            || !trip.valid_clock(clock)
        {
            return false;
        }
        if matches!(trip.phase, AirportTripPhase::Flying { .. }) {
            if !self.activity.is_free()
                || position.level != 0
                || position.point != origin.gate.stand
            {
                return false;
            }
            self.player = position.point;
            self.player_level = 0;
            self.interior = None;
            self.activity = PlayerActivity::Flying;
        }
        self.airport_trip = Some(trip);
        true
    }
}
