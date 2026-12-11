//! Scheduled waterway ferry ride and passenger custody across navigable water berths.

#![warn(clippy::unwrap_used)]

use crate::agents::{AgentId, FLAG_IN_TRANSIT, FLAG_SEATED};
use crate::{PlayerActivity, Sandbox, WorldSource};
use serde::{Deserialize, Serialize};
use worldgen::storeys::StoreyPosition;
use worldgen::{Point, Terrain};

const DWELL_TICKS: u64 = 10;
const METRES_PER_TICK: u64 = 4;
const CAPACITY: u8 = 24;
const DEFAULT_FERRY_SPAN_M: i32 = 48;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FerryAction {
    Boarded,
    Alighted,
    NotAtPier,
    DoorsClosed,
    Full,
    AlreadyRiding,
    NotRiding,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FerryPose {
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
pub struct FerryRide {
    pub route: Point,
    pub boarded_at: usize,
    pub boarded_tick: u64,
}

fn ferry_endpoints(world: &WorldSource, route: Point) -> [Point; 2] {
    if let WorldSource::Region(region) = world
        && let Some(cand) = region
            .ferry_routes()
            .iter()
            .find(|r| r.id == route || r.pier_a == route || r.channel_start == route)
    {
        return [cand.channel_start, cand.channel_end];
    }
    // Scan cardinal axes for an open water span up to DEFAULT_FERRY_SPAN_M, falling back
    // deterministically to a straight eastbound channel from `route`.
    let mut best_end = Point::new(route.x + DEFAULT_FERRY_SPAN_M, route.y);
    let mut best_len = 0i32;
    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        let mut water_len = 0i32;
        for step in 1..=DEFAULT_FERRY_SPAN_M {
            let p = Point::new(route.x + dx * step, route.y + dy * step);
            if !p.in_bounds() {
                break;
            }
            if world.tile(p).terrain == Terrain::Water {
                water_len = step;
            } else if water_len > 0 {
                break;
            }
        }
        if water_len > best_len {
            best_len = water_len;
            best_end = Point::new(
                route.x + dx * water_len.max(12),
                route.y + dy * water_len.max(12),
            );
        }
    }
    [route, best_end]
}

#[derive(Clone, Copy)]
struct FerryTrip {
    stops: [Point; 2],
    travel_ticks: u64,
}

impl FerryTrip {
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
    pub fn active_ferry(&self) -> Option<&FerryRide> {
        match &self.activity {
            PlayerActivity::Ferry(ride) => Some(ride),
            _ => None,
        }
    }

    pub fn riding_ferry(&self) -> Option<Point> {
        self.active_ferry().map(|r| r.route)
    }

    pub fn ferry_pose(&self, route: Point) -> Option<FerryPose> {
        let stops = ferry_endpoints(self.worldgen(), route);
        let trip = FerryTrip::new(stops);
        let now = self.inhabitant_tick();
        let fraction = self.tick_fraction();
        let (stop, _) = trip.stop_and_elapsed(now);
        let next_stop = 1 - stop;
        let passengers = u8::from(self.riding_ferry() == Some(route)).saturating_add(
            self.npc_custody
                .ferries
                .values()
                .filter(|r| r.route == route)
                .count() as u8,
        );
        Some(FerryPose {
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

    pub fn board_ferry(&mut self, route: Point) -> FerryAction {
        self.board_ferry_at(route, 0, false)
    }

    /// Deterministically board a ferry route at `route` (or showcase mode when `force_showcase` is true).
    pub fn board_ferry_at(
        &mut self,
        route: Point,
        stop: usize,
        force_showcase: bool,
    ) -> FerryAction {
        if !self.activity.is_free() {
            return FerryAction::AlreadyRiding;
        }
        let stop = stop.min(1);
        let Some(pose) = self.ferry_pose(route) else {
            return FerryAction::NotAtPier;
        };
        if !force_showcase && pose.berth != Some(stop) {
            return FerryAction::DoorsClosed;
        }
        if pose.passengers >= pose.capacity {
            return FerryAction::Full;
        }
        let boarded_tick = self.inhabitant_tick();
        let anchor = pose.anchor;
        self.activity = PlayerActivity::Ferry(FerryRide {
            route,
            boarded_at: stop,
            boarded_tick,
        });
        self.interior = None;
        self.player_level = 0;
        self.player = anchor;
        self.update_hall_sight(true);
        self.sync_player_to_agent();
        FerryAction::Boarded
    }

    pub fn alight_ferry(&mut self) -> FerryAction {
        let PlayerActivity::Ferry(ride) = self.activity else {
            return FerryAction::NotRiding;
        };
        let stops = ferry_endpoints(self.worldgen(), ride.route);
        let trip = FerryTrip::new(stops);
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
        FerryAction::Alighted
    }

    pub fn board_ferry_for(&mut self, agent: AgentId, route: Point) -> FerryAction {
        if agent == AgentId(0) {
            return self.board_ferry(route);
        }
        if self.npc_custody.ferries.contains_key(&agent) {
            return FerryAction::AlreadyRiding;
        }
        let Some(pose) = self.ferry_pose(route) else {
            return FerryAction::NotAtPier;
        };
        let Some(stop) = pose.berth else {
            return FerryAction::DoorsClosed;
        };
        if pose.passengers >= pose.capacity {
            return FerryAction::Full;
        }
        self.npc_custody.ferries.insert(
            agent,
            FerryRide {
                route,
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
        FerryAction::Boarded
    }

    pub fn alight_ferry_for(&mut self, agent: AgentId) -> FerryAction {
        if agent == AgentId(0) {
            return self.alight_ferry();
        }
        let Some(ride) = self.npc_custody.ferries.remove(&agent) else {
            return FerryAction::NotRiding;
        };
        let stops = ferry_endpoints(self.worldgen(), ride.route);
        let trip = FerryTrip::new(stops);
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
        FerryAction::Alighted
    }

    pub(super) fn advance_ferry_service(&mut self) {
        let now = self.inhabitant_tick();
        let npc_rides: Vec<_> = self
            .npc_custody
            .ferries
            .iter()
            .map(|(&aid, &ride)| (aid, ride.route))
            .collect();
        for (aid, route) in npc_rides {
            let stops = ferry_endpoints(self.worldgen(), route);
            let pt = FerryTrip::new(stops).anchor(now);
            if let Some(km) = self.agents.get_kinematic_mut(aid) {
                km.pos_x = pt.x;
                km.pos_y = pt.y;
            }
        }
        if let Some(ride) = self.active_ferry().copied() {
            let stops = ferry_endpoints(self.worldgen(), ride.route);
            self.player = FerryTrip::new(stops).anchor(now);
            self.sync_player_to_agent();
        }
    }

    pub(super) fn restore_ferry_rider(
        &mut self,
        ride: FerryRide,
        position: StoreyPosition,
        clock: u64,
    ) -> bool {
        if !self.activity.is_free() || ride.boarded_tick > clock || position.level != 0 {
            return false;
        }
        let stops = ferry_endpoints(self.worldgen(), ride.route);
        let trip = FerryTrip::new(stops);
        let expected = trip.anchor(clock);
        if position.point != expected
            && !(clock == ride.boarded_tick && position.point == stops[ride.boarded_at.min(1)])
        {
            return false;
        }
        self.interior = None;
        self.player = position.point;
        self.player_level = 0;
        self.activity = PlayerActivity::Ferry(ride);
        true
    }
}
