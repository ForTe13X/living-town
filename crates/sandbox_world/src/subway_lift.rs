//! Station elevator calls and passenger custody on signed subway levels.
pub use crate::hospital_lift::{LiftAction, LiftPhase};
use crate::{
    PlayerActivity, Sandbox, SaveError, WorldSource,
    hospital_lift::{LiftSnapshot, LiftState},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use worldgen::{
    Point,
    regional::{SubwayStation, SubwaySurface},
    storeys::StoreyPosition,
};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SubwayLiftStatus {
    pub station: Point,
    pub floor: i8,
    pub destination: Option<i8>,
    pub phase: LiftPhase,
    pub riding: bool,
    pub progress: f32,
    pub queued: Vec<i8>,
    pub elevation_metres: f32,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SubwayLiftEdit {
    station: Point,
    state: LiftSnapshot,
}

impl Sandbox {
    fn subway_station(&self, id: Point) -> Option<&SubwayStation> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        region.subway_station(id)
    }

    pub fn active_subway_station(&self) -> Option<&SubwayStation> {
        self.subway_station(self.active_building_plan()?.id)
    }

    /// The position of the cab, whether its doors are open, and who controls it.
    pub fn subway_lift_status(&self, station: Point) -> Option<SubwayLiftStatus> {
        let layout = self.subway_station(station)?;
        let default = LiftState::default();
        let state = self.subway_lifts.get(&station).unwrap_or(&default);
        let (phase, progress, destination) =
            state.projection(self.inhabitant_tick(), self.tick_fraction());
        let elevation = layout.elevation(state.floor)?;
        let elevation_metres = if let Some(destination) = destination {
            let target = layout.elevation(destination)?;
            elevation + (target - elevation) * progress
        } else {
            elevation
        };
        Some(SubwayLiftStatus {
            station,
            floor: state.floor,
            destination,
            phase,
            riding: self.subway_lift_rider() == Some(station),
            progress,
            queued: state.queued.iter().copied().collect(),
            elevation_metres,
        })
    }

    pub fn subway_lift_rider(&self) -> Option<Point> {
        match self.activity {
            PlayerActivity::SubwayLift(station) => Some(station),
            _ => None,
        }
    }

    pub fn nearby_subway_lift(&self) -> Option<Point> {
        if let Some(station) = self.subway_lift_rider() {
            return Some(station);
        }
        let station = self.active_subway_station()?;
        let stop = station.lift.stop(self.player_level)?;
        (self.player == stop.landing.point).then_some(station.id)
    }

    pub fn operate_subway_lift(&mut self, action: LiftAction) -> bool {
        let Some(id) = self.nearby_subway_lift() else {
            return false;
        };
        let Some(station) = self.subway_station(id) else {
            return false;
        };
        let level = self.player_level;
        let Some(stop) = station.lift.stop(level) else {
            return false;
        };
        let now = self.inhabitant_tick();
        let mut state = self.subway_lifts.get(&id).cloned().unwrap_or_default();
        let riding = self.subway_lift_rider() == Some(id);
        match action {
            LiftAction::Call if !riding && self.activity.is_free() => {
                if !state.call(false, level, now) {
                    return false;
                }
            }
            LiftAction::Board if !riding && state.is_open_at(level) => {
                if !self.activity.is_free() {
                    return false;
                }
                state.board();
                self.activity = PlayerActivity::SubwayLift(id);
                self.player = stop.cab.point;
            }
            LiftAction::Select(destination) if riding && state.is_open_at(level) => {
                if destination == level
                    || station.lift.stop(destination).is_none()
                    || !state.depart(destination, now)
                {
                    return false;
                }
            }
            LiftAction::Exit if riding && state.is_open_at(level) => {
                if !self.is_walkable(stop.landing.point) || self.resident_at(stop.landing) {
                    return false;
                }
                self.activity = PlayerActivity::Free;
                state.open_at(false, now);
                self.player = stop.landing.point;
            }
            _ => return false,
        }
        self.subway_lifts.insert(id, state);
        self.update_hall_sight(true);
        true
    }

    pub(crate) fn subway_blocks_walk(&self, at: StoreyPosition) -> bool {
        matches!(
            self.worldgen(),
            WorldSource::Region(region) if matches!(
                region.subway_station_on(at).and_then(|station| station.surface(at)),
                Some(SubwaySurface::Guard | SubwaySurface::StairOpening | SubwaySurface::Shaft | SubwaySurface::Track)
            )
        )
    }

    pub fn operate_subway_lift_for(
        &mut self,
        agent: crate::agents::AgentId,
        id: Point,
        action: LiftAction,
    ) -> bool {
        if agent == crate::agents::AgentId(0) {
            return self.nearby_subway_lift() == Some(id) && self.operate_subway_lift(action);
        }
        let Some(k) = self.agents.get_kinematic(agent) else {
            return false;
        };
        let level = k.level;
        let agent_pt = Point::new(k.pos_x, k.pos_y);
        let Some(station) = self.subway_station(id) else {
            return false;
        };
        let Some(stop) = station.lift.stop(level) else {
            return false;
        };
        let now = self.inhabitant_tick();
        let mut state = self.subway_lifts.get(&id).cloned().unwrap_or_default();
        let riding = self.npc_custody.subway_lifts.get(&agent) == Some(&id);
        match action {
            LiftAction::Call if !riding && agent_pt == stop.landing.point => {
                if !state.call(false, level, now) {
                    return false;
                }
            }
            LiftAction::Board
                if !riding && state.is_open_at(level) && agent_pt == stop.landing.point =>
            {
                state.board();
                self.npc_custody.subway_lifts.insert(agent, id);
                if let Some(km) = self.agents.get_kinematic_mut(agent) {
                    km.pos_x = stop.cab.point.x;
                    km.pos_y = stop.cab.point.y;
                    km.flags |= crate::agents::FLAG_IN_TRANSIT;
                }
            }
            LiftAction::Select(destination) if riding && state.is_open_at(level) => {
                if destination == level
                    || station.lift.stop(destination).is_none()
                    || !state.depart(destination, now)
                {
                    return false;
                }
            }
            LiftAction::Exit if riding && state.is_open_at(level) => {
                self.npc_custody.subway_lifts.remove(&agent);
                state.open_at(false, now);
                if let Some(km) = self.agents.get_kinematic_mut(agent) {
                    km.pos_x = stop.landing.point.x;
                    km.pos_y = stop.landing.point.y;
                    km.flags &= !crate::agents::FLAG_IN_TRANSIT;
                }
            }
            _ => return false,
        }
        self.subway_lifts.insert(id, state);
        true
    }

    pub(crate) fn advance_subway_lifts(&mut self) {
        let now = self.inhabitant_tick();
        let rider = self.subway_lift_rider();
        let mut arrival = None;
        let mut npc_arrivals = Vec::new();
        for (&id, state) in &mut self.subway_lifts {
            let player_riding = rider == Some(id);
            let npc_riding = self.npc_custody.subway_lifts.values().any(|&s| s == id);
            if let Some(level) = state.advance(player_riding || npc_riding, now) {
                if player_riding {
                    arrival = Some((id, level));
                }
                if npc_riding {
                    npc_arrivals.push((id, level));
                }
            }
        }
        for (id, level) in npc_arrivals {
            if let Some(stop) = self
                .subway_station(id)
                .and_then(|station| station.lift.stop(level))
            {
                let riders: Vec<_> = self
                    .npc_custody
                    .subway_lifts
                    .iter()
                    .filter_map(|(&aid, &sid)| (sid == id).then_some(aid))
                    .collect();
                for aid in riders {
                    if let Some(km) = self.agents.get_kinematic_mut(aid) {
                        km.pos_x = stop.cab.point.x;
                        km.pos_y = stop.cab.point.y;
                        km.level = stop.cab.level;
                    }
                }
            }
        }
        if let Some((id, level)) = arrival
            && let Some(stop) = self
                .subway_station(id)
                .and_then(|station| station.lift.stop(level))
        {
            self.player = stop.cab.point;
            self.player_level = stop.cab.level;
            self.update_hall_sight(true);
        }
    }

    pub(crate) fn subway_lift_edits(&self) -> Vec<SubwayLiftEdit> {
        let rider = self.subway_lift_rider();
        self.subway_lifts
            .iter()
            .map(|(&station, state)| SubwayLiftEdit {
                station,
                state: state.snapshot(rider == Some(station)),
            })
            .collect()
    }

    pub(crate) fn restore_subway_lifts(
        &mut self,
        edits: Vec<SubwayLiftEdit>,
        position: StoreyPosition,
        now: u64,
        occupied: bool,
    ) -> Result<bool, SaveError> {
        let mut states = BTreeMap::new();
        let mut rider_landing = None;
        for SubwayLiftEdit { station, state } in edits {
            let layout = self
                .subway_station(station)
                .ok_or(SaveError::InvalidSubwayLift(station))?;
            let (state, riding) = LiftState::from_snapshot(state);
            if !state.valid(riding, |level| layout.lift.stop(level).is_some(), now)
                || states.contains_key(&station)
            {
                return Err(SaveError::InvalidSubwayLift(station));
            }
            if riding {
                let stop = layout
                    .lift
                    .stop(state.floor)
                    .expect("validated served floor");
                if occupied
                    || !self.activity.is_free()
                    || rider_landing.is_some()
                    || stop.cab != position
                {
                    return Err(SaveError::InvalidSubwayLift(station));
                }
                rider_landing = Some((station, stop.landing));
            }
            states.insert(station, state);
        }
        if let Some((station, landing)) = rider_landing {
            // Resolve the real level before placing the player in the shaft,
            // which remains excluded from ordinary walking and load positions.
            if !self.restore_position(landing) {
                return Err(SaveError::InvalidSubwayLift(station));
            }
            self.player = position.point;
            self.activity = PlayerActivity::SubwayLift(station);
        }
        self.subway_lifts = states;
        Ok(rider_landing.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ActionResult, WORLD_TICK};
    use worldgen::{Terrain, storeys::FloorCellKind};

    fn restore_exact(world: &Sandbox, cold: bool) -> Sandbox {
        let encoded = world.to_json().unwrap();
        let loaded = if cold {
            Sandbox::from_json(&encoded).unwrap()
        } else {
            world.restore_json(&encoded).unwrap()
        };
        assert_eq!(loaded.to_json().unwrap(), encoded);
        loaded
    }

    #[test]
    fn ordinary_subway_levels_restore_through_roads_and_keep_lift_custody() {
        for seed in [42, 731] {
            let mut world = Sandbox::new_region_at(seed, |region| {
                let station = region.subway_stations().next()?;
                Some(station.lift.stop(0)?.landing.point)
            })
            .expect("ordinary district has a fitted subway entrance");
            let station = world.active_subway_station().unwrap();
            let id = station.id;
            let shaft = station.lift.cab;
            let surface = station.lift.stop(0).unwrap();
            let platform = station.lift.stop(-2).unwrap();
            let platform_elevation = station.elevation(-2).unwrap();
            let storeys = station.building.resolved_storeys.as_deref().unwrap();
            let stairs: Vec<_> = [0, -1]
                .into_iter()
                .map(|level| {
                    *storeys
                        .stairs
                        .iter()
                        .find(|flight| {
                            flight.upper.level == level && flight.lower.level == level - 1
                        })
                        .expect("signed surface and platform stairs")
                })
                .collect();
            let street_opening = stairs[0].treads[0];
            let below_road = [-1, -2]
                .into_iter()
                .filter_map(|level| {
                    let floor = storeys.floor(level)?;
                    let cell = floor.cells.iter().find(|cell| {
                        matches!(cell.kind, FloorCellKind::Room(_))
                            && world.tile(cell.point).terrain == Terrain::Road
                            && floor.props.iter().all(|prop| prop.point != cell.point)
                            && cell.point != shaft
                    })?;
                    Some(StoreyPosition {
                        point: cell.point,
                        level,
                    })
                })
                .collect::<Vec<_>>();
            assert_eq!(
                below_road.len(),
                2,
                "mezzanine and platform must cross beneath a road"
            );
            assert!(!world.is_walkable(street_opening));
            assert!(!world.is_walkable(surface.cab.point));

            for flight in stairs {
                assert!(world.restore_position(flight.upper));
                assert_eq!(world.stair_destination(false), Some(flight.lower));
                assert!(world.use_stairs(false));
                assert_eq!(world.player(), flight.lower.point);
                assert_eq!(world.player_level(), flight.lower.level);
                assert!(world.use_stairs(true));
                assert_eq!(world.player_level(), flight.upper.level);
            }
            for (index, at) in below_road.into_iter().enumerate() {
                assert!(world.restore_position(at));
                let resumed = restore_exact(&world, seed == 731 && index == 0);
                assert_eq!(resumed.active_subway_station().unwrap().id, id);
                assert_eq!(resumed.player_level(), at.level);
                assert_eq!(resumed.player(), at.point);
                assert_eq!(resumed.tile(at.point).terrain, Terrain::Road);
            }

            assert!(world.restore_position(platform.landing));
            assert!(!world.is_walkable(platform.cab.point));
            assert!(!world.restore_position(platform.cab));
            assert_eq!(world.nearby_subway_lift(), Some(id));
            assert!(!world.operate_subway_lift(LiftAction::Board));
            assert!(world.operate_subway_lift(LiftAction::Call));
            world.advance_time(WORLD_TICK * 6);
            assert_eq!(world.subway_lift_status(id).unwrap().phase, LiftPhase::Open);
            assert!(world.operate_subway_lift(LiftAction::Board));
            assert!(world.operate_subway_lift(LiftAction::Select(0)));
            assert_eq!(world.subway_lift_rider(), Some(id));
            assert!(!world.operate_subway_lift(LiftAction::Exit));
            assert!(!world.step(1, 0));
            assert!(!world.use_stairs(true));
            assert_eq!(
                world.interact(platform.landing.point),
                ActionResult::OutOfReach
            );
            world.advance_time(WORLD_TICK * 3 + WORLD_TICK / 2);

            let moving = world.subway_lift_status(id).unwrap();
            assert_eq!(moving.phase, LiftPhase::Moving);
            assert_eq!(moving.destination, Some(0));
            assert!((platform_elevation..0.).contains(&moving.elevation_metres));
            let mut resumed = restore_exact(&world, seed == 42);
            assert_eq!(resumed.subway_lift_rider(), Some(id));
            assert_eq!(resumed.subway_lift_status(id), Some(moving));
            assert_eq!(resumed.player_level(), -2);
            assert_eq!(resumed.player(), platform.cab.point);

            let save = resumed.to_json().unwrap();
            let mut forged: serde_json::Value = serde_json::from_str(&save).unwrap();
            forged["player"] = serde_json::to_value(platform.landing.point).unwrap();
            assert!(matches!(
                resumed.restore_json(&forged.to_string()),
                Err(SaveError::InvalidSubwayLift(site)) if site == id
            ));

            for current in [&mut world, &mut resumed] {
                current.advance_time(WORLD_TICK * 3);
                assert_eq!(current.player_level(), 0);
                assert_eq!(current.player(), surface.cab.point);
                current.set_resident_presence(surface.landing, true);
                assert!(!current.operate_subway_lift(LiftAction::Exit));
                current.set_resident_presence(surface.landing, false);
                assert!(current.operate_subway_lift(LiftAction::Exit));
                assert_eq!(current.player(), surface.landing.point);
                assert_eq!(current.subway_lift_rider(), None);
            }
            assert_eq!(world.to_json().unwrap(), resumed.to_json().unwrap());
        }
    }
}
