//! Scheduled subway shuttle and passenger custody on a fitted track corridor.
use crate::{PlayerActivity, Sandbox, WorldSource};
use serde::{Deserialize, Serialize};
use worldgen::{
    Point,
    regional::{RegionalWorld, SubwayRailLine},
    storeys::StoreyPosition,
};

const DWELL_TICKS: u64 = 12;
const METRES_PER_TICK: usize = 6;
const CAPACITY: u8 = 32;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TrainAction {
    Boarded,
    Alighted,
    NotAtStop,
    DoorsClosed,
    Full,
    PlatformOccupied,
    AlreadyRiding,
    NotRiding,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrainPose {
    /// Absolute metre coordinates at the centre of the carriage.
    pub position: [f32; 2],
    /// Body orientation from the first station toward the second, even when reversing.
    pub forward: [f32; 2],
    /// Direction relative to `forward`. Zero during the entire door cycle.
    pub motion_sign: i8,
    pub elevation_metres: f32,
    /// Exact cell associated with the current whole clock tick.
    pub anchor: Point,
    pub berth: Option<usize>,
    pub door_stop: Option<usize>,
    pub door_fraction: f32,
    pub next_stop: usize,
    pub ticks_until_stop: u64,
    pub passengers: u8,
    pub capacity: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TrainRide {
    pub line: Point,
    boarded_at: usize,
    boarded_tick: u64,
}

impl TrainRide {
    fn exit_stop(self, trip: Trip<'_>, clock: u64) -> Option<usize> {
        let stop = trip.leg(clock).berth()?;
        // An origin stop cannot open again until at least half a cycle has passed.
        // Keep the current boarding interval reserved for the outbound trip.
        (stop != self.boarded_at || clock - self.boarded_tick >= trip.half_cycle()).then_some(stop)
    }
}

#[derive(Clone, Copy)]
enum Leg {
    Dwell { stop: usize, elapsed: u64 },
    Travel { from: usize, elapsed: u64 },
}

impl Leg {
    fn berth(self) -> Option<usize> {
        match self {
            Self::Dwell { stop, elapsed } if (1..DWELL_TICKS - 1).contains(&elapsed) => Some(stop),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
struct Trip<'a> {
    line: &'a SubwayRailLine,
    travel_ticks: u64,
}

impl<'a> Trip<'a> {
    fn new(line: &'a SubwayRailLine) -> Self {
        let metres = line.stops[0].lane_index.abs_diff(line.stops[1].lane_index);
        Self {
            line,
            travel_ticks: metres.div_ceil(METRES_PER_TICK).max(1) as u64,
        }
    }

    fn half_cycle(self) -> u64 {
        self.travel_ticks + DWELL_TICKS
    }

    fn phase(self, clock: u64) -> u64 {
        let cycle = 2 * self.half_cycle();
        // At tick zero the first berth is already open.
        (clock % cycle + 1) % cycle
    }

    fn leg(self, clock: u64) -> Leg {
        let phase = self.phase(clock);
        let half = self.half_cycle();
        let stop = usize::from(phase >= half);
        let elapsed = phase % half;
        if elapsed < DWELL_TICKS {
            Leg::Dwell { stop, elapsed }
        } else {
            Leg::Travel {
                from: stop,
                elapsed: elapsed - DWELL_TICKS,
            }
        }
    }

    fn arrival_ticks(self, clock: u64, stop: usize) -> u64 {
        let phase = self.phase(clock);
        let opens = stop as u64 * self.half_cycle() + 1;
        if (opens..opens + DWELL_TICKS - 2).contains(&phase) {
            return 0;
        }
        let cycle = 2 * self.half_cycle();
        (opens + cycle - phase) % cycle
    }

    fn endpoints(self, from: usize) -> (usize, usize) {
        (
            self.line.stops[from].lane_index,
            self.line.stops[1 - from].lane_index,
        )
    }

    fn index(self, leg: Leg) -> usize {
        match leg {
            Leg::Dwell { stop, .. } => self.line.stops[stop].lane_index,
            Leg::Travel { from, elapsed } => {
                let (origin, target) = self.endpoints(from);
                let n = u128::from(self.travel_ticks);
                let t = u128::from(elapsed);
                // Cubic ease between the signed endpoints, evaluated as an integer
                // rational so the durable cell does not depend on render fractions.
                let denominator = n.pow(3);
                let numerator = (origin.abs_diff(target) as u128) * t * t * (3 * n - 2 * t);
                let travelled = ((numerator + denominator / 2) / denominator) as usize;
                if origin <= target {
                    origin + travelled
                } else {
                    origin - travelled
                }
            }
        }
    }

    fn position(self, leg: Leg, fraction: f32) -> [f32; 2] {
        let index = match leg {
            Leg::Dwell { stop, .. } => self.line.stops[stop].lane_index as f64,
            Leg::Travel { from, elapsed } => {
                let (origin, target) = self.endpoints(from);
                let t = (elapsed as f64 + f64::from(fraction)) / self.travel_ticks as f64;
                let progress = t * t * (3.0 - 2.0 * t);
                origin as f64 + (target as f64 - origin as f64) * progress
            }
        };
        let lower = index.floor() as usize;
        let upper = index.ceil() as usize;
        let a = self.line.lane[lower];
        let b = self.line.lane[upper];
        let along = index.fract();
        [
            (f64::from(a.x) + f64::from(b.x - a.x) * along) as f32,
            (f64::from(a.y) + f64::from(b.y - a.y) * along) as f32,
        ]
    }
}

impl Sandbox {
    fn rail_region(&self) -> Option<&RegionalWorld> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        Some(region)
    }

    fn rail_line(&self, id: Point) -> Option<&SubwayRailLine> {
        self.rail_region()?.subway_rail_line(id)
    }

    /// The signed rail route currently carrying the player.
    pub fn riding_train(&self) -> Option<Point> {
        match self.activity {
            PlayerActivity::Train(ride) => Some(ride.line),
            _ => None,
        }
    }

    pub fn train_boarded_stop(&self) -> Option<usize> {
        match self.activity {
            PlayerActivity::Train(ride) => Some(ride.boarded_at),
            _ => None,
        }
    }

    /// An exact signed boarding contact beneath the current station.
    pub fn nearby_train(&self) -> Option<(Point, usize)> {
        let station = self.active_subway_station()?.id;
        let region = self.rail_region()?;
        let at = StoreyPosition {
            point: self.player,
            level: self.player_level,
        };
        let contact = region.subway_rail_stop(station)?;
        if at != contact.boarding {
            return None;
        }
        region.subway_rail_lines().find_map(|line| {
            line.stops
                .iter()
                .position(|stop| stop.station == station)
                .map(|index| (line.id, index))
        })
    }

    pub fn train_pose(&self, id: Point) -> Option<TrainPose> {
        let line = self.rail_line(id)?;
        let trip = Trip::new(line);
        let now = self.inhabitant_tick();
        let fraction = self.tick_fraction();
        let leg = trip.leg(now);
        let (motion_sign, door_stop, door_fraction, next_stop) = match leg {
            Leg::Dwell { stop, elapsed } => {
                let within = elapsed as f32 + fraction;
                (
                    0,
                    Some(stop),
                    within.min(DWELL_TICKS as f32 - within).clamp(0.0, 1.0),
                    if elapsed == 0 { stop } else { 1 - stop },
                )
            }
            Leg::Travel { from, .. } => (if from == 0 { 1 } else { -1 }, None, 0.0, 1 - from),
        };
        Some(TrainPose {
            position: trip.position(leg, fraction),
            forward: line.forward.map(|component| component as f32),
            motion_sign,
            elevation_metres: line.elevation(),
            anchor: line.lane[trip.index(leg)],
            berth: leg.berth(),
            door_stop,
            door_fraction,
            next_stop,
            ticks_until_stop: trip.arrival_ticks(now, next_stop),
            passengers: u8::from(self.riding_train() == Some(id)).saturating_add(
                self.npc_custody
                    .trains
                    .values()
                    .filter(|r| r.line == id)
                    .count() as u8,
            ),
            capacity: CAPACITY,
        })
    }

    pub fn train_arrival_ticks(&self, id: Point, stop: usize) -> Option<u64> {
        let line = self.rail_line(id)?;
        line.stops.get(stop)?;
        Some(Trip::new(line).arrival_ticks(self.inhabitant_tick(), stop))
    }

    pub fn board_train(&mut self, id: Point) -> TrainAction {
        if matches!(
            self.activity,
            PlayerActivity::Flying
                | PlayerActivity::Train(_)
                | PlayerActivity::SurfaceRail(_)
                | PlayerActivity::Ferry(_)
                | PlayerActivity::Bus(_)
                | PlayerActivity::AirportLink(_)
                | PlayerActivity::AirportCoach(_)
                | PlayerActivity::SubwayLift(_)
                | PlayerActivity::HospitalLift(_)
                | PlayerActivity::Escalator(_)
        ) {
            return TrainAction::AlreadyRiding;
        }
        let Some((_, stop)) = self.nearby_train().filter(|(line, _)| *line == id) else {
            return TrainAction::NotAtStop;
        };
        if !self.activity.is_free() {
            return TrainAction::NotAtStop;
        }
        let Some(pose) = self.train_pose(id).filter(|pose| pose.berth == Some(stop)) else {
            return TrainAction::DoorsClosed;
        };
        if pose.passengers >= pose.capacity {
            return TrainAction::Full;
        }
        self.activity = PlayerActivity::Train(TrainRide {
            line: id,
            boarded_at: stop,
            boarded_tick: self.inhabitant_tick(),
        });
        self.interior = None;
        self.move_player_to(pose.anchor);
        TrainAction::Boarded
    }

    fn train_exit(&self, ride: TrainRide) -> Result<StoreyPosition, TrainAction> {
        let region = self.rail_region().ok_or(TrainAction::NotAtStop)?;
        let line = region
            .subway_rail_line(ride.line)
            .ok_or(TrainAction::NotAtStop)?;
        let stop = ride
            .exit_stop(Trip::new(line), self.inhabitant_tick())
            .ok_or(TrainAction::DoorsClosed)?;
        let target = &line.stops[stop];
        let walkable = region
            .subway_station_on(target.boarding)
            .filter(|station| station.id == target.station)
            .and_then(|station| station.building.resolved_storeys.as_deref())
            .is_some_and(|plan| self.storey_is_walkable(plan, target.boarding));
        if !walkable || self.resident_at(target.boarding) {
            return Err(TrainAction::PlatformOccupied);
        }
        Ok(target.boarding)
    }

    /// The berth where the rider can request an exit, before testing platform occupancy.
    pub fn train_exit_stop(&self) -> Option<usize> {
        let PlayerActivity::Train(ride) = self.activity else {
            return None;
        };
        let trip = Trip::new(self.rail_line(ride.line)?);
        ride.exit_stop(trip, self.inhabitant_tick())
    }

    pub fn can_alight_train(&self) -> bool {
        matches!(self.activity, PlayerActivity::Train(ride) if self.train_exit(ride).is_ok())
    }

    pub fn alight_train(&mut self) -> TrainAction {
        let PlayerActivity::Train(ride) = self.activity else {
            return TrainAction::NotRiding;
        };
        let boarding = match self.train_exit(ride) {
            Ok(boarding) => boarding,
            Err(action) => return action,
        };
        if !self.restore_position(boarding) {
            return TrainAction::PlatformOccupied;
        }
        self.activity = PlayerActivity::Free;
        self.update_hall_sight(true);
        TrainAction::Alighted
    }

    pub fn board_train_for(&mut self, agent: crate::agents::AgentId, id: Point) -> TrainAction {
        if agent == crate::agents::AgentId(0) {
            return self.board_train(id);
        }
        if self.npc_custody.trains.contains_key(&agent) {
            return TrainAction::AlreadyRiding;
        }
        let Some(k) = self.agents.get_kinematic(agent) else {
            return TrainAction::NotAtStop;
        };
        let at = StoreyPosition {
            point: Point::new(k.pos_x, k.pos_y),
            level: k.level,
        };
        let Some(line) = self.rail_line(id) else {
            return TrainAction::NotAtStop;
        };
        let Some(stop) = line.stops.iter().position(|s| s.boarding == at) else {
            return TrainAction::NotAtStop;
        };
        let Some(pose) = self.train_pose(id).filter(|pose| pose.berth == Some(stop)) else {
            return TrainAction::DoorsClosed;
        };
        if pose.passengers >= pose.capacity {
            return TrainAction::Full;
        }
        self.npc_custody.trains.insert(
            agent,
            TrainRide {
                line: id,
                boarded_at: stop,
                boarded_tick: self.inhabitant_tick(),
            },
        );
        if let Some(km) = self.agents.get_kinematic_mut(agent) {
            km.pos_x = pose.anchor.x;
            km.pos_y = pose.anchor.y;
            km.flags |= crate::agents::FLAG_SEATED | crate::agents::FLAG_IN_TRANSIT;
        }
        TrainAction::Boarded
    }

    pub fn alight_train_for(&mut self, agent: crate::agents::AgentId) -> TrainAction {
        if agent == crate::agents::AgentId(0) {
            return self.alight_train();
        }
        let Some(&ride) = self.npc_custody.trains.get(&agent) else {
            return TrainAction::NotRiding;
        };
        let Some(line) = self.rail_line(ride.line) else {
            return TrainAction::NotAtStop;
        };
        let Some(stop) = ride.exit_stop(Trip::new(line), self.inhabitant_tick()) else {
            return TrainAction::DoorsClosed;
        };
        let landing = line.stops[stop].boarding;
        self.npc_custody.trains.remove(&agent);
        if let Some(km) = self.agents.get_kinematic_mut(agent) {
            km.pos_x = landing.point.x;
            km.pos_y = landing.point.y;
            km.level = landing.level;
            km.flags &= !(crate::agents::FLAG_SEATED | crate::agents::FLAG_IN_TRANSIT);
        }
        TrainAction::Alighted
    }

    pub(super) fn advance_train_service(&mut self) {
        let now = self.inhabitant_tick();
        let npc_rides: Vec<_> = self
            .npc_custody
            .trains
            .iter()
            .map(|(&aid, &ride)| (aid, ride.line))
            .collect();
        for (aid, line_id) in npc_rides {
            if let Some(line) = self.rail_line(line_id) {
                let trip = Trip::new(line);
                let pt = line.lane[trip.index(trip.leg(now))];
                if let Some(km) = self.agents.get_kinematic_mut(aid) {
                    km.pos_x = pt.x;
                    km.pos_y = pt.y;
                }
            }
        }
        if let Some(id) = self.riding_train()
            && let Some(line) = self.rail_line(id)
        {
            let trip = Trip::new(line);
            self.player = line.lane[trip.index(trip.leg(now))];
        }
    }

    /// Track cells are intentionally unwalkable, so a loaded rider must match
    /// the exact clocked anchor of the vehicle before the floor can be restored.
    pub(super) fn restore_train_rider(
        &mut self,
        ride: TrainRide,
        position: StoreyPosition,
        clock: u64,
    ) -> bool {
        let Some(line) = self.rail_line(ride.line) else {
            return false;
        };
        let trip = Trip::new(line);
        if !self.activity.is_free()
            || ride.boarded_tick > clock
            || trip.leg(ride.boarded_tick).berth() != Some(ride.boarded_at)
            || position.level != line.level()
            || position.point != line.lane[trip.index(trip.leg(clock))]
        {
            return false;
        }
        self.interior = None;
        self.player = position.point;
        self.player_level = position.level;
        self.activity = PlayerActivity::Train(ride);
        true
    }
}

#[cfg(test)]
mod tests;
