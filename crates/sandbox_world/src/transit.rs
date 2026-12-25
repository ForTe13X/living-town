//! Clock-driven local bus service on signed, closed street circuits.

mod commuter;
pub use commuter::{BusCommuter, BusCommuterActivity};
#[cfg(test)]
mod tests;

use crate::{PlayerActivity, Sandbox, WorldSource};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use worldgen::{
    Point, Terrain,
    regional::{BUS_REGION_GENERATOR_VERSION, BusLoop, RegionalWorld},
    storeys::StoreyPosition,
};

const METRES_PER_TICK: u64 = 5;
const DWELL_TICKS: u64 = 10;
const DWELL: u64 = DWELL_TICKS * METRES_PER_TICK;
const CAPACITY: u8 = 12;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BusAction {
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
pub struct BusPose {
    /// Absolute grid coordinates, in metres, at the vehicle centre.
    pub position: [f32; 2],
    pub forward: [f32; 2],
    /// The exact integer address used by the stream and saved rider.
    pub anchor: Point,
    /// Actionable stop while the passenger doors are fully open.
    pub berth: Option<usize>,
    /// Berth throughout the opening, fully open, and closing intervals.
    pub door_stop: Option<usize>,
    pub door_fraction: f32,
    pub next_stop: usize,
    pub ticks_until_stop: u64,
    pub passengers: u8,
    pub capacity: u8,
    pub yielding: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BusRide {
    pub line: Point,
    boarded_at: usize,
}

#[derive(Default)]
pub(super) struct Transit {
    delays: BTreeMap<Point, u64>,
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TransitSnapshot {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rider: Option<BusRide>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    delays: Vec<(Point, u64)>,
}

impl TransitSnapshot {
    pub(super) fn is_empty(&self) -> bool {
        self.rider.is_none() && self.delays.is_empty()
    }

    pub(super) fn rider(&self) -> Option<BusRide> {
        self.rider
    }
}

impl Transit {
    pub(super) fn delay_of(&self, line: Point) -> u64 {
        self.delays.get(&line).copied().unwrap_or(0)
    }

    pub(super) fn set_delay(&mut self, line: Point, delay: u64) {
        if delay > 0 {
            self.delays.insert(line, delay);
        } else {
            self.delays.remove(&line);
        }
    }

    pub(super) fn snapshot(&self, rider: Option<BusRide>) -> TransitSnapshot {
        TransitSnapshot {
            rider,
            delays: self
                .delays
                .iter()
                .map(|(&id, &ticks)| (id, ticks))
                .collect(),
        }
    }

    fn phase(&self, run: Circuit<'_>, clock: u64) -> u64 {
        let served = self.service_clock(run.line.id, clock);
        // At the time origin the bus is already at its first open stop.
        ((served % run.cycle + 1) * METRES_PER_TICK) % run.cycle
    }

    fn service_clock(&self, line: Point, clock: u64) -> u64 {
        clock.saturating_sub(self.delays.get(&line).copied().unwrap_or(0))
    }
}

#[derive(Clone, Copy)]
struct Circuit<'a> {
    line: &'a BusLoop,
    first_leg: u64,
    second_arrival: u64,
    cycle: u64,
}

impl<'a> Circuit<'a> {
    fn new(line: &'a BusLoop) -> Self {
        let len = line.lane.len();
        let first_leg = ((line.stops[1].lane_index + len - line.stops[0].lane_index) % len) as u64;
        let second_leg = len as u64 - first_leg;
        Self {
            line,
            first_leg,
            second_arrival: DWELL + first_leg.next_multiple_of(METRES_PER_TICK),
            cycle: 2 * DWELL
                + first_leg.next_multiple_of(METRES_PER_TICK)
                + second_leg.next_multiple_of(METRES_PER_TICK),
        }
    }

    fn door_cycle(self, phase: u64) -> Option<(usize, u64)> {
        if phase < DWELL {
            Some((0, phase))
        } else if (self.second_arrival..self.second_arrival + DWELL).contains(&phase) {
            Some((1, phase - self.second_arrival))
        } else {
            None
        }
    }

    fn berth(self, phase: u64) -> Option<usize> {
        self.door_cycle(phase)
            .filter(|&(_, phase)| (METRES_PER_TICK..DWELL - METRES_PER_TICK).contains(&phase))
            .map(|(stop, _)| stop)
    }

    fn arrival_ticks(self, phase: u64, stop: usize) -> u64 {
        if self.berth(phase) == Some(stop) {
            return 0;
        }
        let arrival = METRES_PER_TICK + if stop == 0 { 0 } else { self.second_arrival };
        ((arrival + self.cycle - phase) % self.cycle).div_ceil(METRES_PER_TICK)
    }

    fn next_stop(self, phase: u64) -> usize {
        usize::from(phase < self.second_arrival + METRES_PER_TICK)
    }

    fn index(self, phase: u64) -> usize {
        let phase = phase % self.cycle;
        let second_leg = self.line.lane.len() as u64 - self.first_leg;
        let movement = phase.saturating_sub(DWELL).min(self.first_leg)
            + phase
                .saturating_sub(self.second_arrival + DWELL)
                .min(second_leg);
        (movement as usize + self.line.stops[0].lane_index) % self.line.lane.len()
    }

    fn anchor(self, phase: u64) -> Point {
        self.line.lane[self.index(phase)]
    }

    fn frame(self, phase: u64, fraction: f32) -> ([f32; 2], [f32; 2]) {
        let elapsed = fraction * METRES_PER_TICK as f32;
        let phase = phase + elapsed.floor() as u64;
        let index = self.index(phase);
        let fraction = if index == self.index(phase + 1) {
            0.0
        } else {
            elapsed.fract()
        };
        let pose = self.line.sample_pose(index, fraction);
        (pose.center, pose.forward)
    }

    fn covers(self, phase: u64, progress: f32, point: Point) -> bool {
        let (centre, forward) = self.frame(phase, progress);
        let dx = point.x as f32 - centre[0];
        let dy = point.y as f32 - centre[1];
        let along = dx * forward[0] + dy * forward[1];
        let across = dx * forward[1] - dy * forward[0];
        along.abs() <= 4.2 && across.abs() <= 1.4
    }

    fn yields_to(self, phase: u64, pedestrian: Point) -> bool {
        (phase..phase + METRES_PER_TICK).any(|cell| {
            let here = self.index(cell);
            self.index(cell + 1) != here && self.line.road_footprint(here).contains(&pedestrian)
        })
    }

    fn next_footprint_cells(self, phase: u64) -> smallvec::SmallVec<[Point; 16]> {
        let mut cells = smallvec::SmallVec::<[Point; 16]>::new();
        for cell in phase..phase + METRES_PER_TICK {
            let here = self.index(cell);
            if self.index(cell + 1) != here {
                for &pt in self.line.road_footprint(here) {
                    if !cells.contains(&pt) {
                        cells.push(pt);
                    }
                }
            }
        }
        cells
    }
}

pub(crate) fn bus_cycle_len(line: &BusLoop) -> u64 {
    Circuit::new(line).cycle
}

pub(crate) fn bus_phase_and_berth(line: &BusLoop, served: u64) -> (u64, Option<usize>) {
    let run = Circuit::new(line);
    let phase = ((served % run.cycle + 1) * METRES_PER_TICK) % run.cycle;
    (phase, run.berth(phase))
}

pub(crate) fn bus_yields_to(line: &BusLoop, phase: u64, pedestrian: Point) -> bool {
    Circuit::new(line).yields_to(phase, pedestrian)
}

pub(crate) fn bus_at_refuge_for_ticks(
    line: &BusLoop,
    delay: u64,
    refuge: [bool; 2],
    before: u64,
    after: u64,
) -> bool {
    let run = Circuit::new(line);
    let phase_at = |clock: u64| {
        let served = clock.saturating_sub(delay);
        ((served % run.cycle + 1) * METRES_PER_TICK) % run.cycle
    };
    let phase = phase_at(before);
    let current_berth = run.berth(phase);
    let following_berth = run.berth(phase_at(after));
    run.door_cycle(phase).is_some_and(|(stop, _)| {
        refuge[stop] && (current_berth == Some(stop) || following_berth == Some(stop))
    })
}

pub(crate) fn bus_anchor_at(line: &BusLoop, delay: u64, clock: u64) -> Point {
    let run = Circuit::new(line);
    let served = clock.saturating_sub(delay);
    let phase = ((served % run.cycle + 1) * METRES_PER_TICK) % run.cycle;
    run.anchor(phase)
}

fn region(source: &WorldSource) -> Option<&RegionalWorld> {
    match source {
        WorldSource::Expedition(_) => None,
        WorldSource::Region(region) => Some(region),
    }
}

impl Sandbox {
    pub fn riding_bus(&self) -> Option<Point> {
        match self.activity {
            PlayerActivity::Bus(ride) => Some(ride.line),
            _ => None,
        }
    }

    pub fn bus_boarded_stop(&self) -> Option<usize> {
        match self.activity {
            PlayerActivity::Bus(ride) => Some(ride.boarded_at),
            _ => None,
        }
    }

    fn bus_yields_to_any_pedestrian(&self, run: Circuit<'_>, phase: u64) -> bool {
        let player_ped = self.riding_bus().is_none()
            && self.riding_airport_link().is_none()
            && self.riding_airport_coach().is_none()
            && self.player_level == 0
            && run.yields_to(phase, self.player);
        if player_ped {
            return true;
        }
        let next_cells = run.next_footprint_cells(phase);
        if next_cells.is_empty() {
            return false;
        }
        crate::nav::crowd_steer::vehicle_should_yield_to_pedestrians(
            &next_cells,
            self.agents.kinematics(),
        )
    }

    pub fn bus_pose(&self, line: Point) -> Option<BusPose> {
        let run = Circuit::new(region(self.worldgen())?.bus_loop(line)?);
        let phase = self.transit.phase(run, self.inhabitant_tick());
        let yielding = self.bus_yields_to_any_pedestrian(run, phase);
        let (position, forward) =
            run.frame(phase, if yielding { 0.0 } else { self.tick_fraction() });
        let next_stop = run.next_stop(phase);
        let door = run.door_cycle(phase);
        let door_fraction = door.map_or(0.0, |(_, elapsed)| {
            let elapsed = elapsed as f32 / METRES_PER_TICK as f32 + self.tick_fraction();
            elapsed.min(DWELL_TICKS as f32 - elapsed).clamp(0.0, 1.0)
        });
        Some(BusPose {
            position,
            forward,
            anchor: run.anchor(phase),
            berth: run.berth(phase),
            door_stop: door.map(|(stop, _)| stop),
            door_fraction,
            next_stop,
            ticks_until_stop: run.arrival_ticks(phase, next_stop),
            passengers: u8::from(self.riding_bus() == Some(line))
                + u8::from(
                    self.commuter_for(run, yielding).activity == BusCommuterActivity::Aboard,
                )
                + self
                    .npc_custody
                    .buses
                    .values()
                    .filter(|r| r.line == line)
                    .count() as u8,
            capacity: CAPACITY,
            yielding,
        })
    }

    pub fn bus_arrival_ticks(&self, line: Point, stop: usize) -> Option<u64> {
        let run = Circuit::new(region(self.worldgen())?.bus_loop(line)?);
        run.line.stops.get(stop)?;
        Some(run.arrival_ticks(self.transit.phase(run, self.inhabitant_tick()), stop))
    }

    pub fn board_bus(&mut self, line: Point) -> BusAction {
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
        let Some(bus) = region(self.worldgen()).and_then(|region| region.bus_loop(line)) else {
            return BusAction::NotAtStop;
        };
        let Some(stop) = bus.stops.iter().position(|s| s.boarding == self.player) else {
            return BusAction::NotAtStop;
        };
        if self.player_level != 0 || self.active_interior().is_some() || !self.activity.is_free() {
            return BusAction::NotAtStop;
        }
        let Some(pose) = self.bus_pose(line).filter(|pose| pose.berth == Some(stop)) else {
            return BusAction::DoorsClosed;
        };
        if pose.passengers == pose.capacity {
            return BusAction::Full;
        }
        self.activity = PlayerActivity::Bus(BusRide {
            line,
            boarded_at: stop,
        });
        self.move_player_to(pose.anchor);
        BusAction::Boarded
    }

    pub fn alight_bus(&mut self) -> BusAction {
        let PlayerActivity::Bus(ride) = self.activity else {
            return BusAction::NotRiding;
        };
        let boarding = match self.bus_exit(ride) {
            Ok(boarding) => boarding,
            Err(result) => return result,
        };
        self.activity = PlayerActivity::Free;
        self.move_player_to(boarding);
        BusAction::Alighted
    }

    pub fn board_bus_for(&mut self, agent: crate::agents::AgentId, line: Point) -> BusAction {
        if self.is_active_protagonist(agent) {
            return self.board_bus(line);
        }
        if self.npc_custody.buses.contains_key(&agent) {
            return BusAction::AlreadyRiding;
        }
        let Some(k) = self.agents.get_kinematic(agent) else {
            return BusAction::NotAtStop;
        };
        if k.level != 0 {
            return BusAction::NotAtStop;
        }
        let pt = Point::new(k.pos_x, k.pos_y);
        let Some(bus) = region(self.worldgen()).and_then(|region| region.bus_loop(line)) else {
            return BusAction::NotAtStop;
        };
        let Some(stop) = bus.stops.iter().position(|s| s.boarding == pt) else {
            return BusAction::NotAtStop;
        };
        let Some(pose) = self.bus_pose(line).filter(|pose| pose.berth == Some(stop)) else {
            return BusAction::DoorsClosed;
        };
        if pose.passengers >= pose.capacity {
            return BusAction::Full;
        }
        self.npc_custody.buses.insert(
            agent,
            BusRide {
                line,
                boarded_at: stop,
            },
        );
        if let Some(km) = self.agents.get_kinematic_mut(agent) {
            km.pos_x = pose.anchor.x;
            km.pos_y = pose.anchor.y;
            km.flags |= crate::agents::FLAG_SEATED | crate::agents::FLAG_IN_TRANSIT;
        }
        BusAction::Boarded
    }

    pub fn alight_bus_for(&mut self, agent: crate::agents::AgentId) -> BusAction {
        if self.is_active_protagonist(agent) {
            return self.alight_bus();
        }
        let Some(&ride) = self.npc_custody.buses.get(&agent) else {
            return BusAction::NotRiding;
        };
        let Some(stop) = self
            .bus_pose(ride.line)
            .and_then(|pose| pose.berth)
            .filter(|&stop| stop != ride.boarded_at)
        else {
            return BusAction::DoorsClosed;
        };
        let Some(line) = region(self.worldgen()).and_then(|region| region.bus_loop(ride.line))
        else {
            return BusAction::NotAtStop;
        };
        let boarding = line.stops[stop].boarding;
        self.npc_custody.buses.remove(&agent);
        if let Some(km) = self.agents.get_kinematic_mut(agent) {
            km.pos_x = boarding.x;
            km.pos_y = boarding.y;
            km.flags &= !(crate::agents::FLAG_SEATED | crate::agents::FLAG_IN_TRANSIT);
        }
        BusAction::Alighted
    }

    pub fn can_alight_bus(&self) -> bool {
        matches!(self.activity, PlayerActivity::Bus(ride) if self.bus_exit(ride).is_ok())
    }

    fn bus_exit(&self, ride: BusRide) -> Result<Point, BusAction> {
        let stop = self
            .bus_pose(ride.line)
            .and_then(|pose| pose.berth)
            .filter(|&stop| stop != ride.boarded_at)
            .ok_or(BusAction::DoorsClosed)?;
        let line = region(self.worldgen())
            .and_then(|region| region.bus_loop(ride.line))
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

    pub(super) fn bus_blocks_ground(&self, target: Point) -> bool {
        if self.generation_version() < BUS_REGION_GENERATOR_VERSION
            || !matches!(
                self.base_tile(target).terrain,
                Terrain::Road | Terrain::Bridge
            )
        {
            return false;
        }
        region(self.worldgen()).is_some_and(|region| {
            region.bus_loops().any(|line| {
                let run = Circuit::new(line);
                let phase = self.transit.phase(run, self.inhabitant_tick());
                let holding = self.bus_yields_to_any_pedestrian(run, phase);
                run.covers(
                    phase,
                    if holding { 0.0 } else { self.tick_fraction() },
                    target,
                )
            })
        })
    }

    pub(super) fn advance_bus_service(&mut self, previous: u64) {
        let now = self.inhabitant_tick();
        if previous >= now || self.generation_version() < BUS_REGION_GENERATOR_VERSION {
            return;
        }
        // Keep NPC bus passengers synced to their bus anchor even while protagonist is elsewhere.
        if !self.npc_custody.buses.is_empty() {
            let npc_rides: Vec<_> = self
                .npc_custody
                .buses
                .iter()
                .map(|(&aid, &ride)| (aid, ride.line))
                .collect();
            for (aid, line) in npc_rides {
                if let Some(pose) = self.bus_pose(line)
                    && let Some(km) = self.agents.get_kinematic_mut(aid)
                {
                    km.pos_x = pose.anchor.x;
                    km.pos_y = pose.anchor.y;
                    km.level = 0;
                }
            }
        }
        if self.riding_airport_link().is_some() || self.riding_airport_coach().is_some() {
            return;
        }
        if let Some(line) = self.riding_bus() {
            if let Some(pose) = self.bus_pose(line) {
                self.player = pose.anchor;
                self.sync_player_to_agent();
            }
            return;
        }
        let source = self.generator.clone();
        let Some(region) = region(&source) else {
            return;
        };
        let mut ground_peds: smallvec::SmallVec<[Point; 16]> = smallvec::SmallVec::new();
        if self.player_level == 0
            && matches!(
                self.base_tile(self.player).terrain,
                Terrain::Road | Terrain::Bridge
            )
        {
            ground_peds.push(self.player);
        }
        for (idx, k) in self.agents.kinematics().iter().enumerate() {
            if (k.flags & crate::agents::FLAG_ALIVE) == 0
                || k.level != 0
                || (k.flags & (crate::agents::FLAG_SEATED | crate::agents::FLAG_SLEEPING)) != 0
            {
                continue;
            }
            if idx == self.active_protagonist_id.0 as usize {
                continue;
            }
            let pt = Point::new(k.pos_x, k.pos_y);
            if matches!(self.base_tile(pt).terrain, Terrain::Road | Terrain::Bridge)
                && !ground_peds.contains(&pt)
            {
                ground_peds.push(pt);
            }
        }
        if ground_peds.is_empty() {
            return;
        }
        for line in region.bus_loops() {
            let near_peds: smallvec::SmallVec<[Point; 8]> = ground_peds
                .iter()
                .copied()
                .filter(|&ped| {
                    line.lane
                        .iter()
                        .any(|p| p.x.abs_diff(ped.x) <= 6 && p.y.abs_diff(ped.y) <= 6)
                })
                .collect();
            if near_peds.is_empty() {
                continue;
            }
            let run = Circuit::new(line);
            // A complete pass proves this fixed point clears the bus. At the first conflict,
            // all remaining ticks are held at the same phase until the pedestrian moves.
            let limit = (now - previous).min(run.cycle);
            if let Some(elapsed) = (0..limit).find(|&elapsed| {
                let phase = self.transit.phase(run, previous + elapsed);
                near_peds.iter().any(|&ped| run.yields_to(phase, ped))
            }) {
                *self.transit.delays.entry(line.id).or_default() += now - previous - elapsed;
            }
        }
    }

    pub(super) fn bus_at_coach_refuge(
        &self,
        line: Point,
        refuge: [bool; 2],
        before: u64,
        after: u64,
    ) -> bool {
        let Some(line) = region(self.worldgen()).and_then(|region| region.bus_loop(line)) else {
            return false;
        };
        let run = Circuit::new(line);
        // Delaying the bus preserves its current phase at `after`. The phase
        // recomputed at `before` can be one tick earlier, when the door was
        // opening but the bus was already stopped at the same curb.
        let phase = self.transit.phase(run, before);
        let current_berth = run.berth(phase);
        let following_berth = run.berth(self.transit.phase(run, after));
        run.door_cycle(phase).is_some_and(|(stop, _)| {
            refuge[stop] && (current_berth == Some(stop) || following_berth == Some(stop))
        })
    }

    pub(super) fn restore_bus_service(
        &mut self,
        snapshot: TransitSnapshot,
        position: StoreyPosition,
        clock: u64,
    ) -> Result<(), Point> {
        let mut restored = Transit {
            delays: BTreeMap::new(),
        };
        for (line, ticks) in snapshot.delays {
            if ticks == 0
                || ticks > clock
                || region(self.worldgen())
                    .and_then(|region| region.bus_loop(line))
                    .is_none()
                || restored.delays.insert(line, ticks).is_some()
            {
                return Err(line);
            }
        }
        if let Some(ride) = snapshot.rider {
            let line = region(self.worldgen())
                .and_then(|region| region.bus_loop(ride.line))
                .ok_or(ride.line)?;
            let run = Circuit::new(line);
            if !self.activity.is_free()
                || position.level != 0
                || ride.boarded_at >= line.stops.len()
                || position.point != run.anchor(restored.phase(run, clock))
                || self.active_interior().is_some()
            {
                return Err(ride.line);
            }
            self.activity = PlayerActivity::Bus(ride);
        }
        self.transit = restored;
        Ok(())
    }
}
