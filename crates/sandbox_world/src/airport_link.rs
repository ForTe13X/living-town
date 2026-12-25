//! Clocked ground transport between a settlement gateway and its airport curb.

use crate::{BusAction, BusPose, PlayerActivity, Sandbox, WorldSource};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use worldgen::{
    Point,
    regional::{AirportLinkGeometryPose, AirportLinkLine, RegionalWorld},
    storeys::StoreyPosition,
};

mod traveler;
pub use traveler::{AirportLinkTraveler, AirportLinkTravelerActivity};

const CRUISE_METRES_PER_TICK: usize = 11;
const APPROACH_METRES_PER_TICK: usize = 3;
const GATEWAY_APPROACH: usize = 72;
const AIRPORT_APPROACH: usize = 150;
const DWELL_TICKS: u64 = 12;
const CAPACITY: u8 = 7;
// Half extents of the measured 6.100-by-2.177-metre airport minibus.
const HALF_LENGTH: f32 = 3.05;
const HALF_WIDTH: f32 = 1.09;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AirportLinkRide {
    pub line: Point,
    boarded_at: usize,
    boarded_tick: u64,
}

#[derive(Default)]
pub(super) struct AirportLinkService {
    delays: BTreeMap<Point, u64>,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AirportLinkSnapshot {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) rider: Option<AirportLinkRide>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    delays: Vec<(Point, u64)>,
}

impl AirportLinkSnapshot {
    pub(super) fn is_empty(&self) -> bool {
        self.rider.is_none() && self.delays.is_empty()
    }
}

impl AirportLinkService {
    pub(super) fn snapshot(&self, rider: Option<AirportLinkRide>) -> AirportLinkSnapshot {
        AirportLinkSnapshot {
            rider,
            delays: self
                .delays
                .iter()
                .map(|(&line, &ticks)| (line, ticks))
                .collect(),
        }
    }

    fn served_ticks(&self, line: Point, clock: u64) -> u64 {
        clock.saturating_sub(self.delays.get(&line).copied().unwrap_or(0))
    }
}

use worldgen::Terrain;

#[derive(Clone, Copy)]
struct Travel {
    before: usize,
    cruise: usize,
    after: usize,
}

impl Travel {
    fn new(length: usize, departure: usize, arrival: usize) -> Self {
        let before = departure.min(length);
        let after = arrival.min(length - before);
        Self {
            before,
            cruise: length - before - after,
            after,
        }
    }

    fn ticks(self) -> u64 {
        (self.before.div_ceil(APPROACH_METRES_PER_TICK)
            + self.cruise.div_ceil(CRUISE_METRES_PER_TICK)
            + self.after.div_ceil(APPROACH_METRES_PER_TICK)) as u64
    }

    fn offset(self, elapsed: u64) -> usize {
        let mut ticks = elapsed as usize;
        let mut distance = 0;
        for (length, speed) in [
            (self.before, APPROACH_METRES_PER_TICK),
            (self.cruise, CRUISE_METRES_PER_TICK),
            (self.after, APPROACH_METRES_PER_TICK),
        ] {
            let used = ticks.min(length.div_ceil(speed));
            distance += (used * speed).min(length);
            ticks -= used;
        }
        distance
    }
}

#[derive(Clone, Copy)]
struct Circuit<'a> {
    line: &'a AirportLinkLine,
    outbound: Travel,
    inbound: Travel,
    airport_arrival: u64,
    cycle: u64,
}

impl<'a> Circuit<'a> {
    fn new(line: &'a AirportLinkLine) -> Self {
        let len = line.lane.len();
        let outbound_samples = (line.stops[1].lane_index + len - line.stops[0].lane_index) % len;
        let outbound = Travel::new(outbound_samples, GATEWAY_APPROACH, AIRPORT_APPROACH);
        let inbound = Travel::new(len - outbound_samples, AIRPORT_APPROACH, GATEWAY_APPROACH);
        Self {
            line,
            outbound,
            inbound,
            airport_arrival: DWELL_TICKS + outbound.ticks(),
            cycle: 2 * DWELL_TICKS + outbound.ticks() + inbound.ticks(),
        }
    }

    fn phase(self, served_ticks: u64) -> u64 {
        // The first fully open tick at the gateway is the clock origin.
        (served_ticks % self.cycle + 1) % self.cycle
    }

    fn door_cycle(self, phase: u64) -> Option<(usize, u64)> {
        if phase < DWELL_TICKS {
            Some((0, phase))
        } else if (self.airport_arrival..self.airport_arrival + DWELL_TICKS).contains(&phase) {
            Some((1, phase - self.airport_arrival))
        } else {
            None
        }
    }

