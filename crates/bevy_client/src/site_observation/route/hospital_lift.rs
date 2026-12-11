use super::{Expedition, Itinerary, Position, Value, json, player};
use sandbox_world::{
    Sandbox,
    hospital_lift::{LiftAction, LiftPhase, LiftStatus},
};
use serde::Deserialize;
use worldgen::Point;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Input {
    Call,
    Board,
    Select,
    Exit,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Phase {
    Closed,
    Open,
    Moving,
}

impl From<LiftPhase> for Phase {
    fn from(phase: LiftPhase) -> Self {
        match phase {
            LiftPhase::Closed => Self::Closed,
            LiftPhase::Open => Self::Open,
            LiftPhase::Moving => Self::Moving,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Expected {
    phase: Phase,
    floor: i8,
    destination: Option<i8>,
    riding: bool,
    at: Position,
    minimum_progress: Option<f32>,
    queued_floor: Option<i8>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    pub(super) hospital: Point,
    action: Option<Input>,
    select: Option<i8>,
    expect: Expected,
}

impl Watch {
    pub(super) fn valid_at(self, at: Position) -> bool {
        self.hospital.in_bounds()
            && at.level >= 0
            && self.expect.at.point.in_bounds()
            && self.expect.at.level >= 0
            && self.expect.floor >= 0
            && self.expect.destination.is_none_or(|level| level >= 0)
            && self.expect.queued_floor.is_none_or(|level| level >= 0)
            && self.expect.minimum_progress.is_none_or(|progress| {
                self.expect.phase == Phase::Moving && (0. ..1.).contains(&progress)
            })
            && match (self.action, self.select) {
                (Some(Input::Select), Some(level)) => level >= 0 && level != at.level,
                (Some(Input::Select), None) | (_, Some(_)) => false,
                (_, None) => true,
            }
    }

    pub(super) fn follows(self, here: Position, sent: bool) -> bool {
        sent || (self.action.is_none() && here == self.expect.at)
    }

    fn input(self) -> Option<LiftAction> {
        Some(match self.action? {
            Input::Call => LiftAction::Call,
            Input::Board => LiftAction::Board,
            Input::Select => LiftAction::Select(self.select?),
            Input::Exit => LiftAction::Exit,
        })
    }

    pub(super) fn observe(
        self,
        visit: &mut Itinerary,
        exp: &mut Expedition,
        here: Position,
        since: f32,
    ) -> Result<Option<Value>, String> {
        let Some((matched, state)) = self.sample(&exp.world, here) else {
            return Err(format!("no fitted hospital lift at {:?}", self.hospital));
        };
        let tick = exp.world.inhabitant_tick();
        if visit.elapsed - since > 90. {
            return Err(format!(
                "timed out at tick {tick}: {self:?}, current {state}"
            ));
        }
        if let Some(input) = self.input().filter(|_| !visit.action_sent) {
            if exp.step_cooldown > 0.0 {
                return Ok(None);
            }
            let label = format!("{input:?}");
            let accepted = crate::operate_hospital_lift(exp, input);
            visit
                .events
                .push(json!({"event":"hospital_lift_action", "input":label,
                "accepted":accepted, "time":visit.elapsed, "tick":tick, "from":here,
                "to":player(&exp.world), "before":state}));
            if !accepted {
                return Err(format!("{label} was rejected: {state}"));
            }
            visit.action_sent = true;
            return Ok(None);
        }
        Ok(matched.then_some(state))
    }

    fn sample(self, world: &Sandbox, here: Position) -> Option<(bool, Value)> {
        let status: LiftStatus = world.hospital_lift_status(self.hospital)?;
        let phase = Phase::from(status.phase);
        let matched = self.expect.phase == phase
            && self.expect.floor == status.floor
            && self.expect.destination == status.destination
            && self.expect.riding == status.riding
            && self.expect.at == here
            && self
                .expect
                .minimum_progress
                .is_none_or(|minimum| status.progress >= minimum)
            && self
                .expect
                .queued_floor
                .is_none_or(|level| status.queued.contains(&level));
        let state = json!({
            "hospital": self.hospital,
            "at": here,
            "floor": status.floor,
            "destination": status.destination,
            "phase": match phase {
                Phase::Closed => "closed",
                Phase::Open => "open",
                Phase::Moving => "moving",
            },
            "riding": status.riding,
            "progress": status.progress,
            "queued": status.queued,
        });
        Some((matched, state))
    }
}
