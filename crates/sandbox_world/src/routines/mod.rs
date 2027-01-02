//! R2/Wave-5 Full Life-Cycle Daily Routines (`atomic`, `procedures`, `chains`, `player_parity`)
//! integrated with `AgentStore`, `CharacterDrivesPacked`, `WorldClock`, `NeedsPacked`,
//! live `UtilityScorer` + `HtnPlanner` + `DesiringMachine` + `AffordanceRegistry`,
//! closed-loop economy/toiletry/dining/entertainment ledgers, `WorkBuffer` conservation,
//! zero-teleport `TierSim` trajectories, and Tier 0 <-> 1 <-> 2 transitions.

#![warn(clippy::unwrap_used)]

mod admission;
mod approach;
pub mod atomic;
mod attendance;
pub mod chains;
mod fixture_use;
mod garment;
pub use fixture_use::{FixtureUse, WashOutlet};
mod circuit;
pub use circuit::AgentCircadianCircuit;
mod commute;
mod employment;
mod hygiene;
mod interval;
mod journey;
mod kitchen;
pub use kitchen::MealTask;
pub mod player_parity;
pub mod procedures;
mod provisions;
mod residence;
mod schedule;
mod space;
mod stops;
pub use space::FloorSpan;
#[cfg(test)]
mod test_visit;
mod venues;
mod visits;
pub use employment::WorkSession;
pub use venues::VenueDirectory;

pub use player_parity::{
    InspectedAgentLiveSnapshot, PlayerFixtureActionKind, PlayerFixtureActionOutcome,
    PlayerUsableFixture, work_role_code,
};

use crate::actions::ActionRejectReason;
use crate::agents::{
    AgentId, FLAG_ALIVE, FLAG_IN_TRANSIT, FLAG_SEATED, FLAG_SLEEPING, TrajectorySample, WorkOrder,
    atomic_code, venue_tag,
};
use crate::ai::affordances::AffordanceKind;
use crate::ai::traits::Traits;
use crate::ai::utility::{
    AiGoal, EntertainmentVenue, LeisureActivity, UtilityContext, UtilityProfileExt, UtilityScorer,
};
use crate::ai::{OpenVenueAvailability, evaluate_agent_desire};
use crate::economy::FacilityRole;
use crate::households::AgeBracket;
use crate::interaction_fx::{InteractionVerb, SkuInteractionEvent};
use crate::needs::{CharacterDrivesPacked, ConditionFlags, ConditionTriggerContext, DesireTag};
use crate::ontology::{ActorObjectAssemblage, AssemblageObject, IcatusDivision, IsicSection};
use crate::stock::ItemKind;
use crate::{Sandbox, WeatherKind, WorldSource};
use atomic::{
    ActiveAtomic, AgentMediaState, AtomicKind, ClothingState, InterruptPolicy, MediaChannel,
    atomic_spec, default_target, refund_work_buffer_to_agent, reserve_inputs_for_agent,
};
use chains::{DailyActionChain, LifeCycleStage};
use procedures::{ProcedureCondition, ProcedureStep, RoutineProcedure};
use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use worldgen::{Point, storeys::StoreyPosition};

fn settles_on_completion(kind: AtomicKind) -> bool {
    hygiene::bathroom(kind)
        || matches!(
            kind,
            AtomicKind::Kitchen(_)
                | AtomicKind::WarmUp
                | AtomicKind::WashGarment
                | AtomicKind::Sleep
        )
}

// Keep a stalled action's claim briefly past its scheduled completion.
// This margin is for recovery and does not extend the expected service time.
const SERVICE_CLAIM_GRACE_TICKS: u64 = 4;

pub(crate) const GROCERY_WALK_RANGE: u32 = 240;
// Walking to the shops for relief requires food that can be eaten on arrival.
const SHOP_GROCERY_ITEMS: [ItemKind; 10] = [
    ItemKind::Bread,
    ItemKind::Milk,
    ItemKind::Apple,
    ItemKind::SaladGreens,
    ItemKind::ConvenienceSandwich,
    ItemKind::PastryBox,
    ItemKind::Ham,
    ItemKind::Orange,
    ItemKind::Preserves,
    ItemKind::PreparedBreakfast,
];

