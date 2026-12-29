//! Scheduled ground service over a fully swept regional airport circuit.

mod clock;

pub(crate) use self::clock::Schedule as CoachSchedule;
use self::clock::{CRUISE_MM_PER_TICK, DWELL_TICKS, Schedule};
use crate::{BusAction, BusPose, PlayerActivity, Sandbox, WorldSource};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use worldgen::{
    Point,
    regional::{AirportCoachCircuit, AirportLinkGeometryPose, RegionalWorld},
    storeys::StoreyPosition,
};

const CAPACITY: u8 = 7;
const HALF_LENGTH: f32 = 3.05;
const HALF_WIDTH: f32 = 1.09;
const SWEEP_STEP_MM: u64 = 250;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AirportCoachRide {
    pub line: Point,
    boarded_at: usize,
    boarded_tick: u64,
}

#[derive(Default)]
pub(super) struct AirportCoachService {
    delays: BTreeMap<Point, u64>,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AirportCoachSnapshot {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rider: Option<AirportCoachRide>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    delays: Vec<(Point, u64)>,
}

impl AirportCoachSnapshot {
    pub(super) fn is_empty(&self) -> bool {
        self.rider.is_none() && self.delays.is_empty()
    }

    pub(super) fn rider(&self) -> Option<AirportCoachRide> {
        self.rider
    }
}

impl AirportCoachService {
    pub(crate) fn delay_of(&self, line: Point) -> u64 {
        self.delays.get(&line).copied().unwrap_or(0)
    }

    pub(crate) fn set_delay(&mut self, line: Point, delay: u64) {
        if delay > 0 {
            self.delays.insert(line, delay);
        } else {
            self.delays.remove(&line);
        }
    }

    pub(super) fn snapshot(&self, rider: Option<AirportCoachRide>) -> AirportCoachSnapshot {
        AirportCoachSnapshot {
            rider,
            delays: self
                .delays
                .iter()
                .map(|(&line, &ticks)| (line, ticks))
                .collect(),
        }
    }

    fn served(&self, line: Point, clock: u64) -> u64 {
        clock.saturating_sub(self.delays.get(&line).copied().unwrap_or(0))
    }
}

#[derive(Clone, Copy)]
struct Circuit<'a> {
    line: &'a AirportCoachCircuit,
    schedule: Schedule,
}

impl<'a> Circuit<'a> {
    fn new(line: &'a AirportCoachCircuit) -> Option<Self> {
        if line.town_traffic_mm != [0, 0] && !line.town_refuge_stops.contains(&true) {
            return None;
        }
        Some(Self {
            line,
            schedule: Schedule::for_line(line)?,
        })
    }

    fn on_route(self, offset: f64) -> AirportLinkGeometryPose {
        self.line.pose(self.schedule.distance(offset))
    }

    fn pose(self, phase: u64, fraction: f32) -> AirportLinkGeometryPose {
        let offset = self.schedule.offset(phase);
        let next = self.schedule.offset(phase + 1);
        self.on_route(offset as f64 + (next - offset) as f64 * f64::from(fraction))
    }

    fn anchor(self, phase: u64) -> Point {
        let [x, y] = self.pose(phase, 0.).position;
        Point::new(x.round() as i32, y.round() as i32)
    }

    fn yields_to(self, phase: u64, point: Point) -> bool {
        let start = self.schedule.offset(phase);
        let end = self.schedule.offset(phase + 1);
        if start == end || !near(self.anchor(phase), point) {
            return false;
        }
        // Check the whole proposed move, including its end; the vehicle can
        // cross more than its length in a single tick.
        (start..end)
            .step_by(SWEEP_STEP_MM as usize)
            .chain(std::iter::once(end))
            .any(|offset| covers(self.on_route(offset as f64), point))
    }

    fn phase(self, service: &AirportCoachService, clock: u64) -> u64 {
        self.schedule
            .phase(service.served(self.line.airport, clock))
    }
}

fn near(centre: Point, target: Point) -> bool {
    // A whole tick of motion plus the body and grid rounding.
    let reach = (CRUISE_MM_PER_TICK / 1_000) as u32 + 5;
    centre.x.abs_diff(target.x) <= reach && centre.y.abs_diff(target.y) <= reach
}

fn covers(pose: AirportLinkGeometryPose, point: Point) -> bool {
    let [fx, fy] = pose.forward;
    let dx = point.x as f32 - pose.position[0];
    let dy = point.y as f32 - pose.position[1];
    (dx * fx + dy * fy).abs() <= HALF_LENGTH && (dx * fy - dy * fx).abs() <= HALF_WIDTH
}

