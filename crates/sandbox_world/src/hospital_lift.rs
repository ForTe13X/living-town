//! Deterministic service-elevator calls, interlocks, and passenger custody.
use crate::{PlayerActivity, Sandbox, SaveError, WorldSource};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use worldgen::{Point, regional::HospitalLift, storeys::StoreyPosition};

const TICKS_PER_FLOOR: u64 = 3;
const CALL_DWELL: u64 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiftAction {
    Call,
    Board,
    Select(i8),
    Exit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LiftPhase {
    Closed,
    Open,
    Moving,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LiftStatus {
    pub hospital: Point,
    pub floor: i8,
    pub destination: Option<i8>,
    pub phase: LiftPhase,
    pub riding: bool,
    pub progress: f32,
    pub queued: Vec<i8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Travel {
    destination: i8,
    started: u64,
    due: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct LiftState {
    pub(crate) floor: i8,
    open: bool,
    travel: Option<Travel>,
    hold_until: Option<u64>,
    pub(crate) queued: VecDeque<i8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LiftSnapshot {
    floor: i8,
    open: bool,
    riding: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    travel: Option<Travel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hold_until: Option<u64>,
    #[serde(default, skip_serializing_if = "VecDeque::is_empty")]
    queued: VecDeque<i8>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LiftEdit {
    hospital: Point,
    state: LiftSnapshot,
}

fn travel_ticks(from: i8, to: i8) -> u64 {
    u64::from(from.abs_diff(to)) * TICKS_PER_FLOOR
}

impl LiftState {
    pub(crate) fn snapshot(&self, riding: bool) -> LiftSnapshot {
        LiftSnapshot {
            floor: self.floor,
            open: self.open,
            riding,
            travel: self.travel,
            hold_until: self.hold_until,
            queued: self.queued.clone(),
        }
    }

    pub(crate) fn from_snapshot(snapshot: LiftSnapshot) -> (Self, bool) {
        (
            Self {
                floor: snapshot.floor,
                open: snapshot.open,
                travel: snapshot.travel,
                hold_until: snapshot.hold_until,
                queued: snapshot.queued,
            },
            snapshot.riding,
        )
    }

    pub(crate) fn depart(&mut self, destination: i8, now: u64) -> bool {
        let Some(due) = now.checked_add(travel_ticks(self.floor, destination)) else {
            return false;
        };
        self.queued.retain(|&floor| floor != destination);
        self.open = false;
        self.hold_until = None;
        self.travel = Some(Travel {
            destination,
            started: now,
            due,
        });
        true
    }

    pub(crate) fn open_at(&mut self, riding: bool, now: u64) {
        self.open = true;
        self.hold_until = now
            .checked_add(CALL_DWELL)
            .filter(|_| !riding && !self.queued.is_empty());
        if !riding && self.hold_until.is_none() {
            self.queued.clear();
        }
    }

    pub(crate) fn call(&mut self, riding: bool, level: i8, now: u64) -> bool {
        if self.travel.is_none() && self.floor == level {
            self.open_at(riding, now);
        } else if self
            .travel
            .is_some_and(|travel| travel.destination == level)
            || self.queued.contains(&level)
        {
            return true;
        } else if self.travel.is_some() || self.hold_until.is_some() {
            self.queued.push_back(level);
        } else {
            return self.depart(level, now);
        }
        true
    }

    pub(crate) fn board(&mut self) {
        self.hold_until = None;
    }

    pub(crate) fn is_open_at(&self, level: i8) -> bool {
        self.open && self.floor == level
    }

    pub(crate) fn projection(&self, tick: u64, fraction: f32) -> (LiftPhase, f32, Option<i8>) {
        if let Some(travel) = self.travel {
            let elapsed = tick.saturating_sub(travel.started) as f32 + fraction;
            (
                LiftPhase::Moving,
                (elapsed / (travel.due - travel.started) as f32).clamp(0., 1.),
                Some(travel.destination),
            )
        } else if self.open {
            (LiftPhase::Open, 0., None)
        } else {
            (LiftPhase::Closed, 0., None)
        }
    }

    pub(crate) fn advance(&mut self, riding: bool, now: u64) -> Option<i8> {
        loop {
            if let Some(travel) = self.travel {
                if travel.due > now {
                    return None;
                }
                self.floor = travel.destination;
                self.travel = None;
                self.open_at(riding, travel.due);
                if riding {
                    return Some(self.floor);
                }
            }
            let at = self.hold_until.filter(|&until| until <= now)?;
            self.hold_until = None;
            let destination = self.queued.front().copied()?;
            if !self.depart(destination, at) {
                self.queued.clear();
                return None;
            }
        }
    }

    pub(crate) fn valid(&self, riding: bool, serves: impl Fn(i8) -> bool, now: u64) -> bool {
        let mut queued = BTreeSet::new();
        let queue_valid = self.queued.iter().all(|&level| {
            serves(level)
                && (self.travel.is_some() || level != self.floor)
                && self.travel.is_none_or(|travel| level != travel.destination)
                && queued.insert(level)
        });
        serves(self.floor)
            && queue_valid
            && if let Some(travel) = self.travel {
                !self.open
                    && self.hold_until.is_none()
                    && travel.destination != self.floor
                    && serves(travel.destination)
                    && travel.started <= now
                    && now < travel.due
                    && travel
                        .started
                        .checked_add(travel_ticks(self.floor, travel.destination))
                        == Some(travel.due)
            } else {
                (!riding || self.open)
                    && (self.hold_until.is_some()
                        == (self.open && !riding && !self.queued.is_empty()))
                    && (self.open || self.queued.is_empty())
                    && self
                        .hold_until
                        .is_none_or(|until| until > now && until - now <= CALL_DWELL)
            }
    }
}

impl Sandbox {
    fn hospital_lift_layout(&self, hospital: Point) -> Option<&HospitalLift> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        region.hospital_lift(hospital)
    }

    /// The installed car is closed at grade until its first call.
    pub fn hospital_lift_status(&self, hospital: Point) -> Option<LiftStatus> {
        self.hospital_lift_layout(hospital)?;
        let default = LiftState::default();
        let state = self.hospital_lifts.get(&hospital).unwrap_or(&default);
        let (phase, progress, destination) =
            state.projection(self.inhabitant_tick(), self.tick_fraction());
        Some(LiftStatus {
            hospital,
            phase,
            progress,
            destination,
            floor: state.floor,
            riding: self.hospital_lift_rider() == Some(hospital),
            queued: state.queued.iter().copied().collect(),
        })
    }

    pub fn hospital_lift_rider(&self) -> Option<Point> {
        match self.activity {
            PlayerActivity::HospitalLift(hospital) => Some(hospital),
            _ => None,
        }
    }

    /// The ordinary hall call is available at the registered landing only.
    pub fn nearby_hospital_lift(&self) -> Option<Point> {
        if let Some(hospital) = self.hospital_lift_rider() {
            return Some(hospital);
        }
        let hospital = self.active_building_plan()?.id;
        let landing = self
            .hospital_lift_layout(hospital)?
            .landing(self.player_level)?;
        (landing.landing == self.player).then_some(hospital)
    }

    pub fn operate_hospital_lift(&mut self, action: LiftAction) -> bool {
        let Some(hospital) = self.nearby_hospital_lift() else {
            return false;
        };
        let now = self.inhabitant_tick();
        let level = self.player_level;
        let mut state = self
            .hospital_lifts
            .get(&hospital)
            .cloned()
            .unwrap_or_default();
        let Some(lift) = self.hospital_lift_layout(hospital) else {
            return false;
        };
        let Some(landing) = lift.landing(level) else {
            return false;
        };
        let riding = self.hospital_lift_rider() == Some(hospital);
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
                let cab = landing.cab;
                state.board();
                self.activity = PlayerActivity::HospitalLift(hospital);
                self.player = cab;
            }
            LiftAction::Select(destination)
                if riding && state.open && state.floor != destination =>
            {
                if lift.landing(destination).is_none() || !state.depart(destination, now) {
                    return false;
                }
            }
            LiftAction::Exit if riding && state.is_open_at(level) => {
                let at = StoreyPosition {
                    point: landing.landing,
                    level,
                };
                if !self.is_walkable(at.point) || self.resident_at(at) {
                    return false;
                }
                self.activity = PlayerActivity::Free;
                state.open_at(false, now);
                self.player = at.point;
            }
            _ => return false,
        }
        self.hospital_lifts.insert(hospital, state);
        self.update_hall_sight(true);
        true
    }

    pub fn operate_hospital_lift_for(
        &mut self,
        agent: crate::agents::AgentId,
        hospital: Point,
        action: LiftAction,
    ) -> bool {
        if agent == crate::agents::AgentId(0) {
            return self.nearby_hospital_lift() == Some(hospital)
                && self.operate_hospital_lift(action);
        }
        let Some(k) = self.agents.get_kinematic(agent) else {
            return false;
        };
        let level = k.level;
        let agent_pt = Point::new(k.pos_x, k.pos_y);
        let now = self.inhabitant_tick();
        let Some(lift) = self.hospital_lift_layout(hospital) else {
            return false;
        };
        let Some(landing) = lift.landing(level) else {
            return false;
        };
        let landing_pt = landing.landing;
        let cab_pt = landing.cab;
        let mut state = self
            .hospital_lifts
            .get(&hospital)
            .cloned()
            .unwrap_or_default();
        let riding = self.npc_custody.hospital_lifts.get(&agent) == Some(&hospital);
        match action {
            LiftAction::Call if !riding && landing_pt == agent_pt => {
                if !state.call(false, level, now) {
                    return false;
                }
            }
            LiftAction::Board if !riding && state.is_open_at(level) && landing_pt == agent_pt => {
                state.board();
                self.npc_custody.hospital_lifts.insert(agent, hospital);
                if let Some(km) = self.agents.get_kinematic_mut(agent) {
                    km.pos_x = cab_pt.x;
                    km.pos_y = cab_pt.y;
                    km.flags |= crate::agents::FLAG_IN_TRANSIT;
                }
            }
            LiftAction::Select(destination)
                if riding && state.open && state.floor != destination =>
            {
                if lift.landing(destination).is_none() || !state.depart(destination, now) {
                    return false;
                }
            }
            LiftAction::Exit if riding && state.is_open_at(level) => {
                self.npc_custody.hospital_lifts.remove(&agent);
                state.open_at(false, now);
                if let Some(km) = self.agents.get_kinematic_mut(agent) {
                    km.pos_x = landing_pt.x;
                    km.pos_y = landing_pt.y;
                    km.flags &= !crate::agents::FLAG_IN_TRANSIT;
                }
            }
            _ => return false,
        }
        self.hospital_lifts.insert(hospital, state);
        true
    }

    pub(crate) fn advance_hospital_lifts(&mut self) {
        let now = self.inhabitant_tick();
        let rider = self.hospital_lift_rider();
        let mut arrival = None;
        let mut npc_arrivals = Vec::new();
        for (&hospital, state) in &mut self.hospital_lifts {
            let player_riding = rider == Some(hospital);
            let npc_riding = self
                .npc_custody
                .hospital_lifts
                .values()
                .any(|&h| h == hospital);
            if let Some(level) = state.advance(player_riding || npc_riding, now) {
                if player_riding {
                    arrival = Some((hospital, level));
                }
                if npc_riding {
                    npc_arrivals.push((hospital, level));
                }
            }
        }
        for (hospital, level) in npc_arrivals {
            if let Some(cab_pt) = self
                .hospital_lift_layout(hospital)
                .and_then(|lift| lift.landing(level))
                .map(|l| l.cab)
            {
                let riders: Vec<_> = self
                    .npc_custody
                    .hospital_lifts
                    .iter()
                    .filter_map(|(&id, &h)| (h == hospital).then_some(id))
                    .collect();
                for id in riders {
                    if let Some(km) = self.agents.get_kinematic_mut(id) {
                        km.pos_x = cab_pt.x;
                        km.pos_y = cab_pt.y;
                        km.level = level;
                    }
                }
            }
        }
        if let Some((hospital, level)) = arrival
            && let Some(landing) = self
                .hospital_lift_layout(hospital)
                .and_then(|lift| lift.landing(level))
        {
            self.player = landing.cab;
            self.player_level = level;
            self.update_hall_sight(true);
        }
    }

    pub(crate) fn hospital_lift_edits(&self) -> Vec<LiftEdit> {
        let rider = self.hospital_lift_rider();
        self.hospital_lifts
            .iter()
            .map(|(&hospital, state)| LiftEdit {
                hospital,
                state: state.snapshot(rider == Some(hospital)),
            })
            .collect()
    }

    pub(crate) fn restore_hospital_lifts(
        &mut self,
        edits: Vec<LiftEdit>,
        position: StoreyPosition,
        now: u64,
        occupied: bool,
    ) -> Result<bool, SaveError> {
        let mut sites = BTreeMap::new();
        let mut rider_door = None;
        for edit in edits {
            let invalid = SaveError::InvalidHospitalLift(edit.hospital);
            let lift = self.hospital_lift_layout(edit.hospital).ok_or(invalid)?;
            let (state, riding) = LiftState::from_snapshot(edit.state);
            if !state.valid(riding, |floor| lift.landing(floor).is_some(), now)
                || sites.contains_key(&edit.hospital)
            {
                return Err(SaveError::InvalidHospitalLift(edit.hospital));
            }
            if riding {
                let landing = lift.landing(state.floor).unwrap();
                if occupied
                    || !self.activity.is_free()
                    || rider_door.is_some()
                    || position.level != state.floor
                    || position.point != landing.cab
                {
                    return Err(SaveError::InvalidHospitalLift(edit.hospital));
                }
                rider_door = Some((edit.hospital, landing.landing));
            }
            sites.insert(edit.hospital, state);
        }
        if let Some((hospital, door)) = rider_door {
            if !self.restore_position(StoreyPosition {
                point: door,
                level: position.level,
            }) {
                return Err(SaveError::InvalidHospitalLift(hospital));
            }
            self.player = position.point;
            self.activity = PlayerActivity::HospitalLift(hospital);
        }
        self.hospital_lifts = sites;
        Ok(rider_door.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_call_arrives_first_and_batched_time_preserves_dwell_and_order() {
        let mut car = LiftState::default();
        assert!(car.depart(3, 4));
        car.queued.extend([1, 0]);
        assert_eq!(car.advance(false, 13), None);
        assert_eq!(car.floor, 3);
        assert!(car.open);
        assert_eq!(car.hold_until, Some(16));
        let mut batched = car.clone();
        for time in 14..=30 {
            car.advance(false, time);
        }
        batched.advance(false, 30);
        assert_eq!(car, batched);
        assert_eq!(car.floor, 0);
        assert!(car.open && car.queued.is_empty() && car.travel.is_none());
    }
}
