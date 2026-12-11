//! Scheduled surface passenger rail ride and passenger custody across regional stations
//! and deterministic local showcase spurs.

#![warn(clippy::unwrap_used)]

use crate::agents::{AgentId, FLAG_IN_TRANSIT, FLAG_SEATED};
use crate::{PlayerActivity, Sandbox, WorldSource};
use serde::{Deserialize, Serialize};
use worldgen::Point;
use worldgen::regional::RailLineKind;
use worldgen::storeys::StoreyPosition;

const DWELL_TICKS: u64 = 10;
const METRES_PER_TICK: u64 = 8;
const CAPACITY: u8 = 40;
const FALLBACK_SPAN_M: i32 = 48;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SurfaceRailAction {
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
pub struct SurfaceRailPose {
    pub position: [f32; 2],
    pub forward: [f32; 2],
    pub anchor: Point,
    pub berth: Option<usize>,
    pub next_stop: usize,
    pub ticks_until_stop: u64,
    pub passengers: u8,
    pub capacity: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SurfaceRailRide {
    pub line: Point,
    pub boarded_at: usize,
    pub boarded_tick: u64,
}

fn surface_rail_endpoints(world: &WorldSource, line: Point) -> [Point; 2] {
    if let WorldSource::Region(region) = world {
        let segs = region.surface_rail_showcase_segments();
        if let Some(seg) = segs
            .iter()
            .find(|s| s.kind == RailLineKind::Mainline && (s.from == line || s.to == line))
        {
            return [seg.from, seg.to];
        }
        if let Some(seg) = segs.first() {
            return [seg.from, seg.to];
        }
    }
    [line, Point::new(line.x + FALLBACK_SPAN_M, line.y)]
}

#[derive(Clone, Copy)]
struct SurfaceTrip {
    stops: [Point; 2],
    travel_ticks: u64,
}

impl SurfaceTrip {
    fn new(stops: [Point; 2]) -> Self {
        let dx = stops[0].x.abs_diff(stops[1].x);
        let dy = stops[0].y.abs_diff(stops[1].y);
        let dist = u64::from((dx * dx + dy * dy).isqrt()).max(1);
        Self {
            stops,
            travel_ticks: dist.div_ceil(METRES_PER_TICK).max(1),
        }
    }

    fn half_cycle(self) -> u64 {
        self.travel_ticks + DWELL_TICKS
    }

    fn phase(self, clock: u64) -> u64 {
        let cycle = 2 * self.half_cycle();
        (clock % cycle + 1) % cycle
    }

    fn stop_and_elapsed(self, clock: u64) -> (usize, u64) {
        let phase = self.phase(clock);
        let half = self.half_cycle();
        (usize::from(phase >= half), phase % half)
    }

    fn berth(self, clock: u64) -> Option<usize> {
        let (stop, elapsed) = self.stop_and_elapsed(clock);
        (1..DWELL_TICKS - 1).contains(&elapsed).then_some(stop)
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

    fn position(self, clock: u64, fraction: f32) -> [f32; 2] {
        let (stop, elapsed) = self.stop_and_elapsed(clock);
        let a = self.stops[stop];
        let b = self.stops[1 - stop];
        if elapsed < DWELL_TICKS {
            [a.x as f32, a.y as f32]
        } else {
            let t = ((elapsed - DWELL_TICKS) as f32 + fraction) / self.travel_ticks as f32;
            let s = t.clamp(0.0, 1.0);
            let smooth = s * s * (3.0 - 2.0 * s);
            [
                a.x as f32 + (b.x - a.x) as f32 * smooth,
                a.y as f32 + (b.y - a.y) as f32 * smooth,
            ]
        }
    }

    fn anchor(self, clock: u64) -> Point {
        let [x, y] = self.position(clock, 0.0);
        Point::new(x.round() as i32, y.round() as i32)
    }

    fn forward(self) -> [f32; 2] {
        let dx = (self.stops[1].x - self.stops[0].x) as f32;
        let dy = (self.stops[1].y - self.stops[0].y) as f32;
        let len = (dx * dx + dy * dy).sqrt().max(1.0);
        [dx / len, dy / len]
    }
}

impl Sandbox {
    pub fn active_surface_rail(&self) -> Option<&SurfaceRailRide> {
        match &self.activity {
            PlayerActivity::SurfaceRail(ride) => Some(ride),
            _ => None,
        }
    }

    pub fn riding_surface_rail(&self) -> Option<Point> {
        self.active_surface_rail().map(|r| r.line)
    }

    pub fn surface_rail_stations(&self) -> Vec<Point> {
        match self.worldgen() {
            WorldSource::Region(region) => {
                region.surface_rail_stops().iter().map(|s| s.id).collect()
            }
            WorldSource::Expedition(_) => Vec::new(),
        }
    }

    pub fn nearby_surface_rail(&self) -> Option<(Point, usize)> {
        if self.player_level != 0 || !self.activity.is_free() {
            return None;
        }
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        for station in region.surface_rail_stops() {
            if self.player.x >= station.platform_min.x
                && self.player.x < station.platform_max.x
                && self.player.y >= station.platform_min.y
                && self.player.y < station.platform_max.y
            {
                let endpoints = surface_rail_endpoints(self.worldgen(), station.id);
                let stop = usize::from(endpoints[1] == station.id);
                return Some((endpoints[0], stop));
            }
        }
        None
    }

    pub fn surface_rail_pose(&self, line: Point) -> Option<SurfaceRailPose> {
        let stops = surface_rail_endpoints(self.worldgen(), line);
        let trip = SurfaceTrip::new(stops);
        let now = self.inhabitant_tick();
        let fraction = self.tick_fraction();
        let (stop, _) = trip.stop_and_elapsed(now);
        let next_stop = 1 - stop;
        let passengers = u8::from(self.riding_surface_rail() == Some(line)).saturating_add(
            self.npc_custody
                .surface_rails
                .values()
                .filter(|r| r.line == line)
                .count() as u8,
        );
        Some(SurfaceRailPose {
            position: trip.position(now, fraction),
            forward: trip.forward(),
            anchor: trip.anchor(now),
            berth: trip.berth(now),
            next_stop,
            ticks_until_stop: trip.arrival_ticks(now, next_stop),
            passengers,
            capacity: CAPACITY,
        })
    }

    pub fn board_surface_rail(&mut self, line: Point) -> SurfaceRailAction {
        self.board_surface_rail_at(line, 0, false)
    }

    /// Deterministically start or board a surface rail ride at `line` (or showcase mode when `force_showcase` is true).
    pub fn board_surface_rail_at(
        &mut self,
        line: Point,
        stop: usize,
        force_showcase: bool,
    ) -> SurfaceRailAction {
        if !self.activity.is_free() {
            return SurfaceRailAction::AlreadyRiding;
        }
        let stop = stop.min(1);
        let Some(pose) = self.surface_rail_pose(line) else {
            return SurfaceRailAction::NotAtStop;
        };
        if !force_showcase && pose.berth != Some(stop) {
            return SurfaceRailAction::DoorsClosed;
        }
        if pose.passengers >= pose.capacity {
            return SurfaceRailAction::Full;
        }
        let boarded_tick = self.inhabitant_tick();
        let anchor = pose.anchor;
        self.activity = PlayerActivity::SurfaceRail(SurfaceRailRide {
            line,
            boarded_at: stop,
            boarded_tick,
        });
        self.interior = None;
        self.player_level = 0;
        self.player = anchor;
        self.update_hall_sight(true);
        self.sync_player_to_agent();
        SurfaceRailAction::Boarded
    }

    pub fn alight_surface_rail(&mut self) -> SurfaceRailAction {
        let PlayerActivity::SurfaceRail(ride) = self.activity else {
            return SurfaceRailAction::NotRiding;
        };
        let stops = surface_rail_endpoints(self.worldgen(), ride.line);
        let trip = SurfaceTrip::new(stops);
        let now = self.inhabitant_tick();
        let stop = trip.berth(now).unwrap_or(ride.boarded_at);
        let landing = stops[stop];
        self.activity = PlayerActivity::Free;
        if !self.restore_position(StoreyPosition {
            point: landing,
            level: 0,
        }) {
            self.player = landing;
            self.player_level = 0;
        }
        self.update_hall_sight(true);
        self.sync_player_to_agent();
        SurfaceRailAction::Alighted
    }

    pub fn board_surface_rail_for(&mut self, agent: AgentId, line: Point) -> SurfaceRailAction {
        if agent == AgentId(0) {
            return self.board_surface_rail(line);
        }
        if self.npc_custody.surface_rails.contains_key(&agent) {
            return SurfaceRailAction::AlreadyRiding;
        }
        let Some(pose) = self.surface_rail_pose(line) else {
            return SurfaceRailAction::NotAtStop;
        };
        let Some(stop) = pose.berth else {
            return SurfaceRailAction::DoorsClosed;
        };
        if pose.passengers >= pose.capacity {
            return SurfaceRailAction::Full;
        }
        self.npc_custody.surface_rails.insert(
            agent,
            SurfaceRailRide {
                line,
                boarded_at: stop,
                boarded_tick: self.inhabitant_tick(),
            },
        );
        if let Some(km) = self.agents.get_kinematic_mut(agent) {
            km.pos_x = pose.anchor.x;
            km.pos_y = pose.anchor.y;
            km.level = 0;
            km.flags |= FLAG_SEATED | FLAG_IN_TRANSIT;
        }
        SurfaceRailAction::Boarded
    }

    pub fn alight_surface_rail_for(&mut self, agent: AgentId) -> SurfaceRailAction {
        if agent == AgentId(0) {
            return self.alight_surface_rail();
        }
        let Some(ride) = self.npc_custody.surface_rails.remove(&agent) else {
            return SurfaceRailAction::NotRiding;
        };
        let stops = surface_rail_endpoints(self.worldgen(), ride.line);
        let trip = SurfaceTrip::new(stops);
        let stop = trip
            .berth(self.inhabitant_tick())
            .unwrap_or(ride.boarded_at);
        let landing = stops[stop];
        if let Some(km) = self.agents.get_kinematic_mut(agent) {
            km.pos_x = landing.x;
            km.pos_y = landing.y;
            km.level = 0;
            km.flags &= !(FLAG_SEATED | FLAG_IN_TRANSIT);
        }
        SurfaceRailAction::Alighted
    }

    pub(super) fn advance_surface_rail_service(&mut self) {
        let now = self.inhabitant_tick();
        let npc_rides: Vec<_> = self
            .npc_custody
            .surface_rails
            .iter()
            .map(|(&aid, &ride)| (aid, ride.line))
            .collect();
        for (aid, line) in npc_rides {
            let stops = surface_rail_endpoints(self.worldgen(), line);
            let pt = SurfaceTrip::new(stops).anchor(now);
            if let Some(km) = self.agents.get_kinematic_mut(aid) {
                km.pos_x = pt.x;
                km.pos_y = pt.y;
            }
        }
        if let Some(ride) = self.active_surface_rail().copied() {
            let stops = surface_rail_endpoints(self.worldgen(), ride.line);
            self.player = SurfaceTrip::new(stops).anchor(now);
            self.sync_player_to_agent();
        }
    }

    pub(super) fn restore_surface_rail_rider(
        &mut self,
        ride: SurfaceRailRide,
        position: StoreyPosition,
        clock: u64,
    ) -> bool {
        if !self.activity.is_free() || ride.boarded_tick > clock || position.level != 0 {
            return false;
        }
        let stops = surface_rail_endpoints(self.worldgen(), ride.line);
        let trip = SurfaceTrip::new(stops);
        let expected = trip.anchor(clock);
        if position.point != expected
            && !(clock == ride.boarded_tick && position.point == stops[ride.boarded_at.min(1)])
        {
            return false;
        }
        self.interior = None;
        self.player = position.point;
        self.player_level = 0;
        self.activity = PlayerActivity::SurfaceRail(ride);
        true
    }
}

pub fn default_surface_rail_anchor(world: &WorldSource, fallback: Point) -> Point {
    if let WorldSource::Region(region) = world
        && let Some(station) = region.surface_rail_stops().first()
    {
        return station.id;
    }
    fallback
}
