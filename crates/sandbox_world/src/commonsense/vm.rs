//! Postfix predicate bytecode compiler & stack-allocated evaluator (zero heap alloc at eval time).
#![warn(clippy::unwrap_used)]

use super::traits::{ActionClass, GarmentTraits, ObjectTraits, SpaceTraits};
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;

/// Runtime enforcement posture for the single assemblage entry gate (Report 12 §8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GateMode {
    /// Phase P0: observe and emit violations without mutating simulation state.
    #[default]
    AuditOnly,
    /// Cutscenes / choreography: allow intended beat when valid, else route through top repair.
    AuditAndRepair,
    /// Production simulation: reject unrepaired Layer 1 violations.
    Enforce,
    /// Headless CI tests: fail fast on any unrepaired invariant violation.
    StrictTest,
}

/// Hard-invariant stratum; `EmergencyInterrupt` may relax `SocialStrict` only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AxiomTier {
    Physical,
    Custody,
    Spatial,
    SocialStrict,
}

/// Compact runtime predicate snapshot evaluated against compiled `PredOp` bytecode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EvalInput<'a> {
    pub action: &'a str,
    pub action_class: ActionClass,
    pub action_is_stationary: bool,
    pub object_or_media: ObjectTraits,
    pub space: SpaceTraits,
    pub garment: GarmentTraits,
    pub temp_c_tenths: i16,
    pub minute_of_day: u16,
    pub weather_precipitating: bool,
    pub space_occupied_by_other: bool,
    pub actor_seated: bool,
    pub actor_lying: bool,
    pub actor_moving: bool,
    pub actor_riding: bool,
    pub actor_on_shift: bool,
    pub actor_has_media: bool,
    pub actor_carrying_visible_bag: bool,
    pub actor_wet: bool,
    pub emergency_active: bool,
    pub actor_is_youth: bool,
    pub actor_is_retiree: bool,
    pub has_household_bond: bool,
    pub has_friend_present: bool,
    pub venue_open_now: bool,
    pub school_in_session: bool,
}

/// Packed bit positions returned by `EvalInput::flag_bits` for branchless/SIMD matching.
pub mod flag_bits {
    pub const WEATHER_PRECIPITATING: u16 = 1 << 0;
    pub const SPACE_OCCUPIED_BY_OTHER: u16 = 1 << 1;
    pub const ACTION_IS_STATIONARY: u16 = 1 << 2;
    pub const ACTOR_SEATED: u16 = 1 << 3;
    pub const ACTOR_LYING: u16 = 1 << 4;
    pub const ACTOR_MOVING: u16 = 1 << 5;
    pub const ACTOR_RIDING: u16 = 1 << 6;
    pub const ACTOR_ON_SHIFT: u16 = 1 << 7;
    pub const ACTOR_HAS_MEDIA: u16 = 1 << 8;
    pub const ACTOR_CARRYING_VISIBLE_BAG: u16 = 1 << 9;
    pub const ACTOR_WET: u16 = 1 << 10;
    pub const NIGHT_SLEEP_WINDOW: u16 = 1 << 11;
}

impl EvalInput<'_> {
    /// Pack all 12 runtime boolean predicates into one dense `u16` mask without branching.
    #[inline(always)]
    pub fn flag_bits(&self) -> u16 {
        let night = !(6 * 60..22 * 60 + 30).contains(&self.minute_of_day);
        u16::from(self.weather_precipitating)
            | (u16::from(self.space_occupied_by_other) << 1)
            | (u16::from(self.action_is_stationary) << 2)
            | (u16::from(self.actor_seated) << 3)
            | (u16::from(self.actor_lying) << 4)
            | (u16::from(self.actor_moving) << 5)
            | (u16::from(self.actor_riding) << 6)
            | (u16::from(self.actor_on_shift) << 7)
            | (u16::from(self.actor_has_media) << 8)
            | (u16::from(self.actor_carrying_visible_bag) << 9)
            | (u16::from(self.actor_wet) << 10)
            | (u16::from(night) << 11)
    }

    /// Pack the 6 Report 16 `v8d` demographic/social/temporal booleans without widening `flag_bits`.
    #[inline(always)]
    pub fn social_flag_bits(&self) -> u8 {
        u8::from(self.actor_is_youth)
            | (u8::from(self.actor_is_retiree) << 1)
            | (u8::from(self.has_household_bond) << 2)
            | (u8::from(self.has_friend_present) << 3)
            | (u8::from(self.venue_open_now) << 4)
            | (u8::from(self.school_in_session) << 5)
    }
}

