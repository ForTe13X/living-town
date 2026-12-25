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
/// Smooth departure acceleration and arrival deceleration ramp duration (world ticks, ~7.8 s).
const RAMP_TICKS: f64 = 14.0;
const CAPACITY: u8 = 40;
const FALLBACK_SPAN_M: i32 = 48;

/// Normalized `[0.0, 1.0]` trapezoidal velocity progress over `travel_ticks` with fixed
/// departure acceleration and arrival deceleration ramps (`RAMP_TICKS`). Unlike global cubic
/// smoothstep (which produces near-zero acceleration on 100 km regional legs), this accelerates
/// smoothly to full cruise speed (`~14.4 m/s`) within seconds while keeping zero-jerk starts/stops.
fn trapezoidal_progress(elapsed_travel: f64, travel_ticks: f64) -> f64 {
    let total = travel_ticks.max(1e-6);
    let x = elapsed_travel.clamp(0.0, total);
    let ramp = (total * 0.5).clamp(1e-6, RAMP_TICKS);
    let area = (total - ramp).max(1e-6);
    let frac = if x < ramp {
        (0.5 * x * x / ramp) / area
    } else if x <= total - ramp {
        (x - 0.5 * ramp) / area
    } else {
        let rem = (total - x).max(0.0);
        1.0 - (0.5 * rem * rem / ramp) / area
    };
    frac.clamp(0.0, 1.0)
}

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
            let elapsed_travel = (elapsed - DWELL_TICKS) as f64 + f64::from(fraction);
            let progress = trapezoidal_progress(elapsed_travel, self.travel_ticks as f64);
            let x = f64::from(a.x) + f64::from(b.x - a.x) * progress;
            let y = f64::from(a.y) + f64::from(b.y - a.y) * progress;
            [x as f32, y as f32]
        }
    }

    fn anchor(self, clock: u64) -> Point {
        let [x, y] = self.position(clock, 0.0);
        Point::new(x.round() as i32, y.round() as i32)
    }

    fn forward(self, clock: u64) -> [f32; 2] {
        let (stop, _) = self.stop_and_elapsed(clock);
        let a = self.stops[stop];
        let b = self.stops[1 - stop];
        let dx = (b.x - a.x) as f32;
        let dy = (b.y - a.y) as f32;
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
        self.nearby_surface_rail_within(0)
    }

    pub fn nearby_surface_rail_within(&self, reach: u32) -> Option<(Point, usize)> {
        if self.player_level != 0 || !self.activity().is_free() {
            return None;
        }
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        let reach_i = reach as i32;
        let player = self.player;
        region
            .surface_rail_stops()
            .iter()
            .filter_map(|station| {
                let min_x = station.platform_min.x.saturating_sub(reach_i);
                let max_x = station.platform_max.x.saturating_add(reach_i);
                let min_y = station.platform_min.y.saturating_sub(reach_i);
                let max_y = station.platform_max.y.saturating_add(reach_i);
                if player.x >= min_x && player.x < max_x && player.y >= min_y && player.y < max_y {
                    let cx = player.x.clamp(
                        station.platform_min.x,
                        station
                            .platform_max
                            .x
                            .saturating_sub(1)
                            .max(station.platform_min.x),
                    );
                    let cy = player.y.clamp(
                        station.platform_min.y,
                        station
                            .platform_max
                            .y
                            .saturating_sub(1)
                            .max(station.platform_min.y),
                    );
                    let dist = player.x.abs_diff(cx).saturating_add(player.y.abs_diff(cy));
                    let endpoints = surface_rail_endpoints(self.worldgen(), station.id);
                    let stop = usize::from(endpoints[1] == station.id);
                    Some((dist, endpoints[0], stop))
                } else {
                    None
                }
            })
            .min_by_key(|&(dist, line, stop)| (dist, line, stop))
            .map(|(_, line, stop)| (line, stop))
    }

    pub fn can_alight_surface_rail(&self) -> bool {
        self.active_surface_rail()
            .and_then(|ride| self.surface_rail_pose(ride.line))
            .is_some_and(|pose| pose.berth.is_some())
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
            forward: trip.forward(now),
            anchor: trip.anchor(now),
            berth: trip.berth(now),
            next_stop,
            ticks_until_stop: trip.arrival_ticks(now, next_stop),
            passengers,
            capacity: CAPACITY,
        })
    }

    pub fn board_surface_rail(&mut self, line: Point) -> SurfaceRailAction {
        let stop = self
            .nearby_surface_rail_within(2)
            .filter(|&(l, _)| l == line)
            .map_or(0, |(_, s)| s);
        self.board_surface_rail_at(line, stop, false)
    }

    /// Deterministically start or board a surface rail ride at `line` (or showcase mode when `force_showcase` is true).
    pub fn board_surface_rail_at(
        &mut self,
        line: Point,
        stop: usize,
        force_showcase: bool,
    ) -> SurfaceRailAction {
        if !self.activity().is_free() {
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
        self.inspect_vehicle_cutaway = None;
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
        let landing = stops[stop.min(1)];
        self.activity = PlayerActivity::Free;
        if self.inspect_vehicle_cutaway == Some(crate::VehicleCutawayKind::SurfaceRail) {
            self.inspect_vehicle_cutaway = None;
        }
        let mut landed = self.restore_position(StoreyPosition {
            point: landing,
            level: 0,
        });
        if !landed {
            'search: for r in 1..=4i32 {
                for dy in -r..=r {
                    for dx in -r..=r {
                        if dx.abs().max(dy.abs()) != r {
                            continue;
                        }
                        let cand = Point::new(landing.x + dx, landing.y + dy);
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
            self.player = landing;
            self.player_level = 0;
        }
        self.update_hall_sight(true);
        self.sync_player_to_agent();
        SurfaceRailAction::Alighted
    }

    /// Find the nearest surface rail `(line, stop_index)` within `reach` tiles of an arbitrary
    /// ground point (shared identically by protagonist and NPCs).
    pub(crate) fn nearby_surface_rail_at(&self, at: Point, reach: u32) -> Option<(Point, usize)> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        let reach_i = reach as i32;
        region
            .surface_rail_stops()
            .iter()
            .filter_map(|station| {
                let min_x = station.platform_min.x.saturating_sub(reach_i);
                let max_x = station.platform_max.x.saturating_add(reach_i);
                let min_y = station.platform_min.y.saturating_sub(reach_i);
                let max_y = station.platform_max.y.saturating_add(reach_i);
                if at.x >= min_x && at.x < max_x && at.y >= min_y && at.y < max_y {
                    let cx = at.x.clamp(
                        station.platform_min.x,
                        station
                            .platform_max
                            .x
                            .saturating_sub(1)
                            .max(station.platform_min.x),
                    );
                    let cy = at.y.clamp(
                        station.platform_min.y,
                        station
                            .platform_max
                            .y
                            .saturating_sub(1)
                            .max(station.platform_min.y),
                    );
                    let dist = at.x.abs_diff(cx).saturating_add(at.y.abs_diff(cy));
                    let endpoints = surface_rail_endpoints(self.worldgen(), station.id);
                    let stop = usize::from(endpoints[1] == station.id);
                    Some((dist, endpoints[0], stop))
                } else {
                    None
                }
            })
            .min_by_key(|&(dist, line, stop)| (dist, line, stop))
            .map(|(_, line, stop)| (line, stop))
    }

    pub fn board_surface_rail_for(&mut self, agent: AgentId, line: Point) -> SurfaceRailAction {
        if self.is_active_protagonist(agent) {
            return self.board_surface_rail(line);
        }
        if self.npc_custody.surface_rails.contains_key(&agent) {
            return SurfaceRailAction::AlreadyRiding;
        }
        let Some(k) = self.agents.get_kinematic(agent) else {
            return SurfaceRailAction::NotAtStop;
        };
        if k.level != 0 {
            return SurfaceRailAction::NotAtStop;
        }
        let agent_pt = Point::new(k.pos_x, k.pos_y);
        let stops = surface_rail_endpoints(self.worldgen(), line);
        // Symmetric platform proximity check (matches protagonist's `nearby_surface_rail_within(2)`).
        let stop_opt = self
            .nearby_surface_rail_at(agent_pt, 2)
            .filter(|&(l, _)| l == line)
            .map(|(_, s)| s)
            .or_else(|| {
                stops.iter().enumerate().find_map(|(idx, &sp)| {
                    (sp.x
                        .abs_diff(agent_pt.x)
                        .saturating_add(sp.y.abs_diff(agent_pt.y))
                        <= 2)
                        .then_some(idx)
                })
            });
        let Some(stop) = stop_opt else {
            return SurfaceRailAction::NotAtStop;
        };
        let Some(pose) = self.surface_rail_pose(line) else {
            return SurfaceRailAction::NotAtStop;
        };
        if pose.berth != Some(stop) {
            return SurfaceRailAction::DoorsClosed;
        }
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
            km.sub_x = 0;
            km.sub_y = 0;
            km.flags |= FLAG_SEATED | FLAG_IN_TRANSIT;
        }
        SurfaceRailAction::Boarded
    }

    pub fn alight_surface_rail_for(&mut self, agent: AgentId) -> SurfaceRailAction {
        if self.is_active_protagonist(agent) {
            return self.alight_surface_rail();
        }
        let Some(ride) = self.npc_custody.surface_rails.remove(&agent) else {
            return SurfaceRailAction::NotRiding;
        };
        let stops = surface_rail_endpoints(self.worldgen(), ride.line);
        let trip = SurfaceTrip::new(stops);
        let stop = trip
            .berth(self.inhabitant_tick())
            .unwrap_or(ride.boarded_at)
            .min(1);
        let raw_landing = stops[stop];
        let landing = if self.ground_is_walkable(raw_landing) {
            raw_landing
        } else {
            (1..=4i32)
                .flat_map(|r| {
                    (-r..=r).flat_map(move |dy| {
                        (-r..=r).filter_map(move |dx| {
                            (dx.abs().max(dy.abs()) == r)
                                .then_some(Point::new(raw_landing.x + dx, raw_landing.y + dy))
                        })
                    })
                })
                .find(|&p| p.in_bounds() && self.ground_is_walkable(p))
                .unwrap_or(raw_landing)
        };
        if let Some(km) = self.agents.get_kinematic_mut(agent) {
            km.pos_x = landing.x;
            km.pos_y = landing.y;
            km.level = 0;
            km.sub_x = 0;
            km.sub_y = 0;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trapezoidal_profile_cruises_realistically_on_long_regional_legs() {
        let a = Point::new(0, 0);
        let b = Point::new(0, 100_000);
        let trip = SurfaceTrip::new([a, b]);
        assert!(trip.travel_ticks >= 12_000);

        // Endpoints and midpoint remain exact and monotonic.
        assert!((trapezoidal_progress(0.0, trip.travel_ticks as f64) - 0.0).abs() < 1e-12);
        assert!(
            (trapezoidal_progress(trip.travel_ticks as f64 * 0.5, trip.travel_ticks as f64) - 0.5)
                .abs()
                < 1e-9
        );
        assert!(
            (trapezoidal_progress(trip.travel_ticks as f64, trip.travel_ticks as f64) - 1.0).abs()
                < 1e-12
        );

        // During dwell (`clock = 0..9`) train holds at origin station.
        let p_dwell = trip.position(0, 0.0);
        assert!((p_dwell[1] - 0.0).abs() < 1e-3);

        // After departing for 32 ticks (~18 s), train accelerates to cruise speed (~14.4 m/s)
        // and covers >= 180 m rather than crawling ~1.6 m under cubic smoothstep.
        let p_departed = trip.position(DWELL_TICKS + 31, 0.0);
        assert!(
            p_departed[1] >= 180.0,
            "expected >= 180 m travel after 32 departure ticks, got {:.2} m",
            p_departed[1]
        );
        // Short fallback trip also stays strictly monotonic.
        let short = SurfaceTrip::new([Point::new(0, 0), Point::new(48, 0)]);
        let mut prev = 0.0_f32;
        for step in 0..=short.travel_ticks {
            let x = short.position(DWELL_TICKS - 1 + step, 0.0)[0];
            assert!(x >= prev - 1e-4);
            prev = x;
        }
    }
}