    fn berth(self, phase: u64) -> Option<usize> {
        self.door_cycle(phase)
            .filter(|&(_, elapsed)| (1..DWELL_TICKS - 1).contains(&elapsed))
            .map(|(stop, _)| stop)
    }

    fn arrival_ticks(self, phase: u64, stop: usize) -> u64 {
        if self.berth(phase) == Some(stop) {
            return 0;
        }
        let opens = 1 + self.airport_arrival * stop as u64;
        (opens + self.cycle - phase) % self.cycle
    }

    fn offset(self, phase: u64) -> usize {
        self.outbound.offset(phase.saturating_sub(DWELL_TICKS))
            + self
                .inbound
                .offset(phase.saturating_sub(self.airport_arrival + DWELL_TICKS))
    }

    fn index(self, offset: usize) -> usize {
        (self.line.stops[0].lane_index + offset) % self.line.lane.len()
    }

    fn anchor(self, phase: u64) -> Point {
        self.line.lane[self.index(self.offset(phase))]
    }

    fn geometry(self, phase: u64, fraction: f32) -> AirportLinkGeometryPose {
        let offset = self.offset(phase);
        let elapsed = (self.offset(phase + 1) - offset) as f32 * fraction;
        self.line
            .pose(self.index(offset + elapsed as usize), elapsed.fract())
    }

    fn covers(self, phase: u64, fraction: f32, point: Point) -> bool {
        covers(self.geometry(phase, fraction), point)
    }

    fn yields_to(self, phase: u64, point: Point) -> bool {
        let start = self.offset(phase);
        let end = self.offset(phase + 1);
        if start == end
            || !within(
                self.anchor(phase),
                point,
                CRUISE_METRES_PER_TICK as u32 * 2 + 6,
            )
        {
            return false;
        }
        // Evaluate every half sample, including the body at the tick boundary.
        // Looking at only the final sample could let an entire vehicle pass in one tick.
        (2 * start..=2 * end).any(|sample| {
            let fraction = (sample % 2) as f32 * 0.5;
            covers(self.line.pose(self.index(sample / 2), fraction), point)
        })
    }
}

fn covers(pose: AirportLinkGeometryPose, point: Point) -> bool {
    let dx = point.x as f32 - pose.position[0];
    let dy = point.y as f32 - pose.position[1];
    let [fx, fy] = pose.forward;
    (dx * fx + dy * fy).abs() <= HALF_LENGTH && (dx * fy - dy * fx).abs() <= HALF_WIDTH
}

fn within(a: Point, b: Point, reach: u32) -> bool {
    a.x.abs_diff(b.x) <= reach && a.y.abs_diff(b.y) <= reach
}

fn region(source: &WorldSource) -> Option<&RegionalWorld> {
    match source {
        WorldSource::Region(region) => Some(region),
        WorldSource::Expedition(_) => None,
    }
}

impl Sandbox {
    pub fn riding_airport_link(&self) -> Option<Point> {
        match self.activity {
            PlayerActivity::AirportLink(ride) => Some(ride.line),
            _ => None,
        }
    }

    pub fn airport_link_boarded_stop(&self) -> Option<usize> {
        match self.activity {
            PlayerActivity::AirportLink(ride) => Some(ride.boarded_at),
            _ => None,
        }
    }

    /// A boarding contact at the player's exact ground cell.
    pub fn nearby_airport_link(&self) -> Option<(Point, usize)> {
        if !self.airport_link_ground_pedestrian() {
            return None;
        }
        region(self.worldgen())?.airport_links().find_map(|line| {
            line.stops
                .iter()
                .position(|stop| stop.boarding == self.player)
                .map(|stop| (line.id, stop))
        })
    }

    pub fn airport_link_pose(&self, line: Point) -> Option<BusPose> {
        let run = Circuit::new(region(self.worldgen())?.airport_link(line)?);
        let served = self.airport_link.served_ticks(line, self.inhabitant_tick());
        let phase = run.phase(served);
        let yielding = self.airport_link_yields_to_any_pedestrian(run, phase)
            || self.airport_link_holds_for_coach(run, served, self.inhabitant_tick());
        let fraction = self.tick_fraction();
        let geometry = run.geometry(phase, if yielding { 0.0 } else { fraction });
        let door = run.door_cycle(phase);
        let door_fraction = door.map_or(0.0, |(_, elapsed)| {
            let elapsed = elapsed as f32 + fraction;
            elapsed.min(DWELL_TICKS as f32 - elapsed).clamp(0.0, 1.0)
        });
        let next_stop = usize::from((1..=run.airport_arrival).contains(&phase));
        Some(BusPose {
            position: geometry.position,
            forward: geometry.forward,
            anchor: run.anchor(phase),
            berth: run.berth(phase),
            door_stop: door.map(|(stop, _)| stop),
            door_fraction,
            next_stop,
            ticks_until_stop: run.arrival_ticks(phase, next_stop),
            passengers: u8::from(self.riding_airport_link() == Some(line))
                + u8::from(self.airport_link_traveler_aboard(run, served))
                + self
                    .npc_custody
                    .airport_links
                    .values()
                    .filter(|r| r.line == line)
                    .count() as u8,
            capacity: CAPACITY,
            yielding,
        })
    }