/// Declarative boolean AST parsed from `commonsense_v1.json` and lowered to `Vec<PredOp>`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleExpr {
    All(Vec<RuleExpr>),
    Any(Vec<RuleExpr>),
    Not(Box<RuleExpr>),
    ObjectOrMediaHas(String),
    SpaceHas(String),
    GarmentHas(String),
    ActionClass(ActionClass),
    ActionIs(String),
    TempBelowC(i16),
    WeatherPrecipitating,
    SpaceOccupiedByOther,
    ActionIsStationary,
    ActorSeated,
    ActorLying,
    ActorMoving,
    ActorRiding,
    ActorOnShift,
    ActorHasMedia,
    ActorCarryingVisibleBag,
    ActorWet,
    NightSleepWindow,
    ActorIsYouth,
    ActorIsRetiree,
    HasHouseholdBond,
    HasFriendPresent,
    VenueOpenNow,
    SchoolInSession,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PredOp {
    And,
    Or,
    Not,
    PushConst(bool),
    ObjectOrMediaHas(u64),
    SpaceHas(u64),
    GarmentHas(u32),
    ActionClass(ActionClass),
    ActionIs(String),
    TempBelowTenths(i16),
    WeatherPrecipitating,
    SpaceOccupiedByOther,
    ActionIsStationary,
    ActorSeated,
    ActorLying,
    ActorMoving,
    ActorRiding,
    ActorOnShift,
    ActorHasMedia,
    ActorCarryingVisibleBag,
    ActorWet,
    NightSleepWindow,
    ActorIsYouth,
    ActorIsRetiree,
    HasHouseholdBond,
    HasFriendPresent,
    VenueOpenNow,
    SchoolInSession,
}

/// Flat compiled postfix predicate program.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompiledPred {
    ops: Vec<PredOp>,
}

impl CompiledPred {
    pub fn compile(expr: &RuleExpr) -> Result<Self, String> {
        let mut ops = Vec::new();
        emit(expr, &mut ops)?;
        Ok(Self { ops })
    }

    /// Evaluate without allocating; malformed empty stack safely returns `false`.
    pub fn eval(&self, input: &EvalInput<'_>) -> bool {
        let mut stack: SmallVec<[bool; 32]> = SmallVec::new();
        for op in &self.ops {
            let val = match op {
                PredOp::And => {
                    let (Some(b), Some(a)) = (stack.pop(), stack.pop()) else {
                        return false;
                    };
                    a && b
                }
                PredOp::Or => {
                    let (Some(b), Some(a)) = (stack.pop(), stack.pop()) else {
                        return false;
                    };
                    a || b
                }
                PredOp::Not => {
                    let Some(a) = stack.pop() else {
                        return false;
                    };
                    !a
                }
                PredOp::PushConst(v) => *v,
                PredOp::ObjectOrMediaHas(bits) => input.object_or_media.has(*bits),
                PredOp::SpaceHas(bits) => input.space.has(*bits),
                PredOp::GarmentHas(bits) => input.garment.has(*bits),
                PredOp::ActionClass(cls) => input.action_class == *cls,
                PredOp::ActionIs(name) => input.action == name,
                PredOp::TempBelowTenths(t) => input.temp_c_tenths < *t,
                PredOp::WeatherPrecipitating => input.weather_precipitating,
                PredOp::SpaceOccupiedByOther => input.space_occupied_by_other,
                PredOp::ActionIsStationary => input.action_is_stationary,
                PredOp::ActorSeated => input.actor_seated,
                PredOp::ActorLying => input.actor_lying,
                PredOp::ActorMoving => input.actor_moving,
                PredOp::ActorRiding => input.actor_riding,
                PredOp::ActorOnShift => input.actor_on_shift,
                PredOp::ActorHasMedia => input.actor_has_media,
                PredOp::ActorCarryingVisibleBag => input.actor_carrying_visible_bag,
                PredOp::ActorWet => input.actor_wet,
                PredOp::NightSleepWindow => !(6 * 60..22 * 60 + 30).contains(&input.minute_of_day),
                PredOp::ActorIsYouth => input.actor_is_youth,
                PredOp::ActorIsRetiree => input.actor_is_retiree,
                PredOp::HasHouseholdBond => input.has_household_bond,
                PredOp::HasFriendPresent => input.has_friend_present,
                PredOp::VenueOpenNow => input.venue_open_now,
                PredOp::SchoolInSession => input.school_in_session,
            };
            stack.push(val);
        }
        stack.pop().unwrap_or(false)
    }
}