pub(crate) fn coach_schedule_for_line(line: &AirportCoachCircuit) -> Option<CoachSchedule> {
    if line.town_traffic_mm != [0, 0] && !line.town_refuge_stops.contains(&true) {
        return None;
    }
    Schedule::for_line(line)
}

pub(crate) fn coach_yields_to_point(
    line: &AirportCoachCircuit,
    schedule: CoachSchedule,
    phase: u64,
    point: Point,
) -> bool {
    Circuit { line, schedule }.yields_to(phase, point)
}

fn region(source: &WorldSource) -> Option<&RegionalWorld> {
    match source {
        WorldSource::Region(region) => Some(region),
        WorldSource::Expedition(_) => None,
    }
}

impl Sandbox {
    pub fn riding_airport_coach(&self) -> Option<Point> {
        match self.activity {
            PlayerActivity::AirportCoach(ride) => Some(ride.line),
            _ => None,
        }
    }

    pub fn airport_coach_boarded_stop(&self) -> Option<usize> {
        match self.activity {
            PlayerActivity::AirportCoach(ride) => Some(ride.boarded_at),
            _ => None,
        }
    }

    /// The coach cue only appears at a signed stop on a complete circuit.
    pub fn nearby_airport_coach(&self) -> Option<(Point, usize)> {
        if !self.coach_ground_pedestrian() {
            return None;
        }
        region(self.worldgen())?
            .airport_coach_circuits()
            .find_map(|line| {
                Circuit::new(line)?;
                line.stops
                    .iter()
                    .position(|stop| stop.boarding == self.player)
                    .map(|stop| (line.airport, stop))
            })
    }

    pub fn airport_coach_pose(&self, line: Point) -> Option<BusPose> {
        let run = self.coach_circuit(line)?;
        let clock = self.inhabitant_tick();
        let phase = run.phase(&self.airport_coach_service, clock);
        let yielding = self.coach_yields(run, phase, clock, clock.saturating_add(1));
        let fraction = self.tick_fraction();
        let geometry = run.pose(phase, if yielding { 0. } else { fraction });
        let door = run.schedule.door(phase);
        let door_fraction = door.map_or(0., |(_, elapsed)| {
            let elapsed = elapsed as f32 + fraction;
            elapsed.min(DWELL_TICKS as f32 - elapsed).clamp(0., 1.)
        });
        let next_stop = run.schedule.next_stop(phase);
        Some(BusPose {
            position: geometry.position,
            forward: geometry.forward,
            anchor: run.anchor(phase),
            berth: run.schedule.berth(phase),
            door_stop: door.map(|(stop, _)| stop),
            door_fraction,
            next_stop,
            ticks_until_stop: run.schedule.arrival_ticks(phase, next_stop),
            passengers: u8::from(self.riding_airport_coach() == Some(line)).saturating_add(
                self.npc_custody
                    .airport_coaches
                    .values()
                    .filter(|r| r.line == line)
                    .count() as u8,
            ),
            capacity: CAPACITY,
            yielding,
        })
    }

    pub fn airport_coach_arrival_ticks(&self, line: Point, stop: usize) -> Option<u64> {
        let run = self.coach_circuit(line)?;
        run.line.stops.get(stop)?;
        let phase = run.phase(&self.airport_coach_service, self.inhabitant_tick());
        Some(run.schedule.arrival_ticks(phase, stop))
    }

    pub fn board_airport_coach(&mut self, line: Point) -> BusAction {
        if self.coach_player_in_transit() {
            return BusAction::AlreadyRiding;
        }
        if !self.coach_ground_pedestrian() || !self.activity.is_free() {
            return BusAction::NotAtStop;
        }
        let Some(run) = self.coach_circuit(line) else {
            return BusAction::NotAtStop;
        };
        let Some(stop) = run
            .line
            .stops
            .iter()
            .position(|stop| stop.boarding == self.player)
        else {
            return BusAction::NotAtStop;
        };
        let served = self
            .airport_coach_service
            .served(line, self.inhabitant_tick());
        let phase = run.schedule.phase(served);
        if run.schedule.berth(phase) != Some(stop) {
            return BusAction::DoorsClosed;
        }
        let anchor = run.anchor(phase);
        self.activity = PlayerActivity::AirportCoach(AirportCoachRide {
            line,
            boarded_at: stop,
            boarded_tick: served,
        });
        self.player = anchor;
        self.interior = None;
        self.update_hall_sight(true);
        BusAction::Boarded
    }