    pub fn airport_link_arrival_ticks(&self, line: Point, stop: usize) -> Option<u64> {
        let run = Circuit::new(region(self.worldgen())?.airport_link(line)?);
        run.line.stops.get(stop)?;
        let phase = run.phase(self.airport_link.served_ticks(line, self.inhabitant_tick()));
        Some(run.arrival_ticks(phase, stop))
    }

    pub fn board_airport_link(&mut self, line: Point) -> BusAction {
        if matches!(
            self.activity,
            PlayerActivity::Flying
                | PlayerActivity::Bus(_)
                | PlayerActivity::Train(_)
                | PlayerActivity::SurfaceRail(_)
                | PlayerActivity::Ferry(_)
                | PlayerActivity::AirportLink(_)
                | PlayerActivity::AirportCoach(_)
                | PlayerActivity::Escalator(_)
                | PlayerActivity::HospitalLift(_)
                | PlayerActivity::SubwayLift(_)
        ) {
            return BusAction::AlreadyRiding;
        }
        if !self.airport_link_ground_pedestrian() || !self.activity.is_free() {
            return BusAction::NotAtStop;
        }
        let Some(stop) = region(self.worldgen())
            .and_then(|region| region.airport_link(line))
            .and_then(|line| {
                line.stops
                    .iter()
                    .position(|stop| stop.boarding == self.player)
            })
        else {
            return BusAction::NotAtStop;
        };
        let Some(pose) = self
            .airport_link_pose(line)
            .filter(|pose| pose.berth == Some(stop))
        else {
            return BusAction::DoorsClosed;
        };
        if pose.passengers >= pose.capacity {
            return BusAction::Full;
        }
        self.activity = PlayerActivity::AirportLink(AirportLinkRide {
            line,
            boarded_at: stop,
            boarded_tick: self.airport_link.served_ticks(line, self.inhabitant_tick()),
        });
        self.player = pose.anchor;
        self.interior = None;
        self.update_hall_sight(true);
        BusAction::Boarded
    }

    /// A berth where the rider may exit once the ground contact is clear.
    pub fn airport_link_exit_stop(&self) -> Option<usize> {
        let PlayerActivity::AirportLink(ride) = self.activity else {
            return None;
        };
        let run = Circuit::new(region(self.worldgen())?.airport_link(ride.line)?);
        let served = self
            .airport_link
            .served_ticks(ride.line, self.inhabitant_tick());
        let stop = run.berth(run.phase(served))?;
        // The original stop can only reopen after more than one entire dwell.
        (stop != ride.boarded_at || served - ride.boarded_tick >= DWELL_TICKS).then_some(stop)
    }

