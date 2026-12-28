//! Scheduled surface passenger rail ride and passenger custody across regional stations
//! and deterministic local showcase spurs.

#![warn(clippy::unwrap_used)]

use crate::agents::{AgentId, FLAG_ALIVE, FLAG_IN_TRANSIT, FLAG_SEATED};
use crate::{PlayerActivity, Sandbox, WorldSource};
use serde::{Deserialize, Serialize};
use worldgen::Point;
use worldgen::storeys::StoreyPosition;

#[cfg(test)]
mod tests;
mod timetable;
mod transfers;
use timetable::SurfaceTrip;
pub(crate) use timetable::service_ticks;
const CAPACITY: u8 = 40;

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
    /// Subtract the render origin in f64 before packing the view transform.
    pub world_position: [f64; 2],
    /// Ordered from the rear to the cab, including during a reversal.
    pub bogies: Option<[[f64; 2]; 2]>,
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
        self.nearby_surface_rail_at(self.player, reach)
    }

    /// Choose a departure at a physical platform. Interchanges expose
    /// all their services, including the inbound end of a branch.
    pub(crate) fn nearby_surface_rail_at(&self, at: Point, reach: u32) -> Option<(Point, usize)> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        let modern = !region.passenger_services().is_empty();
        let station = region
            .surface_rail_stops()
            .iter()
            .filter(|s| s.contains(at, reach.min(2048) as i32))
            .filter_map(|s| {
                let d = if modern {
                    s.boarding_distance(at)
                } else {
                    at.x.abs_diff(at.x.clamp(s.platform_min.x, s.platform_max.x - 1))
                        .saturating_add(
                            at.y.abs_diff(at.y.clamp(s.platform_min.y, s.platform_max.y - 1)),
                        )
                };
                (d <= reach).then_some((d, s.id))
            })
            .min()?
            .1;
        self.next_surface_rail_at(station)
    }

    pub fn next_surface_rail_at(&self, station: Point) -> Option<(Point, usize)> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        if region.passenger_services().is_empty() {
            let trip = SurfaceTrip::resolve(self.worldgen(), station)?;
            return Some((station, trip.stops.iter().position(|p| *p == station)?));
        }
        region
            .passenger_services()
            .iter()
            .filter_map(|s| {
                let stop = s.stops.iter().position(|p| *p == station)?;
                Some((self.surface_rail_eta(s.id, stop)?, s.id, stop))
            })
            .min()
            .map(|(_, line, stop)| (line, stop))
    }

    /// Ticks until doors open at the requested stop. Zero throughout boarding.
    pub fn surface_rail_eta(&self, line: Point, stop: usize) -> Option<u64> {
        let trip = SurfaceTrip::resolve(self.worldgen(), line)?;
        (stop < 2).then(|| trip.arrival_ticks(self.inhabitant_tick(), stop))
    }

    pub fn can_alight_surface_rail(&self) -> bool {
        self.active_surface_rail().is_some_and(|ride| {
            SurfaceTrip::resolve(self.worldgen(), ride.line)
                .is_some_and(|t| t.berth(self.inhabitant_tick()).is_some())
                && self.rail_landing(*ride).is_ok()
        })
    }

    fn rail_load(&self, line: Point) -> u8 {
        let player = usize::from(self.riding_surface_rail() == Some(line));
        let others = self
            .npc_custody
            .surface_rails
            .values()
            .filter(|r| r.line == line)
            .count();
        (player + others).min(usize::from(u8::MAX)) as u8
    }

    /// Locate the closest train itself, including between stations.
    /// A changed departure board must not despawn a departing train.
    pub fn surface_train_near(&self, p: Point, radius: u32) -> Option<Point> {
        let WorldSource::Region(r) = self.worldgen() else {
            return None;
        };
        r.passenger_services()
            .iter()
            .filter_map(|s| {
                let trip = SurfaceTrip::resolve(self.worldgen(), s.id)?;
                let a = trip.anchor(self.inhabitant_tick());
                let d = p.x.abs_diff(a.x).saturating_add(p.y.abs_diff(a.y));
                (d <= radius).then_some((d, s.id))
            })
            .min()
            .map(|(_, line)| line)
    }

    pub fn surface_rail_pose(&self, line: Point) -> Option<SurfaceRailPose> {
        let trip = SurfaceTrip::resolve(self.worldgen(), line)?;
        let now = self.inhabitant_tick();
        let (stop, elapsed) = trip.stop_and_elapsed(now);
        let next_stop = if elapsed == 0 { stop } else { 1 - stop };
        let (world_position, forward) = trip.pose(now, self.tick_fraction());
        Some(SurfaceRailPose {
            position: world_position.map(|p| p as f32),
            world_position,
            bogies: trip.service.map(|route| {
                route.bogies(trip.progress(now, self.tick_fraction()) * route.length_m)
            }),
            forward,
            anchor: trip.anchor(now),
            berth: trip.berth(now),
            next_stop,
            ticks_until_stop: trip.arrival_ticks(now, next_stop),
            passengers: self.rail_load(trip.key(line)),
            capacity: CAPACITY,
        })
    }

    fn rail_board(
        &self,
        line: Point,
        position: StoreyPosition,
        requested: Option<usize>,
        showcase: bool,
    ) -> Result<(SurfaceRailRide, Point), SurfaceRailAction> {
        use SurfaceRailAction::*;
        let trip = SurfaceTrip::resolve(self.worldgen(), line).ok_or(NotAtStop)?;
        let line = trip.key(line);
        let legacy_showcase = showcase && trip.service.is_none();
        let stop = if legacy_showcase {
            requested.filter(|s| *s < 2).ok_or(NotAtStop)?
        } else {
            if position.level != 0 {
                return Err(NotAtStop);
            }
            let p = position.point;
            trip.stops
                .iter()
                .enumerate()
                .find_map(|(stop, &id)| {
                    if requested.is_some_and(|s| s != stop) {
                        return None;
                    }
                    let in_reach = match self.worldgen() {
                        WorldSource::Region(r) => r
                            .surface_rail_stops()
                            .iter()
                            .find(|s| s.id == id)
                            .is_some_and(|s| {
                                if trip.service.is_some() {
                                    s.boarding_strip(p)
                                } else {
                                    s.contains(p, 2)
                                }
                            }),
                        WorldSource::Expedition(_) => {
                            p.x.abs_diff(id.x).saturating_add(p.y.abs_diff(id.y)) <= 2
                        }
                    };
                    in_reach.then_some(stop)
                })
                .ok_or(NotAtStop)?
        };
        let now = self.inhabitant_tick();
        if !legacy_showcase && trip.berth(now) != Some(stop) {
            return Err(DoorsClosed);
        }
        if self.rail_load(line) >= CAPACITY {
            return Err(Full);
        }
        Ok((
            SurfaceRailRide {
                line,
                boarded_at: stop,
                boarded_tick: now,
            },
            trip.anchor(now),
        ))
    }

    pub fn board_surface_rail(&mut self, line: Point) -> SurfaceRailAction {
        self.board_player_rail(line, None, false)
    }

    pub fn board_surface_rail_at(
        &mut self,
        line: Point,
        stop: usize,
        force_showcase: bool,
    ) -> SurfaceRailAction {
        self.board_player_rail(line, Some(stop), force_showcase)
    }

    fn board_player_rail(
        &mut self,
        line: Point,
        stop: Option<usize>,
        showcase: bool,
    ) -> SurfaceRailAction {
        if !self.activity.is_free() {
            return SurfaceRailAction::AlreadyRiding;
        }
        let pos = StoreyPosition {
            point: self.player,
            level: self.player_level,
        };
        let (ride, anchor) = match self.rail_board(line, pos, stop, showcase) {
            Ok(r) => r,
            Err(reason) => return reason,
        };
        self.activity = PlayerActivity::SurfaceRail(ride);
        self.inspect_vehicle_cutaway = None;
        self.interior = None;
        self.active_non_grid = None;
        self.player_level = 0;
        self.player = anchor;
        self.update_hall_sight(true);
        self.sync_player_to_agent();
        SurfaceRailAction::Boarded
    }

    pub fn board_surface_rail_for(&mut self, agent: AgentId, line: Point) -> SurfaceRailAction {
        if self.is_active_protagonist(agent) {
            return self.board_surface_rail(line);
        }
        let Some(k) = self.agents.get_kinematic(agent) else {
            return SurfaceRailAction::NotAtStop;
        };
        if k.flags & (FLAG_SEATED | FLAG_IN_TRANSIT) != 0
            || self.npc_custody.surface_rails.contains_key(&agent)
        {
            return SurfaceRailAction::AlreadyRiding;
        }
        let pos = StoreyPosition {
            point: Point::new(k.pos_x, k.pos_y),
            level: k.level,
        };
        let (ride, anchor) = match self.rail_board(line, pos, None, false) {
            Ok(r) => r,
            Err(reason) => return reason,
        };
        self.npc_custody.surface_rails.insert(agent, ride);
        if let Some(k) = self.agents.get_kinematic_mut(agent) {
            k.pos_x = anchor.x;
            k.pos_y = anchor.y;
            k.level = 0;
            k.sub_x = 0;
            k.sub_y = 0;
            k.flags |= FLAG_SEATED | FLAG_IN_TRANSIT;
        }
        SurfaceRailAction::Boarded
    }

    /// Test the whole transfer before releasing the seat. Passengers
    /// waiting for a free landing remain attached to their moving train.
    fn rail_landing(&self, ride: SurfaceRailRide) -> Result<Point, SurfaceRailAction> {
        use SurfaceRailAction::*;
        let trip = SurfaceTrip::resolve(self.worldgen(), ride.line).ok_or(NotAtStop)?;
        let now = self.inhabitant_tick();
        if trip.service.is_some() {
            let stop = trip.berth(now).ok_or(DoorsClosed)?;
            let WorldSource::Region(r) = self.worldgen() else {
                return Err(NotAtStop);
            };
            let access = r
                .station_accesses()
                .iter()
                .find(|a| a.station.id == trip.stops[stop])
                .ok_or(NotAtStop)?;
            let st = access.station;
            let side = st.local(access.boarding)[1].signum();
            let mut taken = [[false; 9]; 13];
            let mut reserve = |p: Point| {
                if st.boarding_strip(p) {
                    let [s, u] = st.local(p);
                    taken[(s + 6) as usize][(u + 4) as usize] = true;
                }
            };
            if self.player_level == 0 && self.active_surface_rail().is_none() {
                reserve(self.player);
            }
            for k in self.agents.kinematics() {
                if k.flags & (FLAG_ALIVE | FLAG_IN_TRANSIT) == FLAG_ALIVE && k.level == 0 {
                    reserve(Point::new(k.pos_x, k.pos_y));
                }
            }
            for facing in [side, -side] {
                for x in [0, -1, 1, -2, 2, -3, 3, -4, 4, -5, 5, -6, 6] {
                    for z in [3, 4, 2] {
                        let p = st.at(x, facing * z);
                        if !taken[(x + 6) as usize][(facing * z + 4) as usize]
                            && st.boarding_strip(p)
                            && self.ground_is_walkable(p)
                        {
                            return Ok(p);
                        }
                    }
                }
            }
            return Err(PlatformOccupied);
        }
        // Historical straight-line cutaways allowed an immediate return
        // to the boarding station, including during their forced previews.
        let stop = trip.berth(now).unwrap_or(ride.boarded_at);
        let &p = trip.stops.get(stop).ok_or(NotAtStop)?;
        for r in 0..=4i32 {
            for dz in -r..=r {
                for dx in -r..=r {
                    if dx.abs().max(dz.abs()) != r {
                        continue;
                    }
                    let q = Point::new(p.x + dx, p.y + dz);
                    if q.in_bounds() && self.ground_is_walkable(q) {
                        return Ok(q);
                    }
                }
            }
        }
        Err(PlatformOccupied)
    }

    pub fn alight_surface_rail(&mut self) -> SurfaceRailAction {
        let PlayerActivity::SurfaceRail(ride) = self.activity else {
            return SurfaceRailAction::NotRiding;
        };
        let landing = match self.rail_landing(ride) {
            Ok(p) => p,
            Err(reason) => return reason,
        };
        if !self.restore_position(StoreyPosition {
            point: landing,
            level: 0,
        }) {
            return SurfaceRailAction::PlatformOccupied;
        }
        self.activity = PlayerActivity::Free;
        self.inspect_vehicle_cutaway = None;
        self.update_hall_sight(true);
        self.sync_player_to_agent();
        SurfaceRailAction::Alighted
    }

    pub fn alight_surface_rail_for(&mut self, agent: AgentId) -> SurfaceRailAction {
        if self.is_active_protagonist(agent) {
            return self.alight_surface_rail();
        }
        let Some(&ride) = self.npc_custody.surface_rails.get(&agent) else {
            return SurfaceRailAction::NotRiding;
        };
        let landing = match self.rail_landing(ride) {
            Ok(p) => p,
            Err(reason) => return reason,
        };
        let Some(k) = self.agents.get_kinematic_mut(agent) else {
            return SurfaceRailAction::NotRiding;
        };
        k.pos_x = landing.x;
        k.pos_y = landing.y;
        k.level = 0;
        k.sub_x = 0;
        k.sub_y = 0;
        k.flags &= !(FLAG_SEATED | FLAG_IN_TRANSIT);
        self.npc_custody.surface_rails.remove(&agent);
        SurfaceRailAction::Alighted
    }

    pub(super) fn advance_surface_rail_service(&mut self) {
        let now = self.inhabitant_tick();
        let npc_rides: Vec<_> = self
            .npc_custody
            .surface_rails
            .iter()
            .filter_map(|(&aid, ride)| {
                Some((
                    aid,
                    SurfaceTrip::resolve(self.worldgen(), ride.line)?.anchor(now),
                ))
            })
            .collect();
        for (agent, pt) in npc_rides {
            if let Some(k) = self.agents.get_kinematic_mut(agent) {
                k.pos_x = pt.x;
                k.pos_y = pt.y;
            }
        }
        if let Some(ride) = self.active_surface_rail()
            && let Some(trip) = SurfaceTrip::resolve(self.worldgen(), ride.line)
        {
            self.player = trip.anchor(now);
            self.sync_player_to_agent();
        }
    }
}

pub fn default_surface_rail_anchor(world: &WorldSource, fallback: Point) -> Point {
    if let WorldSource::Region(region) = world {
        if let Some(service) = region.passenger_services().first() {
            return service.id;
        }
        if let Some(station) = region.surface_rail_stops().first() {
            return station.id;
        }
    }
    fallback
}