    /// Return the signed exit stop after the initial boarding dwell.
    pub fn airport_coach_exit_stop(&self) -> Option<usize> {
        let PlayerActivity::AirportCoach(ride) = self.activity else {
            return None;
        };
        let run = self.coach_circuit(ride.line)?;
        let served = self
            .airport_coach_service
            .served(ride.line, self.inhabitant_tick());
        let stop = run.schedule.berth(run.schedule.phase(served))?;
        (stop != ride.boarded_at || served.saturating_sub(ride.boarded_tick) >= DWELL_TICKS)
            .then_some(stop)
    }

    pub fn board_airport_coach_for(
        &mut self,
        agent: crate::agents::AgentId,
        line: Point,
    ) -> BusAction {
        if self.is_active_protagonist(agent) {
            return self.board_airport_coach(line);
        }
        if self.npc_custody.airport_coaches.contains_key(&agent) {
            return BusAction::AlreadyRiding;
        }
        let Some(k) = self.agents.get_kinematic(agent) else {
            return BusAction::NotAtStop;
        };
        if k.level != 0 {
            return BusAction::NotAtStop;
        }
        let pt = Point::new(k.pos_x, k.pos_y);
        let Some(run) = self.coach_circuit(line) else {
            return BusAction::NotAtStop;
        };
        let Some(stop) = run.line.stops.iter().position(|s| s.boarding == pt) else {
            return BusAction::NotAtStop;
        };
        let served = self
            .airport_coach_service
            .served(line, self.inhabitant_tick());
        let phase = run.schedule.phase(served);
        if run.schedule.berth(phase) != Some(stop) {
            return BusAction::DoorsClosed;
        }
        let anchor = run.anchor(phase);
        self.npc_custody.airport_coaches.insert(
            agent,
            AirportCoachRide {
                line,
                boarded_at: stop,
                boarded_tick: served,
            },
        );
        if let Some(km) = self.agents.get_kinematic_mut(agent) {
            km.pos_x = anchor.x;
            km.pos_y = anchor.y;
            km.flags |= crate::agents::FLAG_SEATED | crate::agents::FLAG_IN_TRANSIT;
        }
        BusAction::Boarded
    }

    pub fn alight_airport_coach_for(&mut self, agent: crate::agents::AgentId) -> BusAction {
        if self.is_active_protagonist(agent) {
            return self.alight_airport_coach();
        }
        let Some(&ride) = self.npc_custody.airport_coaches.get(&agent) else {
            return BusAction::NotRiding;
        };
        let Some(run) = self.coach_circuit(ride.line) else {
            return BusAction::NotAtStop;
        };
        let served = self
            .airport_coach_service
            .served(ride.line, self.inhabitant_tick());
        let Some(stop) = run.schedule.berth(run.schedule.phase(served)).filter(|&s| {
            s != ride.boarded_at || served.saturating_sub(ride.boarded_tick) >= DWELL_TICKS
        }) else {
            return BusAction::DoorsClosed;
        };
        let boarding = run.line.stops[stop].boarding;
        self.npc_custody.airport_coaches.remove(&agent);
        if let Some(km) = self.agents.get_kinematic_mut(agent) {
            km.pos_x = boarding.x;
            km.pos_y = boarding.y;
            km.flags &= !(crate::agents::FLAG_SEATED | crate::agents::FLAG_IN_TRANSIT);
        }
        BusAction::Alighted
    }

    pub fn can_alight_airport_coach(&self) -> bool {
        self.coach_exit().is_ok()
    }

    pub fn alight_airport_coach(&mut self) -> BusAction {
        let boarding = match self.coach_exit() {
            Ok(point) => point,
            Err(action) => return action,
        };
        self.activity = PlayerActivity::Free;
        self.move_player_to(boarding);
        BusAction::Alighted
    }

    pub(super) fn airport_coach_gateway_reserved(&self, line: Point, clock: u64) -> bool {
        self.coach_circuit(line).is_some_and(|run| {
            run.schedule
                .gateway_reserved(run.phase(&self.airport_coach_service, clock))
        })
    }