fn emit(expr: &RuleExpr, out: &mut Vec<PredOp>) -> Result<(), String> {
    match expr {
        RuleExpr::All(list) => {
            if list.is_empty() {
                out.push(PredOp::PushConst(true));
                return Ok(());
            }
            emit(&list[0], out)?;
            for item in &list[1..] {
                emit(item, out)?;
                out.push(PredOp::And);
            }
        }
        RuleExpr::Any(list) => {
            if list.is_empty() {
                out.push(PredOp::PushConst(false));
                return Ok(());
            }
            emit(&list[0], out)?;
            for item in &list[1..] {
                emit(item, out)?;
                out.push(PredOp::Or);
            }
        }
        RuleExpr::Not(inner) => {
            emit(inner, out)?;
            out.push(PredOp::Not);
        }
        RuleExpr::ObjectOrMediaHas(name) => {
            let bit = ObjectTraits::from_name(name)
                .ok_or_else(|| format!("unknown ObjectTraits flag: {name}"))?;
            out.push(PredOp::ObjectOrMediaHas(bit));
        }
        RuleExpr::SpaceHas(name) => {
            let bit = SpaceTraits::from_name(name)
                .ok_or_else(|| format!("unknown SpaceTraits flag: {name}"))?;
            out.push(PredOp::SpaceHas(bit));
        }
        RuleExpr::GarmentHas(name) => {
            let bit = GarmentTraits::from_name(name)
                .ok_or_else(|| format!("unknown GarmentTraits flag: {name}"))?;
            out.push(PredOp::GarmentHas(bit));
        }
        RuleExpr::ActionClass(cls) => out.push(PredOp::ActionClass(*cls)),
        RuleExpr::ActionIs(name) => out.push(PredOp::ActionIs(name.clone())),
        RuleExpr::TempBelowC(c) => out.push(PredOp::TempBelowTenths(c.saturating_mul(10))),
        RuleExpr::WeatherPrecipitating => out.push(PredOp::WeatherPrecipitating),
        RuleExpr::SpaceOccupiedByOther => out.push(PredOp::SpaceOccupiedByOther),
        RuleExpr::ActionIsStationary => out.push(PredOp::ActionIsStationary),
        RuleExpr::ActorSeated => out.push(PredOp::ActorSeated),
        RuleExpr::ActorLying => out.push(PredOp::ActorLying),
        RuleExpr::ActorMoving => out.push(PredOp::ActorMoving),
        RuleExpr::ActorRiding => out.push(PredOp::ActorRiding),
        RuleExpr::ActorOnShift => out.push(PredOp::ActorOnShift),
        RuleExpr::ActorHasMedia => out.push(PredOp::ActorHasMedia),
        RuleExpr::ActorCarryingVisibleBag => out.push(PredOp::ActorCarryingVisibleBag),
        RuleExpr::ActorWet => out.push(PredOp::ActorWet),
        RuleExpr::NightSleepWindow => out.push(PredOp::NightSleepWindow),
        RuleExpr::ActorIsYouth => out.push(PredOp::ActorIsYouth),
        RuleExpr::ActorIsRetiree => out.push(PredOp::ActorIsRetiree),
        RuleExpr::HasHouseholdBond => out.push(PredOp::HasHouseholdBond),
        RuleExpr::HasFriendPresent => out.push(PredOp::HasFriendPresent),
        RuleExpr::VenueOpenNow => out.push(PredOp::VenueOpenNow),
        RuleExpr::SchoolInSession => out.push(PredOp::SchoolInSession),
    }
    Ok(())
}
