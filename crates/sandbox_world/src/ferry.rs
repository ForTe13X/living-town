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
        let dx = u64::from(stops[0].x.abs_diff(stops[1].x));
        let dy = u64::from(stops[0].y.abs_diff(stops[1].y));
        let dist = dx
            .saturating_mul(dx)
            .saturating_add(dy.saturating_mul(dy))
            .isqrt()
            .max(1);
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

    pub fn nearby_ferry(&self, reach: u32) -> Option<(Point, usize)> {
        if self.player_level != 0 || !self.activity().is_free() {
            return None;
        }
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        let player = self.player;
        region
            .ferry_routes()
            .iter()
            .flat_map(|r| [(r.id, 0usize, r.pier_a), (r.id, 1usize, r.pier_b)])
            .filter_map(|(route_id, stop, pier)| {
                let d = pier
                    .x
                    .abs_diff(player.x)
                    .saturating_add(pier.y.abs_diff(player.y));
                (d <= reach).then_some((d, route_id, stop))
            })
            .min_by_key(|&(d, route_id, stop)| (d, route_id, stop))
            .map(|(_, route_id, stop)| (route_id, stop))
    }

    pub fn can_alight_ferry(&self) -> bool {
        self.active_ferry()
            .and_then(|ride| self.ferry_pose(ride.route))
            .is_some_and(|pose| pose.berth.is_some())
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
        let stop = self
            .nearby_ferry(4)
            .filter(|&(r, _)| r == route)
            .map_or(0, |(_, s)| s);
        self.board_ferry_at(route, stop, false)
    }

    /// Deterministically board a ferry route at `route` (or showcase mode when `force_showcase` is true).
    pub fn board_ferry_at(
        &mut self,
        route: Point,
        stop: usize,
        force_showcase: bool,
    ) -> FerryAction {
        if !self.activity().is_free() {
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
        self.inspect_vehicle_cutaway = None;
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
        let stop = trip.berth(now).unwrap_or(ride.boarded_at).min(1);
        let pier_target = match self.worldgen() {
            WorldSource::Region(region) => region
                .ferry_routes()
                .iter()
                .find(|r| {
                    r.id == ride.route || r.pier_a == ride.route || r.channel_start == ride.route
                })
                .map_or(stops[stop], |r| if stop == 0 { r.pier_a } else { r.pier_b }),
            WorldSource::Expedition(_) => stops[stop],
        };
        self.activity = PlayerActivity::Free;
        if self.inspect_vehicle_cutaway == Some(crate::VehicleCutawayKind::Ferry) {
            self.inspect_vehicle_cutaway = None;
        }
        let mut landed = self.restore_position(StoreyPosition {
            point: pier_target,
            level: 0,
        });
        if !landed {
            'search: for r in 1..=16i32 {
                for dy in -r..=r {
                    for dx in -r..=r {
                        if dx.abs().max(dy.abs()) != r {
                            continue;
                        }
                        let cand = Point::new(pier_target.x + dx, pier_target.y + dy);
                        if self.restore_position(StoreyPosition {
                            point: cand,
                            level: 0,
                        }) {
                            landed = true;
                            break 'search;
                        }
                    }
                }
            }
        }
        if !landed {
            self.player = pier_target;
            self.player_level = 0;
        }
        self.update_hall_sight(true);
        self.sync_player_to_agent();
        FerryAction::Alighted
    }

    /// Find the nearest ferry `(route_id, stop_index)` within `reach` tiles of an arbitrary ground
    /// point (shared identically by protagonist and NPCs).
    pub(crate) fn nearby_ferry_at(&self, at: Point, reach: u32) -> Option<(Point, usize)> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        region
            .ferry_routes()
            .iter()
            .flat_map(|r| [(r.id, 0usize, r.pier_a), (r.id, 1usize, r.pier_b)])
            .filter_map(|(route_id, stop, pier)| {
                let d = pier.x.abs_diff(at.x).saturating_add(pier.y.abs_diff(at.y));
                (d <= reach).then_some((d, route_id, stop))
            })
            .min_by_key(|&(d, route_id, stop)| (d, route_id, stop))
            .map(|(_, route_id, stop)| (route_id, stop))
    }

    pub fn board_ferry_for(&mut self, agent: AgentId, route: Point) -> FerryAction {
        if self.is_active_protagonist(agent) {
            return self.board_ferry(route);
        }
        if self.npc_custody.ferries.contains_key(&agent) {
            return FerryAction::AlreadyRiding;
        }
        let Some(k) = self.agents.get_kinematic(agent) else {
            return FerryAction::NotAtPier;
        };
        if k.level != 0 {
            return FerryAction::NotAtPier;
        }
        let agent_pt = Point::new(k.pos_x, k.pos_y);
        let stops = ferry_endpoints(self.worldgen(), route);
        // Symmetric pier proximity check (matches protagonist's `nearby_ferry(4)`).
        let stop_opt = self
            .nearby_ferry_at(agent_pt, 4)
            .filter(|&(r, _)| r == route)
            .map(|(_, s)| s)
            .or_else(|| {
                stops.iter().enumerate().find_map(|(idx, &sp)| {
                    (sp.x
                        .abs_diff(agent_pt.x)
                        .saturating_add(sp.y.abs_diff(agent_pt.y))
                        <= 4)
                        .then_some(idx)
                })
            });
        let Some(stop) = stop_opt else {
            return FerryAction::NotAtPier;
        };
        let Some(pose) = self.ferry_pose(route) else {
            return FerryAction::NotAtPier;
        };
        if pose.berth != Some(stop) {
            return FerryAction::DoorsClosed;
        }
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
            km.sub_x = 0;
            km.sub_y = 0;
            km.flags |= FLAG_SEATED | FLAG_IN_TRANSIT;
        }
        FerryAction::Boarded
    }

    pub fn alight_ferry_for(&mut self, agent: AgentId) -> FerryAction {
        if self.is_active_protagonist(agent) {
            return self.alight_ferry();
        }
        let Some(ride) = self.npc_custody.ferries.remove(&agent) else {
            return FerryAction::NotRiding;
        };
        let stops = ferry_endpoints(self.worldgen(), ride.route);
        let trip = FerryTrip::new(stops);
        let stop = trip
            .berth(self.inhabitant_tick())
            .unwrap_or(ride.boarded_at)
            .min(1);
        let pier_target = match self.worldgen() {
            WorldSource::Region(region) => region
                .ferry_routes()
                .iter()
                .find(|r| {
                    r.id == ride.route || r.pier_a == ride.route || r.channel_start == ride.route
                })
                .map_or(stops[stop], |r| if stop == 0 { r.pier_a } else { r.pier_b }),
            WorldSource::Expedition(_) => stops[stop],
        };
        let landing = if self.ground_is_walkable(pier_target) {
            pier_target
        } else {
            (1..=16i32)
                .flat_map(|r| {
                    (-r..=r).flat_map(move |dy| {
                        (-r..=r).filter_map(move |dx| {
                            (dx.abs().max(dy.abs()) == r)
                                .then_some(Point::new(pier_target.x + dx, pier_target.y + dy))
                        })
                    })
                })
                .find(|&p| p.in_bounds() && self.ground_is_walkable(p))
                .unwrap_or(pier_target)
        };
        if let Some(km) = self.agents.get_kinematic_mut(agent) {
            km.pos_x = landing.x;
            km.pos_y = landing.y;
            km.level = 0;
            km.sub_x = 0;
            km.sub_y = 0;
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