    pub(super) fn airport_coach_blocks_ground(&self, point: Point) -> bool {
        let Some(region) = region(self.worldgen()) else {
            return false;
        };
        let clock = self.inhabitant_tick();
        region
            .airport_coach_circuits()
            .filter_map(Circuit::new)
            .any(|run| {
                let phase = run.phase(&self.airport_coach_service, clock);
                if !near(run.anchor(phase), point) {
                    return false;
                }
                crate::transit::vehicle_blocks(
                    self.tick_fraction(),
                    |progress| covers(run.pose(phase, progress), point),
                    || self.coach_yields(run, phase, clock, clock.saturating_add(1)),
                )
            })
    }

    pub(super) fn restore_airport_coach_service(
        &mut self,
        snapshot: AirportCoachSnapshot,
        position: StoreyPosition,
        clock: u64,
    ) -> Result<(), Point> {
        let mut restored = AirportCoachService {
            delays: BTreeMap::new(),
        };
        for (line, ticks) in snapshot.delays {
            if ticks == 0
                || ticks > clock
                || self.coach_circuit(line).is_none()
                || restored.delays.insert(line, ticks).is_some()
            {
                return Err(line);
            }
        }
        if let Some(ride) = snapshot.rider {
            let run = self.coach_circuit(ride.line).ok_or(ride.line)?;
            let served = restored.served(ride.line, clock);
            if !self.activity.is_free()
                || position.level != 0
                || ride.boarded_tick > served
                || run.schedule.berth(run.schedule.phase(ride.boarded_tick))
                    != Some(ride.boarded_at)
                || position.point != run.anchor(run.schedule.phase(served))
            {
                return Err(ride.line);
            }
            self.player = position.point;
            self.player_level = 0;
            self.interior = None;
            self.activity = PlayerActivity::AirportCoach(ride);
        }
        self.airport_coach_service = restored;
        Ok(())
    }

    fn coach_circuit(&self, line: Point) -> Option<Circuit<'_>> {
        Circuit::new(region(self.worldgen())?.airport_coach_circuit(line)?)
    }

    fn coach_player_in_transit(&self) -> bool {
        !self.activity.can_step()
    }

    fn coach_ground_pedestrian(&self) -> bool {
        self.player_level == 0
            && self.active_interior().is_none()
            && !self.coach_player_in_transit()
    }

    fn coach_yields(&self, run: Circuit<'_>, phase: u64, before: u64, after: u64) -> bool {
        if self.coach_ground_pedestrian() && run.yields_to(phase, self.player) {
            return true;
        }
        let anchor = run.anchor(phase);
        let any_npc_ped = self.agents.kinematics().iter().enumerate().any(|(idx, k)| {
            if idx == self.active_protagonist_id.0 as usize
                || (k.flags & crate::agents::FLAG_ALIVE) == 0
                || k.level != 0
                || (k.flags & (crate::agents::FLAG_SEATED | crate::agents::FLAG_SLEEPING)) != 0
            {
                return false;
            }
            let pt = Point::new(k.pos_x, k.pos_y);
            near(anchor, pt) && run.yields_to(phase, pt)
        });
        if any_npc_ped {
            return true;
        }
        // The street bus advances first and holds when it is already at a
        // refuge. A bus arriving during this tick still moved, so the coach
        // waits for the following tick before taking the shared road.
        if run.schedule.requests_town_clearance(phase)
            && run.schedule.offset(phase) != run.schedule.offset(phase + 1)
            && !self.bus_at_coach_refuge(run.line.bus, run.line.town_refuge_stops, before, after)
        {
            return true;
        }
        // Airport Link moves first. A coach may wait before the shared span,
        // then owns the working road until it has fully left in its own direction.
        !run.schedule.gateway_reserved(phase)
            && run.schedule.gateway_reserved(phase + 1)
            && (self.airport_link_gateway_reserved(run.line.airport, before)
                || self.airport_link_gateway_reserved(run.line.airport, after))
    }

    fn coach_exit(&self) -> Result<Point, BusAction> {
        let PlayerActivity::AirportCoach(ride) = self.activity else {
            return Err(BusAction::NotRiding);
        };
        let stop = self
            .airport_coach_exit_stop()
            .ok_or(BusAction::DoorsClosed)?;
        let run = self.coach_circuit(ride.line).ok_or(BusAction::NotAtStop)?;
        let boarding = run.line.stops[stop].boarding;
        if !self.ground_is_walkable(boarding)
            || self.resident_at(StoreyPosition {
                point: boarding,
                level: 0,
            })
        {
            return Err(BusAction::PlatformOccupied);
        }
        Ok(boarding)
    }
}