const SHOP_TOILETRY_ITEMS: [ItemKind; 4] = [
    ItemKind::BlankPaper,
    ItemKind::Soap,
    ItemKind::Shampoo,
    ItemKind::Detergent,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UtilityDistrictState {
    pub power_on: bool,
    pub water_on: bool,
}

impl Default for UtilityDistrictState {
    fn default() -> Self {
        Self {
            power_on: true,
            water_on: true,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AgentRoutineState {
    pub chain: Option<DailyActionChain>,
    pub active_procedure: Option<RoutineProcedure>,
    pub active_atomic: Option<ActiveAtomic>,
    pub media: AgentMediaState,
    pub clothing: ClothingState,
    pub alarm_minute: Option<u16>,
    pub completed_stages_today: Vec<LifeCycleStage>,
    pub workday_blocks_completed: u8,
    pub sleeping: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub third_place: Option<Point>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claimed_affordance: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    occupied_span: Option<FloorSpan>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_goal: Option<AiGoal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_venue_target: Option<Point>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    active_visit: Option<visits::Visit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    active_shift: Option<employment::Shift>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    first_shift_end: Option<u64>,
    #[serde(default)]
    pub pending_wash_hands: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carried_purchase: Option<(ItemKind, u16)>,
    #[serde(default)]
    pub last_trajectory_tick: u64,
    #[serde(default)]
    pub last_trajectory_tile: [i32; 2],
    #[serde(default)]
    pub last_trajectory_atomic: u8,
    #[serde(default)]
    pub last_trajectory_venue: u8,
    #[serde(default)]
    pub toiletry_uses: u32,
    #[serde(default)]
    pub entertainment_visits: u32,
    #[serde(default)]
    pub work_shifts_completed: u32,
    #[serde(default)]
    pub pantry_restocks: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_player_fixture: Option<PlayerFixtureActionKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_lunch_day: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_breakfast_day: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_shower_day: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_admission_day: Option<u32>,
    /// Entry rights held on `last_admission_day`. A resident's choice to
    /// go out once per day is separate from the set of venues already paid.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    admitted_sites: Vec<Point>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub committed_restroom: Option<StoreyPosition>,
    #[serde(default)]
    pub last_stair_transition_tick: u64,
    #[serde(default)]
    pub last_shop_tick: u64,
    #[serde(default)]
    pub restroom_blocked_ticks: u16,
    #[serde(default)]
    pub last_sidestep_tile: [i32; 2],
    #[serde(default)]
    pub school_sessions_completed: u32,
    #[serde(default)]
    pub clinic_visits_completed: u32,
    #[serde(default)]
    pub laundry_washes_completed: u32,
    #[serde(default)]
    pub apparel_purchases_completed: u32,
    #[serde(default)]
    pub restrooms_cleaned: u32,
    #[serde(default)]
    pub utilities_repaired: u32,
    #[serde(default)]
    pub transit_stall_ticks: u16,
    #[serde(default)]
    pub last_stall_check_tile: [i32; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked_venue_until: Option<(Point, u64)>,
    #[serde(default)]
    pub last_laundry_tick: u64,
    #[serde(default)]
    pub last_apparel_tick: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_stage_reset_day: Option<u32>,
    #[serde(default)]
    pub goal_hold_until: u64,
    #[serde(default)]
    pub last_warmth_tick: u64,
    #[serde(default)]
    pub vehicle_board_cooldown_until: u64,
    #[serde(skip)]
    pub blocked_venues_recent: Vec<(Point, u64)>,
    #[serde(skip)]
    pub best_restroom_progress: Option<(Point, u32)>,
}

impl AgentRoutineState {
    pub(crate) fn record_blocked_venue(&mut self, pt: Point, until: u64, now_tick: u64) {
        self.blocked_venue_until = Some((pt, until));
        self.blocked_venues_recent
            .retain(|&(p, u)| now_tick < u && p != pt);
        if self.blocked_venues_recent.len() >= 16 {
            self.blocked_venues_recent.remove(0);
        }
        self.blocked_venues_recent.push((pt, until));
    }

    pub(crate) fn collect_active_blocked_venues(&self, now_tick: u64) -> SmallVec<[Point; 16]> {
        let mut out: SmallVec<[Point; 16]> = SmallVec::new();
        if let Some((bp, until)) = self.blocked_venue_until
            && now_tick < until
        {
            out.push(bp);
        }
        for &(bp, until) in &self.blocked_venues_recent {
            if now_tick < until && !out.contains(&bp) {
                out.push(bp);
            }
        }
        out
    }
}

#[derive(Clone, Debug, Default)]
pub struct RoutineWorldState {
    pub utilities: UtilityDistrictState,
    pub agents: FxHashMap<AgentId, AgentRoutineState>,
    pub circuits: FxHashMap<AgentId, AgentCircadianCircuit>,
    venue_stops: FxHashMap<(Point, Option<AiGoal>), stops::VenueStops>,
    // A transient preference for the visible product. Never a reservation.
    shelf_selection: Option<(AgentId, StoreyPosition, ItemKind)>,
    control_selection: Option<(AgentId, StoreyPosition, PlayerUsableFixture)>,
    pub(crate) home_leases: FxHashMap<StoreyPosition, crate::housing::HomeLease>,
    pub venues: VenueDirectory,
    pub(crate) unit_index: crate::housing::UnitIndex,
    pub facility_roles: FxHashMap<Point, FacilityRole>,
    pub opened_interior_floors: FxHashSet<(Point, i8)>,
    pub opened_home_floors: FxHashSet<(Point, i8)>,
    pub(crate) journeys: FxHashMap<AgentId, journey::Journey>,
    drives: FxHashMap<AgentId, commute::DriveLeg>,
    dispatch: employment::callout::Dispatch,
    walking_costs: Option<crate::walkability::WalkingCosts>,
    stationary: FxHashSet<StoreyPosition>,
    uses: FxHashMap<StoreyPosition, AgentId>,
    pub last_utility_fault_tick: u64,
}

fn is_indoor_only_atomic_kind(kind: AtomicKind) -> bool {
    matches!(
        kind,
        AtomicKind::UseToilet
            | AtomicKind::TakeShower
            | AtomicKind::MakeCoffeeElectric
            | AtomicKind::MakeCoffeeMokaPot
            | AtomicKind::PrepareBreakfast
            | AtomicKind::Kitchen(_)
            | AtomicKind::PrepareBreakfastVariant(_)
            | AtomicKind::ChangeClothes
            | AtomicKind::BrushTeeth
            | AtomicKind::WashHands
            | AtomicKind::WashGarment
            | AtomicKind::Sleep
    )
}

impl Sandbox {
    pub fn utility_power_available(&self) -> bool {
        self.routines.utilities.power_on
    }

    pub fn utility_water_available(&self) -> bool {
        self.routines.utilities.water_on
    }

    pub fn agent_power_available(&self, agent: AgentId) -> bool {
        self.building_has_power(self.agent_position(agent).point)
    }

    pub fn agent_water_available(&self, agent: AgentId) -> bool {
        self.building_has_water(self.agent_position(agent).point)
    }

    pub fn set_district_utilities(&mut self, power_on: bool, water_on: bool) {
        self.routines.utilities.power_on = power_on;
        self.routines.utilities.water_on = water_on;
        if !power_on || !water_on {
            self.interrupt_unserved_actions();
        }
    }

    pub fn agent_routine(&self, agent: AgentId) -> Option<&AgentRoutineState> {
        self.routines.agents.get(&agent)
    }

    pub fn assign_daily_chain(&mut self, agent: AgentId, chain: DailyActionChain) {
        self.routines.circuits.remove(&agent);
        let state = self.routines.agents.entry(agent).or_default();
        state.alarm_minute = Some(chain.alarm_minute);
        state.chain = Some(chain);
    }

    pub fn init_seeded_daily_chain(
        &mut self,
        agent: AgentId,
        home: Point,
        workplace: Option<Point>,
    ) {
        let stable_id = self
            .agents
            .get_warm(agent)
            .map_or(u64::from(agent.0), |w| w.stable_id);
        let needs = self.agents.needs_of(agent);
        let flags = self.agents.conditions_of(agent);
        let traits = Traits::from_stable_id(stable_id);
        let cold_or_wet = self.weather().ambient_temp_c_tenths < 80
            || flags.has(ConditionFlags::COLD)
            || flags.has(ConditionFlags::WET);
        let chain =
            DailyActionChain::seeded(stable_id, home, workplace, needs, traits, cold_or_wet);
        self.assign_daily_chain(agent, chain);
    }

    pub fn start_agent_media(&mut self, agent: AgentId, channel: MediaChannel) -> bool {
        if let Some(state) = self.routines.agents.get(&agent)
            && let Some(active) = &state.active_atomic
            && !active.allows_concurrent_media
        {
            return false;
        }
        let state = self.routines.agents.entry(agent).or_default();
        state.media.start(channel);
        true
    }

    pub fn stop_agent_media(&mut self, agent: AgentId) {
        if let Some(state) = self.routines.agents.get_mut(&agent) {
            state.media.stop();
        }
    }

    /// Stock follows the room in use. Household dispensers live at
    /// their pantry address even when two units share a front door.
    fn washroom_stock(&self, id: AgentId, claimed_site: Option<Point>) -> Point {
        let here = self.agent_position(id);
        if let Some(hh) = self.household_of(id)
            && self.resident_at_home(id, here)
            && claimed_site.is_none_or(|site| site == hh.building)
        {
            return hh.home.point;
        }
        claimed_site.unwrap_or(here.point)
    }

    fn release_agent_affordance_claim(&mut self, agent: AgentId) {
        self.release_span(agent);
        if let Some(st) = self.routines.agents.get_mut(&agent)
            && let Some(key) = st.claimed_affordance.take()
        {
            self.ai_state.affordances.release_affordance(agent, key);
        }
    }

    /// Start an `AtomicAction`, reserving inputs into `WorkBuffer` and rejecting overlapping actions.
    pub fn start_agent_atomic(
        &mut self,
        agent: AgentId,
        kind: AtomicKind,
    ) -> Result<(), ActionRejectReason> {
        self.start_agent_atomic_with_code(agent, kind, None)
    }

    /// Start an `AtomicAction` with an optional specialized `atomic_code::*` override for
    /// role-authentic labor & civic/service postures (`CLEAN_RESTROOM`, `TREAT_PATIENT`,
    /// `REPAIR_UTILITY`, `RESTOCK_SHELF`, `COOK_STOVE`, `DISPATCH_FREIGHT`, `ATTEND_SCHOOL`, etc.).
    pub fn start_agent_atomic_with_code(
        &mut self,
        agent: AgentId,
        kind: AtomicKind,
        code_override: Option<u8>,
    ) -> Result<(), ActionRejectReason> {
        let is_protag = self.is_active_protagonist(agent);
        if is_protag && !self.agents.is_alive(agent) {
            self.ensure_player_agent();
        } else if !self.agents.is_alive(agent) {
            return Err(ActionRejectReason::InvalidAgent);
        }

        if let Some(state) = self.routines.agents.get(&agent)
            && state.active_atomic.is_some()
        {
            return Err(ActionRejectReason::OverlappingAction);
        }

        if code_override == Some(atomic_code::DO_LAUNDRY)
            || kind == AtomicKind::WashGarment && code_override.is_some()
        {
            return Err(ActionRejectReason::NotAllowed);
        }
        let now = self.inhabitant_tick();
        let visit = self.begin_visit(agent, kind, code_override)?;
        let binding = if let Some(v) = visit {
            self.visit_binding(agent, v, now)?
        } else {
            None
        };
        // A resident may have wanted to read or play at home. At a venue
        // the installed seat or machine determines the action and utilities.
        let kind = if visit.is_some_and(|v| {
            matches!(
                v.goal,
                AiGoal::SeekEntertainment(_) | AiGoal::Socialize | AiGoal::EveningLeisure(_)
            )
        }) {
            binding
                .and_then(|(id, _)| self.ai_state.affordances.get(id))
                .and_then(|ad| admission::seat_activity(ad.kind))
                .unwrap_or(kind)
        } else {
            kind
        };
        if matches!(kind, AtomicKind::WatchShow | AtomicKind::SitQuietly) && binding.is_none() {
            return Err(ActionRejectReason::Unavailable);
        }
        let spec = atomic_spec(kind);
        let kitchen = matches!(kind, AtomicKind::Kitchen(_));
        if kitchen && code_override.is_some() {
            return Err(ActionRejectReason::NotAllowed);
        }
        if !kitchen && spec.requires_power && !self.agent_power_available(agent) {
            return Err(ActionRejectReason::Unavailable);
        }
        let shift = self.begin_shift(agent, kind, code_override)?;
        let code_override = shift.map(|s| s.code).or(code_override);
        let mut service = if let Some(s) = shift {
            self.shift_binding(agent, s, now)?
        } else if visit.is_some() {
            binding
        } else {
            spec.required_affordance
                .map(|kind| self.available_service(agent, kind, now))
                .transpose()?
                .flatten()
        };
        if let AtomicKind::Kitchen(task) = kind {
            let ad = service
                .and_then(|(key, _)| self.ai_affordances().get(key))
                .ok_or(ActionRejectReason::Unavailable)?;
            if !self.meal_supplied(agent, self.agent_position(agent), ad.building, ad.at, task)
                || (spec.requires_water || ad.requires_water)
                    && !self.building_has_water(ad.building)
                || (spec.requires_power || ad.requires_power)
                    && !self.building_has_power(ad.building)
            {
                return Err(ActionRejectReason::Unavailable);
            }
        }
        if kind == AtomicKind::WashGarment {
            let ad = service
                .and_then(|(key, _)| self.ai_affordances().get(key))
                .ok_or(ActionRejectReason::Unavailable)?;
            if !self.may_wash_garment(agent, self.agent_position(agent), ad.building)
                || !self.building_has_water(ad.building)
            {
                return Err(ActionRejectReason::Unavailable);
            }
        }
        let used_water_measure = if hygiene::bathroom(kind) {
            let required = spec
                .required_affordance
                .ok_or(ActionRejectReason::Unavailable)?;
            let ad = service.and_then(|(key, _)| self.ai_affordances().get(key));
            self.needs_carried_water(agent, kind, required, ad)?
        } else {
            !kitchen
                && kind != AtomicKind::WashGarment
                && spec.requires_water
                && !self.agent_water_available(agent)
        };
        if used_water_measure {
            if !self
                .agents
                .bag_of(agent)
                .iter()
                .any(|s| s.item == ItemKind::WaterMeasure && s.quantity > 0)
            {
                return Err(ActionRejectReason::Unavailable);
            }
            if kind == AtomicKind::DrinkWater {
                service = None;
            }
        }
        let target = visit.map_or_else(
            || service.map_or_else(default_target, |(_, at)| at),
            |v| v.at,
        );
        let mut wb = reserve_inputs_for_agent(&mut self.agents, agent, &spec.item_inputs, target)
            .ok_or(ActionRejectReason::Unavailable)?;
        if used_water_measure {
            if self
                .agents
                .remove_bag_item(agent, ItemKind::WaterMeasure, 1)
                == 0
            {
                refund_work_buffer_to_agent(&mut self.agents, agent, &mut wb);
                return Err(ActionRejectReason::Unavailable);
            }
            wb.push_stack(ItemKind::WaterMeasure, 1);
        }
        if matches!(kind, AtomicKind::EatMeal | AtomicKind::LunchBreak) {
            // Reserve the real portion before applying any need deltas.
            // An interruption returns the unconsumed food via the work buffer.
            let item = self
                .consume_grounded_meal_item_for_agent(agent)
                .ok_or(ActionRejectReason::Unavailable)?;
            wb.push_stack(item, 1);
        }
        if shift.is_some_and(|s| !s.reserve(&mut self.economy.accounts)) {
            refund_work_buffer_to_agent(&mut self.agents, agent, &mut wb);
            return Err(ActionRejectReason::Unavailable);
        }
        let duration = if service.is_some() {
            spec.fixture_ticks()
        } else {
            spec.duration_ticks
        };
        let due = now.saturating_add(u64::from(duration));
        if let Some((aff_id, _)) = service {
            if !self.ai_state.affordances.claim_affordance_at(
                agent,
                aff_id,
                now,
                due.saturating_add(SERVICE_CLAIM_GRACE_TICKS),
            ) {
                refund_work_buffer_to_agent(&mut self.agents, agent, &mut wb);
                if let Some(shift) = shift {
                    shift.cancel(&mut self.economy.accounts);
                }
                return Err(ActionRejectReason::Unavailable);
            }
            self.routines
                .agents
                .entry(agent)
                .or_default()
                .claimed_affordance = Some(aff_id);
        }
        if !wb.is_empty() {
            self.agents
                .set_work_order(agent, Some(wb.to_work_order(now, due)));
        }

        let state = self.routines.agents.entry(agent).or_default();
        if kind == AtomicKind::Sleep {
            state.sleeping = true;
            if let Some(k) = self.agents.get_kinematic_mut(agent) {
                k.flags |= FLAG_SLEEPING;
            }
        } else if kind == AtomicKind::WakeUp {
            state.sleeping = false;
            if let Some(k) = self.agents.get_kinematic_mut(agent) {
                k.flags &= !FLAG_SLEEPING;
            }
        }
        // Pin stationary actions so `step_crowd_tiers` never walks an agent off their fixture
        // (or out the door mid-`UseToilet`) on the tick the action starts, and mark seated
        // fixtures with `FLAG_SEATED` so `crowd_steer` never idle-swaps them off the toilet/chair!
        if !matches!(kind, AtomicKind::CommuteTravel)
            && let Some(k) = self.agents.get_kinematic_mut(agent)
        {
            k.goal_x = k.pos_x;
            k.goal_y = k.pos_y;
            k.flags &= !FLAG_IN_TRANSIT;
            k.blocked_ticks = 0;
            if !is_protag
                && matches!(
                    kind,
                    AtomicKind::UseToilet
                        | AtomicKind::EatMeal
                        | AtomicKind::Kitchen(MealTask::Eat(_))
                        | AtomicKind::LunchBreak
                        | AtomicKind::WatchShow
                        | AtomicKind::SitQuietly
                )
            {
                k.flags |= FLAG_SEATED;
            }
        }
        state.active_visit = visit;
        state.active_shift = shift;
        state.active_atomic = Some(ActiveAtomic {
            kind,
            started_tick: now,
            started_phase: self.tick_phase,
            remaining_ticks: duration,
            total_ticks: duration,
            work_buffer: wb,
            outputs: spec.item_outputs.to_vec(),
            interrupt: spec.interrupt,
            allows_concurrent_media: spec.allows_concurrent_media,
            requires_power: spec.requires_power,
            requires_water: spec.requires_water || hygiene::bathroom(kind),
            used_water_measure,
            atomic_code_override: code_override,
        });
        if kind == AtomicKind::Sleep && service.is_none() {
            self.deploy_bedroll(agent);
        }
        let eff_code = code_override.unwrap_or_else(|| atomic_code::from_atomic_kind(kind));
        self.agents.set_current_atomic(agent, eff_code);
        Ok(())
    }

    /// Abort an in-progress `AtomicAction` and refund ALL unconsumed items in `WorkBuffer`
    /// back to the agent's bag (`sum(items) == const` at every tick!).
    pub fn abort_agent_atomic(&mut self, agent: AgentId, force: bool) -> bool {
        let is_protag = self.is_active_protagonist(agent);
        let had_work_order = self.agents.work_order(agent).is_some();
        let Some(state) = self.routines.agents.get_mut(&agent) else {
            return false;
        };
        let Some(mut active) = state.active_atomic.take() else {
            return false;
        };
        if !force && active.interrupt == InterruptPolicy::NonInterruptible {
            state.active_atomic = Some(active);
            return false;
        }
        if active.work_buffer.is_empty() || had_work_order {
            refund_work_buffer_to_agent(&mut self.agents, agent, &mut active.work_buffer);
        }
        self.agents.set_work_order(agent, None);
        if matches!(active.kind, AtomicKind::Kitchen(_)) {
            state.active_procedure = None;
        }
        if active.kind == AtomicKind::Sleep {
            state.sleeping = false;
            if let Some(k) = self.agents.get_kinematic_mut(agent) {
                k.flags &= !FLAG_SLEEPING;
            }
        }
        if !is_protag
            && matches!(
                active.kind,
                AtomicKind::UseToilet
                    | AtomicKind::WatchShow
                    | AtomicKind::SitQuietly
                    | AtomicKind::EatMeal
                    | AtomicKind::Kitchen(MealTask::Eat(_))
                    | AtomicKind::LunchBreak
                    | AtomicKind::RecreationBreak
            )
            && let Some(k) = self.agents.get_kinematic_mut(agent)
        {
            k.flags &= !FLAG_SEATED;
        }
        let leave_bed = state.active_player_fixture == Some(crate::PlayerFixtureActionKind::Bed);
        state.active_visit = None;
        if let Some(s) = state.active_shift.take() {
            s.cancel(&mut self.economy.accounts);
        }
        state.active_player_fixture = None;
        if leave_bed
            && matches!(
                self.actor_activity_of(agent),
                crate::PlayerActivity::BedRest(_)
            )
        {
            self.leave_bed_for(agent);
        }
        self.release_agent_affordance_claim(agent);
        self.agents.set_current_atomic(agent, atomic_code::NONE);
        true
    }

    /// Do not send a resident on the outward leg of a meal trip that
    /// ends after closing. Recheck on the way if a queue slows the walk.
    fn can_dine_after_walk(
        &self,
        diner: Point,
        from: StoreyPosition,
        minute: u16,
        payer: u64,
    ) -> bool {
        let delay = approach::HomeApproach::service_ticks(from, diner);
        if self
            .economy
            .venue_demand
            .venues
            .get(&diner)
            .is_some_and(|v| u32::from(minute) + delay >= u32::from(v.close_minute))
        {
            return false;
        }
        self.is_venue_open_and_staffed(diner, minute)
            && self
                .meal_price(diner, 2)
                .is_some_and(|bill| self.resolve_payer_account(payer, bill).is_some())
    }

    fn find_open_diner_near(
        &self,
        from: StoreyPosition,
        minute: u16,
        payer: u64,
        allowed: impl Fn(Point) -> bool,
    ) -> Option<Point> {
        let distance = |site: Point| {
            site.x
                .abs_diff(from.point.x)
                .saturating_add(site.y.abs_diff(from.point.y))
        };
        self.routines
            .venues
            .diners
            .iter()
            .copied()
            .filter(|&d| {
                distance(d) <= 200 && allowed(d) && self.can_dine_after_walk(d, from, minute, payer)
            })
            .min_by_key(|&d| (distance(d), d))
    }

    fn find_open_entertainment_near(
        &self,
        here: StoreyPosition,
        minute: u16,
        novelty_seed: u8,
        home: approach::HomeApproach,
        bedtime: u16,
    ) -> Option<Point> {
        let from = here.point;
        let mut open: Vec<(u32, Point)> = self
            .routines
            .venues
            .entertainment_venues
            .iter()
            .copied()
            .filter(|&v| {
                home.fits_evening(here, v, minute, bedtime)
                    && self.is_venue_open_and_staffed(v, minute)
                    && self.is_venue_open_and_staffed(
                        v,
                        ((u32::from(minute) + approach::HomeApproach::service_ticks(here, v))
                            % 1440) as u16,
                    )
            })
            .map(|v| (v.x.abs_diff(from.x).saturating_add(v.y.abs_diff(from.y)), v))
            .collect();
        if open.is_empty() {
            return None;
        }
        open.sort_unstable_by_key(|&(d, p)| (d, p.x, p.y));
        let top = open.len().min(4);
        let pick = usize::from(novelty_seed) % top;
        Some(open[pick].1)
    }

    fn consume_grounded_meal_item_for_agent(&mut self, agent: AgentId) -> Option<ItemKind> {
        for item in ItemKind::READY_MEALS {
            if self.remove_agent_bag_item(agent, item, 1) > 0 {
                return Some(item);
            }
        }
        let home_info = self
            .household_of(agent)
            .map(|h| (h.home, h.building))
            .or_else(|| {
                self.routines.agents.get(&agent).and_then(|r| {
                    r.chain.as_ref().map(|c| {
                        (
                            StoreyPosition {
                                point: c.home,
                                level: 0,
                            },
                            c.home,
                        )
                    })
                })
            });
        if let Some((home, building)) = home_info
            && (self.resident_at_home(agent, self.agent_position(agent))
                || self.agent_position(agent) == home)
        {
            for item in ItemKind::READY_MEALS {
                if self.economy.spoilage.consume_from_site(home.point, item, 1) > 0 {
                    self.economy.waste.deposit_waste(home, building, 1);
                    return Some(item);
                }
            }
        }
        None
    }

    fn is_adult_worker(&self, agent: AgentId) -> bool {
        if let Some(m) = self.households.member_of_agent(agent) {
            return m.bracket == AgeBracket::Adult;
        }
        true
    }

    fn role_specific_work_atomic_code(role: FacilityRole, has_utility_outage: bool) -> u8 {
        match role {
            FacilityRole::SanitationDepot | FacilityRole::PublicRestroom => {
                atomic_code::CLEAN_RESTROOM
            }
            FacilityRole::Clinic => atomic_code::TREAT_PATIENT,
            FacilityRole::UtilityPlant => {
                if has_utility_outage {
                    atomic_code::REPAIR_UTILITY
                } else {
                    atomic_code::WORK_SHIFT
                }
            }
            FacilityRole::Grocery
            | FacilityRole::Bookshop
            | FacilityRole::HardwareStore
            | FacilityRole::ClothingShop => atomic_code::RESTOCK_SHELF,
            FacilityRole::Diner | FacilityRole::Cafe | FacilityRole::Bakery => {
                atomic_code::COOK_STOVE
            }
            FacilityRole::Warehouse => atomic_code::DISPATCH_FREIGHT,
            FacilityRole::Farm
            | FacilityRole::Mill
            | FacilityRole::Dairy
            | FacilityRole::SoapPaperWorks
            | FacilityRole::TextileApparelWorks
            | FacilityRole::Factory
            | FacilityRole::Laundromat
            | FacilityRole::School
            | FacilityRole::Library
            | FacilityRole::CivicBankPost
            | FacilityRole::Hotel
            | FacilityRole::Entertainment => atomic_code::WORK_SHIFT,
        }
    }

    fn find_nearest_in_list(list: &[Point], from: Point, max_dist: u32) -> Option<Point> {
        list.iter()
            .copied()
            .filter(|&p| p.x.abs_diff(from.x).saturating_add(p.y.abs_diff(from.y)) <= max_dist)
            .min_by_key(|&p| p.x.abs_diff(from.x).saturating_add(p.y.abs_diff(from.y)))
    }

    /// Returns `true` if `door` is NOT a `v400` `NonGridBuilding` OR its `door_world` opens onto
    /// a street-connected outdoor region (`>= 24` walkable outdoor tiles via bounded BFS),
    /// returning `false` for doors whose alley is sealed into a tiny OBB pocket (`< 24` tiles).
    pub(crate) fn is_non_grid_door_street_connected(&self, door: Point) -> bool {
        let WorldSource::Region(region) = self.worldgen() else {
            return true;
        };
        if !region.features().non_grid_towns {
            return true;
        }
        let Some(b) = region.active_town_building_at(door, self.pinned_legacy_building()) else {
            return true;
        };
        let dpt = b.door_world;
        let outside = b.approach_world;
        if self
            .agent_ground_step_cost_for_goal(outside, dpt, dpt)
            .is_none()
            || self
                .agent_ground_step_cost_for_goal(dpt, outside, dpt)
                .is_none()
        {
            return false;
        }
        let mut visited = FxHashSet::default();
        let mut queue = std::collections::VecDeque::new();
        visited.insert(outside);
        queue.push_back(outside);
        while let Some(cur) = queue.pop_front() {
            if visited.len() >= 24 {
                return true;
            }
            for &(ox, oy, _) in &crate::nav::grid::DIRS {
                let nxt = Point::new(cur.x + ox, cur.y + oy);
                if nxt.in_bounds()
                    && !visited.contains(&nxt)
                    && !self.is_indoor_or_building_tile(nxt)
                    && self
                        .agent_ground_step_cost_for_goal(cur, nxt, dpt)
                        .is_some()
                {
                    visited.insert(nxt);
                    if visited.len() >= 24 {
                        return true;
                    }
                    queue.push_back(nxt);
                }
            }
        }
        visited.len() >= 24
    }

    fn find_building_entrance_for_tile(&self, target: Point) -> Option<(Point, Point)> {
        if let WorldSource::Region(region) = self.worldgen()
            && region.features().non_grid_towns
            && let Some(b) = region.active_town_building_at(target, self.pinned_legacy_building())
        {
            return Some((b.door_world, b.approach_world));
        }
        if let Some(bid) = self.effective_building_id_at(target) {
            let mut plan_opt = self
                .buildings_in_chunk(bid.chunk())
                .into_iter()
                .find(|p| p.id == bid || p.door == bid);
            if plan_opt.is_none() {
                let c = bid.chunk();
                'chunk_scan: for cy in -1..=1i32 {
                    for cx in -1..=1i32 {
                        if cx == 0 && cy == 0 {
                            continue;
                        }
                        if let Some(found) = self
                            .buildings_in_chunk(worldgen::ChunkCoord::new(c.x + cx, c.y + cy))
                            .into_iter()
                            .find(|p| p.id == bid || p.door == bid)
                        {
                            plan_opt = Some(found);
                            break 'chunk_scan;
                        }
                    }
                }
            }
            if let Some(plan) = plan_opt {
                // Prefer the true street-side exterior tile adjacent to `plan.door` on the actual
                // Door edge (even before the door is opened!) — NEVER a back-alley Wall/Window side!
                let approach = [(0, -1), (1, 0), (0, 1), (-1, 0)]
                    .into_iter()
                    .map(|(dx, dy)| Point::new(plan.door.x + dx, plan.door.y + dy))
                    .find(|&ext| {
                        ext.in_bounds()
                            && !self.is_indoor_or_building_tile(ext)
                            && matches!(
                                self.floor_edge(ext, plan.door, 0).map(|e| e.kind),
                                Some(worldgen::storeys::FloorEdgeKind::Door { .. })
                            )
                    })
                    .or_else(|| {
                        [(0, -1), (1, 0), (0, 1), (-1, 0)]
                            .into_iter()
                            .map(|(dx, dy)| Point::new(plan.door.x + dx, plan.door.y + dy))
                            .find(|&ext| {
                                ext.in_bounds()
                                    && !self.is_indoor_or_building_tile(ext)
                                    && !matches!(
                                        self.floor_edge(ext, plan.door, 0).map(|e| e.kind),
                                        Some(
                                            worldgen::storeys::FloorEdgeKind::Wall
                                                | worldgen::storeys::FloorEdgeKind::Window
                                        )
                                    )
                                    && self.tile(ext).walkable()
                                    && !self.outdoor_fixture_blocks(ext)
                            })
                    })
                    .unwrap_or(plan.door);
                return Some((plan.door, approach));
            }
        }
        None
    }

    /// Tick one agent's active `AtomicAction`, concurrent `MediaChannel`, `RoutineProcedure`,
    /// `NeedsPacked` thermal/condition triggers, `ApparelWearState`, and grounded completion effects.
    pub fn step_agent_routine_tick(&mut self, agent: AgentId) {
        self.step_agent_interval(agent, 1);
    }

    fn step_agent_interval(&mut self, agent: AgentId, span: u64) {
        if !self.agents.is_alive(agent) {
            return;
        }
        let now = self.inhabitant_tick();
        let weather = self.weather();
        let ambient = weather.ambient_temp_c_tenths;
        let is_protag = self.is_active_protagonist(agent);
        let econ_sid = self.economy_agent_id(agent);
        // If TierSim already settled this agent's WorkOrder while in Tier 2 (e.g. during
        // `advance_time` without routine stepping), clear active_atomic cleanly without double-refund.
        if let Some(state) = self.routines.agents.get_mut(&agent)
            && let Some(active) = &state.active_atomic
            && !active.work_buffer.is_empty()
            && self.agents.work_order(agent).is_none()
        {
            state.active_atomic = None;
            state.active_visit = None;
            if let Some(s) = state.active_shift.take() {
                s.cancel(&mut self.economy.accounts);
            }
            self.release_agent_affordance_claim(agent);
        }

        if let Some(s) = self.agent_routine(agent)
            && let Some(shift) = s.active_shift
            && !self.shift_continues(agent, shift, s.active_player_fixture.is_some(), now)
        {
            self.abort_agent_atomic(agent, true);
        }
        let interval::Interval {
            mut needs,
            flags: mut conds,
            mut drives,
            apparel,
            mut environment,
            finished: atomic_finished,
            disconnected: utility_aborted,
        } = self.integrate_interval(agent, span, now);

        let commute_mode = self
            .routines
            .agents
            .get(&agent)
            .and_then(|s| s.chain.as_ref())
            .map_or(crate::actions::VehicleMode::Walk, |c| c.vehicle_mode);

        let mut dirty_restroom_exposure = false;
        if utility_aborted {
            self.abort_agent_atomic(agent, true);
        } else if atomic_finished
            && self.routines.agents.get(&agent).is_some_and(|s| {
                s.active_player_fixture.is_some()
                    && s.active_shift.is_none()
                    && !s
                        .active_atomic
                        .as_ref()
                        .is_some_and(|a| settles_on_completion(a.kind))
            })
        {
            // Direct purchases settle on acceptance. Their duration
            // holds the pose and working position, never a second sale.
            self.abort_agent_atomic(agent, true);
        } else if atomic_finished {
            let finished_opt = self
                .routines
                .agents
                .get_mut(&agent)
                .and_then(|s| s.active_atomic.take());
            if let Some(finished) = finished_opt {
                let reserved_visit = self.agent_routine(agent).and_then(|s| s.active_visit);
                let visit = self.finish_visit(agent);
                let work = (finished.kind == AtomicKind::WorkShift)
                    .then(|| self.finish_shift(agent, now))
                    .flatten();
                for &(out_item, out_qty) in &finished.outputs {
                    self.agents.add_bag_item(agent, out_item, out_qty);
                }
                self.agents.set_work_order(agent, None);
                let claimed = self
                    .agent_routine(agent)
                    .and_then(|s| s.claimed_affordance)
                    .and_then(|id| self.ai_affordances().get(id))
                    .map(|a| (a.kind, a.building, a.at));
                let claimed_site = claimed.map(|(_, site, _)| site);
                self.release_agent_affordance_claim(agent);
                if !is_protag
                    && matches!(
                        finished.kind,
                        AtomicKind::UseToilet
                            | AtomicKind::WatchShow
                            | AtomicKind::SitQuietly
                            | AtomicKind::EatMeal
                            | AtomicKind::Kitchen(MealTask::Eat(_))
                            | AtomicKind::LunchBreak
                            | AtomicKind::RecreationBreak
                    )
                    && let Some(k) = self.agents.get_kinematic_mut(agent)
                {
                    k.flags &= !FLAG_SEATED;
                }
                if let Some(st) = self.routines.agents.get_mut(&agent) {
                    // A goal hold protects a journey from distractors. A
                    // completed errand no longer needs it.
                    st.goal_hold_until = 0;
                    if settles_on_completion(finished.kind)
                        && st.active_player_fixture.take().is_some()
                    {
                        self.agents.set_current_atomic(agent, atomic_code::NONE);
                        if finished.kind == AtomicKind::Sleep
                            && matches!(
                                self.actor_activity_of(agent),
                                crate::PlayerActivity::BedRest(_)
                            )
                        {
                            self.leave_bed_for(agent);
                        }
                    }
                }

                let eff_code = finished.effective_atomic_code();
                let spec = atomic_spec(finished.kind);
                let aff = claimed
                    .map(|(kind, _, _)| kind)
                    .or(spec.required_affordance)
                    .unwrap_or(AffordanceKind::Workstation);
                let icatus = IcatusDivision::from_atomic_kind(finished.kind);
                let isic = IsicSection::from_affordance(aff);
                let obj = if finished.used_water_measure && finished.kind == AtomicKind::DrinkWater
                {
                    AssemblageObject::Item(ItemKind::WaterMeasure)
                } else if claimed.is_some() || hygiene::bathroom(finished.kind) {
                    AssemblageObject::Service(aff)
                } else if let Some(&(item, _)) = finished.outputs.first() {
                    AssemblageObject::Item(item)
                } else if finished.kind == AtomicKind::CommuteTravel {
                    AssemblageObject::Vehicle(commute_mode)
                } else {
                    AssemblageObject::Service(aff)
                };
                let mut recorded_custom_event = false;
                let agent_pt = self.agent_position(agent).point;
                let agent_sp = self.agent_position(agent);
                let mut fx_event: Option<employment::WorkEffect> = None;
                let mut stock_delta = finished.outputs.first().map(|&(it, q)| (it, i32::from(q)));
                // Handle specialized Wave 6 deep-need, civic, school, and physical labor completions first!
                let mut handled_specialized = true;
                match eff_code {
                    _ if finished.kind == AtomicKind::WorkShift => {
                        fx_event = work;
                        // The payroll ledger emits the financial event.
                        recorded_custom_event = true;
                    }
                    atomic_code::SEEK_MEDICAL => {
                        if let Some(v) = visit.filter(|v| v.goal == AiGoal::SeekMedical)
                            && let Ok(res) = self.treat_clinic_patient_for_agent(v.site, econ_sid)
                        {
                            needs = self.agents.needs_of(agent);
                            conds = self.agents.conditions_of(agent);
                            drives = self.agents.drives_of(agent);
                            if let Some(st) = self.routines.agents.get_mut(&agent) {
                                st.clinic_visits_completed =
                                    st.clinic_visits_completed.saturating_add(1);
                            }
                            if let Some(item) = res.stock_consumed {
                                recorded_custom_event = true;
                                self.record_assemblage_event(ActorObjectAssemblage {
                                    tick: now,
                                    actor: agent,
                                    object: AssemblageObject::Item(item),
                                    icatus: IcatusDivision::SelfCareMaintenance,
                                    isic: Some(IsicSection::Q),
                                    affordance: AffordanceKind::ClinicBed,
                                    stock_delta: Some((item, 1)),
                                    cents_delta: res.copay_cents,
                                    outcome_tag: "clinic_treatment".to_string(),
                                });
                            }
                        } else if self.resident_at_home(agent, agent_sp) {
                            // Recuperation is slower than a staffed treatment and
                            // never increments a visit or produces a medicine FX.
                            needs.health = needs.health.saturating_add(10).min(100);
                            needs.stress = needs.stress.saturating_sub(4);
                            if needs.health >= 70 {
                                for flag in [
                                    ConditionFlags::SPRAIN,
                                    ConditionFlags::CUT,
                                    ConditionFlags::FEVER,
                                ] {
                                    if conds.has(flag) {
                                        conds.set(flag, false);
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    atomic_code::SEEK_WARMTH => {
                        needs.warmth = needs.warmth.saturating_add(22).min(55);
                        conds.set(ConditionFlags::WET, false);
                        if needs.warmth >= 35 {
                            conds.set(ConditionFlags::COLD, false);
                        }
                        needs.stress = needs.stress.saturating_sub(6);
                        needs.morale = needs.morale.saturating_add(4).min(100);
                        if let Some(st) = self.routines.agents.get_mut(&agent) {
                            st.last_warmth_tick = now;
                        }
                        // Shelter changes exposure. Only consuming a drink may
                        // produce a beverage event.
                    }
                    atomic_code::RELIEVE_STRESS => {
                        needs.stress = needs.stress.saturating_sub(28);
                        needs.morale = needs.morale.saturating_add(10).min(100);
                        drives.apply_entertainment(14, 8);
                        if needs.fatigue >= 86 {
                            needs.fatigue = needs.fatigue.saturating_sub(24);
                        }
                    }
                    atomic_code::DO_LAUNDRY if finished.kind == AtomicKind::WashGarment => {
                        let mut clothes = apparel;
                        if let crate::laundry::ResidentLaundryOutcome::Washed { .. } =
                            crate::laundry::wash_resident_garment(
                                &mut clothes,
                                &mut needs,
                                &mut conds,
                                now,
                                claimed_site.is_some_and(|site| self.building_has_water(site)),
                            )
                        {
                            self.agents.set_apparel(agent, clothes);
                            drives
                                .set_flag(CharacterDrivesPacked::DRIVE_FLAG_LAUNDRY_NEEDED, false);
                            drives.set_flag(
                                CharacterDrivesPacked::DRIVE_FLAG_APPAREL_NEEDED,
                                clothes.needs_replacement(),
                            );
                            drives.comfort = drives.comfort.saturating_add(8).min(100);
                            self.note_laundry(agent);
                            fx_event = Some((InteractionVerb::Wash, None, None, 0));
                        }
                    }
                    atomic_code::BUY_APPAREL => {
                        let shop_pt = visit
                            .filter(|v| v.goal == AiGoal::BuyApparel)
                            .map(|v| v.site);
                        if let Some(spt) = shop_pt {
                            let is_winter = ambient < 80 || !apparel.has_winter_coat;
                            let is_rain =
                                matches!(weather.kind, WeatherKind::Rain | WeatherKind::Storm)
                                    || !apparel.has_rain_gear;
                            if let Ok(res) =
                                self.purchase_apparel_for_agent(spt, econ_sid, is_winter, is_rain)
                            {
                                needs = self.agents.needs_of(agent);
                                let mut ap = self.agents.apparel_of(agent);
                                ap.buy_replacement(
                                    res.winter_coat_acquired,
                                    res.rain_gear_acquired,
                                );
                                self.agents.set_apparel(agent, ap);
                                drives.set_flag(
                                    CharacterDrivesPacked::DRIVE_FLAG_APPAREL_NEEDED,
                                    false,
                                );
                                if let Some(st) = self.routines.agents.get_mut(&agent) {
                                    st.apparel_purchases_completed =
                                        st.apparel_purchases_completed.saturating_add(1);
                                    st.last_apparel_tick = now;
                                }
                                recorded_custom_event = true;
                                let bought_item = res.stock_consumed.unwrap_or(ItemKind::Cloth);
                                drives = self.agents.drives_of(agent);
                                conds = self.agents.conditions_of(agent);
                                self.record_assemblage_event(ActorObjectAssemblage {
                                    tick: now,
                                    actor: agent,
                                    object: AssemblageObject::Item(bought_item),
                                    icatus: IcatusDivision::UnpaidDomestic,
                                    isic: Some(IsicSection::G),
                                    affordance: AffordanceKind::ApparelRack,
                                    stock_delta: Some((
                                        bought_item,
                                        i32::from(res.cloth_units_consumed),
                                    )),
                                    cents_delta: res.cost_cents,
                                    outcome_tag: "buy_apparel".to_string(),
                                });
                            }
                        }
                    }
                    atomic_code::ATTEND_SCHOOL => {
                        if visit.is_some_and(|v| v.goal == AiGoal::AttendSchool) {
                            // Youth schooling: strictly zero factory wages or work_shifts_completed!
                            needs.morale = needs.morale.saturating_add(6).min(100);
                            needs.stress = needs.stress.saturating_sub(4);
                            drives.apply_social(12);
                            drives.apply_entertainment(8, 6);
                            if let Some(st) = self.routines.agents.get_mut(&agent) {
                                st.school_sessions_completed =
                                    st.school_sessions_completed.saturating_add(1);
                            }
                            fx_event = Some((
                                InteractionVerb::ReadFlip,
                                Some(ItemKind::Notebook),
                                None,
                                0,
                            ));
                        }
                    }
                    atomic_code::VISIT_LIBRARY => {
                        if visit.is_some_and(|v| v.goal == AiGoal::VisitLibrary) {
                            needs.stress = needs.stress.saturating_sub(14);
                            needs.morale = needs.morale.saturating_add(8).min(100);
                            drives.apply_entertainment(16, 10);
                            drives.apply_social(6);
                            if let Some(st) = self.routines.agents.get_mut(&agent) {
                                st.entertainment_visits = st.entertainment_visits.saturating_add(1);
                            }
                            fx_event = Some((
                                InteractionVerb::ReadFlip,
                                Some(ItemKind::ReferenceBook),
                                None,
                                0,
                            ));
                        }
                    }
                    atomic_code::CIVIC_ERRAND => {
                        if visit.is_some_and(|v| v.goal == AiGoal::CivicErrand) {
                            needs.stress = needs.stress.saturating_sub(6);
                            needs.morale = needs.morale.saturating_add(4).min(100);
                            drives.apply_social(8);
                            fx_event = Some((
                                InteractionVerb::ReadFlip,
                                Some(ItemKind::DepositSlip),
                                None,
                                0,
                            ));
                        }
                    }
                    _ => {
                        handled_specialized = false;
                    }
                }

                if !handled_specialized {
                    match finished.kind {
                        AtomicKind::Sleep => {
                            if let Some(st) = self.routines.agents.get_mut(&agent) {
                                st.sleeping = false;
                            }
                            if let Some(k) = self.agents.get_kinematic_mut(agent) {
                                k.flags &= !FLAG_SLEEPING;
                            }
                            drives.record_sleep_recovery(25);
                            if claimed.is_some() {
                                fx_event = Some((
                                    InteractionVerb::EquipUse,
                                    Some(ItemKind::BedLinens),
                                    None,
                                    0,
                                ));
                            }
                        }
                        AtomicKind::UseToilet => {
                            let site = self.washroom_stock(agent, claimed_site);
                            let rr_res =
                                self.draw_toiletries(site, crate::economy::ToiletryUse::Toilet);
                            if rr_res.dirty_penalty_applied {
                                dirty_restroom_exposure = true;
                                needs.hygiene = needs.hygiene.saturating_sub(6);
                                needs.stress = needs.stress.saturating_add(6).min(100);
                            }
                            drives.apply_restroom_relief();
                            if let Some(st) = self.routines.agents.get_mut(&agent) {
                                st.toiletry_uses = st.toiletry_uses.saturating_add(1);
                                st.committed_restroom = None;
                                st.restroom_blocked_ticks = 0;
                                st.best_restroom_progress = None;
                                st.pending_wash_hands = true;
                            }
                            // A household supply point can satisfy the need without plumbing.
                            if matches!(claimed, Some((AffordanceKind::Toilet, ..))) {
                                fx_event = Some((InteractionVerb::Flush, None, None, 0));
                            }
                        }
                        AtomicKind::TakeShower => {
                            let site = self.washroom_stock(agent, claimed_site);
                            let used =
                                self.draw_toiletries(site, crate::economy::ToiletryUse::Shower);
                            drives.apply_shower_comfort(22);
                            if let Some(st) = self.routines.agents.get_mut(&agent) {
                                st.toiletry_uses = st.toiletry_uses.saturating_add(1);
                                st.last_shower_day =
                                    Some((now / crate::economy::spoilage::TICKS_PER_DAY) as u32);
                                st.pending_wash_hands = false;
                            }
                            if used.soap_used > 0 {
                                fx_event =
                                    Some((InteractionVerb::Wash, Some(ItemKind::Shampoo), None, 0));
                            }
                        }
                        AtomicKind::WashHands | AtomicKind::BrushTeeth => {
                            let site = self.washroom_stock(agent, claimed_site);
                            let used =
                                self.draw_toiletries(site, crate::economy::ToiletryUse::Wash);
                            drives.apply_wash_hands();
                            if let Some(st) = self.routines.agents.get_mut(&agent) {
                                // A wash at the basin can stand in for a morning shower.
                                // Hand washing after the toilet fulfils a separate need.
                                if finished.kind == AtomicKind::WashHands && !st.pending_wash_hands
                                {
                                    st.last_shower_day = Some(
                                        (now / crate::economy::spoilage::TICKS_PER_DAY) as u32,
                                    );
                                }
                                st.pending_wash_hands = false;
                                st.toiletry_uses = st.toiletry_uses.saturating_add(1);
                            }
                            if finished.kind == AtomicKind::BrushTeeth || used.soap_used > 0 {
                                let item = if finished.kind == AtomicKind::WashHands {
                                    ItemKind::Soap
                                } else {
                                    ItemKind::Toothbrush
                                };
                                fx_event = Some((InteractionVerb::Wash, Some(item), None, 0));
                            }
                        }
                        AtomicKind::DrinkWater
                        | AtomicKind::DrinkTea
                        | AtomicKind::MakeCoffeeElectric
                        | AtomicKind::MakeCoffeeMokaPot => {
                            drives.record_drink_intake(18);
                            self.finish_drink_trip(agent);
                            let drink_item = match finished.kind {
                                AtomicKind::DrinkTea => ItemKind::Tea,
                                AtomicKind::MakeCoffeeElectric | AtomicKind::MakeCoffeeMokaPot => {
                                    ItemKind::BrewedCoffee
                                }
                                _ => ItemKind::WaterMeasure,
                            };
                            fx_event =
                                Some((InteractionVerb::ConsumeDrink, Some(drink_item), None, 0));
                        }
                        AtomicKind::Kitchen(task) => {
                            if let Some((_, site, at)) = claimed
                                && let Some((verb, input)) =
                                    self.settle_meal_task(agent, task, site, at, &mut needs)
                            {
                                stock_delta = task.output().map(|i| (i, 1)).or(Some((input, -1)));
                                fx_event = Some((verb, Some(input), None, 0));
                            }
                        }
                        AtomicKind::EatMeal | AtomicKind::LunchBreak => {
                            let portion = finished
                                .work_buffer
                                .reserved
                                .first()
                                .map(|s| s.item)
                                .or_else(|| self.consume_grounded_meal_item_for_agent(agent));
                            if let Some(item) = portion {
                                if let Some(w) = self.agents.get_warm_mut(agent) {
                                    w.meals = w.meals.saturating_add(1);
                                }
                                fx_event = Some((InteractionVerb::ConsumeEat, Some(item), None, 0));
                            }
                        }
                        AtomicKind::ChangeClothes => {
                            if let Some(state) = self.routines.agents.get_mut(&agent)
                                && let Some(chain) = &state.chain
                            {
                                let in_bedtime_proc = state
                                    .active_procedure
                                    .as_ref()
                                    .is_some_and(|p| p.name == "bedtime_prep");
                                state.clothing =
                                    if in_bedtime_proc || state.clothing == chain.work_clothing {
                                        ClothingState::Sleepwear
                                    } else {
                                        chain.work_clothing
                                    };
                            }
                        }
                        AtomicKind::WarmUp => {
                            needs.warmth = needs.warmth.saturating_add(20).min(55);
                            conds.set(ConditionFlags::WET, false);
                            if needs.warmth >= 35 {
                                conds.set(ConditionFlags::COLD, false);
                            }
                            if let Some(st) = self.routines.agents.get_mut(&agent) {
                                st.last_warmth_tick = now;
                            }
                        }
                        AtomicKind::TreatInjury => {
                            let med_item = if conds.has(ConditionFlags::FEVER) {
                                ItemKind::ColdMedicine
                            } else {
                                ItemKind::Bandage
                            };
                            let _ = needs.apply_medical_treatment(&mut conds);
                            let clinician = self.nearest_on_duty_staff_at(agent_pt, agent);
                            fx_event = Some((InteractionVerb::Treat, Some(med_item), clinician, 0));
                        }
                        AtomicKind::WatchShow | AtomicKind::SitQuietly => {
                            recorded_custom_event = true;
                            if let Some((Some(_), paid)) =
                                self.settle_leisure(agent, reserved_visit, visit, now)
                            {
                                drives.apply_entertainment(24, 15);
                                drives.apply_social(6);
                                needs.morale = needs.morale.saturating_add(6).min(100);
                                needs.stress = needs.stress.saturating_sub(8);
                                fx_event = Some((
                                    InteractionVerb::EquipUse,
                                    (paid > 0).then_some(ItemKind::AdmissionTicket),
                                    None,
                                    -(paid.clamp(0, i64::from(i32::MAX)) as i32),
                                ));
                                self.record_assemblage_event(ActorObjectAssemblage {
                                    tick: now,
                                    actor: agent,
                                    object: AssemblageObject::Fixture(
                                        worldgen::config::FixtureKind::StageSeat,
                                    ),
                                    icatus,
                                    isic,
                                    affordance: aff,
                                    stock_delta: None,
                                    cents_delta: paid,
                                    outcome_tag: "leisure_entertainment".to_string(),
                                });
                            }
                        }
                        AtomicKind::LeisureActivity(act) => match act {
                            LeisureActivity::Shopping => {
                                if let Some(v) = visit {
                                    recorded_custom_event =
                                        self.settle_groceries(agent, v, &mut needs);
                                }
                            }
                            LeisureActivity::Restaurants => {
                                if let Some(diner) =
                                    visit.filter(|v| v.goal == AiGoal::DineOut).map(|v| v.site)
                                    && let Ok(paid) = self.record_dining_visit(diner, econ_sid, 2)
                                {
                                    needs = self.agents.needs_of(agent);
                                    drives.apply_social(10);
                                    drives.apply_entertainment(8, 6);
                                    if let Some(w) = self.agents.get_warm_mut(agent) {
                                        w.meals = w.meals.saturating_add(1);
                                    }
                                    if let Some(st) = self.routines.agents.get_mut(&agent) {
                                        st.entertainment_visits =
                                            st.entertainment_visits.saturating_add(1);
                                    }
                                    recorded_custom_event = true;
                                    self.record_assemblage_event(ActorObjectAssemblage {
                                        tick: now,
                                        actor: agent,
                                        object: AssemblageObject::Fixture(
                                            worldgen::config::FixtureKind::DiningTable,
                                        ),
                                        icatus: IcatusDivision::SelfCareMaintenance,
                                        isic: Some(IsicSection::I),
                                        affordance: AffordanceKind::RestaurantTable,
                                        stock_delta: None,
                                        cents_delta: paid,
                                        outcome_tag: "leisure_restaurant".to_string(),
                                    });
                                }
                            }
                            _ => {
                                // A visit that lost its seat or failed to pay
                                // must not turn into a successful free activity.
                                recorded_custom_event = true;
                                if let Some((venue, paid)) =
                                    self.settle_leisure(agent, reserved_visit, visit, now)
                                {
                                    let other = act;
                                    drives.apply_entertainment(24, 15);
                                    let social_gain = match other {
                                        LeisureActivity::Partying
                                        | LeisureActivity::Karaoke
                                        | LeisureActivity::Sports => 22,
                                        LeisureActivity::Reading => 6,
                                        _ => 14,
                                    };
                                    drives.apply_social(social_gain);
                                    needs.morale = needs.morale.saturating_add(6).min(100);
                                    needs.stress = needs.stress.saturating_sub(8);
                                    let venue_staff = venue.filter(|_| paid > 0).and_then(|site| {
                                        self.nearest_on_duty_staff_at(site, agent)
                                    });
                                    let (leisure_verb, leisure_item) = match other {
                                        LeisureActivity::Reading => {
                                            (InteractionVerb::ReadFlip, ItemKind::Paperback)
                                        }
                                        LeisureActivity::Gaming => {
                                            (InteractionVerb::EquipUse, ItemKind::GamingHandheld)
                                        }
                                        LeisureActivity::Sports | LeisureActivity::Gyms => {
                                            (InteractionVerb::EquipUse, ItemKind::Basketball)
                                        }
                                        LeisureActivity::Karaoke | LeisureActivity::Partying => {
                                            if venue_staff.is_some() {
                                                (InteractionVerb::OfferHandoff, ItemKind::CraftSoda)
                                            } else {
                                                (InteractionVerb::ConsumeDrink, ItemKind::CraftSoda)
                                            }
                                        }
                                        _ => (InteractionVerb::EquipUse, ItemKind::Paperback),
                                    };
                                    fx_event = Some((
                                        leisure_verb,
                                        Some(leisure_item),
                                        venue_staff,
                                        -(paid.clamp(0, i64::from(i32::MAX)) as i32),
                                    ));
                                    self.record_assemblage_event(ActorObjectAssemblage {
                                        tick: now,
                                        actor: agent,
                                        object: obj,
                                        icatus,
                                        isic,
                                        affordance: aff,
                                        stock_delta: None,
                                        cents_delta: paid,
                                        outcome_tag: "leisure_entertainment".to_string(),
                                    });
                                }
                            }
                        },
                        _ => {}
                    }
                }

                if let Some((verb, item, target_actor, cents_delta)) = fx_event {
                    self.push_interaction_fx(SkuInteractionEvent {
                        tick: now,
                        actor: agent,
                        target_actor,
                        pos: claimed.map_or(agent_sp, |(_, _, at)| at),
                        verb,
                        item,
                        hs_family: None,
                        settled_service: settles_on_completion(finished.kind)
                            || finished.kind == AtomicKind::DrinkTea
                            || (claimed.is_some()
                                && matches!(
                                    finished.kind,
                                    AtomicKind::EatMeal
                                        | AtomicKind::LunchBreak
                                        | AtomicKind::DrinkWater
                                )),
                        cents_delta,
                    });
                }

                if !recorded_custom_event {
                    self.record_assemblage_event(ActorObjectAssemblage {
                        tick: now,
                        actor: agent,
                        object: obj,
                        icatus,
                        isic,
                        affordance: aff,
                        stock_delta,
                        cents_delta: 0,
                        outcome_tag: "atomic_complete".to_string(),
                    });
                }
            }
        }

        // Evaluate live deterministic weather / labor / dirty-restroom condition triggers.
        let latest_apparel = self.agents.apparel_of(agent);
        environment.has_rain_gear = latest_apparel.has_rain_gear;
        environment.has_winter_coat = latest_apparel.has_winter_coat;
        environment.dirty_restroom_exposure = dirty_restroom_exposure;
        needs.evaluate_condition_triggers(&mut conds, environment);

        if self
            .routines
            .agents
            .get(&agent)
            .is_some_and(|s| s.active_atomic.is_none() && s.active_procedure.is_some())
        {
            self.advance_agent_procedure(agent);
        }

        self.agents.set_needs(agent, needs);
        self.agents.set_conditions(agent, conds);
        self.agents.set_drives(agent, drives);
    }

    fn eval_procedure_condition(&self, agent: AgentId, cond: ProcedureCondition) -> bool {
        match cond {
            ProcedureCondition::HasPower => self.agent_power_available(agent),
            ProcedureCondition::HasWater => {
                self.agent_water_available(agent)
                    || self
                        .agents
                        .bag_of(agent)
                        .iter()
                        .any(|s| s.item == ItemKind::WaterMeasure && s.quantity > 0)
            }
            ProcedureCondition::HasItem(item) => self
                .agents
                .bag_of(agent)
                .iter()
                .any(|s| s.item == item && s.quantity > 0),
            ProcedureCondition::HasAffordance(kind) => self
                .procedure_service(agent, kind, self.inhabitant_tick())
                .is_some(),
            ProcedureCondition::HasTelevision => {
                !self.televisions.is_empty() && self.agent_power_available(agent)
            }
            ProcedureCondition::HasRadio => {
                (!self.radios.is_empty()
                    || self
                        .ai_state
                        .affordances
                        .has_kind(AffordanceKind::Radio, None))
                    && self.agent_power_available(agent)
            }
            ProcedureCondition::HasAnyFood => self
                .agents
                .bag_of(agent)
                .iter()
                .any(|s| s.item.ready_to_eat() && s.quantity > 0),
        }
    }

    pub fn start_agent_procedure(&mut self, agent: AgentId, proc: RoutineProcedure) {
        let state = self.routines.agents.entry(agent).or_default();
        state.active_procedure = Some(proc);
        self.advance_agent_procedure(agent);
    }

    /// Resolve a horizontal target on the actor's actual level. Reaching a
    /// landing spends this action on the transition. A blocked link leaves
    /// both the position and goal on the departure landing.
    fn approach_floor_leg(
        &mut self,
        agent: AgentId,
        goal: StoreyPosition,
        stairs_ready: bool,
    ) -> (StoreyPosition, bool) {
        use crate::storey::FloorLeg;
        let cur = self.agent_position(agent);
        match self.floor_leg(cur, goal) {
            None => (cur, false),
            Some(FloorLeg::Walk(point)) => (
                StoreyPosition {
                    point,
                    level: cur.level,
                },
                false,
            ),
            Some(FloorLeg::Stairs { landing, ascending }) => {
                if cur.point != landing {
                    return (
                        StoreyPosition {
                            point: landing,
                            level: cur.level,
                        },
                        false,
                    );
                }
                let moved = stairs_ready && self.use_stairs_for(agent, ascending);
                (self.agent_position(agent), moved)
            }
        }
    }

    /// One cardinal step or a single stair action, using the agent's
    /// own building, permissions and floor even outside the camera.
    pub(crate) fn step_toward_fixture(&mut self, agent: AgentId, goal: StoreyPosition) -> bool {
        let cur = self.agent_position(agent);
        let (dest, transitioned) = self.approach_floor_leg(agent, goal, true);
        if let Some(km) = self.agents.get_kinematic_mut(agent) {
            km.goal_x = dest.point.x;
            km.goal_y = dest.point.y;
        }
        if transitioned || cur == dest {
            return transitioned;
        }
        let Some(next) = self
            .local_actor_path(agent, dest.point)
            .and_then(|path| path.first().copied())
        else {
            return false;
        };
        let at = StoreyPosition {
            point: next,
            level: cur.level,
        };
        if let Some(door) = self.door_on_step(cur, at)
            && !self.door_open_at(door)
            && self.operate_door_for(agent, next, true) != crate::ActionResult::DoorOpened
        {
            return false;
        }
        let Some(km) = self.agents.get_kinematic_mut(agent) else {
            return false;
        };
        km.pos_x = next.x;
        km.pos_y = next.y;
        km.sub_x = 0;
        km.sub_y = 0;
        km.facing = worldgen::geom::facing_between(cur.point, next).expect("cardinal path");
        km.blocked_ticks = 0;
        if next == dest.point {
            km.flags &= !FLAG_IN_TRANSIT;
        } else {
            km.flags |= FLAG_IN_TRANSIT;
        }
        true
    }
    fn advance_agent_procedure(&mut self, agent: AgentId) {
        for _ in 0..16 {
            let step = {
                let Some(state) = self.routines.agents.get(&agent) else {
                    return;
                };
                let Some(proc) = &state.active_procedure else {
                    return;
                };
                if proc.completed {
                    None
                } else {
                    proc.current_step().cloned()
                }
            };
            let Some(step) = step else {
                if let Some(state) = self.routines.agents.get_mut(&agent) {
                    state.active_procedure = None;
                }
                return;
            };
            match step {
                ProcedureStep::Branch { cond, .. } => {
                    let take_then = self.eval_procedure_condition(agent, cond);
                    if let Some(state) = self.routines.agents.get_mut(&agent)
                        && let Some(proc) = &mut state.active_procedure
                    {
                        proc.expand_branch(take_then);
                    }
                }
                ProcedureStep::StartMedia(ch) => {
                    self.start_agent_media(agent, ch);
                    if let Some(state) = self.routines.agents.get_mut(&agent)
                        && let Some(proc) = &mut state.active_procedure
                    {
                        proc.advance_step();
                    }
                }
                ProcedureStep::StopMedia => {
                    self.stop_agent_media(agent);
                    if let Some(state) = self.routines.agents.get_mut(&agent)
                        && let Some(proc) = &mut state.active_procedure
                    {
                        proc.advance_step();
                    }
                }
                ProcedureStep::MoveToAffordance {
                    kind,
                    max_wait_ticks,
                } => {
                    let pos = self.agent_position(agent);
                    let now = self.inhabitant_tick();
                    let mut progressed = false;
                    if let Some((key, at, site, side)) = self
                        .procedure_service(agent, kind, now)
                        .map(|a| (a.id, a.at, a.building, a.standing()))
                    {
                        let goal = side.unwrap_or(at);
                        let arrived = |w: &Self, p| {
                            side.is_none_or(|standing| standing == p)
                                && w.touches_service(p, at, site)
                        };
                        let managed = self
                            .routines
                            .agents
                            .get(&agent)
                            .is_some_and(|r| r.chain.is_some())
                            && !self.is_active_protagonist(agent);
                        if !arrived(self, pos) {
                            if managed {
                                // Only the crowd can commit this step. A reservation
                                // by itself is not movement and cannot reset a timeout.
                                progressed = self
                                    .routines
                                    .journeys
                                    .get(&agent)
                                    .is_some_and(|p| p.departed(pos));
                                let home = self.household_of(agent).map_or(at, |h| h.home);
                                self.advance_journey(
                                    agent,
                                    journey::Trip {
                                        goal,
                                        home,
                                        venue: None,
                                        household: None,
                                        vehicle: crate::actions::VehicleMode::Walk,
                                        ticks: 1,
                                        now,
                                    },
                                    arrived,
                                );
                            } else {
                                progressed = self.step_toward_fixture(agent, goal);
                            }
                        }
                        if arrived(self, self.agent_position(agent))
                            && self.ai_state.affordances.claim_affordance_at(
                                agent,
                                key,
                                now,
                                now.saturating_add(24),
                            )
                        {
                            if managed {
                                self.rest_at_current_position(agent);
                            }
                            if let Some(state) = self.routines.agents.get_mut(&agent) {
                                state.claimed_affordance = Some(key);
                                if let Some(proc) = &mut state.active_procedure {
                                    proc.advance_step();
                                }
                            }
                            continue;
                        }
                    }
                    if let Some(proc) = self
                        .routines
                        .agents
                        .get_mut(&agent)
                        .and_then(|state| state.active_procedure.as_mut())
                    {
                        if progressed {
                            proc.waited_ticks = 0;
                        } else if proc.record_wait_tick(max_wait_ticks) {
                            self.rest_at_current_position(agent);
                        }
                    }
                    return;
                }
                ProcedureStep::AcquireItem {
                    item,
                    max_wait_ticks,
                } => {
                    if self.eval_procedure_condition(agent, ProcedureCondition::HasItem(item)) {
                        if let Some(state) = self.routines.agents.get_mut(&agent)
                            && let Some(proc) = &mut state.active_procedure
                        {
                            proc.advance_step();
                        }
                    } else if self.resident_at_home(agent, self.agent_position(agent))
                        && let Some(home_pt) = self.household_of(agent).map(|h| h.home.point)
                        && self.economy.spoilage.consume_from_site(home_pt, item, 1) > 0
                    {
                        self.agents.add_bag_item(agent, item, 1);
                        if let Some(state) = self.routines.agents.get_mut(&agent)
                            && let Some(proc) = &mut state.active_procedure
                        {
                            proc.advance_step();
                        }
                    } else if let Some(state) = self.routines.agents.get_mut(&agent)
                        && let Some(proc) = &mut state.active_procedure
                    {
                        let _ = proc.record_wait_tick(max_wait_ticks);
                        return;
                    }
                }
                ProcedureStep::RunAtomic(kind) => {
                    if self.start_agent_atomic(agent, kind).is_ok() {
                        if let Some(state) = self.routines.agents.get_mut(&agent)
                            && let Some(proc) = &mut state.active_procedure
                        {
                            proc.advance_step();
                        }
                        return;
                    }
                    self.release_agent_affordance_claim(agent);
                    if let Some(state) = self.routines.agents.get_mut(&agent)
                        && let Some(proc) = &mut state.active_procedure
                    {
                        proc.timed_out = true;
                        proc.completed = true;
                    }
                    return;
                }
            }
        }
    }

    /// Safely handle Tier 0 <-> Tier 1 <-> Tier 2 demotion while an agent holds an active `WorkBuffer`,
    /// guaranteeing `sum(items) == const` across tier transitions!
    pub fn demote_agent_with_routine_preservation(&mut self, agent: AgentId, far_pos: Point) {
        if let Some(km) = self.agents.get_kinematic_mut(agent) {
            km.pos_x = far_pos.x;
            km.pos_y = far_pos.y;
        }
        let now = self.inhabitant_tick();
        if let Some(state) = self.routines.agents.get(&agent)
            && let Some(active) = &state.active_atomic
            && !active.work_buffer.is_empty()
        {
            let due = now.saturating_add(u64::from(active.remaining_ticks));
            self.agents.set_work_order(
                agent,
                Some(WorkOrder {
                    target: active.work_buffer.target,
                    started_tick: active.started_tick,
                    due_tick: due,
                    work_buffer: active.work_buffer.reserved.iter().copied().collect(),
                }),
            );
        }
        let focus = self.player;
        self.tiers.sync_tiers(&mut self.agents, focus, now);
    }

    pub fn step_all_routines(&mut self) -> usize {
        self.step_circadian_routines(1)
    }

    fn build_open_venue_availability(&self, minute: u16) -> OpenVenueAvailability {
        let has_grocery = self
            .economy
            .grocery_sites
            .iter()
            .any(|&s| self.is_venue_open_and_staffed(s, minute));
        let has_toiletry_shop = self.economy.grocery_sites.iter().any(|&s| {
            self.is_venue_open_and_staffed(s, minute)
                && (self.economy.spoilage.site_qty(s, ItemKind::Soap) > 0
                    || self.economy.spoilage.site_qty(s, ItemKind::BlankPaper) > 0)
        });
        let has_diner = self
            .routines
            .venues
            .diners
            .iter()
            .any(|&d| self.is_venue_open_and_staffed(d, minute));
        let has_ent = self
            .routines
            .venues
            .entertainment_venues
            .iter()
            .any(|&v| self.is_venue_open_and_staffed(v, minute));
        let has_public_restroom = !self.routines.venues.public_restrooms.is_empty();
        OpenVenueAvailability {
            has_grocery,
            has_toiletry_shop,
            has_diner,
            has_cinema: has_ent,
            has_arcade: has_ent,
            has_bar: has_ent && !(2 * 60..16 * 60).contains(&minute),
            has_cafe: has_diner,
            has_park: true,
            has_library: has_ent && (8 * 60..21 * 60).contains(&minute),
            has_gym: has_ent,
            has_public_restroom,
        }
    }

    fn classify_venue_tag(
        &self,
        pos: StoreyPosition,
        home_pt: Point,
        work_pt: Option<Point>,
    ) -> u8 {
        if pos.level != 0 || self.is_indoor_or_building_tile(pos.point) {
            if pos
                .point
                .x
                .abs_diff(home_pt.x)
                .saturating_add(pos.point.y.abs_diff(home_pt.y))
                <= 10
            {
                return venue_tag::HOME;
            }
            if let Some(&role) = self.routines.facility_roles.get(&pos.point) {
                return match role {
                    FacilityRole::Grocery
                    | FacilityRole::Bookshop
                    | FacilityRole::HardwareStore
                    | FacilityRole::ClothingShop
                    | FacilityRole::Laundromat => venue_tag::SHOP,
                    FacilityRole::Diner | FacilityRole::Cafe => venue_tag::DINER,
                    FacilityRole::Entertainment => venue_tag::ENTERTAINMENT,
                    FacilityRole::PublicRestroom | FacilityRole::SanitationDepot => {
                        venue_tag::RESTROOM
                    }
                    FacilityRole::Clinic => venue_tag::CLINIC,
                    FacilityRole::Hotel => venue_tag::HOTEL,
                    FacilityRole::School | FacilityRole::Library | FacilityRole::CivicBankPost => {
                        venue_tag::CIVIC_PARK
                    }
                    FacilityRole::Farm
                    | FacilityRole::Mill
                    | FacilityRole::Bakery
                    | FacilityRole::Dairy
                    | FacilityRole::SoapPaperWorks
                    | FacilityRole::TextileApparelWorks
                    | FacilityRole::Factory
                    | FacilityRole::Warehouse
                    | FacilityRole::UtilityPlant => venue_tag::WORKPLACE,
                };
            }
            if work_pt.is_some_and(|w| {
                pos.point
                    .x
                    .abs_diff(w.x)
                    .saturating_add(pos.point.y.abs_diff(w.y))
                    <= 10
            }) {
                return venue_tag::WORKPLACE;
            }
            return venue_tag::CIVIC_PARK;
        }
        venue_tag::OUTDOOR
    }

    /// True while a vehicle or a transit service owns this tick's movement.
    fn step_npc_commute_transport(
        &mut self,
        id: AgentId,
        cur: StoreyPosition,
        nav_target: StoreyPosition,
        hh_id: Option<u64>,
        vmode: crate::actions::VehicleMode,
        now_tick: u64,
    ) -> bool {
        use crate::actions::VehicleMode;

        let dist = cur
            .point
            .x
            .abs_diff(nav_target.point.x)
            .saturating_add(cur.point.y.abs_diff(nav_target.point.y));

        if let Some(vid) = self.driving_vehicle_for(id) {
            if let Some(car) = self.parking.vehicles.get(&vid).copied() {
                self.drive_commute(id, car, nav_target.point, now_tick);
                return true;
            }
            return false;
        }

        if self.npc_custody.buses.contains_key(&id) {
            let _ = self.alight_bus_for(id);
            let still_riding = self.npc_custody.buses.contains_key(&id);
            if !still_riding {
                self.routines
                    .agents
                    .entry(id)
                    .or_default()
                    .vehicle_board_cooldown_until = now_tick.saturating_add(90);
            }
            return still_riding;
        }
        if self.npc_custody.surface_rails.contains_key(&id) {
            if let Some(&ride) = self.npc_custody.surface_rails.get(&id)
                && self
                    .surface_rail_pose(ride.line)
                    .and_then(|p| p.berth)
                    .is_some_and(|stop| stop != ride.boarded_at)
            {
                let _ = self.alight_surface_rail_for(id);
            }
            let still_riding = self.npc_custody.surface_rails.contains_key(&id);
            if !still_riding {
                self.routines
                    .agents
                    .entry(id)
                    .or_default()
                    .vehicle_board_cooldown_until = now_tick.saturating_add(90);
            }
            return still_riding;
        }
        if self.npc_custody.trains.contains_key(&id) {
            let _ = self.alight_train_for(id);
            let still_riding = self.npc_custody.trains.contains_key(&id);
            if !still_riding {
                self.routines
                    .agents
                    .entry(id)
                    .or_default()
                    .vehicle_board_cooldown_until = now_tick.saturating_add(90);
            }
            return still_riding;
        }
        if self.npc_custody.ferries.contains_key(&id) {
            if let Some(&ride) = self.npc_custody.ferries.get(&id)
                && self
                    .ferry_pose(ride.route)
                    .and_then(|p| p.berth)
                    .is_some_and(|stop| stop != ride.boarded_at)
            {
                let _ = self.alight_ferry_for(id);
            }
            let still_riding = self.npc_custody.ferries.contains_key(&id);
            if !still_riding {
                self.routines
                    .agents
                    .entry(id)
                    .or_default()
                    .vehicle_board_cooldown_until = now_tick.saturating_add(90);
            }
            return still_riding;
        }

        if cur.level != 0 || dist <= 64 || self.is_indoor_or_building_tile(cur.point) {
            return false;
        }
        if self
            .routines
            .agents
            .get(&id)
            .is_some_and(|st| now_tick < st.vehicle_board_cooldown_until)
        {
            return false;
        }

        // 3. Board own household's idle `ParkedVehicle` (`Car` / `Bicycle`) if adjacent (`<= 2` tiles).
        if let Some(hid) = hh_id {
            let owned_vid = self
                .parking
                .vehicles
                .values()
                .find(|v| {
                    v.owner_household == Some(hid)
                        && v.in_use_by.is_none()
                        && v.parked_at
                            .x
                            .abs_diff(cur.point.x)
                            .saturating_add(v.parked_at.y.abs_diff(cur.point.y))
                            <= 2
                })
                .map(|v| v.id);
            if let Some(vid) = owned_vid
                && self.board_vehicle_for(id, vid)
            {
                return true;
            }
        }

        // 4. Opportunistic physical public-transit boarding when standing at a real berthed stop/pier.
        match vmode {
            VehicleMode::Bus => {
                let bus_line = match self.worldgen() {
                    WorldSource::Region(r) => r
                        .bus_loops()
                        .find(|b| b.stops.iter().any(|s| s.boarding == cur.point))
                        .map(|b| b.id),
                    WorldSource::Expedition(_) => None,
                };
                if let Some(line) = bus_line
                    && self.board_bus_for(id, line) == crate::BusAction::Boarded
                {
                    return true;
                }
            }
            VehicleMode::SurfaceRail => {
                if let Some((line, _)) = self.nearby_surface_rail_at(cur.point, 2)
                    && self.board_surface_rail_for(id, line) == crate::SurfaceRailAction::Boarded
                {
                    return true;
                }
            }
            VehicleMode::Ferry => {
                if let Some((route, _)) = self.nearby_ferry_at(cur.point, 4)
                    && self.board_ferry_for(id, route) == crate::FerryAction::Boarded
                {
                    return true;
                }
            }
            _ => {}
        }
        false
    }

    /// Direct interactions are timed even in a region with no populated
    /// households. At high time scales the lease must outlive the last
    /// tick of the action, including when a single update crosses it.
    pub(crate) fn step_direct_fixtures(
        &mut self,
        elapsed_ticks: u64,
    ) -> smallvec::SmallVec<[AgentId; 2]> {
        // Explicit actions keep their original actor even when the player
        // switches characters. Use stable order for simultaneous settlement.
        let mut actors: smallvec::SmallVec<[AgentId; 2]> = self
            .routines
            .agents
            .iter()
            .filter(|(_, s)| s.active_player_fixture.is_some() && s.active_atomic.is_some())
            .map(|(&id, _)| id)
            .collect();
        actors.sort_unstable_by_key(|id| id.0);
        for &id in &actors {
            if !self.agents.is_alive(id) {
                self.abort_agent_atomic(id, true);
                continue;
            }
            self.step_agent_interval(id, elapsed_ticks);
        }
        actors
    }

    /// Advance live AI desires, fixture-level circadian routines, zero-teleport `TierSim`
    /// waypoint goals, grounded toiletry/pantry/dining/entertainment/wage execution,
    /// `CharacterDrivesPacked`, `current_atomic`, `current_desire`, and 24h trajectory rings.
    pub fn step_circadian_routines(&mut self, elapsed_ticks: u64) -> usize {
        if elapsed_ticks == 0 {
            return 0;
        }
        // Scheduled work begins at a tick boundary. Save the fractional
        // part of the frame for direct interactions after this interval.
        // This also applies when callers step the simulation in whole ticks.
        let remainder = std::mem::take(&mut self.tick_phase);
        let stepped = self.schedule_routines(elapsed_ticks);
        self.tick_phase = remainder;
        stepped
    }

    fn schedule_routines(&mut self, elapsed_ticks: u64) -> usize {
        let clock = self.world_clock();
        let minute = clock.minute_of_day;
        let hour = clock.hour();
        let now_tick = clock.total_ticks;
        let day = (now_tick / crate::economy::spoilage::TICKS_PER_DAY) as u32;
        let ticket_day = self.ticket_day();
        let is_weekend = clock.is_weekend();

        let direct = self.step_direct_fixtures(elapsed_ticks);
        self.ai_state.affordances.expire_claims(now_tick);
        self.mark_standing_room();
        let mut traffic = attendance::FixtureTraffic::survey(self);
        let open_venues = self.build_open_venue_availability(minute);
        let dirty_restrooms = self.dirty_restrooms();
        let utility_outages = self.active_utility_outage_districts();
        self.dispatch_relief(&utility_outages, now_tick);
        let has_clinic_any = !self.routines.venues.clinics.is_empty();
        let has_laundromat_any = !self.routines.venues.laundromats.is_empty();
        let has_clothing_shop_any = !self.routines.venues.clothing_shops.is_empty();
        let has_school_any = !self.routines.venues.schools.is_empty();
        let has_civic_any = !self.routines.venues.civic_bank_posts.is_empty()
            || !self.routines.venues.libraries.is_empty();

        let len = self.agents.kinematics().len();
        let large_crowd = self.agents.len() > 512 && elapsed_ticks > 1;
        let shoppers = self.household_errands(clock);
        let orders = self.expected_pantry_orders();
        let mut stepped = 0usize;

        for idx in 0..len {
            if (self.agents.kinematics()[idx].flags & FLAG_ALIVE) == 0 {
                continue;
            }
            let id = AgentId(idx as u32);
            if direct.contains(&id) {
                if !self.is_active_protagonist(id) {
                    self.tiers.hold_position(id, self.agent_position(id));
                }
                stepped += 1;
                continue;
            }
            if self.is_active_protagonist(id) {
                if self.routines.agents.contains_key(&id) {
                    self.step_agent_interval(id, elapsed_ticks);
                    stepped += 1;
                }
                continue;
            }
            let tier = self.agents.kinematics()[idx].tier;

            let Some(chain_meta) = self.routines.agents.get(&id).and_then(|s| {
                let c = s.chain.as_ref()?;
                let rest_day = self.rest_day_for(id, clock, c);
                Some((
                    c.stage_for_minute(minute, rest_day),
                    rest_day,
                    c.shift,
                    c.shift.wake_minute(),
                    c.shift.lunch_minute(),
                    c.breakfast_variant,
                    c.vehicle_mode,
                    c.transit_media,
                    c.evening_leisure,
                    c.workplace.is_some(),
                ))
            }) else {
                if self.routines.agents.contains_key(&id) {
                    self.step_agent_interval(id, elapsed_ticks);
                    stepped += 1;
                }
                continue;
            };

            let (
                stage,
                rest_day,
                shift,
                wake_min,
                lunch_min,
                variant,
                vmode,
                tmedia,
                leisure,
                has_wp,
            ) = chain_meta;
            let cur_pos = self.agent_position(id);
            let cur_indoors = cur_pos.level != 0 || self.is_indoor_or_building_tile(cur_pos.point);

            // 1. Tick CharacterDrivesPacked cleanly (realistic circadian nocturnal bladder fill
            //    while sleeping or resting indoors overnight so residents wake at most once).
            let active_atomic_kind_now = self
                .routines
                .agents
                .get(&id)
                .and_then(|s| s.active_atomic.as_ref().map(|a| a.kind));
            let active_atomic_code_now = self
                .routines
                .agents
                .get(&id)
                .and_then(|s| {
                    s.active_atomic
                        .as_ref()
                        .map(ActiveAtomic::effective_atomic_code)
                })
                .unwrap_or(atomic_code::NONE);
            let was_sleeping = self.routines.agents.get(&id).is_some_and(|s| s.sleeping)
                || active_atomic_kind_now == Some(AtomicKind::Sleep);
            let mut drives = interval::drives_over(
                self.agents.drives_of(id),
                now_tick,
                elapsed_ticks,
                stage,
                active_atomic_kind_now,
                was_sleeping,
                cur_indoors,
            );
            // A normal distant walk can batch up to three decisions. As soon
            // as a trip has a deadline, continue on every slice, including
            // at doors and landings where one path segment ends. Keep the
            // movement allowance on exactly the same cadence as decisions.
            let needs = self.agents.needs_of(id);
            let conds = self.agents.conditions_of(id);
            let batch_walk = large_crowd
                && tier == 2
                // Two people on opposite schedules cannot exchange places at
                // a single-file exit. Rejoin the common clock after a denied
                // step, until the route advances or the walker stops.
                && self.agents.kinematics()[idx].blocked_ticks == 0
                && active_atomic_kind_now.is_none()
                && !drives.bladder_urgent()
                && !needs.has_critical_emergency(conds)
                && self
                    .agent_routine(id)
                    .is_none_or(|s| s.active_procedure.is_none() && s.committed_restroom.is_none());
            if batch_walk && !(idx as u64 + now_tick / elapsed_ticks).is_multiple_of(3) {
                self.agents.set_drives(id, drives);
                self.step_agent_interval(id, elapsed_ticks);
                stepped += 1;
                continue;
            }
            let (dinner_min, hh_members_len, household_home, hh_id_opt) = self
                .household_of(id)
                .map_or((18 * 60 + 30, 1usize, None, None), |h| {
                    (h.dinner_minute, h.members.len(), Some(h.home), Some(h.id))
                });
            let circuit = self.ensure_circadian_circuit(id);
            let pantry = household_home.unwrap_or(circuit.home_slots[0]);
            let home_pt = pantry.point;

            self.put_away_purchase(id, cur_pos);

            // 3. Evaluate live UtilityScorer::select_goal_with_profile + DesiringMachine from
            //    real needs, conditions, apparel wear, demographics, wallet & unmet-need duties!
            let econ_sid = self.economy_agent_id(id);
            let wallet_cents = self.agent_wallet_cents(econ_sid);
            let apparel = self.agents.apparel_of(id);
            let traits = Traits::from_stable_id(econ_sid);
            let member_opt = self.households.member_of_agent(id).copied();
            let member_age = member_opt.map_or(30, |m| m.age_years);
            let member_bracket = member_opt.map_or(AgeBracket::Adult, |m| m.bracket);
            let is_adult = member_bracket == AgeBracket::Adult;
            let member_wp = if is_adult {
                member_opt.map_or(circuit.work_building, |m| m.workplace)
            } else {
                None
            };
            let member_role = if is_adult {
                member_opt.and_then(|m| m.occupation_role).or_else(|| {
                    member_wp.and_then(|w| self.routines.facility_roles.get(&w).copied())
                })
            } else {
                None
            };

            let pantry_units = self.economy.spoilage.ready_servings(home_pt);
            let coming = hh_id_opt.and_then(|key| orders.get(&key).copied());
            let pantry_low = pantry_units + u32::from(coming.map_or(0, |(_, qty)| qty))
                < (hh_members_len as u32).saturating_mul(4).max(4);
            let (bath_tp, bath_soap) = self.venue_toiletry_units(home_pt);
            let bath_low = bath_tp < 3 || bath_soap < 4;
            drives.set_flag(
                CharacterDrivesPacked::DRIVE_FLAG_SHOPPING_NEEDED,
                pantry_low || bath_low,
            );
            drives.set_flag(
                CharacterDrivesPacked::DRIVE_FLAG_LAUNDRY_NEEDED,
                apparel.needs_laundry(),
            );
            drives.set_flag(
                CharacterDrivesPacked::DRIVE_FLAG_APPAREL_NEEDED,
                apparel.needs_replacement(),
            );

            // Reset daily stage completion cleanly every simulated day so Day 2 / Day 3+
            // reliably execute MorningWakeUpHygiene (daily shower) & BreakfastAndMedia!
            if let Some(st) = self.routines.agents.get_mut(&id)
                && st.last_stage_reset_day != Some(day)
            {
                st.completed_stages_today.clear();
                st.last_stage_reset_day = Some(day);
            }

            let (prev_goal, prev_venue_target, prev_goal_hold_until) = self
                .routines
                .agents
                .get(&id)
                .map_or((AiGoal::Idle, None, 0), |s| {
                    (
                        s.active_goal.unwrap_or(AiGoal::Idle),
                        s.active_venue_target,
                        s.goal_hold_until,
                    )
                });
            let util_ctx = UtilityContext {
                clock,
                shift,
                has_open_blackboard_job: None,
                pantry_low,
                alarm_ringing: minute == wake_min,
                has_workplace: is_adult && (has_wp || member_wp.is_some()),
            };
            let profile_ext = UtilityProfileExt {
                rest_day: Some(rest_day),
                age_years: member_age,
                apparel,
                has_clinic: has_clinic_any,
                has_laundromat: has_laundromat_any,
                has_clothing_shop: has_clothing_shop_any,
                has_school: has_school_any,
                has_civic_bank_post: has_civic_any,
                has_dirty_restroom_duty: is_adult
                    && matches!(
                        member_role,
                        Some(FacilityRole::SanitationDepot | FacilityRole::PublicRestroom)
                    )
                    && !dirty_restrooms.is_empty(),
                has_utility_fault_duty: is_adult
                    && member_role == Some(FacilityRole::UtilityPlant)
                    && !utility_outages.is_empty(),
                has_freight_duty: is_adult
                    && member_role == Some(FacilityRole::Warehouse)
                    && stage == LifeCycleStage::WorkdayAndReturn,
                has_restock_duty: is_adult
                    && matches!(
                        member_role,
                        Some(
                            FacilityRole::Grocery
                                | FacilityRole::Bookshop
                                | FacilityRole::HardwareStore
                                | FacilityRole::ClothingShop
                        )
                    )
                    && stage == LifeCycleStage::WorkdayAndReturn,
                has_clinic_staff_duty: is_adult
                    && member_role == Some(FacilityRole::Clinic)
                    && stage == LifeCycleStage::WorkdayAndReturn,
            };
            let scored = UtilityScorer::select_goal_with_profile(
                prev_goal,
                needs,
                drives,
                conds,
                traits,
                util_ctx,
                wallet_cents,
                open_venues,
                profile_ext,
            );
            let desire_dec =
                evaluate_agent_desire(needs, drives, wallet_cents, hour, traits, open_venues);
            // Scores are proposals. Only promote one to an executable goal
            // after resolving its destination. A failed search must not turn
            // an ordinary schedule waypoint into a shop, clinic or venue.
            let mut active_goal = AiGoal::Idle;
            let mut desire_tag = desire_dec.desire;
            let idle_walk = if stage == LifeCycleStage::EveningLeisure && prev_goal == AiGoal::Idle
            {
                self.routines.journeys.get(&id).map(|path| path.destination)
            } else {
                None
            };
            let scheduled = circuit.scheduled_stop(stage, minute, wake_min, dinner_min, idle_walk);
            let mut target_pos = scheduled.position();
            let mut venue_override: Option<Point> = None;
            let mut garment = None;

            let pending_wash = self
                .routines
                .agents
                .get(&id)
                .is_some_and(|s| s.pending_wash_hands);
            let carrying_home = self
                .routines
                .agents
                .get(&id)
                .is_some_and(|s| s.carried_purchase.is_some());
            let d_home_now = cur_pos
                .point
                .x
                .abs_diff(home_pt.x)
                .saturating_add(cur_pos.point.y.abs_diff(home_pt.y));
            // Hysteresis band for sleep: enter at BedtimeAndSleep or fatigue >= 74, hold until <= 35.
            let wants_sleep_now = stage == LifeCycleStage::BedtimeAndSleep
                || needs.fatigue >= 74
                || ((prev_goal == AiGoal::Sleep || was_sleeping) && needs.fatigue > 35);
            let last_shop_tick = self
                .routines
                .agents
                .get(&id)
                .map_or(0, |s| s.last_shop_tick);
            let shop_cooldown_ok = now_tick >= last_shop_tick.saturating_add(60);
            let last_laundry_tick = self
                .routines
                .agents
                .get(&id)
                .map_or(0, |s| s.last_laundry_tick);
            let laundry_cooldown_ok = now_tick >= last_laundry_tick.saturating_add(180);
            let last_apparel_tick = self
                .routines
                .agents
                .get(&id)
                .map_or(0, |s| s.last_apparel_tick);
            let apparel_cooldown_ok = now_tick >= last_apparel_tick.saturating_add(240);
            let last_warmth_tick = self
                .routines
                .agents
                .get(&id)
                .map_or(0, |s| s.last_warmth_tick);
            let warmth_cooldown_ok = now_tick >= last_warmth_tick.saturating_add(45);
            let active_blocked_venues: SmallVec<[Point; 16]> = self
                .routines
                .agents
                .get(&id)
                .map(|s| s.collect_active_blocked_venues(now_tick))
                .unwrap_or_default();
            let is_venue_blocked = |pt: Point| -> bool { active_blocked_venues.contains(&pt) };

            // A long return to a private bathroom needs an earlier start.
            let committed_rr =
                self.committed_bathroom(id, &circuit, &active_blocked_venues, &traffic);
            let restroom = committed_rr.or_else(|| {
                // Finish the ascent to the household bathroom on the
                // way to a late meal. Walking back downstairs to a public
                // fixture would require making the entire trip twice.
                let returning_for_food = prev_goal == AiGoal::EatMeal
                    && needs.hunger >= 68
                    && pantry_units > 0
                    && self
                        .routines
                        .journeys
                        .get(&id)
                        .is_some_and(|j| j.destination == circuit.home_kitchen)
                    && (self.effective_building_id_at(cur_pos.point)
                        == Some(circuit.home_building)
                        || self
                            .resolve_non_grid_at(cur_pos.point)
                            .is_some_and(|(_, fx)| fx.door == circuit.home_building));
                if drives.bladder < 40 {
                    Some(circuit.home_toilet)
                } else if returning_for_food && self.building_has_water(circuit.home_building) {
                    Some(self.home_wash_stop(id, &circuit, AffordanceKind::Toilet, &traffic))
                } else {
                    self.find_washroom(id, cur_pos, &circuit, AffordanceKind::Toilet, &traffic)
                }
            });
            let best_rr_preview = restroom.unwrap_or(circuit.home_toilet);
            let approach = approach::fixture_ticks(cur_pos, best_rr_preview);
            // Once en route, keep the table until the kitchen closes or a
            // higher priority need intervenes. A routine break can wait.
            let dinner_in_progress = prev_goal == AiGoal::DineOut
                && self.routines.journeys.contains_key(&id)
                && prev_venue_target.is_some_and(|site| {
                    !is_venue_blocked(site)
                        && self.can_dine_after_walk(site, cur_pos, minute, econ_sid)
                });
            // A short remaining walk to a serving table can finish before
            // reaching the toilet. Do not send a hungry diner back across
            // town on a forecast, only to return when hunger takes over.
            let close_to_dinner = dinner_in_progress
                && needs.hunger >= 78
                && prev_venue_target.is_some_and(|site| {
                    hygiene::can_finish_meal(
                        approach::HomeApproach::service_ticks(cur_pos, site),
                        approach,
                        drives.bladder,
                    )
                });
            let urgent_food = needs.hunger >= 82 || close_to_dinner;
            let urgent_water = needs.thirst >= 82;
            let in_medical_care = active_atomic_kind_now == Some(AtomicKind::TreatInjury)
                || active_atomic_code_now == atomic_code::SEEK_MEDICAL;
            // A meal arrives at settlement. Escalating hunger while the
            // kitchen is preparing it must not cancel and restart the order.
            let receiving_meal = matches!(
                active_atomic_kind_now,
                Some(
                    AtomicKind::EatMeal
                        | AtomicKind::Kitchen(MealTask::Eat(_))
                        | AtomicKind::LunchBreak
                        | AtomicKind::LeisureActivity(LeisureActivity::Restaurants)
                )
            ) || (prev_goal == AiGoal::ShopGroceries
                && active_atomic_kind_now
                    == Some(AtomicKind::LeisureActivity(LeisureActivity::Shopping)));
            // Arrival clears the walking journey. Keep the same priority
            // until the meal settles or the bladder is actually urgent.
            let acute = urgent_food || urgent_water || receiving_meal;
            let bladder_urgent_threshold =
                hygiene::restroom_threshold(approach, acute, needs.thirst >= 52 && !was_sleeping);
            let wants_to_wash = needs.hygiene < 45
                || scored.goal == AiGoal::WashUp
                || (prev_goal == AiGoal::WashUp && needs.hygiene < 72);
            let wants_a_drink =
                needs.thirst >= 62 || (prev_goal == AiGoal::DrinkWater && needs.thirst > 25);
            let basin = if wants_to_wash || wants_a_drink || pending_wash {
                self.basin_trip(id, cur_pos, &circuit, home_pt, &traffic)
            } else {
                None
            };
            let wash = if wants_to_wash
                && !pending_wash
                && d_home_now <= 48
                && self.building_has_water(circuit.home_building)
            {
                let shower = self.home_wash_stop(id, &circuit, AffordanceKind::Shower, &traffic);
                Some((shower, Some(home_pt)))
            } else {
                basin
            };
            let drink = if wants_a_drink {
                self.drink_trip(id, cur_pos, pantry, basin)
            } else {
                None
            };
            let resting_at_home_overnight =
                stage == LifeCycleStage::BedtimeAndSleep && self.resident_at_home(id, cur_pos);
            let at_home = needs.hunger >= 50 && self.resident_at_home(id, cur_pos);
            let walk_to_meal =
                circuit
                    .home_approach
                    .return_ticks(cur_pos, circuit.home_kitchen, at_home);
            let hunger_active_now = if resting_at_home_overnight || needs.fatigue >= 80 {
                urgent_food || (prev_goal == AiGoal::EatMeal && needs.hunger > 30)
            } else {
                needs.hunger >= 78
                    || (active_atomic_kind_now.is_none()
                        && (needs.hunger >= 68
                            || approach::HomeApproach::meal_due(
                                walk_to_meal,
                                needs.hunger,
                                at_home,
                            )))
                    || (prev_goal == AiGoal::EatMeal && needs.hunger > 30)
            };
            let thirst_active_now = if resting_at_home_overnight || needs.fatigue >= 80 {
                urgent_water || (prev_goal == AiGoal::DrinkWater && needs.thirst > 25)
            } else {
                needs.thirst >= 76
                    || (needs.thirst >= 62 && active_atomic_kind_now.is_none())
                    || (prev_goal == AiGoal::DrinkWater && needs.thirst > 25)
            };
            let has_bag_food = self
                .agents
                .bag_of(id)
                .iter()
                .any(|s| s.item.ready_to_eat() && s.quantity > 0);
            let can_make_meal = (hunger_active_now || prev_goal == AiGoal::EatMeal)
                && pantry_units == 0
                && !has_bag_food
                && (self.economy.spoilage.meal_units(home_pt) > 0
                    || self
                        .agents
                        .bag_of(id)
                        .iter()
                        .any(|s| s.item.supplies_meal() && s.quantity > 0))
                && self.plan_household_meal(id).is_some();
            let has_home_or_bag_food = pantry_units > 0 || has_bag_food || can_make_meal;
            let making_meal = self.making_meal(id);
            let food = if making_meal {
                Some(provisions::Supply::Portion(circuit.home_kitchen, home_pt))
            } else if hunger_active_now {
                provisions::MealRequest {
                    here: cur_pos,
                    indoors: cur_indoors,
                    home: home_pt,
                    circuit: &circuit,
                    at_home,
                    return_ticks: walk_to_meal,
                    packed: has_bag_food,
                    supplied: has_home_or_bag_food,
                    arrival: coming
                        .filter(|&(_, qty)| usize::from(qty) >= hh_members_len)
                        .map(|(eta, _)| eta),
                    blocked: &active_blocked_venues,
                }
                .find(self, id, minute)
            } else {
                None
            };
            // Commit the short recipe once it has a working kitchen.
            // Unavailable or lost services still stop the procedure.
            let supply = provisions::Supply::choose(
                needs,
                prev_goal,
                food,
                drink.filter(|_| thirst_active_now && !making_meal),
            );
            let drinking_now = matches!(
                active_atomic_kind_now,
                Some(AtomicKind::DrinkWater | AtomicKind::DrinkTea)
            );
            let drink_first = supply
                .filter(|s| restroom.is_some_and(|at| s.drink_first(needs, drives, cur_pos, at)));
            let preempt_for_supply =
                supply.is_some_and(|s| s.interrupts(needs, active_atomic_kind_now));
            let preempt_for_hygiene = needs.hygiene <= 22
                && wash.is_some()
                && !in_medical_care
                && !matches!(
                    active_atomic_kind_now,
                    Some(
                        AtomicKind::UseToilet
                            | AtomicKind::TakeShower
                            | AtomicKind::BrushTeeth
                            | AtomicKind::WashHands
                            | AtomicKind::EatMeal
                            | AtomicKind::DrinkWater
                    )
                )
                && (active_atomic_kind_now != Some(AtomicKind::Sleep)
                    || needs.fatigue < 90
                    || needs.hygiene <= 14);
            let dry_first = interval::dry_before_clinic(
                needs.health,
                conds,
                prev_goal,
                active_atomic_kind_now,
                in_medical_care,
            );
            let preempt_for_medical = !dry_first
                && (conds.any_medical() || needs.health <= 55)
                && !in_medical_care
                && !matches!(
                    active_atomic_kind_now,
                    Some(
                        AtomicKind::UseToilet
                            | AtomicKind::EatMeal
                            | AtomicKind::DrinkWater
                            | AtomicKind::TakeShower
                            | AtomicKind::WashHands
                    )
                );
            let in_exhaustion_rest = active_atomic_code_now == atomic_code::RELIEVE_STRESS
                && needs.fatigue >= 88
                && drives.bladder < 86;
            let preempt_for_fatigue = needs.fatigue >= 76
                && !in_medical_care
                && !in_exhaustion_rest
                && !matches!(
                    active_atomic_kind_now,
                    Some(
                        AtomicKind::Sleep
                            | AtomicKind::UseToilet
                            | AtomicKind::DrinkWater
                            | AtomicKind::EatMeal
                            | AtomicKind::TakeShower
                            | AtomicKind::WashHands
                    )
                );
            let mut preempted_this_tick = false;
            if restroom.is_some()
                && drink_first.is_none()
                && !drinking_now
                && drives.bladder >= bladder_urgent_threshold
                && !in_exhaustion_rest
            {
                if let Some(st) = self.routines.agents.get_mut(&id) {
                    st.active_procedure = None;
                }
                if active_atomic_kind_now != Some(AtomicKind::UseToilet) {
                    preempted_this_tick = self.abort_agent_atomic(id, false);
                }
            } else if !receiving_meal
                && !drinking_now
                && !making_meal
                && (preempt_for_supply
                    || preempt_for_hygiene
                    || preempt_for_medical
                    || preempt_for_fatigue)
            {
                if let Some(st) = self.routines.agents.get_mut(&id) {
                    st.active_procedure = None;
                }
                preempted_this_tick = self.abort_agent_atomic(id, false);
            }
            if drives.bladder < 25
                && let Some(st) = self.routines.agents.get_mut(&id)
            {
                st.committed_restroom = None;
                st.restroom_blocked_ticks = 0;
                st.best_restroom_progress = None;
            }

            let needs_medical_now = !dry_first
                && (scored.goal == AiGoal::SeekMedical
                    || conds.any_medical()
                    || needs.health <= 58);
            // Seek warm shelter when genuinely cold/chilled (`COLD` or `warmth <= 24`, or `WET`
            // with chill `warmth <= 38` after shelter cooldown) — NEVER ping-ponging in/out of a
            // doorway every 6 ticks on a single raindrop while still warm (`warmth > 38`)!
            let needs_warmth_now = conds.has(ConditionFlags::COLD)
                || needs.warmth <= 24
                || (conds.has(ConditionFlags::WET) && needs.warmth <= 38 && warmth_cooldown_ok)
                || (scored.goal == AiGoal::SeekWarmth
                    && (conds.has(ConditionFlags::COLD) || needs.warmth <= 35)
                    && warmth_cooldown_ok)
                || (prev_goal == AiGoal::SeekWarmth
                    && (needs.warmth < 45 || conds.has(ConditionFlags::COLD)));
            // Once a service is chosen, stepping closer must not cancel it
            // just because the remaining journey is shorter. Leave room
            // for acute competing needs. Also use an available fitting
            // before leaving the building on a new errand.
            let finish_trip = committed_rr.is_some() && drives.bladder >= 40 && !acute;
            let before_departure = !acute
                && !was_sleeping
                && cur_indoors
                && active_atomic_kind_now.is_none()
                && drives.bladder >= 40
                && (self.resident_in_reach(id, cur_pos, best_rr_preview)
                    || (drives.bladder >= 48
                        && approach <= 12
                        && cur_pos.level == best_rr_preview.level
                        && self.home_wash_at(
                            id,
                            &circuit,
                            AffordanceKind::Toilet,
                            best_rr_preview,
                        )
                        && self.resident_at_home(id, cur_pos)));
            let urgent_bladder_now =
                drives.bladder >= bladder_urgent_threshold || finish_trip || before_departure;
            let urgent_hygiene_now =
                needs.hygiene <= 24 && (needs.fatigue < 90 || needs.hygiene <= 14);
            let mut is_urgent_goal = true;
            let shopping_goal = if bath_low && !pantry_low {
                AiGoal::ShopToiletries
            } else {
                AiGoal::ShopGroceries
            };

            if let Some(drink) = drink_first {
                (active_goal, target_pos, venue_override) = drink.destination();
                desire_tag = active_goal.to_desire_tag();
            } else if urgent_bladder_now && let Some(chosen) = restroom {
                active_goal = AiGoal::UseRestroom;
                desire_tag = DesireTag::Restroom;
                if let Some(st) = self.routines.agents.get_mut(&id) {
                    st.committed_restroom = Some(chosen);
                }
                target_pos = chosen;
                venue_override = Some(self.wash_supply(id, &circuit, home_pt, chosen));
            } else if pending_wash
                && needs.hunger < 84
                && needs.thirst < 84
                && needs.fatigue < 92
                && let Some(tap) = basin
            {
                (target_pos, venue_override) = tap;
                active_goal = AiGoal::WashUp;
                desire_tag = DesireTag::Wash;
            } else if urgent_hygiene_now && let Some(water) = wash {
                active_goal = AiGoal::WashUp;
                desire_tag = DesireTag::Wash;
                (target_pos, venue_override) = water;
            } else if carrying_home && needs.hunger < 84 && needs.thirst < 84 && !wants_sleep_now {
                // Carrying a purchase commits the return journey. Leaving
                // the scored goal in place could buy again, or charge for
                // clinic treatment at the kitchen when the shopper arrived.
                active_goal = AiGoal::ReturnHome;
                target_pos = circuit.home_kitchen;
                venue_override = Some(home_pt);
                desire_tag = DesireTag::Commute;
            } else if let Some(source) = supply {
                (active_goal, target_pos, venue_override) = source.destination();
                desire_tag = active_goal.to_desire_tag();
            } else if hunger_active_now && coming.is_some() && !at_home {
                // Meet the delivery. Only actual stock can start a meal.
                active_goal = AiGoal::ReturnHome;
                target_pos = circuit.home_kitchen;
                venue_override = Some(home_pt);
                desire_tag = DesireTag::Commute;
            } else if let Some(call) = self.relief_call(id)
                && !is_venue_blocked(call.work)
                && needs.fatigue < 76
                && !needs_medical_now
            {
                active_goal = AiGoal::RepairUtility;
                desire_tag = DesireTag::RepairUtility;
                target_pos = StoreyPosition {
                    point: call.work,
                    level: 0,
                };
                venue_override = Some(call.work);
            } else if dinner_in_progress
                && (!wants_sleep_now
                    || needs.fatigue < 74
                        && prev_venue_target.is_some_and(|site| {
                            approach::HomeApproach::finish_before_rest(
                                cur_pos,
                                site,
                                minute,
                                shift.bedtime_minute(),
                            )
                        }))
                && !needs_medical_now
                && !needs_warmth_now
            {
                active_goal = AiGoal::DineOut;
                desire_tag = DesireTag::DineOut;
                venue_override = prev_venue_target;
            } else if ((drives.bladder >= 54 && !wants_sleep_now)
                || (drives.bladder >= 40 && committed_rr.is_some()))
                && let Some(chosen) = restroom
            {
                active_goal = AiGoal::UseRestroom;
                desire_tag = DesireTag::Restroom;
                if let Some(st) = self.routines.agents.get_mut(&id) {
                    st.committed_restroom = Some(chosen);
                }
                target_pos = chosen;
                venue_override = Some(self.wash_supply(id, &circuit, home_pt, chosen));
            } else if wants_sleep_now {
                active_goal = AiGoal::Sleep;
                desire_tag = DesireTag::Rest;
                target_pos = circuit.home_bed;
                venue_override = Some(home_pt);
            } else if needs_medical_now {
                // Sick leave: walk to nearest reachable Clinic (or home bed if clinic is far/blocked).
                active_goal = AiGoal::SeekMedical;
                desire_tag = DesireTag::SeekMedical;
                let can_treat = |p| {
                    !is_venue_blocked(p)
                        && self.building_has_power(p)
                        && self.treatment_offer(p, econ_sid).is_some_and(|offer| {
                            self.resolve_payer_account(econ_sid, offer.copay).is_some()
                        })
                };
                let clinic_pick = circuit.clinic_slot.filter(|&p| can_treat(p)).or_else(|| {
                    self.routines
                        .venues
                        .clinics
                        .iter()
                        .copied()
                        .filter(|&p| {
                            can_treat(p)
                                && p.x
                                    .abs_diff(cur_pos.point.x)
                                    .saturating_add(p.y.abs_diff(cur_pos.point.y))
                                    <= 160
                        })
                        .min_by_key(|&p| {
                            p.x.abs_diff(cur_pos.point.x)
                                .saturating_add(p.y.abs_diff(cur_pos.point.y))
                        })
                });
                if let Some(cpt) = clinic_pick
                    && cpt
                        .x
                        .abs_diff(cur_pos.point.x)
                        .saturating_add(cpt.y.abs_diff(cur_pos.point.y))
                        <= 160
                {
                    target_pos = StoreyPosition {
                        point: cpt,
                        level: 0,
                    };
                    venue_override = Some(cpt);
                } else {
                    target_pos = circuit.home_bed;
                    venue_override = Some(home_pt);
                }
            } else if needs_warmth_now {
                active_goal = AiGoal::SeekWarmth;
                desire_tag = DesireTag::SeekWarmth;
                // Finish the short approach to a heated building before
                // redirecting a cold resident to some other shelter.
                let on_way = prev_venue_target
                    .filter(|&site| !is_venue_blocked(site) && self.building_has_power(site))
                    .zip(self.routines.journeys.get(&id))
                    .filter(|(_, path)| {
                        let at = path.destination;
                        let dist = at.point.x.abs_diff(cur_pos.point.x)
                            + at.point.y.abs_diff(cur_pos.point.y)
                            + 6 * u32::from(cur_pos.level.abs_diff(at.level));
                        dist <= 32 && (at.level != 0 || self.is_indoor_or_building_tile(at.point))
                    });
                if self.resident_at_home(id, cur_pos) && self.building_has_power(home_pt) {
                    // Already indoors inside own heated home: warm up in place without
                    // bouncing back and forth between bedroom and kitchen overnight!
                    target_pos = cur_pos;
                    venue_override = Some(home_pt);
                } else if let Some((site, path)) = on_way {
                    target_pos = path.destination;
                    venue_override = Some(site);
                } else {
                    let warm_shelter = if d_home_now <= 48 && self.building_has_power(home_pt) {
                        None
                    } else {
                        self.routines
                            .venues
                            .diners
                            .iter()
                            .chain(self.routines.venues.libraries.iter())
                            .copied()
                            .filter(|&p| {
                                !is_venue_blocked(p)
                                    && self.building_has_power(p)
                                    && self.is_indoor_or_building_tile(p)
                                    && p.x
                                        .abs_diff(cur_pos.point.x)
                                        .saturating_add(p.y.abs_diff(cur_pos.point.y))
                                        <= 120
                            })
                            .min_by_key(|&p| {
                                p.x.abs_diff(cur_pos.point.x)
                                    .saturating_add(p.y.abs_diff(cur_pos.point.y))
                            })
                    };
                    if let Some(sh) = warm_shelter {
                        target_pos = StoreyPosition {
                            point: sh,
                            level: 0,
                        };
                        venue_override = Some(sh);
                    } else {
                        target_pos = circuit.home_kitchen;
                        venue_override = Some(home_pt);
                    }
                }
            } else if wants_to_wash
                && active_atomic_kind_now.is_none()
                && let Some(water) = wash
            {
                active_goal = AiGoal::WashUp;
                desire_tag = DesireTag::Wash;
                (target_pos, venue_override) = water;
            } else {
                is_urgent_goal = false;
                if (needs.stress >= 68
                    || scored.goal == AiGoal::RelieveStress
                    || (prev_goal == AiGoal::RelieveStress && needs.stress > 38))
                    && active_atomic_kind_now.is_none()
                {
                    active_goal = AiGoal::RelieveStress;
                    desire_tag = DesireTag::RelieveStress;
                    let quiet_pt = circuit
                        .library_slot
                        .filter(|&p| !is_venue_blocked(p))
                        .or_else(|| {
                            Self::find_nearest_in_list(
                                &self.routines.venues.libraries,
                                home_pt,
                                100,
                            )
                            .filter(|&p| !is_venue_blocked(p))
                        });
                    if let Some(qp) = quiet_pt {
                        target_pos = StoreyPosition {
                            point: qp,
                            level: 0,
                        };
                        venue_override = Some(qp);
                    } else {
                        target_pos = circuit.home_slots[0];
                        venue_override = Some(home_pt);
                    }
                } else if garment::due(apparel, traits)
                    && laundry_cooldown_ok
                    && active_atomic_kind_now.is_none()
                    && !matches!(stage, LifeCycleStage::WorkdayAndReturn)
                    && let Some(stop) = self.garment_stop(id, &circuit, &traffic, is_venue_blocked)
                {
                    active_goal = AiGoal::DoLaundry;
                    desire_tag = DesireTag::DoLaundry;
                    target_pos = stop.stand;
                    venue_override = Some(stop.site);
                    garment = Some(stop);
                } else if (scored.goal == AiGoal::BuyApparel || apparel.needs_replacement())
                    && stage != LifeCycleStage::WorkdayAndReturn
                    && apparel_cooldown_ok
                    && wallet_cents >= 2_500
                    && active_atomic_kind_now.is_none()
                    && let Some(cs) = circuit
                        .clothing_shop_slot
                        .filter(|&p| {
                            !is_venue_blocked(p)
                                && !self.register_closed(p)
                                && self.economy.spoilage.site_qty(p, ItemKind::Cloth) > 0
                        })
                        .or_else(|| {
                            self.routines
                                .venues
                                .clothing_shops
                                .iter()
                                .copied()
                                .filter(|&p| {
                                    !is_venue_blocked(p)
                                        && !self.register_closed(p)
                                        && self.economy.spoilage.site_qty(p, ItemKind::Cloth) > 0
                                        && p.x
                                            .abs_diff(home_pt.x)
                                            .saturating_add(p.y.abs_diff(home_pt.y))
                                            <= 120
                                })
                                .min_by_key(|&p| {
                                    p.x.abs_diff(home_pt.x)
                                        .saturating_add(p.y.abs_diff(home_pt.y))
                                })
                        })
                {
                    active_goal = AiGoal::BuyApparel;
                    desire_tag = DesireTag::BuyApparel;
                    target_pos = StoreyPosition {
                        point: cs,
                        level: 0,
                    };
                    venue_override = Some(cs);
                } else if (pantry_low || bath_low)
                    && (hh_id_opt.is_none() || shoppers.contains(&id))
                    && (shop_cooldown_ok || pantry_units == 0)
                    && (matches!(
                        stage,
                        LifeCycleStage::EveningLeisure | LifeCycleStage::WorkdayAndReturn
                    ) || (pantry_units == 0
                        && matches!(
                            stage,
                            LifeCycleStage::MorningWakeUpHygiene
                                | LifeCycleStage::BreakfastAndMedia
                        )))
                    && minute.abs_diff(dinner_min) > 25
                    && let Some(shop) =
                        self.find_stocked_grocery_near(id, minute, shopping_goal, |site| {
                            !is_venue_blocked(site)
                                && site.x.abs_diff(cur_pos.point.x)
                                    + site.y.abs_diff(cur_pos.point.y)
                                    <= 220
                        })
                {
                    active_goal = shopping_goal;
                    desire_tag = active_goal.to_desire_tag();
                    target_pos = StoreyPosition {
                        point: shop,
                        level: 0,
                    };
                    venue_override = Some(shop);
                } else if member_bracket == AgeBracket::Youth
                    && !is_weekend
                    && (8 * 60..15 * 60 + 30).contains(&minute)
                {
                    active_goal = AiGoal::AttendSchool;
                } else if member_bracket == AgeBracket::Retiree
                    && (9 * 60..17 * 60).contains(&minute)
                    && !matches!(
                        stage,
                        LifeCycleStage::MorningWakeUpHygiene | LifeCycleStage::BreakfastAndMedia
                    )
                {
                    active_goal = if scored.goal == AiGoal::CivicErrand || hour.is_multiple_of(3) {
                        AiGoal::CivicErrand
                    } else {
                        AiGoal::VisitLibrary
                    };
                } else if is_adult
                    && !rest_day
                    && (stage == LifeCycleStage::WorkdayAndReturn
                        || matches!(
                            scored.goal,
                            AiGoal::CleanRestroom
                                | AiGoal::RepairUtility
                                | AiGoal::TreatPatient
                                | AiGoal::RestockShelf
                                | AiGoal::DispatchFreight
                        ))
                    && (member_wp.is_some()
                        || matches!(scored.goal, AiGoal::CleanRestroom | AiGoal::RepairUtility))
                {
                    // Match the catchment used to advertise the job.
                    let local_member_wp = member_wp.filter(|&w| {
                        w.x.abs_diff(home_pt.x)
                            .saturating_add(w.y.abs_diff(home_pt.y))
                            <= crate::economy::labor_market::MAX_HIRING_COMMUTE_TILES
                    });
                    let role = member_role.unwrap_or(FacilityRole::Factory);
                    if (scored.goal == AiGoal::CleanRestroom
                        || matches!(
                            role,
                            FacilityRole::SanitationDepot | FacilityRole::PublicRestroom
                        ))
                        && !dirty_restrooms.is_empty()
                    {
                        active_goal = AiGoal::CleanRestroom;
                        desire_tag = DesireTag::CleanRestroom;
                        let dirty_target =
                            Self::find_nearest_in_list(&dirty_restrooms, cur_pos.point, 180)
                                .filter(|&p| {
                                    !is_venue_blocked(p)
                                        && p.x
                                            .abs_diff(home_pt.x)
                                            .saturating_add(p.y.abs_diff(home_pt.y))
                                            <= 240
                                })
                                .or(local_member_wp)
                                .unwrap_or(target_pos.point);
                        target_pos = StoreyPosition {
                            point: dirty_target,
                            level: 0,
                        };
                        venue_override = Some(dirty_target);
                    } else if (scored.goal == AiGoal::RepairUtility
                        || role == FacilityRole::UtilityPlant)
                        && !utility_outages.is_empty()
                    {
                        active_goal = AiGoal::RepairUtility;
                        desire_tag = DesireTag::RepairUtility;
                        let outage_pt = utility_outages
                            .iter()
                            .map(|&(p, _)| p)
                            .filter(|&p| {
                                !is_venue_blocked(p)
                                    && p.x
                                        .abs_diff(home_pt.x)
                                        .saturating_add(p.y.abs_diff(home_pt.y))
                                        <= 240
                            })
                            .min_by_key(|&p| {
                                p.x.abs_diff(cur_pos.point.x)
                                    .saturating_add(p.y.abs_diff(cur_pos.point.y))
                            })
                            .filter(|&p| {
                                p.x.abs_diff(cur_pos.point.x)
                                    .saturating_add(p.y.abs_diff(cur_pos.point.y))
                                    <= 180
                            })
                            .or(local_member_wp)
                            .unwrap_or(target_pos.point);
                        target_pos = StoreyPosition {
                            point: outage_pt,
                            level: 0,
                        };
                        venue_override = Some(outage_pt);
                    } else {
                        active_goal = employment::duty(role);
                        desire_tag = active_goal.to_desire_tag();
                        venue_override = local_member_wp;
                        if let Some(ws) = circuit.work_slot
                            && local_member_wp.is_some_and(|site| !is_venue_blocked(site))
                            && !is_venue_blocked(ws.point)
                        {
                            target_pos = ws;
                        } else if let Some(wp) = local_member_wp
                            && !is_venue_blocked(wp)
                            && wp
                                .x
                                .abs_diff(cur_pos.point.x)
                                .saturating_add(wp.y.abs_diff(cur_pos.point.y))
                                <= 160
                        {
                            target_pos = StoreyPosition {
                                point: wp,
                                level: 0,
                            };
                        }
                    }
                } else if stage == LifeCycleStage::EveningLeisure
                    && minute.abs_diff(dinner_min) > 30
                    && (drives.fun < 60
                        || drives.social < 60
                        || matches!(
                            desire_dec.goal,
                            AiGoal::SeekEntertainment(_)
                                | AiGoal::Socialize
                                | AiGoal::DineOut
                                | AiGoal::EveningLeisure(_)
                        ))
                {
                    let near_diner = self.find_open_diner_near(cur_pos, minute, econ_sid, |d| {
                        !is_venue_blocked(d)
                            && d.x.abs_diff(cur_pos.point.x) + d.y.abs_diff(cur_pos.point.y) <= 140
                    });
                    if needs.hunger >= 45
                        && let Some(diner) = near_diner
                    {
                        active_goal = AiGoal::DineOut;
                        desire_tag = DesireTag::DineOut;
                        target_pos = StoreyPosition {
                            point: diner,
                            level: 0,
                        };
                        venue_override = Some(diner);
                    } else if self
                        .agent_routine(id)
                        .is_none_or(|s| s.last_admission_day != Some(ticket_day))
                        && let Some(ent) = self.find_open_entertainment_near(
                            cur_pos,
                            minute,
                            drives.novelty_trace,
                            circuit.home_approach,
                            shift.bedtime_minute(),
                        )
                        && !is_venue_blocked(ent)
                        && ent
                            .x
                            .abs_diff(cur_pos.point.x)
                            .saturating_add(ent.y.abs_diff(cur_pos.point.y))
                            <= 140
                    {
                        active_goal = if drives.social < drives.fun {
                            AiGoal::Socialize
                        } else {
                            AiGoal::SeekEntertainment(EntertainmentVenue::Cinema)
                        };
                        desire_tag = active_goal.to_desire_tag();
                        target_pos = StoreyPosition {
                            point: ent,
                            level: 0,
                        };
                        venue_override = Some(ent);
                    }
                } else if matches!(scored.goal, AiGoal::VisitLibrary | AiGoal::CivicErrand) {
                    active_goal = scored.goal;
                }
            }

            if matches!(
                active_goal,
                AiGoal::AttendSchool | AiGoal::VisitLibrary | AiGoal::CivicErrand
            ) {
                if let Some((goal, site, at)) =
                    self.civic_stop(id, &circuit, active_goal, is_venue_blocked)
                {
                    active_goal = goal;
                    venue_override = Some(site);
                    target_pos = at;
                    desire_tag = goal.to_desire_tag();
                } else {
                    active_goal = AiGoal::Idle;
                }
            }

            // Anti-oscillation commitment hold (24 ticks) for non-urgent goals so citizens never
            // bounce `A -> B -> A -> B` across 15-minute samples between adjacent venues/tasks.
            let is_holdable_non_urgent = |g: AiGoal| {
                matches!(
                    g,
                    AiGoal::WorkShift
                        | AiGoal::CleanRestroom
                        | AiGoal::RepairUtility
                        | AiGoal::TreatPatient
                        | AiGoal::RestockShelf
                        | AiGoal::DispatchFreight
                        | AiGoal::RelieveStress
                        | AiGoal::BuyApparel
                        | AiGoal::ShopGroceries
                        | AiGoal::ShopToiletries
                        | AiGoal::DineOut
                        | AiGoal::Socialize
                        | AiGoal::SeekEntertainment(_)
                        | AiGoal::VisitLibrary
                        | AiGoal::CivicErrand
                        | AiGoal::AttendSchool
                )
            };
            // Keep an outing's actual stop until arrival when the only
            // alternative is an unscheduled wander. The general hold also
            // protects short errands against competing preferences.
            let on_outing = matches!(prev_goal, AiGoal::Socialize | AiGoal::SeekEntertainment(_))
                && self
                    .agent_routine(id)
                    .is_none_or(|s| s.last_admission_day != Some(ticket_day))
                && prev_venue_target.is_some_and(|v| self.is_venue_open_and_staffed(v, minute))
                && self.routines.journeys.contains_key(&id);
            if !is_urgent_goal
                && (now_tick < prev_goal_hold_until || (on_outing && active_goal == AiGoal::Idle))
                && prev_goal != active_goal
                && is_holdable_non_urgent(prev_goal)
                && prev_venue_target.is_none_or(|p| !is_venue_blocked(p))
                && (member_bracket == AgeBracket::Adult
                    || !matches!(
                        prev_goal,
                        AiGoal::WorkShift
                            | AiGoal::CleanRestroom
                            | AiGoal::RepairUtility
                            | AiGoal::TreatPatient
                            | AiGoal::RestockShelf
                            | AiGoal::DispatchFreight
                    ))
            {
                active_goal = prev_goal;
                desire_tag = prev_goal.to_desire_tag();
                venue_override = prev_venue_target;
                if let Some(pv) = prev_venue_target {
                    if member_wp == Some(pv)
                        && let Some(ws) = circuit.work_slot
                    {
                        target_pos = ws;
                    } else if pv == home_pt {
                        target_pos = circuit.home_slots[0];
                    } else {
                        target_pos = StoreyPosition {
                            point: pv,
                            level: 0,
                        };
                    }
                }
            }

            // A step across a distance cutoff cannot switch an ongoing trip
            // between two service locations. Reconsider if the destination
            // fails, the need changes or the current transaction ends.
            // Moving around a block changes the ranking of nearby jobs.
            // Keep the current assignment until it is done or blocked.
            let job_open = prev_venue_target.is_some_and(|site| match active_goal {
                AiGoal::CleanRestroom => dirty_restrooms.contains(&site),
                AiGoal::RepairUtility => utility_outages.iter().any(|&(p, _)| p == site),
                _ => false,
            });
            // Ranking by distance from the moving actor can reverse on
            // every step. Stay with a meal while the original source can
            // still serve it, even if another kitchen has become closer.
            let meal_trip = matches!(active_goal, AiGoal::DineOut | AiGoal::EatMeal)
                && match prev_goal {
                    AiGoal::DineOut => dinner_in_progress,
                    AiGoal::EatMeal => has_home_or_bag_food,
                    _ => false,
                };
            if (meal_trip
                || (on_outing
                    && matches!(
                        active_goal,
                        AiGoal::Socialize | AiGoal::SeekEntertainment(_)
                    ))
                || (prev_goal == active_goal
                    && (job_open
                        || matches!(
                            active_goal,
                            AiGoal::WashUp
                                | AiGoal::DrinkWater
                                | AiGoal::SeekMedical
                                | AiGoal::SeekWarmth
                                | AiGoal::RelieveStress
                        ))))
                && prev_venue_target.is_some_and(|p| !is_venue_blocked(p))
                && let Some(journey) = self.routines.journeys.get(&id)
                && (!matches!(active_goal, AiGoal::WashUp | AiGoal::DrinkWater)
                    || journey.destination == target_pos
                    || self.continuing_wash(
                        id,
                        journey.destination,
                        &circuit,
                        &active_blocked_venues,
                        &traffic,
                    ))
            {
                active_goal = prev_goal;
                desire_tag = active_goal.to_desire_tag();
                target_pos = journey.destination;
                venue_override = prev_venue_target;
            } else if let Some(site) = venue_override
                && site != home_pt
                && target_pos.level == 0
                && target_pos.point == site
                && !(active_goal == AiGoal::RepairUtility && self.relief_call(id).is_some())
                && let Some(at) = self.venue_stop(id, site, active_goal)
            {
                target_pos = at;
            }

            // Use the personal rest position selected by the circulation
            // survey. A household's address may also be its supply point.
            // Waiting beside that marker can block every other member.
            let mut outside = false;
            if active_goal == AiGoal::Idle
                && stage == LifeCycleStage::EveningLeisure
                && (shift.bedtime_minute() + 1440 - minute) % 1440 <= 45
            {
                // Wind down at this person's own sleeping place, avoiding
                // a detour to the shared kitchen before bedtime.
                target_pos = circuit.home_bed;
            } else if active_goal == AiGoal::Idle
                && let circuit::Stop::Outside(anchor) = scheduled
            {
                // A scheduled walk is a fallback after work and real errands.
                // A blocked meeting place sends the resident to a private
                // slot, never to an arbitrary doorway.
                target_pos = if let Some(place) = self.meeting_place(id, &circuit, anchor, day) {
                    outside = true;
                    place
                } else {
                    circuit.home_bed
                };
            } else if active_goal == AiGoal::Idle && self.resident_at_home(id, target_pos) {
                target_pos = circuit.home_bed;
            }
            let rest_stop = if active_goal == AiGoal::Sleep {
                let place = self.rest_stop(id, circuit.home_bed, &traffic);
                // A full room is a reason to wait before trying again.
                target_pos = place.unwrap_or(cur_pos);
                place
            } else {
                None
            };

            let stationary_active = self
                .routines
                .agents
                .get(&id)
                .and_then(|s| s.active_atomic.as_ref())
                .is_some_and(|a| !matches!(a.kind, AtomicKind::CommuteTravel));

            if (!stationary_active || preempted_this_tick)
                && let Some(st) = self.routines.agents.get_mut(&id)
            {
                if !is_urgent_goal
                    && active_goal != prev_goal
                    && is_holdable_non_urgent(active_goal)
                {
                    st.goal_hold_until = now_tick.saturating_add(24);
                }
                st.active_goal = Some(active_goal);
                st.active_venue_target = venue_override;
            }

            // An adjacent landing can be outside the lease. Arrivals must
            // use the same unit boundary as pantry and household services.
            let domestic = active_goal == AiGoal::EatMeal && !has_bag_food
                || venue_override == Some(home_pt)
                    && matches!(
                        active_goal,
                        AiGoal::SeekMedical
                            | AiGoal::UseRestroom
                            | AiGoal::DrinkWater
                            | AiGoal::WashUp
                    );
            // The target of a plumbed fitting is already its approach.
            // An adjacency check here would stop one tile short of use.
            let working_stop = matches!(
                active_goal,
                AiGoal::UseRestroom | AiGoal::DrinkWater | AiGoal::WashUp
            ) && self
                .ai_affordances()
                .operated_from(target_pos)
                .any(|ad| attendance::requested(active_goal, ad.kind));
            let in_reach = |world: &Sandbox, here| match active_goal {
                _ if working_stop => here == target_pos,
                AiGoal::Sleep | AiGoal::DoLaundry => here == target_pos,
                // The destination is the selected standing square. Stopping
                // one step short can put a full shift across the only aisle.
                goal if employment::on_duty(goal) => here == target_pos,
                AiGoal::DineOut
                | AiGoal::ShopGroceries
                | AiGoal::ShopToiletries
                | AiGoal::BuyApparel
                    if venue_override.is_some_and(|site| world.has_checkout(site)) =>
                {
                    here == target_pos
                }
                AiGoal::Idle if outside => world.near_idle_stop(id, here, target_pos),
                AiGoal::Idle if target_pos == circuit.home_bed => here == target_pos,
                AiGoal::ReturnHome => world.resident_at_home(id, here),
                _ => {
                    (!domestic || world.resident_at_home(id, here))
                        && world.resident_in_reach(id, here, target_pos)
                }
            };
            let at_fixture_reach = in_reach(self, cur_pos);
            let procedure_walking = self
                .routines
                .agents
                .get(&id)
                .is_some_and(|s| s.active_atomic.is_none() && s.active_procedure.is_some());
            if procedure_walking {
                // The procedure owns the next edge in step_agent_routine_tick.
                self.tiers.cancel_reservation(id);
            } else if stationary_active || at_fixture_reach {
                self.rest_at_current_position(id);
            } else {
                self.advance_journey(
                    id,
                    journey::Trip {
                        goal: target_pos,
                        home: pantry,
                        venue: venue_override,
                        household: hh_id_opt,
                        vehicle: vmode,
                        ticks: if batch_walk {
                            elapsed_ticks.saturating_mul(3)
                        } else {
                            elapsed_ticks
                        },
                        now: now_tick,
                    },
                    in_reach,
                );
                if active_goal == AiGoal::DoLaundry
                    && let Some(ad) =
                        garment.and_then(|stop| self.ai_affordances().get(stop.service))
                {
                    traffic.announce(ad, id, self.agent_position(id));
                } else if active_goal != AiGoal::Sleep || rest_stop.is_some() {
                    traffic.approach(self, id, target_pos, active_goal);
                }
            }

            let at_pos = self.agent_position(id);
            let agent_indoors = at_pos.level != 0 || self.is_indoor_or_building_tile(at_pos.point);
            let arrived_at_target = if cur_pos == at_pos {
                at_fixture_reach
            } else {
                in_reach(self, at_pos)
            };
            drives.set_flag(
                CharacterDrivesPacked::DRIVE_FLAG_AT_VENUE,
                arrived_at_target,
            );

            // Abort any indoor-only atomic immediately if the citizen stepped outdoors!
            let active_atomic_kind = self
                .routines
                .agents
                .get(&id)
                .and_then(|s| s.active_atomic.as_ref().map(|a| a.kind));
            if !agent_indoors
                && let Some(active_kind) = active_atomic_kind
                && is_indoor_only_atomic_kind(active_kind)
            {
                let _ = self.abort_agent_atomic(id, true);
            }

            let should_sleep = agent_indoors && rest_stop == Some(at_pos);
            let at_home_for_sleep = should_sleep || agent_indoors && at_pos == circuit.home_bed;
            if let Some(st) = self.routines.agents.get_mut(&id)
                && !should_sleep
                && active_atomic_kind != Some(AtomicKind::Sleep)
                && st.sleeping
            {
                st.sleeping = false;
                if let Some(km) = self.agents.get_kinematic_mut(id) {
                    km.flags &= !FLAG_SLEEPING;
                }
            }

            // 6. Execute grounded fixture-level actions upon arrival (NO free magic need resets!).
            let idle_now = self
                .routines
                .agents
                .get(&id)
                .is_some_and(|s| s.active_atomic.is_none() && s.active_procedure.is_none());

            // An incidental break must not consume the next ration or
            // cancel a reserved step during an urgent trip. A planned
            // drink or wash uses its own arrival and settlement checks.
            let at_break = arrived_at_target && agent_indoors && !is_urgent_goal;
            if idle_now {
                if active_goal == AiGoal::UseRestroom && agent_indoors && arrived_at_target {
                    if self.start_agent_atomic(id, AtomicKind::UseToilet).is_ok()
                        && let Some(km) = self.agents.get_kinematic_mut(id)
                    {
                        km.blocked_ticks = 0;
                    }
                } else if active_goal == AiGoal::SeekMedical && arrived_at_target {
                    // Start clinic treatment (using RecreationBreak/TreatInjury without requiring
                    // personal Bandage in bag so clinic pharmacy stock serves the patient!).
                    let _ = self.start_agent_atomic_with_code(
                        id,
                        AtomicKind::RecreationBreak,
                        Some(atomic_code::SEEK_MEDICAL),
                    );
                } else if active_goal == AiGoal::SeekWarmth && agent_indoors && arrived_at_target {
                    let _ = self.start_agent_atomic_with_code(
                        id,
                        AtomicKind::WarmUp,
                        Some(atomic_code::SEEK_WARMTH),
                    );
                } else if should_sleep {
                    if self.start_agent_atomic(id, AtomicKind::Sleep).is_ok()
                        && let Some(st) = self.routines.agents.get_mut(&id)
                        && stage == LifeCycleStage::BedtimeAndSleep
                        && !st.completed_stages_today.contains(&stage)
                    {
                        st.completed_stages_today.push(stage);
                    }
                } else if needs.fatigue >= 92
                    && !at_home_for_sleep
                    && drives.bladder < 84
                    && active_goal != AiGoal::SeekMedical
                {
                    // Grounded 6-tick seated catch-breath break when exhausted away from bed
                    // (NOT Sleep: never sleeps on shop/street floors, zero nav mutation!).
                    if self
                        .start_agent_atomic_with_code(
                            id,
                            AtomicKind::RecreationBreak,
                            Some(atomic_code::RELIEVE_STRESS),
                        )
                        .is_ok()
                    {
                        if let Some(st) = self.routines.agents.get_mut(&id)
                            && let Some(act) = st.active_atomic.as_mut()
                        {
                            act.remaining_ticks = act.remaining_ticks.min(6);
                            act.total_ticks = act.remaining_ticks;
                        }
                        if let Some(km) = self.agents.get_kinematic_mut(id) {
                            km.flags |= FLAG_SEATED;
                            km.flags &= !FLAG_IN_TRANSIT;
                        }
                    }
                } else if active_goal == AiGoal::WashUp && agent_indoors && arrived_at_target {
                    self.wash_here(id, pending_wash);
                } else if active_goal == AiGoal::RelieveStress && arrived_at_target {
                    let _ = self.start_agent_atomic_with_code(
                        id,
                        AtomicKind::RecreationBreak,
                        Some(atomic_code::RELIEVE_STRESS),
                    );
                } else if active_goal == AiGoal::DoLaundry
                    && arrived_at_target
                    && let Some(stop) = garment
                {
                    self.wash_at_stop(id, stop);
                } else if active_goal == AiGoal::BuyApparel && arrived_at_target {
                    let _ = self.start_agent_atomic_with_code(
                        id,
                        AtomicKind::LeisureActivity(LeisureActivity::Shopping),
                        Some(atomic_code::BUY_APPAREL),
                    );
                } else if active_goal == AiGoal::AttendSchool && arrived_at_target {
                    let _ = self.start_agent_atomic_with_code(
                        id,
                        AtomicKind::LeisureActivity(LeisureActivity::Reading),
                        Some(atomic_code::ATTEND_SCHOOL),
                    );
                } else if active_goal == AiGoal::VisitLibrary && arrived_at_target {
                    let _ = self.start_agent_atomic_with_code(
                        id,
                        AtomicKind::LeisureActivity(LeisureActivity::Reading),
                        Some(atomic_code::VISIT_LIBRARY),
                    );
                } else if active_goal == AiGoal::CivicErrand && arrived_at_target {
                    let _ = self.start_agent_atomic_with_code(
                        id,
                        AtomicKind::LeisureActivity(LeisureActivity::Reading),
                        Some(atomic_code::CIVIC_ERRAND),
                    );
                } else if is_adult
                    && matches!(
                        active_goal,
                        AiGoal::CleanRestroom
                            | AiGoal::RepairUtility
                            | AiGoal::TreatPatient
                            | AiGoal::RestockShelf
                            | AiGoal::DispatchFreight
                            | AiGoal::WorkShift
                    )
                    && arrived_at_target
                {
                    let _ = self.start_agent_atomic(id, AtomicKind::WorkShift);
                } else if active_goal == AiGoal::EatMeal && arrived_at_target {
                    if can_make_meal && let Some(meal) = self.plan_household_meal(id) {
                        self.start_agent_procedure(id, meal);
                    } else {
                        let _ = self.start_agent_atomic(id, AtomicKind::EatMeal);
                    }
                } else if active_goal == AiGoal::DrinkWater && arrived_at_target {
                    self.drink_here(id, home_pt, &mut drives);
                } else if at_break && needs.hygiene <= 24 && wash.is_some() {
                    self.wash_here(id, pending_wash);
                } else if at_break && needs.thirst >= 52 && self.agent_water_available(id) {
                    let _ = self.start_agent_atomic(id, AtomicKind::DrinkWater);
                } else if matches!(active_goal, AiGoal::ShopGroceries | AiGoal::ShopToiletries)
                    && arrived_at_target
                {
                    let _ = self.start_agent_atomic(
                        id,
                        AtomicKind::LeisureActivity(LeisureActivity::Shopping),
                    );
                } else if active_goal == AiGoal::DineOut && arrived_at_target {
                    let _ = self.start_agent_atomic(
                        id,
                        AtomicKind::LeisureActivity(LeisureActivity::Restaurants),
                    );
                } else if matches!(
                    active_goal,
                    AiGoal::SeekEntertainment(_) | AiGoal::Socialize
                ) && arrived_at_target
                {
                    let chosen_leisure = if active_goal == AiGoal::Socialize {
                        LeisureActivity::Partying
                    } else if matches!(
                        leisure,
                        LeisureActivity::Restaurants | LeisureActivity::Shopping
                    ) {
                        LeisureActivity::Gaming
                    } else {
                        leisure
                    };
                    let _ =
                        self.start_agent_atomic(id, AtomicKind::LeisureActivity(chosen_leisure));
                } else {
                    // Stage-driven grounded domestic & work actions (completed_stages_today is
                    // cleanly reset at every simulated day rollover via `last_stage_reset_day`).
                    // A scheduled activity may fill free time. Once a journey
                    // owns this tick, the schedule must not start a conflicting
                    // action at the point the actor is trying to leave.
                    let pending_stage = active_goal == AiGoal::Idle
                        && self
                            .routines
                            .agents
                            .get(&id)
                            .is_some_and(|s| !s.completed_stages_today.contains(&stage));
                    if pending_stage {
                        let stage_place_ok = match stage {
                            LifeCycleStage::MorningWakeUpHygiene
                            | LifeCycleStage::BreakfastAndMedia => {
                                self.resident_at_home(id, at_pos) && arrived_at_target
                            }
                            LifeCycleStage::BedtimeAndSleep => false,
                            LifeCycleStage::DressingAndCommute => true,
                            LifeCycleStage::WorkdayAndReturn | LifeCycleStage::EveningLeisure => {
                                arrived_at_target
                            }
                        };
                        if stage_place_ok {
                            if let Some(s) = self.routines.agents.get_mut(&id) {
                                s.completed_stages_today.push(stage);
                            }
                            match stage {
                                LifeCycleStage::MorningWakeUpHygiene => {
                                    let showered_today = self
                                        .routines
                                        .agents
                                        .get(&id)
                                        .is_some_and(|s| s.last_shower_day == Some(day));
                                    if drives.bladder >= 30 {
                                        let _ = self.start_agent_atomic(id, AtomicKind::UseToilet);
                                    } else if !showered_today {
                                        self.wash_here(id, pending_wash);
                                    } else {
                                        self.start_agent_procedure(
                                            id,
                                            procedures::make_coffee_procedure(),
                                        );
                                    }
                                }
                                LifeCycleStage::BreakfastAndMedia => {
                                    let ate_breakfast = self
                                        .routines
                                        .agents
                                        .get(&id)
                                        .is_some_and(|s| s.last_breakfast_day == Some(day));
                                    if !ate_breakfast {
                                        if let Some(s) = self.routines.agents.get_mut(&id) {
                                            s.last_breakfast_day = Some(day);
                                        }
                                        if needs.hunger < 68
                                            && self.resident_at_home(id, at_pos)
                                            && let Some(meal) = self.plan_household_meal(id)
                                        {
                                            self.start_agent_procedure(id, meal);
                                        } else if (pantry_units > 0
                                            || self
                                                .agents
                                                .bag_of(id)
                                                .iter()
                                                .any(|s| s.item.ready_to_eat() && s.quantity > 0))
                                            && self
                                                .start_agent_atomic(id, AtomicKind::EatMeal)
                                                .is_err()
                                        {
                                            self.start_agent_procedure(
                                                id,
                                                procedures::prepare_breakfast_procedure(variant),
                                            );
                                        }
                                    }
                                }
                                LifeCycleStage::DressingAndCommute => {
                                    if agent_indoors {
                                        let _ =
                                            self.start_agent_atomic(id, AtomicKind::ChangeClothes);
                                    } else if at_pos != target_pos {
                                        self.start_agent_procedure(
                                            id,
                                            procedures::commute_with_media_procedure(vmode, tmedia),
                                        );
                                    }
                                }
                                LifeCycleStage::WorkdayAndReturn => {
                                    if is_adult && member_wp.is_some() {
                                        let _ = self.start_agent_atomic(id, AtomicKind::WorkShift);
                                    } else if member_bracket == AgeBracket::Youth {
                                        let _ = self.start_agent_atomic_with_code(
                                            id,
                                            AtomicKind::LeisureActivity(LeisureActivity::Reading),
                                            Some(atomic_code::ATTEND_SCHOOL),
                                        );
                                    } else {
                                        let _ = self.start_agent_atomic_with_code(
                                            id,
                                            AtomicKind::LeisureActivity(LeisureActivity::Reading),
                                            Some(atomic_code::VISIT_LIBRARY),
                                        );
                                    }
                                }
                                LifeCycleStage::EveningLeisure => {
                                    if drives.bladder < bladder_urgent_threshold {
                                        let _ = self.start_agent_atomic(
                                            id,
                                            AtomicKind::LeisureActivity(leisure),
                                        );
                                    }
                                }
                                // Sleep is started only by the explicit need above.
                                LifeCycleStage::BedtimeAndSleep => {}
                            }
                        }
                    } else if active_goal == AiGoal::Idle
                        && minute.abs_diff(lunch_min) <= 15
                        && needs.hunger >= 32
                        && self
                            .routines
                            .agents
                            .get(&id)
                            .is_none_or(|s| s.last_lunch_day != Some(day))
                    {
                        if let Some(s) = self.routines.agents.get_mut(&id) {
                            s.last_lunch_day = Some(day);
                        }
                        if (pantry_units > 0 && self.resident_at_home(id, at_pos))
                            || self
                                .agents
                                .bag_of(id)
                                .iter()
                                .any(|s| s.item.ready_to_eat() && s.quantity > 0)
                        {
                            let _ = self.start_agent_atomic(id, AtomicKind::LunchBreak);
                        }
                    } else if stage == LifeCycleStage::MorningWakeUpHygiene && agent_indoors {
                        let showered_today = self
                            .routines
                            .agents
                            .get(&id)
                            .is_some_and(|s| s.last_shower_day == Some(day));
                        if !showered_today {
                            self.wash_here(id, pending_wash);
                        } else if needs.hygiene < 75 && self.agent_water_available(id) {
                            let _ = self.start_agent_atomic(id, AtomicKind::BrushTeeth);
                        }
                    }
                }
            }

            // Persist drives before stepping routine tick so completion callbacks see latest drives.
            drives.set_desire(desire_tag);
            self.agents.set_drives(id, drives);
            self.agents.set_current_desire(id, desire_tag);

            self.step_agent_interval(id, elapsed_ticks);
            // Completion consumes this tick too. A neighbour may pass
            // on the first free tick, after the next intent is known.
            if stationary_active
                || self
                    .routines
                    .agents
                    .get(&id)
                    .and_then(|s| s.active_atomic.as_ref())
                    .is_some_and(|a| !matches!(a.kind, AtomicKind::CommuteTravel))
            {
                self.tiers.hold_position(id, self.agent_position(id));
            }

            // 7. Update live `current_atomic` & record 24h trajectory checkpoint on phase/venue/move!
            let final_pos = self.agent_position(id);
            let final_in_transit = self
                .agents
                .get_kinematic(id)
                .is_some_and(|k| (k.flags & FLAG_IN_TRANSIT) != 0);
            let cur_atomic_code = self
                .routines
                .agents
                .get(&id)
                .and_then(|s| {
                    s.active_atomic
                        .as_ref()
                        .map(ActiveAtomic::effective_atomic_code)
                })
                .unwrap_or_else(|| {
                    if self.routines.agents.get(&id).is_some_and(|s| s.sleeping) {
                        atomic_code::SLEEP
                    } else if final_in_transit {
                        atomic_code::COMMUTE
                    } else {
                        atomic_code::NONE
                    }
                });
            self.agents.set_current_atomic(id, cur_atomic_code);

            let vtag = self.classify_venue_tag(final_pos, home_pt, circuit.work_building);
            let should_record = self.routines.agents.get(&id).is_none_or(|s| {
                let moved = final_pos
                    .point
                    .x
                    .abs_diff(s.last_trajectory_tile[0])
                    .saturating_add(final_pos.point.y.abs_diff(s.last_trajectory_tile[1]));
                s.last_trajectory_tick == 0
                    || now_tick >= s.last_trajectory_tick.saturating_add(15)
                    || s.last_trajectory_atomic != cur_atomic_code
                    || s.last_trajectory_venue != vtag
                    || moved >= 6
            });
            if should_record {
                self.agents.record_trajectory_point(
                    id,
                    TrajectorySample {
                        tick: now_tick,
                        x: final_pos.point.x,
                        y: final_pos.point.y,
                        level: final_pos.level,
                        atomic: cur_atomic_code,
                        desire: desire_tag.as_u8(),
                        venue_tag: vtag,
                    },
                );
                if let Some(st) = self.routines.agents.get_mut(&id) {
                    st.last_trajectory_tick = now_tick;
                    st.last_trajectory_tile = [final_pos.point.x, final_pos.point.y];
                    st.last_trajectory_atomic = cur_atomic_code;
                    st.last_trajectory_venue = vtag;
                }
            }

            stepped += 1;
        }
        stepped
    }

    pub fn set_agent_clothing(&mut self, agent: AgentId, clothing: ClothingState) {
        if self.is_active_protagonist(agent) && !self.agents.is_alive(agent) {
            self.ensure_player_agent();
        }
        let state = self.routines.agents.entry(agent).or_default();
        state.clothing = clothing;
    }

    pub fn mark_routine_stage_completed(&mut self, agent: AgentId, stage: LifeCycleStage) {
        if self.is_active_protagonist(agent) && !self.agents.is_alive(agent) {
            self.ensure_player_agent();
        }
        let state = self.routines.agents.entry(agent).or_default();
        if !state.completed_stages_today.contains(&stage) {
            state.completed_stages_today.push(stage);
        }
    }

    /// Launch a genuine `AtomicKind` step for the active protagonist, topping up any
    /// required recipe inputs first so strict `WorkBuffer` conservation holds while ensuring
    /// showcase/tutorial sessions exercise the real routine state machine and media hooks.
    pub fn start_player_routine_step(
        &mut self,
        kind: AtomicKind,
        media: MediaChannel,
        clothing: ClothingState,
    ) {
        let active = self.ensure_player_agent();
        let _ = self.abort_agent_atomic(active, true);
        let spec = atomic_spec(kind);
        for &(item, qty) in &spec.item_inputs {
            let have: u32 = self
                .agents
                .bag_of(active)
                .iter()
                .filter(|s| s.item == item)
                .map(|s| u32::from(s.quantity))
                .sum();
            let need = u32::from(qty);
            if have < need {
                self.agents.add_bag_item(active, item, (need - have) as u16);
            }
        }
        if spec.requires_water && !self.agent_water_available(active) {
            self.agents.add_bag_item(active, ItemKind::WaterMeasure, 1);
        }
        self.set_agent_clothing(active, clothing);
        if self.start_agent_atomic(active, kind).is_err() {
            let now = self.inhabitant_tick();
            let state = self.routines.agents.entry(active).or_default();
            state.sleeping = kind == AtomicKind::Sleep;
            state.active_atomic = Some(ActiveAtomic {
                kind,
                started_tick: now,
                started_phase: self.tick_phase,
                remaining_ticks: spec.duration_ticks.max(6),
                total_ticks: spec.duration_ticks.max(6),
                work_buffer: atomic::WorkBuffer::default(),
                outputs: Vec::new(),
                interrupt: spec.interrupt,
                allows_concurrent_media: true,
                requires_power: false,
                requires_water: false,
                used_water_measure: false,
                atomic_code_override: None,
            });
            self.agents
                .set_current_atomic(active, atomic_code::from_atomic_kind(kind));
        }
        let state = self.routines.agents.entry(active).or_default();
        if media == MediaChannel::None {
            state.media.stop();
        } else {
            state.media.start(media);
        }
    }

    pub fn set_player_needs(&mut self, needs: crate::needs::NeedsPacked) {
        let active = self.ensure_player_agent();
        self.agents.set_needs(active, needs);
    }

    pub fn r2_venue_count(&self) -> usize {
        match self.worldgen() {
            WorldSource::Region(r) => r
                .venues_v2()
                .iter()
                .filter(|v| matches!(v.category, worldgen::regional::VenueCategory::R2(_)))
                .count(),
            WorldSource::Expedition(_) => 0,
        }
    }
}

#[cfg(test)]
mod street_connectivity_tests {
    use super::*;

    #[test]
    fn v400_seed731_sealed_pocket_restroom_is_rejected() {
        let mut features = worldgen::regional::WorldFeatures::for_version(
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
        );
        features.pcg_v2 = true;
        features.venues_v2 = true;
        features.non_grid_towns = true;
        features.megaprojects = true;
        let mut world = Sandbox::new_region_with_features(
            731,
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
            features,
        )
        .expect("v400 non-grid seed 731 world");
        world.populate_regional_living_world(32);

        // Track 1 (`SLREGN04` door-pocket prevention) guarantees every generated non-grid
        // building door clears neighbor OBBs and reaches the street network, so zero live
        // `public_restrooms` should report sealed on `v400-seed731`.
        assert!(
            !world.routines.venues.public_restrooms.is_empty(),
            "v400-seed731 must register live public restrooms"
        );
        let non_grid_restrooms: Vec<Point> = match world.worldgen() {
            WorldSource::Region(region) => world
                .routines
                .venues
                .public_restrooms
                .iter()
                .copied()
                .filter(|&rr| region.non_grid_building_at_door_or_interior(rr).is_some())
                .collect(),
            WorldSource::Expedition(_) => Vec::new(),
        };
        assert!(
            !non_grid_restrooms.is_empty(),
            "v400-seed731 must include live NonGridBuilding public restrooms"
        );
        let sealed: Vec<Point> = world
            .routines
            .venues
            .public_restrooms
            .iter()
            .copied()
            .filter(|&rr| !world.is_non_grid_door_street_connected(rr))
            .collect();
        assert!(
            sealed.is_empty(),
            "SLREGN04 must eliminate sealed OBB pocket public_restrooms on v400-seed731 (sealed={sealed:?})"
        );
        for &rr in &non_grid_restrooms {
            assert!(
                world.is_non_grid_door_street_connected(rr),
                "live v400 non-grid public restroom {rr:?} must report street-connected"
            );
        }
        assert!(
            world.is_non_grid_door_street_connected(Point::new(53_913, -206_375)),
            "street-facing Diner door must report street-connected"
        );
    }

    #[test]
    fn routine_completions_emit_live_fx_for_work_warmup_treat_and_leisure() {
        let mut world = Sandbox::new(731);
        world.set_district_utilities(true, true);
        world.seed_economy_baseline(25_000);
        // Keep the worker independent of the player at the expedition spawn.
        world.ensure_player_agent();
        let wp = Point::new(12, 12);
        world.register_economy_facility(wp, FacilityRole::Bakery, None);
        world
            .routines
            .facility_roles
            .insert(wp, FacilityRole::Bakery);

        let worker = world
            .agents
            .spawn(
                crate::agents::AgentKinematic {
                    pos_x: wp.x,
                    pos_y: wp.y,
                    goal_x: wp.x,
                    goal_y: wp.y,
                    level: 0,
                    tier: 0,
                    flags: crate::agents::FLAG_ALIVE | crate::agents::FLAG_HOUSEHOLD,
                    ..Default::default()
                },
                crate::agents::AgentWarm {
                    stable_id: 77_001,
                    age_years: 30,
                    ..Default::default()
                },
            )
            .expect("spawn worker");
        assert!(!world.is_active_protagonist(worker));
        assert_eq!(world.agent_position(worker).point, wp);
        world
            .households
            .households
            .push(crate::households::Household {
                id: 7701,
                building: Point::new(2, 2),
                home: StoreyPosition {
                    point: Point::new(2, 2),
                    level: 0,
                },
                district: Point::new(0, 0),
                kind: crate::households::HouseholdKind::Solo,
                bedroom_count: 1,
                members: vec![crate::households::HouseholdMember {
                    agent: worker,
                    stable_id: 77_001,
                    age_years: 30,
                    bracket: crate::households::AgeBracket::Adult,
                    is_head: true,
                    workplace: Some(wp),
                    occupation_role: Some(FacilityRole::Bakery),
                    work_sector: None,
                    wage_cents_per_hour: 1_800,
                }],
                dinner_minute: 19 * 60,
                last_shared_dinner_day: None,
                member_slots: Vec::new(),
            });
        world
            .households
            .agent_to_household
            .insert(worker, world.households.households.len() - 1);

        // 1. WorkShift at Bakery emits Cook / CastIronPan FX.
        let _ = world.drain_interaction_fx().count();
        world
            .start_agent_atomic(worker, AtomicKind::WorkShift)
            .expect("start work shift");
        for _ in 0..60 {
            world.step_agent_routine_tick(worker);
        }
        let work_fx: Vec<_> = world.drain_interaction_fx().collect();
        assert!(
            work_fx
                .iter()
                .any(|e| e.verb == InteractionVerb::Cook && e.item == Some(ItemKind::CastIronPan)),
            "Bakery WorkShift must emit Cook/CastIronPan FX"
        );

        // 2. A heater and a scheduled shelter visit both dry and warm the
        // worker without creating a cup of coffee or a consumption event.
        for code in [None, Some(crate::agents::atomic_code::SEEK_WARMTH)] {
            let mut needs = world.agents.needs_of(worker);
            needs.warmth = 23;
            world.agents.set_needs(worker, needs);
            let mut flags = world.agents.conditions_of(worker);
            flags.set(ConditionFlags::WET, true);
            flags.set(ConditionFlags::COLD, true);
            world.agents.set_conditions(worker, flags);
            world
                .start_agent_atomic_with_code(worker, AtomicKind::WarmUp, code)
                .expect("start warm up");
            for _ in 0..10 {
                world.step_agent_routine_tick(worker);
            }
            assert!(world.agents.needs_of(worker).warmth >= 35, "{code:?}");
            let after = world.agents.conditions_of(worker);
            assert!(!after.has(ConditionFlags::WET));
            assert!(!after.has(ConditionFlags::COLD));
            assert!(world.drain_interaction_fx().next().is_none(), "{code:?}");
        }

        // 3. TreatInjury with FEVER emits Treat / ColdMedicine FX.
        world.agents.add_bag_item(worker, ItemKind::Bandage, 1);
        let mut cond = world.agents.conditions_of(worker);
        cond.set(ConditionFlags::FEVER, true);
        world.agents.set_conditions(worker, cond);
        world
            .start_agent_atomic(worker, AtomicKind::TreatInjury)
            .expect("start treat injury");
        for _ in 0..10 {
            world.step_agent_routine_tick(worker);
        }
        let treat_fx: Vec<_> = world.drain_interaction_fx().collect();
        assert!(
            treat_fx
                .iter()
                .any(|e| e.verb == InteractionVerb::Treat && e.item == Some(ItemKind::ColdMedicine)),
            "TreatInjury with FEVER must emit Treat/ColdMedicine FX"
        );

        // 4. LeisureActivity::Reading, Gaming, Sports emit Paperback, GamingHandheld, Basketball FX.
        for (act, expected_item) in [
            (LeisureActivity::Reading, ItemKind::Paperback),
            (LeisureActivity::Gaming, ItemKind::GamingHandheld),
            (LeisureActivity::Sports, ItemKind::Basketball),
        ] {
            world
                .start_agent_atomic(worker, AtomicKind::LeisureActivity(act))
                .expect("start leisure");
            for _ in 0..24 {
                world.step_agent_routine_tick(worker);
            }
            let leisure_fx: Vec<_> = world.drain_interaction_fx().collect();
            assert!(
                leisure_fx.iter().any(|e| e.item == Some(expected_item)),
                "LeisureActivity::{act:?} must emit {expected_item:?} FX"
            );
        }
    }
}