    fn airport_link_exit(&self) -> Result<Point, BusAction> {
        let PlayerActivity::AirportLink(ride) = self.activity else {
            return Err(BusAction::NotRiding);
        };
        let stop = self
            .airport_link_exit_stop()
            .ok_or(BusAction::DoorsClosed)?;
        let line = region(self.worldgen())
            .and_then(|region| region.airport_link(ride.line))
            .ok_or(BusAction::NotAtStop)?;
        let boarding = line.stops[stop].boarding;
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

    pub fn board_airport_link_for(
        &mut self,
        agent: crate::agents::AgentId,
        line: Point,
    ) -> BusAction {
        if self.is_active_protagonist(agent) {
            return self.board_airport_link(line);
        }
        if self.npc_custody.airport_links.contains_key(&agent) {
            return BusAction::AlreadyRiding;
        }
        let Some(k) = self.agents.get_kinematic(agent) else {
            return BusAction::NotAtStop;
        };
        if k.level != 0 {
            return BusAction::NotAtStop;
        }
        let pt = Point::new(k.pos_x, k.pos_y);
        let Some(stop) = region(self.worldgen())
            .and_then(|region| region.airport_link(line))
            .and_then(|l| l.stops.iter().position(|stop| stop.boarding == pt))
        else {
            return BusAction::NotAtStop;
        };
        let Some(pose) = self
            .airport_link_pose(line)
            .filter(|pose| pose.berth == Some(stop))
        else {
            return BusAction::DoorsClosed;
        };
        if pose.passengers >= pose.capacity {
            return BusAction::Full;
        }
        self.npc_custody.airport_links.insert(
            agent,
            AirportLinkRide {
                line,
                boarded_at: stop,
                boarded_tick: self.airport_link.served_ticks(line, self.inhabitant_tick()),
            },
        );
        if let Some(km) = self.agents.get_kinematic_mut(agent) {
            km.pos_x = pose.anchor.x;
            km.pos_y = pose.anchor.y;
            km.flags |= crate::agents::FLAG_SEATED | crate::agents::FLAG_IN_TRANSIT;
        }
        BusAction::Boarded
    }

    pub fn alight_airport_link_for(&mut self, agent: crate::agents::AgentId) -> BusAction {
        if self.is_active_protagonist(agent) {
            return self.alight_airport_link();
        }
        let Some(&ride) = self.npc_custody.airport_links.get(&agent) else {
            return BusAction::NotRiding;
        };
        let Some(run) = region(self.worldgen()).and_then(|region| region.airport_link(ride.line))
        else {
            return BusAction::NotAtStop;
        };
        let served = self
            .airport_link
            .served_ticks(ride.line, self.inhabitant_tick());
        let c = Circuit::new(run);
        let Some(stop) = c
            .berth(c.phase(served))
            .filter(|&stop| stop != ride.boarded_at || served - ride.boarded_tick >= DWELL_TICKS)
        else {
            return BusAction::DoorsClosed;
        };
        let boarding = run.stops[stop].boarding;
        self.npc_custody.airport_links.remove(&agent);
        if let Some(km) = self.agents.get_kinematic_mut(agent) {
            km.pos_x = boarding.x;
            km.pos_y = boarding.y;
            km.flags &= !(crate::agents::FLAG_SEATED | crate::agents::FLAG_IN_TRANSIT);
        }
        BusAction::Alighted
    }

    pub fn can_alight_airport_link(&self) -> bool {
        self.airport_link_exit().is_ok()
    }

    pub fn alight_airport_link(&mut self) -> BusAction {
        let boarding = match self.airport_link_exit() {
            Ok(point) => point,
            Err(action) => return action,
        };
        self.activity = PlayerActivity::Free;
        self.move_player_to(boarding);
        BusAction::Alighted
    }

    fn airport_link_ground_pedestrian(&self) -> bool {
        self.player_level == 0 && self.active_interior().is_none() && self.activity.can_step()
    }

    fn airport_link_yields_to_any_pedestrian(&self, run: Circuit<'_>, phase: u64) -> bool {
        if self.airport_link_ground_pedestrian() && run.yields_to(phase, self.player) {
            return true;
        }
        let anchor = run.anchor(phase);
        self.agents.kinematics().iter().enumerate().any(|(idx, k)| {
            if idx == self.active_protagonist_id.0 as usize
                || (k.flags & crate::agents::FLAG_ALIVE) == 0
                || k.level != 0
                || (k.flags & (crate::agents::FLAG_SEATED | crate::agents::FLAG_SLEEPING)) != 0
            {
                return false;
            }
            let pt = Point::new(k.pos_x, k.pos_y);
            within(anchor, pt, CRUISE_METRES_PER_TICK as u32 * 2 + 8) && run.yields_to(phase, pt)
        })
    }

    pub(super) fn airport_link_blocks_ground(&self, point: Point) -> bool {
        region(self.worldgen()).is_some_and(|region| {
            region.airport_links().any(|line| {
                let run = Circuit::new(line);
                let phase = run.phase(
                    self.airport_link
                        .served_ticks(line.id, self.inhabitant_tick()),
                );
                // One tick of travel plus the largest body radius.
                if !within(
                    run.anchor(phase),
                    point,
                    CRUISE_METRES_PER_TICK as u32 * 2 + 6,
                ) {
                    return false;
                }
                let served = self
                    .airport_link
                    .served_ticks(line.id, self.inhabitant_tick());
                let holding = self.airport_link_yields_to_any_pedestrian(run, phase)
                    || self.airport_link_holds_for_coach(run, served, self.inhabitant_tick());
                run.covers(
                    phase,
                    if holding { 0.0 } else { self.tick_fraction() },
                    point,
                )
            })
        })
    }

    fn in_shared_gateway(run: Circuit<'_>, shared: [usize; 2], served: u64) -> bool {
        let count = run.line.lane.len();
        let gateway = run.line.stops[0].lane_index;
        let relative = |index| (count + index - gateway) % count;
        let index = relative(run.index(run.offset(run.phase(served))));
        let [outward, inward] = shared.map(relative);
        // Reserve room for the body and the next approach step past each junction.
        let margin = 14;
        index <= outward + margin || index >= inward.saturating_sub(margin)
    }

    pub(super) fn airport_link_gateway_reserved(&self, line: Point, clock: u64) -> bool {
        let Some(region) = region(self.worldgen()) else {
            return false;
        };
        let Some(coach) = region.airport_coach_circuit(line) else {
            return false;
        };
        let Some(local) = region.airport_link(line) else {
            return false;
        };
        let run = Circuit::new(local);
        Self::in_shared_gateway(
            run,
            coach.airport_link_gateway_shared,
            self.airport_link.served_ticks(line, clock),
        )
    }

    fn airport_link_holds_for_coach(&self, run: Circuit<'_>, served: u64, clock: u64) -> bool {
        let Some(coach) =
            region(self.worldgen()).and_then(|region| region.airport_coach_circuit(run.line.id))
        else {
            return false;
        };
        let shared = coach.airport_link_gateway_shared;
        !Self::in_shared_gateway(run, shared, served)
            && Self::in_shared_gateway(run, shared, served.saturating_add(1))
            && self.airport_coach_gateway_reserved(run.line.id, clock)
    }

    pub(super) fn advance_airport_ground_services(&mut self, previous: u64) {
        let now = self.inhabitant_tick();
        if previous >= now {
            return;
        }
        let source = self.generator.clone();
        let Some(region) =
            region(&source).filter(|region| region.airport_coach_circuits().next().is_some())
        else {
            self.advance_bus_service(previous);
            self.advance_airport_link_service(previous);
            return;
        };

        // Pre-check player pedestrian status once; if riding, player moves with the vehicle.
        let riding_bus = self.riding_bus();
        let riding_link = self.riding_airport_link();
        let riding_coach = self.riding_airport_coach();
        let any_riding = riding_bus.is_some() || riding_link.is_some() || riding_coach.is_some();
        let player = self.player;

        let bus_pedestrian = !any_riding
            && self.player_level == 0
            && matches!(
                self.base_tile(player).terrain,
                Terrain::Road | Terrain::Bridge
            );
        let link_pedestrian = self.airport_link_ground_pedestrian();
        let coach_pedestrian = !any_riding
            && self.player_level == 0
            && self.active_interior().is_none()
            && self.activity.can_step();

        // Collect ALL alive ground-level non-seated pedestrians (protagonist + NPCs) once!
        let mut road_peds: smallvec::SmallVec<[Point; 16]> = smallvec::SmallVec::new();
        let mut outdoor_peds: smallvec::SmallVec<[Point; 16]> = smallvec::SmallVec::new();
        if bus_pedestrian {
            road_peds.push(player);
        }
        if link_pedestrian || coach_pedestrian {
            outdoor_peds.push(player);
        }
        for (idx, k) in self.agents.kinematics().iter().enumerate() {
            if idx == self.active_protagonist_id.0 as usize
                || (k.flags & crate::agents::FLAG_ALIVE) == 0
                || k.level != 0
                || (k.flags & (crate::agents::FLAG_SEATED | crate::agents::FLAG_SLEEPING)) != 0
            {
                continue;
            }
            let pt = Point::new(k.pos_x, k.pos_y);
            let terrain = self.base_tile(pt).terrain;
            if matches!(terrain, Terrain::Road | Terrain::Bridge) {
                if !road_peds.contains(&pt) {
                    road_peds.push(pt);
                }
                if !outdoor_peds.contains(&pt) {
                    outdoor_peds.push(pt);
                }
            } else if terrain != Terrain::Floor && !outdoor_peds.contains(&pt) {
                outdoor_peds.push(pt);
            }
        }

        // Precompute cached circuits and nearby ground pedestrians (protagonist + NPCs) per lane.
        struct CachedBus<'a> {
            id: Point,
            line: &'a worldgen::regional::BusLoop,
            near_peds: smallvec::SmallVec<[Point; 8]>,
            delay: u64,
        }
        struct CachedLink<'a> {
            run: Circuit<'a>,
            near_peds: smallvec::SmallVec<[Point; 8]>,
            delay: u64,
        }
        struct CachedCoach<'a> {
            airport: Point,
            bus: Point,
            refuge: [bool; 2],
            line: &'a worldgen::regional::AirportCoachCircuit,
            schedule: crate::airport_coach_service::CoachSchedule,
            near_peds: smallvec::SmallVec<[Point; 8]>,
            delay: u64,
        }

        let mut buses: Vec<CachedBus<'_>> = region
            .bus_loops()
            .map(|line| {
                let near_peds: smallvec::SmallVec<[Point; 8]> = road_peds
                    .iter()
                    .copied()
                    .filter(|&ped| {
                        line.lane
                            .iter()
                            .any(|p| p.x.abs_diff(ped.x) <= 6 && p.y.abs_diff(ped.y) <= 6)
                    })
                    .collect();
                let delay = self.transit.delay_of(line.id);
                CachedBus {
                    id: line.id,
                    line,
                    near_peds,
                    delay,
                }
            })
            .collect();

        let mut links: Vec<CachedLink<'_>> = region
            .airport_links()
            .map(|line| {
                let run = Circuit::new(line);
                let near_peds: smallvec::SmallVec<[Point; 8]> = outdoor_peds
                    .iter()
                    .copied()
                    .filter(|&ped| line.lane.iter().any(|&p| within(p, ped, 6)))
                    .collect();
                let delay = self.airport_link.delays.get(&line.id).copied().unwrap_or(0);
                CachedLink {
                    run,
                    near_peds,
                    delay,
                }
            })
            .collect();

        let mut coaches: Vec<CachedCoach<'_>> = region
            .airport_coach_circuits()
            .filter_map(|line| {
                let schedule = crate::airport_coach_service::coach_schedule_for_line(line)?;
                let near_peds: smallvec::SmallVec<[Point; 8]> = outdoor_peds
                    .iter()
                    .copied()
                    .filter(|&ped| {
                        (0..=line.length_mm()).step_by(8_000).any(|dist| {
                            let [x, y] = line.pose(dist as f64).position;
                            (x - ped.x as f32).abs() <= 16.0 && (y - ped.y as f32).abs() <= 16.0
                        })
                    })
                    .collect();
                let delay = self.airport_coach_service.delay_of(line.airport);
                Some(CachedCoach {
                    airport: line.airport,
                    bus: line.bus,
                    refuge: line.town_refuge_stops,
                    line,
                    schedule,
                    near_peds,
                    delay,
                })
            })
            .collect();

        let any_near_player = buses.iter().any(|b| !b.near_peds.is_empty())
            || links.iter().any(|l| !l.near_peds.is_empty())
            || coaches.iter().any(|c| !c.near_peds.is_empty());

        // Step event-by-event with zero-alloc cycle detection when player is away.
        type CycleSnapshot = (
            u64,
            smallvec::SmallVec<[u64; 16]>,
            smallvec::SmallVec<[u64; 16]>,
        );
        let mut seen: rustc_hash::FxHashMap<u64, CycleSnapshot> = Default::default();
        let mut tick = previous;
        while tick < now {
            if !any_near_player && now - tick > 16 {
                let mut h = 0xcbf2_9ce4_8422_2325u64;
                let mut phases = smallvec::SmallVec::<[u64; 16]>::new();
                for b in &buses {
                    let served = tick.saturating_sub(b.delay);
                    let cyc = crate::transit::bus_cycle_len(b.line);
                    let p = served % cyc;
                    phases.push(p);
                    h = h.wrapping_mul(0x100_0000_01b3) ^ p;
                }
                for l in &links {
                    let served = tick.saturating_sub(l.delay);
                    let p = served % l.run.cycle;
                    phases.push(p);
                    h = h.wrapping_mul(0x100_0000_01b3) ^ p;
                }
                for c in &coaches {
                    let served = tick.saturating_sub(c.delay);
                    let p = c.schedule.phase(served);
                    phases.push(p);
                    h = h.wrapping_mul(0x100_0000_01b3) ^ p;
                }
                let mut snapshot_delays = smallvec::SmallVec::<[u64; 16]>::new();
                snapshot_delays.extend(buses.iter().map(|b| b.delay));
                snapshot_delays.extend(links.iter().map(|l| l.delay));
                snapshot_delays.extend(coaches.iter().map(|c| c.delay));
                if let Some((prev_tick, prev_phases, prev_delays)) = seen.get(&h)
                    && *prev_phases == phases
                {
                    let period = tick - *prev_tick;
                    let remaining = now - tick;
                    let repeats = remaining / period;
                    if period > 0 && repeats > 0 {
                        let mut k = 0usize;
                        for b in &mut buses {
                            b.delay += (b.delay - prev_delays[k]) * repeats;
                            k += 1;
                        }
                        for l in &mut links {
                            l.delay += (l.delay - prev_delays[k]) * repeats;
                            k += 1;
                        }
                        for c in &mut coaches {
                            c.delay += (c.delay - prev_delays[k]) * repeats;
                            k += 1;
                        }
                        tick += repeats * period;
                        seen.clear();
                        continue;
                    }
                } else if seen.len() < 4096 {
                    seen.entry(h).or_insert((tick, phases, snapshot_delays));
                }
            }

            let following = tick + 1;
            // 1. Advance bus delays for this tick.
            for b in &mut buses {
                let served = tick.saturating_sub(b.delay);
                let (phase, berth) = crate::transit::bus_phase_and_berth(b.line, served);
                let waiting_at_refuge = berth.is_some_and(|stop| {
                    coaches.iter().any(|c| {
                        c.bus == b.id
                            && c.refuge[stop]
                            && c.schedule.requests_town_clearance(
                                c.schedule.phase(tick.saturating_sub(c.delay)),
                            )
                    })
                });
                let ped_yield = b
                    .near_peds
                    .iter()
                    .any(|&ped| crate::transit::bus_yields_to(b.line, phase, ped));
                if waiting_at_refuge || ped_yield {
                    b.delay += 1;
                }
            }

            // 2. Advance airport link delays for this tick.
            for l in &mut links {
                let served = tick.saturating_sub(l.delay);
                let l_phase = l.run.phase(served);
                let ped_hold = l.near_peds.iter().any(|&ped| l.run.yields_to(l_phase, ped));
                let coach_hold = coaches
                    .iter()
                    .find(|c| c.airport == l.run.line.id)
                    .is_some_and(|c| {
                        let shared = c.line.airport_link_gateway_shared;
                        let coach_reserved = c
                            .schedule
                            .gateway_reserved(c.schedule.phase(tick.saturating_sub(c.delay)));
                        !Self::in_shared_gateway(l.run, shared, served)
                            && Self::in_shared_gateway(l.run, shared, served.saturating_add(1))
                            && coach_reserved
                    });
                if ped_hold || coach_hold {
                    l.delay += 1;
                }
            }

            // 3. Advance airport coach delays for this tick.
            for c in &mut coaches {
                let served = tick.saturating_sub(c.delay);
                let phase = c.schedule.phase(served);
                let ped_yield = c.near_peds.iter().any(|&ped| {
                    crate::airport_coach_service::coach_yields_to_point(
                        c.line, c.schedule, phase, ped,
                    )
                });
                let town_hold = c.schedule.requests_town_clearance(phase)
                    && c.schedule.offset(phase) != c.schedule.offset(phase + 1)
                    && !buses.iter().find(|b| b.id == c.bus).is_some_and(|b| {
                        crate::transit::bus_at_refuge_for_ticks(
                            b.line, b.delay, c.refuge, tick, following,
                        )
                    });
                let gateway_hold = !c.schedule.gateway_reserved(phase)
                    && c.schedule.gateway_reserved(phase + 1)
                    && links
                        .iter()
                        .find(|l| l.run.line.id == c.airport)
                        .is_some_and(|l| {
                            let shared = c.line.airport_link_gateway_shared;
                            Self::in_shared_gateway(l.run, shared, tick.saturating_sub(l.delay))
                                || Self::in_shared_gateway(
                                    l.run,
                                    shared,
                                    following.saturating_sub(l.delay),
                                )
                        });
                if ped_yield || town_hold || gateway_hold {
                    c.delay += 1;
                }
            }

            tick = following;
        }

        // Write accumulated delays back cleanly and sync both protagonist & NPC riders.
        for b in &buses {
            self.transit.set_delay(b.id, b.delay);
            let anchor = crate::transit::bus_anchor_at(b.line, b.delay, now);
            if riding_bus == Some(b.id) {
                self.player = anchor;
            }
            for (&aid, &ride) in &self.npc_custody.buses {
                if ride.line == b.id
                    && let Some(km) = self.agents.get_kinematic_mut(aid)
                {
                    km.pos_x = anchor.x;
                    km.pos_y = anchor.y;
                    km.level = 0;
                }
            }
        }
        for l in &links {
            if l.delay > 0 {
                self.airport_link.delays.insert(l.run.line.id, l.delay);
            }
            let served = now.saturating_sub(l.delay);
            let anchor = l.run.anchor(l.run.phase(served));
            if riding_link == Some(l.run.line.id) {
                self.player = anchor;
            }
            for (&aid, &ride) in &self.npc_custody.airport_links {
                if ride.line == l.run.line.id
                    && let Some(km) = self.agents.get_kinematic_mut(aid)
                {
                    km.pos_x = anchor.x;
                    km.pos_y = anchor.y;
                    km.level = 0;
                }
            }
        }
        for c in &coaches {
            self.airport_coach_service.set_delay(c.airport, c.delay);
            let served = now.saturating_sub(c.delay);
            let phase = c.schedule.phase(served);
            let [x, y] = c
                .line
                .pose(c.schedule.distance(c.schedule.offset(phase) as f64))
                .position;
            let anchor = Point::new(x.round() as i32, y.round() as i32);
            if riding_coach == Some(c.airport) {
                self.player = anchor;
            }
            for (&aid, &ride) in &self.npc_custody.airport_coaches {
                if ride.line == c.airport
                    && let Some(km) = self.agents.get_kinematic_mut(aid)
                {
                    km.pos_x = anchor.x;
                    km.pos_y = anchor.y;
                    km.level = 0;
                }
            }
        }
    }

    pub(super) fn advance_airport_link_service(&mut self, previous: u64) {
        let now = self.inhabitant_tick();
        if previous >= now {
            return;
        }
        if !self.npc_custody.airport_links.is_empty() {
            let npc_rides: Vec<_> = self
                .npc_custody
                .airport_links
                .iter()
                .map(|(&aid, &ride)| (aid, ride.line))
                .collect();
            for (aid, line) in npc_rides {
                if let Some(pose) = self.airport_link_pose(line)
                    && let Some(km) = self.agents.get_kinematic_mut(aid)
                {
                    km.pos_x = pose.anchor.x;
                    km.pos_y = pose.anchor.y;
                    km.level = 0;
                }
            }
        }
        if let Some(id) = self.riding_airport_link() {
            if let Some(pose) = self.airport_link_pose(id) {
                self.player = pose.anchor;
                self.sync_player_to_agent();
            }
            return;
        }
        let source = self.generator.clone();
        let Some(region) = region(&source) else {
            return;
        };
        let mut peds: smallvec::SmallVec<[Point; 16]> = smallvec::SmallVec::new();
        if self.airport_link_ground_pedestrian() {
            peds.push(self.player);
        }
        for (idx, k) in self.agents.kinematics().iter().enumerate() {
            if idx == self.active_protagonist_id.0 as usize
                || (k.flags & crate::agents::FLAG_ALIVE) == 0
                || k.level != 0
                || (k.flags & (crate::agents::FLAG_SEATED | crate::agents::FLAG_SLEEPING)) != 0
            {
                continue;
            }
            let pt = Point::new(k.pos_x, k.pos_y);
            if self.base_tile(pt).terrain != Terrain::Floor && !peds.contains(&pt) {
                peds.push(pt);
            }
        }
        if peds.is_empty() {
            return;
        }
        for line in region.airport_links() {
            let near_peds: smallvec::SmallVec<[Point; 8]> = peds
                .iter()
                .copied()
                .filter(|&ped| line.lane.iter().any(|&sample| within(sample, ped, 6)))
                .collect();
            if near_peds.is_empty() {
                continue;
            }
            let run = Circuit::new(line);
            let served = self.airport_link.served_ticks(line.id, previous);
            let inspected = (now - previous).min(run.cycle);
            if let Some(elapsed) = (0..inspected).find(|&elapsed| {
                let phase = run.phase(served + elapsed);
                near_peds.iter().any(|&ped| run.yields_to(phase, ped))
            }) {
                // A fixed obstruction keeps the same phase until that obstruction moves.
                *self.airport_link.delays.entry(line.id).or_default() += now - previous - elapsed;
            }
        }
    }

    pub(super) fn restore_airport_link_service(
        &mut self,
        snapshot: AirportLinkSnapshot,
        position: StoreyPosition,
        clock: u64,
    ) -> Result<(), Point> {
        let mut restored = AirportLinkService {
            delays: BTreeMap::new(),
        };
        let region = region(self.worldgen());
        for (line, ticks) in snapshot.delays {
            if ticks == 0
                || ticks > clock
                || region
                    .and_then(|region| region.airport_link(line))
                    .is_none()
                || restored.delays.insert(line, ticks).is_some()
            {
                return Err(line);
            }
        }
        if let Some(ride) = snapshot.rider {
            let line = region
                .and_then(|region| region.airport_link(ride.line))
                .ok_or(ride.line)?;
            let run = Circuit::new(line);
            let served = restored.served_ticks(ride.line, clock);
            if !self.activity.is_free()
                || position.level != 0
                || ride.boarded_tick > served
                || run.berth(run.phase(ride.boarded_tick)) != Some(ride.boarded_at)
                || position.point != run.anchor(run.phase(served))
            {
                return Err(ride.line);
            }
            self.player = position.point;
            self.player_level = 0;
            self.interior = None;
            self.activity = PlayerActivity::AirportLink(ride);
        }
        self.airport_link = restored;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
