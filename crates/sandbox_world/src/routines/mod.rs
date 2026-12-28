//! R2/Wave-5 Full Life-Cycle Daily Routines (`atomic`, `procedures`, `chains`, `player_parity`)
//! integrated with `AgentStore`, `CharacterDrivesPacked`, `WorldClock`, `NeedsPacked`,
//! live `UtilityScorer` + `HtnPlanner` + `DesiringMachine` + `AffordanceRegistry`,
//! closed-loop economy/toiletry/dining/entertainment ledgers, `WorkBuffer` conservation,
//! zero-teleport `TierSim` trajectories, and Tier 0 <-> 1 <-> 2 transitions.

#![warn(clippy::unwrap_used)]

mod admission;
mod approach;
pub mod atomic;
pub mod chains;
mod commute;
mod employment;
mod journey;
pub mod player_parity;
pub mod procedures;
mod residence;
mod stops;
mod venues;
mod visits;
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

const PANTRY_FOOD_PRIORITY: [ItemKind; 15] = [
    ItemKind::PreparedBreakfast,
    ItemKind::Bread,
    ItemKind::Meat,
    ItemKind::Ham,
    ItemKind::Bacon,
    ItemKind::Egg,
    ItemKind::SaladGreens,
    ItemKind::Apple,
    ItemKind::Milk,
    ItemKind::Beans,
    ItemKind::ConvenienceSandwich,
    ItemKind::FishFillet,
    ItemKind::PastaPack,
    ItemKind::PastryBox,
    ItemKind::OliveOil,
];

pub(crate) const GROCERY_WALK_RANGE: u32 = 240;
const SHOP_GROCERY_ITEMS: [ItemKind; 11] = [
    ItemKind::Bread,
    ItemKind::Milk,
    ItemKind::Apple,
    ItemKind::Egg,
    ItemKind::SaladGreens,
    ItemKind::ConvenienceSandwich,
    ItemKind::FishFillet,
    ItemKind::PastaPack,
    ItemKind::CraftSoda,
    ItemKind::PastryBox,
    ItemKind::OliveOil,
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
    pub active_goal: Option<AiGoal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_venue_target: Option<Point>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    active_visit: Option<visits::Visit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    active_shift: Option<employment::Shift>,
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

/// A resident's destinations. Schedules choose a place or a fitting.
/// Travel follows current passages, queues and occupancy on departure.
#[derive(Clone, Debug)]
pub struct AgentCircadianCircuit {
    pub home_slots: SmallVec<[StoreyPosition; 4]>,
    pub day_venue_slots: SmallVec<[Point; 5]>,
    pub errand_slots: SmallVec<[Point; 5]>,
    pub home_building: Point,
    pub home_bed: StoreyPosition,
    pub home_toilet: StoreyPosition,
    pub home_shower: StoreyPosition,
    pub home_vanity: StoreyPosition,
    pub home_kitchen: StoreyPosition,
    home_approach: approach::HomeApproach,
    pub work_building: Option<Point>,
    pub work_slot: Option<StoreyPosition>,
    pub shop_slot: Option<Point>,
    pub diner_slot: Option<Point>,
    pub entertainment_slot: Option<Point>,
    pub public_restroom_slot: Option<Point>,
    pub school_slot: Option<Point>,
    pub clinic_slot: Option<Point>,
    pub library_slot: Option<Point>,
    pub civic_slot: Option<Point>,
    pub laundromat_slot: Option<Point>,
    pub clothing_shop_slot: Option<Point>,
}

impl Default for AgentCircadianCircuit {
    fn default() -> Self {
        let zero = StoreyPosition {
            point: Point::new(0, 0),
            level: 0,
        };
        Self {
            home_slots: SmallVec::new(),
            day_venue_slots: SmallVec::new(),
            errand_slots: SmallVec::new(),
            home_building: Point::new(0, 0),
            home_bed: zero,
            home_toilet: zero,
            home_shower: zero,
            home_vanity: zero,
            home_kitchen: zero,
            home_approach: approach::HomeApproach::ground(zero.point),
            work_building: None,
            work_slot: None,
            shop_slot: None,
            diner_slot: None,
            entertainment_slot: None,
            public_restroom_slot: None,
            school_slot: None,
            clinic_slot: None,
            library_slot: None,
            civic_slot: None,
            laundromat_slot: None,
            clothing_shop_slot: None,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct RoutineWorldState {
    pub utilities: UtilityDistrictState,
    pub agents: FxHashMap<AgentId, AgentRoutineState>,
    pub circuits: FxHashMap<AgentId, AgentCircadianCircuit>,
    venue_stops: FxHashMap<Point, stops::VenueStops>,
    // A transient preference for the visible product. Never a reservation.
    shelf_selection: Option<(AgentId, StoreyPosition, ItemKind)>,
    pub(crate) home_floors: FxHashMap<StoreyPosition, crate::housing::HomeFloor>,
    pub venues: VenueDirectory,
    pub(crate) unit_index: crate::housing::UnitIndex,
    pub facility_roles: FxHashMap<Point, FacilityRole>,
    pub opened_interior_floors: FxHashSet<(Point, i8)>,
    pub opened_home_floors: FxHashSet<(Point, i8)>,
    pub(crate) journeys: FxHashMap<AgentId, journey::Journey>,
    drives: FxHashMap<AgentId, commute::DriveLeg>,
    walking_costs: Option<journey::WalkingCosts>,
    pub last_labor_pulse_tick: u64,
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
            | AtomicKind::PrepareBreakfastVariant(_)
            | AtomicKind::ChangeClothes
            | AtomicKind::BrushTeeth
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

    fn restroom_site_for_agent(&self, agent: AgentId) -> Point {
        let here = self.agent_position(agent);
        if self.resident_at_home(agent, here)
            && let Some(hh) = self.household_of(agent)
        {
            return hh.home.point;
        }
        let pos = here.point;
        if let Some(target) = self
            .routines
            .agents
            .get(&agent)
            .and_then(|s| s.active_venue_target)
            && pos
                .x
                .abs_diff(target.x)
                .saturating_add(pos.y.abs_diff(target.y))
                <= 12
        {
            return target;
        }
        self.routines
            .venues
            .public_restrooms
            .iter()
            .copied()
            .min_by_key(|&p| p.x.abs_diff(pos.x).saturating_add(p.y.abs_diff(pos.y)))
            .or_else(|| self.household_of(agent).map(|h| h.home.point))
            .unwrap_or(pos)
    }

    fn release_agent_affordance_claim(&mut self, agent: AgentId) {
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
        if spec.requires_power && !self.agent_power_available(agent) {
            return Err(ActionRejectReason::Unavailable);
        }
        let mut used_water_measure = false;
        if spec.requires_water && !self.agent_water_available(agent) {
            let has_water_item = self
                .agents
                .bag_of(agent)
                .iter()
                .any(|s| s.item == ItemKind::WaterMeasure && s.quantity > 0);
            if !has_water_item {
                return Err(ActionRejectReason::Unavailable);
            }
            used_water_measure = true;
        }

        let shift = self.begin_shift(agent, kind, code_override)?;
        let code_override = shift.map(|s| s.code).or(code_override);
        let service = if let Some(s) = shift {
            self.shift_binding(agent, s, now)?
        } else if visit.is_some() {
            binding
        } else {
            spec.required_affordance
                .map(|kind| self.available_service(agent, kind, now))
                .transpose()?
                .flatten()
        };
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
        let due = now.saturating_add(u64::from(spec.duration_ticks));
        if !wb.is_empty() {
            self.agents
                .set_work_order(agent, Some(wb.to_work_order(now, due)));
        }

        if let Some((aff_id, _)) = service
            && self.ai_state.affordances.claim_affordance_at(
                agent,
                aff_id,
                now,
                due.saturating_add(4),
            )
        {
            self.routines
                .agents
                .entry(agent)
                .or_default()
                .claimed_affordance = Some(aff_id);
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
            remaining_ticks: spec.duration_ticks,
            total_ticks: spec.duration_ticks,
            work_buffer: wb,
            outputs: spec.item_outputs.to_vec(),
            interrupt: spec.interrupt,
            allows_concurrent_media: spec.allows_concurrent_media,
            requires_power: spec.requires_power,
            requires_water: spec.requires_water,
            used_water_measure,
            atomic_code_override: code_override,
        });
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
                    | AtomicKind::LunchBreak
                    | AtomicKind::RecreationBreak
            )
            && let Some(k) = self.agents.get_kinematic_mut(agent)
        {
            k.flags &= !FLAG_SEATED;
        }
        let leave_bed =
            !is_protag && state.active_player_fixture == Some(crate::PlayerFixtureActionKind::Bed);
        state.active_visit = None;
        state.active_shift = None;
        state.active_player_fixture = None;
        if leave_bed {
            self.leave_bed_for(agent);
        }
        self.release_agent_affordance_claim(agent);
        self.agents.set_current_atomic(agent, atomic_code::NONE);
        true
    }

    fn find_stocked_grocery_near(
        &self,
        from: Point,
        minute: u16,
        items: &[ItemKind],
    ) -> Option<(Point, ItemKind)> {
        let mut best: Option<(u32, Point, ItemKind)> = None;
        for &shop in &self.economy.grocery_sites {
            if !self.is_venue_open_and_staffed(shop, minute) {
                continue;
            }
            if let Some(&item) = items
                .iter()
                .find(|&&it| self.economy.spoilage.site_qty(shop, it) > 0)
            {
                let dist = shop
                    .x
                    .abs_diff(from.x)
                    .saturating_add(shop.y.abs_diff(from.y));
                if best.is_none_or(|(bd, _, _)| dist < bd) {
                    best = Some((dist, shop, item));
                }
            }
        }
        best.map(|(_, shop, item)| (shop, item))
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

    fn find_open_diner_near(&self, from: StoreyPosition, minute: u16, payer: u64) -> Option<Point> {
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
            .filter(|&d| distance(d) <= 200 && self.can_dine_after_walk(d, from, minute, payer))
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
        for item in PANTRY_FOOD_PRIORITY {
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
            for item in PANTRY_FOOD_PRIORITY {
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

    /// Score only signed, advertised facilities. Upper flats over public
    /// shops do not inherit the shop's access policy.
    fn find_best_nearby_restroom(
        &self,
        id: AgentId,
        cur: StoreyPosition,
        circuit: &AgentCircadianCircuit,
        excluded: Option<StoreyPosition>,
    ) -> StoreyPosition {
        let now = self.world_clock().total_ticks;
        let blocked = self
            .routines
            .agents
            .get(&id)
            .map(|s| s.collect_active_blocked_venues(now))
            .unwrap_or_default();
        // A fitting just across a party wall can be a block away on
        // foot. Compare trips via both front doors unless already inside.
        let door = match self.worldgen() {
            WorldSource::Region(region) if region.features().non_grid_towns => region
                .active_town_building_at(cur.point, self.pinned_legacy_building())
                .map(|b| b.door_world),
            _ => None,
        }
        .or_else(|| self.effective_building_id_at(cur.point));
        let distance = |p: Point, q: Point| p.x.abs_diff(q.x).saturating_add(p.y.abs_diff(q.y));
        let walk = |at: StoreyPosition, site: Point| {
            let floors = u32::from(cur.level.abs_diff(at.level));
            if door == Some(site) || at == cur {
                return distance(cur.point, at.point) + floors * 5;
            }
            let exit = door.unwrap_or(cur.point);
            distance(cur.point, exit)
                + distance(exit, site)
                + distance(site, at.point)
                + (u32::from(cur.level.unsigned_abs()) + u32::from(at.level.unsigned_abs())) * 5
        };
        let urgent = self.agents.drives_of(id).bladder >= 65;
        let penalty = |site| {
            let (paper, soap) = self.venue_toiletry_units(site);
            let clean = self.restroom_cleanliness_at(site);
            let dirt = if clean < 0.45 {
                36
            } else if clean < 0.70 {
                10
            } else {
                0
            };
            let penalty = dirt + u32::from(paper == 0) * 16 + u32::from(soap == 0) * 8;
            if urgent { penalty.min(6) } else { penalty }
        };
        let home = circuit.home_toilet;
        let home_site = self
            .household_of(id)
            .map_or(circuit.home_building, |h| h.home.point);
        let mut best = (
            walk(home, circuit.home_building)
                + penalty(home_site)
                + u32::from(excluded == Some(home)) * 240,
            home,
        );
        if best.0 <= 6 {
            return home;
        }
        for fixture in self.ai_state.affordances.nearby(
            AffordanceKind::Toilet,
            cur.point,
            best.0.min(140) as u16,
        ) {
            let at = fixture.at;
            let site = fixture.building;
            if at.level != 0
                || walk(at, site) >= best.0
                || excluded == Some(at)
                || blocked.contains(&at.point)
                || blocked.contains(&site)
                || !fixture.is_available_at(now, Some(id))
                || !self.routines.venues.public_restrooms.contains(&site)
            {
                continue;
            }
            best = best.min((walk(at, site) + penalty(site), at));
        }
        best.1
    }

    /// Tick one agent's active `AtomicAction`, concurrent `MediaChannel`, `RoutineProcedure`,
    /// `NeedsPacked` thermal/condition triggers, `ApparelWearState`, and grounded completion effects.
    pub fn step_agent_routine_tick(&mut self, agent: AgentId) {
        if !self.agents.is_alive(agent) {
            return;
        }
        let now = self.inhabitant_tick();
        let weather = self.weather();
        let ambient = weather.ambient_temp_c_tenths;
        let is_protag = self.is_active_protagonist(agent);
        let agent_pos = self.agent_position(agent);
        let sheltered = if is_protag {
            self.is_indoors() || self.is_indoor_or_building_tile(self.player)
        } else {
            agent_pos.level != 0 || self.is_indoor_or_building_tile(agent_pos.point)
        };
        let effective_indoor = self.effective_indoor_temp_tenths(agent_pos.point);
        let sleeping = self.routines.agents.get(&agent).is_some_and(|s| s.sleeping);
        let econ_sid = self.economy_agent_id(agent);

        let cur_active_code = self
            .routines
            .agents
            .get(&agent)
            .and_then(|s| s.active_atomic.as_ref())
            .map_or(atomic_code::NONE, ActiveAtomic::effective_atomic_code);
        let is_working_now = matches!(
            cur_active_code,
            atomic_code::WORK_SHIFT
                | atomic_code::CLEAN_RESTROOM
                | atomic_code::TREAT_PATIENT
                | atomic_code::REPAIR_UTILITY
                | atomic_code::RESTOCK_SHELF
                | atomic_code::COOK_STOVE
                | atomic_code::DISPATCH_FREIGHT
        );
        let heavy_labor = matches!(
            cur_active_code,
            atomic_code::WORK_SHIFT
                | atomic_code::CLEAN_RESTROOM
                | atomic_code::REPAIR_UTILITY
                | atomic_code::DISPATCH_FREIGHT
                | atomic_code::RESTOCK_SHELF
        );
        let raining_outdoors =
            !sheltered && matches!(weather.kind, WeatherKind::Rain | WeatherKind::Storm);

        // Tick cold ApparelWearState and adapt live weather-driven ClothingState!
        let mut apparel = self.agents.apparel_of(agent);
        apparel.tick_wear(is_working_now, heavy_labor, raining_outdoors, sleeping);
        let eff_temp_for_clothes = if sheltered { effective_indoor } else { ambient };
        let weather_clothing = apparel.select_weather_clothing_state(
            eff_temp_for_clothes,
            raining_outdoors,
            is_working_now,
            sleeping,
        );
        if let Some(st) = self.routines.agents.get_mut(&agent) {
            st.clothing = weather_clothing;
        }
        let insulated = weather_clothing.is_insulated() || apparel.has_winter_coat;

        let mut needs = self.agents.needs_of(agent);
        let mut conds = self.agents.conditions_of(agent);
        let mut drives = self.agents.drives_of(agent);
        needs.tick_baseline_with_indoor_temp(
            &mut conds,
            now,
            ambient,
            effective_indoor,
            sheltered,
            sleeping,
            insulated,
        );
        drives.set_flag(
            CharacterDrivesPacked::DRIVE_FLAG_LAUNDRY_NEEDED,
            apparel.needs_laundry(),
        );
        drives.set_flag(
            CharacterDrivesPacked::DRIVE_FLAG_APPAREL_NEEDED,
            apparel.needs_replacement(),
        );
        self.agents.set_apparel(agent, apparel);

        // If TierSim already settled this agent's WorkOrder while in Tier 2 (e.g. during
        // `advance_time` without routine stepping), clear active_atomic cleanly without double-refund.
        if let Some(state) = self.routines.agents.get_mut(&agent)
            && let Some(active) = &state.active_atomic
            && !active.work_buffer.is_empty()
            && self.agents.work_order(agent).is_none()
        {
            state.active_atomic = None;
            state.active_visit = None;
            state.active_shift = None;
            self.release_agent_affordance_claim(agent);
        }

        let agent_power = self.agent_power_available(agent);
        let agent_water = self.agent_water_available(agent);
        let mut atomic_finished = false;
        let mut utility_aborted = false;
        if let Some(state) = self.routines.agents.get_mut(&agent)
            && let Some(active) = &mut state.active_atomic
        {
            if (active.requires_power && !agent_power)
                || (active.requires_water && !active.used_water_measure && !agent_water)
            {
                utility_aborted = true;
            } else {
                let spec = atomic_spec(active.kind);
                needs.apply(spec.need_deltas_per_tick);
                if active.allows_concurrent_media && state.media.channel != MediaChannel::None {
                    needs.apply(state.media.channel.need_deltas());
                    state.media.ticks_engaged = state.media.ticks_engaged.saturating_add(1);
                }
                if active.remaining_ticks <= 1 {
                    atomic_finished = true;
                } else {
                    active.remaining_ticks -= 1;
                }
            }
        }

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
            && self
                .routines
                .agents
                .get(&agent)
                .is_some_and(|s| s.active_player_fixture.is_some())
        {
            // Direct fixture actions settle on acceptance. Their duration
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
                self.release_agent_affordance_claim(agent);
                if !is_protag
                    && matches!(
                        finished.kind,
                        AtomicKind::UseToilet
                            | AtomicKind::WatchShow
                            | AtomicKind::SitQuietly
                            | AtomicKind::EatMeal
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
                }

                let eff_code = finished.effective_atomic_code();
                let spec = atomic_spec(finished.kind);
                let aff = spec
                    .required_affordance
                    .unwrap_or(AffordanceKind::Workstation);
                let icatus = IcatusDivision::from_atomic_kind(finished.kind);
                let isic = IsicSection::from_affordance(aff);
                let obj = if let Some(&(item, _)) = finished.outputs.first() {
                    AssemblageObject::Item(item)
                } else if finished.kind == AtomicKind::CommuteTravel {
                    AssemblageObject::Vehicle(commute_mode)
                } else {
                    AssemblageObject::Fixture(worldgen::config::FixtureKind::DiningTable)
                };
                let mut recorded_custom_event = false;
                let agent_pt = self.agent_position(agent).point;
                let agent_sp = self.agent_position(agent);
                let mut fx_event: Option<employment::WorkEffect> = None;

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
                        fx_event = Some((
                            InteractionVerb::ConsumeDrink,
                            Some(ItemKind::BrewedCoffee),
                            None,
                            0,
                        ));
                    }
                    atomic_code::RELIEVE_STRESS => {
                        needs.stress = needs.stress.saturating_sub(28);
                        needs.morale = needs.morale.saturating_add(10).min(100);
                        drives.apply_entertainment(14, 8);
                        if needs.fatigue >= 86 {
                            needs.fatigue = needs.fatigue.saturating_sub(24);
                        }
                    }
                    atomic_code::DO_LAUNDRY => {
                        let site = visit
                            .filter(|v| v.goal == AiGoal::DoLaundry)
                            .map(|v| v.site)
                            .or_else(|| self.resident_at_home(agent, agent_sp).then_some(agent_pt));
                        if let Some(site) = site
                            && let Ok((fee, _)) = self.laundry_service(agent, site)
                        {
                            needs = self.agents.needs_of(agent);
                            conds = self.agents.conditions_of(agent);
                            drives = self.agents.drives_of(agent);
                            drives
                                .set_flag(CharacterDrivesPacked::DRIVE_FLAG_LAUNDRY_NEEDED, false);
                            fx_event = Some((
                                InteractionVerb::Wash,
                                None,
                                None,
                                -SkuInteractionEvent::clamp_cents(fee),
                            ));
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
                        }
                        AtomicKind::UseToilet => {
                            let site = self.restroom_site_for_agent(agent);
                            let rr_res = self.consume_toiletry_supply(site, false);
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
                            fx_event =
                                Some((InteractionVerb::Wash, Some(ItemKind::BlankPaper), None, 0));
                        }
                        AtomicKind::TakeShower => {
                            let site = self.restroom_site_for_agent(agent);
                            let _ = self.consume_toiletry_supply(site, true);
                            drives.apply_shower_comfort(22);
                            if let Some(st) = self.routines.agents.get_mut(&agent) {
                                st.toiletry_uses = st.toiletry_uses.saturating_add(1);
                            }
                            fx_event =
                                Some((InteractionVerb::Wash, Some(ItemKind::Shampoo), None, 0));
                        }
                        AtomicKind::BrushTeeth => {
                            let site = self.restroom_site_for_agent(agent);
                            let _ = self.consume_toiletry_supply(site, false);
                            drives.apply_wash_hands();
                            if let Some(st) = self.routines.agents.get_mut(&agent) {
                                st.toiletry_uses = st.toiletry_uses.saturating_add(1);
                            }
                            fx_event =
                                Some((InteractionVerb::Wash, Some(ItemKind::Toothbrush), None, 0));
                        }
                        AtomicKind::DrinkWater
                        | AtomicKind::DrinkTea
                        | AtomicKind::MakeCoffeeElectric
                        | AtomicKind::MakeCoffeeMokaPot => {
                            drives.record_drink_intake(18);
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
                            fx_event = Some((
                                InteractionVerb::ConsumeDrink,
                                Some(ItemKind::BrewedCoffee),
                                None,
                                0,
                            ));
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
                        pos: agent_sp,
                        verb,
                        item,
                        hs_family: None,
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
                        stock_delta: finished.outputs.first().map(|&(it, q)| (it, i32::from(q))),
                        cents_delta: 0,
                        outcome_tag: "atomic_complete".to_string(),
                    });
                }
            }
        }

        // Evaluate live deterministic weather / labor / dirty-restroom condition triggers.
        let latest_apparel = self.agents.apparel_of(agent);
        let _ = needs.evaluate_condition_triggers(
            &mut conds,
            ConditionTriggerContext {
                tick: now,
                stable_id: econ_sid,
                weather_kind: weather.kind,
                effective_temp_c_tenths: if sheltered { effective_indoor } else { ambient },
                sheltered,
                has_rain_gear: latest_apparel.has_rain_gear,
                has_winter_coat: latest_apparel.has_winter_coat,
                heavy_labor,
                dirty_restroom_exposure,
                medical_treatment: false,
            },
        );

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
                .any(|s| s.item.is_food() && s.quantity > 0),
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
                    if let Some((key, at, site)) = self
                        .procedure_service(agent, kind, now)
                        .map(|a| (a.id, a.at, a.building))
                    {
                        let managed = self
                            .routines
                            .agents
                            .get(&agent)
                            .is_some_and(|r| r.chain.is_some())
                            && !self.is_active_protagonist(agent);
                        if !self.touches_service(pos, at, site) {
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
                                        goal: at,
                                        home,
                                        venue: None,
                                        household: None,
                                        vehicle: crate::actions::VehicleMode::Walk,
                                        ticks: 1,
                                        now,
                                    },
                                );
                            } else {
                                progressed = self.step_toward_fixture(agent, at);
                            }
                        }
                        if self.touches_service(self.agent_position(agent), at, site)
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

    fn outdoor_stop(&self, p: Point) -> bool {
        p.in_bounds()
            && !self.is_non_grid_door_or_interior(p)
            && self.effective_building_id_at(p).is_none()
            && self.ground_is_walkable(p)
            && !self.outdoor_fixture_blocks(p)
            && self.tile(p).terrain != worldgen::Terrain::Floor
    }

    /// Prefer the surveyed frontage. For park and street destinations,
    /// compare the nearest patch of pavement with the closest open ground.
    fn outdoor_stop_near(&self, anchor: Point, radius: i32) -> Point {
        if let Some((_, approach)) = self.find_building_entrance_for_tile(anchor)
            && self.outdoor_stop(approach)
        {
            return approach;
        }
        let mut nearest = None;
        for r in 0..=radius {
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx.abs().max(dy.abs()) != r {
                        continue;
                    }
                    let p = Point::new(anchor.x + dx, anchor.y + dy);
                    if !self.outdoor_stop(p) {
                        continue;
                    }
                    if self.paved_footway(p) {
                        return p;
                    }
                    nearest.get_or_insert((r, p));
                }
            }
            if let Some((distance, p)) = nearest
                && r >= distance + 2
            {
                return p;
            }
        }
        nearest.map_or(anchor, |(_, p)| p)
    }

    fn clear_of_entrances(&self, p: Point) -> bool {
        if let WorldSource::Region(r) = self.worldgen() {
            // The approach is outside the parcel. Looking up a building
            // by that tile cannot tell whether someone needs to pass.
            return !r.obstructs_entrance(
                worldgen::OrientedBox {
                    center: [f64::from(p.x), f64::from(p.y)],
                    half_extents: [0.25; 2],
                    angle_rad: 0.,
                },
                self.pinned_legacy_building(),
            );
        }
        crate::nav::DIRS.iter().all(|&(dx, dy, _)| {
            let q = Point::new(p.x + dx, p.y + dy);
            !self
                .find_building_entrance_for_tile(q)
                .is_some_and(|(door, approach)| door == q && approach == p)
        })
    }

    // A place to wait needs lateral space for someone else to pass.
    // Door approaches and narrow lanes are travel targets only.
    fn place_to_wait(&self, p: Point) -> bool {
        self.outdoor_stop(p)
            && self.tile(p).terrain != worldgen::Terrain::Road
            && self.clear_of_entrances(p)
            && crate::nav::DIRS
                .iter()
                .filter(|&&(dx, dy, _)| {
                    let next = Point::new(p.x + dx, p.y + dy);
                    self.outdoor_stop(next) && self.ground_step_between(p, next)
                })
                .take(3)
                .count()
                == 3
    }

    fn collect_walkable_cluster(&self, center: Point, count: usize) -> SmallVec<[Point; 5]> {
        let mut out = SmallVec::<[Point; 5]>::new();
        let base = center;
        if self.place_to_wait(base) {
            out.push(base);
        }
        for r in 2..=14i32 {
            for (dx, dy) in [
                (r, 0),
                (0, r),
                (-r, 0),
                (0, -r),
                (r, r),
                (-r, r),
                (r, -r),
                (-r, -r),
            ] {
                if out.len() >= count {
                    return out;
                }
                let pt = Point::new(base.x + dx, base.y + dy);
                if self.place_to_wait(pt) {
                    out.push(pt);
                }
            }
        }
        out
    }

    pub(crate) fn ensure_circadian_circuit(&mut self, id: AgentId) -> AgentCircadianCircuit {
        if let Some(existing) = self.routines.circuits.get(&id) {
            return existing.clone();
        }
        let pos = self.agent_position(id);
        let mut home_slots = SmallVec::<[StoreyPosition; 4]>::new();
        let mut home_building = pos.point;
        let mut member_index = 0;
        let mut wp_hint: Option<Point> = None;
        let mut third_hint: Option<Point> = None;

        if let Some(&h_idx) = self.households.agent_to_household.get(&id)
            && let Some(hh) = self.households.households.get(h_idx)
        {
            home_building = hh.building;
            let m_pos = hh.members.iter().position(|m| m.agent == id).unwrap_or(0);
            member_index = m_pos;
            let own_slot = hh.slot_for_member(m_pos);
            home_slots.push(own_slot);
            for s in &hh.member_slots {
                if !home_slots.contains(s)
                    && (s.level != 0 || self.is_indoor_or_building_tile(s.point))
                    && home_slots.len() < 4
                {
                    home_slots.push(*s);
                }
            }
            let member_opt = hh.members.get(m_pos);
            let is_adult = member_opt.is_none_or(|m| m.bracket == AgeBracket::Adult);
            wp_hint = if is_adult {
                member_opt.and_then(|m| m.workplace)
            } else {
                None
            };
            third_hint = self
                .households
                .demographics
                .get(&hh.id)
                .and_then(|d| d.third_places.first().copied());
        }
        if home_slots.is_empty() {
            home_slots.push(pos);
        }
        if let Some(st) = self.routines.agents.get(&id) {
            if wp_hint.is_none() && self.household_of(id).is_none() && self.is_adult_worker(id) {
                wp_hint = st.chain.as_ref().and_then(|c| c.workplace);
            }
            if third_hint.is_none() {
                third_hint = st.third_place;
            }
        }

        let primary_home = home_slots[0];
        let home_pt = primary_home.point;
        let household_home = self.household_of(id).map_or(primary_home, |hh| hh.home);
        let floor = self.home_floor(home_building, household_home);
        for extra in floor.positions() {
            if home_slots.len() >= 4 {
                break;
            }
            if !home_slots.contains(&extra) {
                home_slots.push(extra);
            }
        }
        let fixture =
            |kind, fallback| self.resolve_home_fixture(kind, home_building, &floor, fallback);
        // Slots are assigned once per household in bedroom-first order.
        // A nearest-bed query sends the entire family to the same anchor.
        let home_bed = floor.rest_for(member_index).unwrap_or(primary_home);
        let home_toilet = fixture(AffordanceKind::Toilet, primary_home);
        let home_shower = fixture(AffordanceKind::Shower, home_toilet);
        let home_vanity = fixture(AffordanceKind::Vanity, home_toilet);
        let home_kitchen = fixture(
            AffordanceKind::Stove,
            home_slots.get(1).copied().unwrap_or(primary_home),
        );

        let school_slot = self
            .households
            .agent_to_household
            .get(&id)
            .and_then(|&hi| self.households.households.get(hi))
            .and_then(|hh| self.households.demographics.get(&hh.id))
            .and_then(|d| d.school)
            .filter(|&s| {
                s.x.abs_diff(home_pt.x)
                    .saturating_add(s.y.abs_diff(home_pt.y))
                    <= 180
            })
            .or_else(|| Self::find_nearest_in_list(&self.routines.venues.schools, home_pt, 180));
        let clinic_slot = Self::find_nearest_in_list(&self.routines.venues.clinics, home_pt, 220);
        let library_slot =
            Self::find_nearest_in_list(&self.routines.venues.libraries, home_pt, 180);
        let civic_slot =
            Self::find_nearest_in_list(&self.routines.venues.civic_bank_posts, home_pt, 180);
        let laundromat_slot =
            Self::find_nearest_in_list(&self.routines.venues.laundromats, home_pt, 180);
        let clothing_shop_slot =
            Self::find_nearest_in_list(&self.routines.venues.clothing_shops, home_pt, 180);

        let local_wp = wp_hint.filter(|&w| {
            let d =
                w.x.abs_diff(home_pt.x)
                    .saturating_add(w.y.abs_diff(home_pt.y));
            (12..=160).contains(&d)
        });
        let raw_day = local_wp
            .or(school_slot.filter(|_| {
                self.households
                    .member_of_agent(id)
                    .is_some_and(|m| m.bracket == AgeBracket::Youth)
            }))
            .or(library_slot.or(civic_slot).filter(|_| {
                self.households
                    .member_of_agent(id)
                    .is_some_and(|m| m.bracket == AgeBracket::Retiree)
            }))
            .or_else(|| {
                self.economy
                    .grocery_sites
                    .iter()
                    .copied()
                    .filter(|&s| {
                        let d =
                            s.x.abs_diff(home_pt.x)
                                .saturating_add(s.y.abs_diff(home_pt.y));
                        (12..=160).contains(&d)
                    })
                    .min_by_key(|&s| s.x.abs_diff(home_pt.x) + s.y.abs_diff(home_pt.y))
            })
            .unwrap_or_else(|| {
                let hash = u64::from(id.0).wrapping_mul(0x9e37_79b9_7f4a_7c15);
                let dx = if (hash & 1) == 0 { 42 } else { -42 };
                let dy = if (hash & 2) == 0 { 36 } else { -36 };
                Point::new(home_pt.x + dx, home_pt.y + dy)
            });

        let work_slot = wp_hint.and_then(|wp| {
            let task = self
                .routines
                .facility_roles
                .get(&wp)
                .copied()
                .map_or(AiGoal::WorkShift, employment::duty);
            self.venue_stop(id, wp, task)
        });

        let day_anchor = self.outdoor_stop_near(raw_day, 28);
        let mut day_venue_slots = self.collect_walkable_cluster(day_anchor, 5);
        if let Some(ws) = work_slot
            && ws.level == 0
            && !day_venue_slots.contains(&ws.point)
        {
            day_venue_slots.insert(0, ws.point);
            day_venue_slots.truncate(5);
        }
        let shop_slot = self
            .economy
            .grocery_sites
            .iter()
            .copied()
            .filter(|&s| {
                s.x.abs_diff(home_pt.x)
                    .saturating_add(s.y.abs_diff(home_pt.y))
                    <= 160
            })
            .min_by_key(|&s| {
                s.x.abs_diff(home_pt.x)
                    .saturating_add(s.y.abs_diff(home_pt.y))
            });
        let diner_slot = self
            .routines
            .venues
            .diners
            .iter()
            .copied()
            .filter(|&d| {
                d.x.abs_diff(day_anchor.x)
                    .saturating_add(d.y.abs_diff(day_anchor.y))
                    <= 140
            })
            .min_by_key(|&d| {
                d.x.abs_diff(day_anchor.x)
                    .saturating_add(d.y.abs_diff(day_anchor.y))
            });
        let entertainment_slot = self
            .routines
            .venues
            .entertainment_venues
            .iter()
            .copied()
            .filter(|&v| {
                v.x.abs_diff(home_pt.x)
                    .saturating_add(v.y.abs_diff(home_pt.y))
                    <= 140
            })
            .min_by_key(|&v| {
                v.x.abs_diff(home_pt.x)
                    .saturating_add(v.y.abs_diff(home_pt.y))
            })
            .or_else(|| {
                third_hint.filter(|&t| {
                    t.x.abs_diff(home_pt.x)
                        .saturating_add(t.y.abs_diff(home_pt.y))
                        <= 140
                })
            });
        let public_restroom_slot =
            Self::find_nearest_in_list(&self.routines.venues.public_restrooms, day_anchor, 96);

        let raw_errand = diner_slot
            .or(entertainment_slot)
            .or(third_hint)
            .or(shop_slot)
            .filter(|&p| {
                let d_home = p.x.abs_diff(home_pt.x) + p.y.abs_diff(home_pt.y);
                let d_day = p.x.abs_diff(day_anchor.x) + p.y.abs_diff(day_anchor.y);
                (12..=280).contains(&d_home) && d_day >= 10
            })
            .unwrap_or_else(|| {
                let mut dx = (day_anchor.y - home_pt.y).clamp(-48, 48);
                let mut dy = -(day_anchor.x - home_pt.x).clamp(-48, 48);
                if dx.abs() + dy.abs() < 24 {
                    dx = 28;
                    dy = -24;
                }
                Point::new(home_pt.x + dx, home_pt.y + dy)
            });
        let mut errand_anchor = self.outdoor_stop_near(raw_errand, 24);
        if errand_anchor.x.abs_diff(day_anchor.x) + errand_anchor.y.abs_diff(day_anchor.y) < 10 {
            let fallback = Point::new(day_anchor.x + 24, day_anchor.y - 24);
            errand_anchor = self.outdoor_stop_near(fallback, 24);
        }
        let mut errand_slots = self.collect_walkable_cluster(errand_anchor, 5);
        errand_slots.retain(|pt| !day_venue_slots.contains(pt));
        let circuit = AgentCircadianCircuit {
            home_slots,
            day_venue_slots,
            errand_slots,
            home_building,
            home_bed,
            home_toilet,
            home_shower,
            home_vanity,
            home_kitchen,
            home_approach: approach::HomeApproach::survey(self, home_kitchen, home_building),
            work_building: wp_hint,
            work_slot,
            shop_slot,
            diner_slot,
            entertainment_slot,
            public_restroom_slot,
            school_slot,
            clinic_slot,
            library_slot,
            civic_slot,
            laundromat_slot,
            clothing_shop_slot,
        };
        self.routines.circuits.insert(id, circuit.clone());
        circuit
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

    fn circadian_target_for_minute(
        circuit: &AgentCircadianCircuit,
        stage: LifeCycleStage,
        minute: u16,
        total_ticks: u64,
        wake_min: u16,
        dinner_min: u16,
    ) -> StoreyPosition {
        // Choose one stable working side for this outing. The day
        // rotation spreads regular visitors across available spots without
        // making an idle resident pace from one to the next.
        let home = circuit.home_slots[0];
        let ordinal = (home.point.x as u32)
            .wrapping_mul(31)
            .wrapping_add(home.point.y as u32)
            .wrapping_add_signed(i32::from(home.level))
            .wrapping_add((total_ticks / 1440) as u32) as usize;
        let destination = |places: &[Point], fallback: Point| {
            places
                .get(ordinal % places.len().max(1))
                .copied()
                .unwrap_or(fallback)
        };
        let rel = (u32::from(minute) + 1440 - u32::from(wake_min)) % 1440;
        match stage {
            LifeCycleStage::MorningWakeUpHygiene => {
                if rel < 12 {
                    circuit.home_toilet
                } else if rel < 28 {
                    circuit.home_shower
                } else if circuit.home_vanity != circuit.home_toilet {
                    circuit.home_vanity
                } else {
                    circuit.home_kitchen
                }
            }
            LifeCycleStage::BreakfastAndMedia => circuit.home_kitchen,
            LifeCycleStage::DressingAndCommute if rel < 70 => circuit.home_slots[0],
            LifeCycleStage::WorkdayAndReturn if rel >= 595 => circuit.home_kitchen,
            LifeCycleStage::WorkdayAndReturn
                if (280..335).contains(&rel) && !circuit.errand_slots.is_empty() =>
            {
                StoreyPosition {
                    point: destination(&circuit.errand_slots, circuit.errand_slots[0]),
                    level: 0,
                }
            }
            LifeCycleStage::DressingAndCommute | LifeCycleStage::WorkdayAndReturn => {
                circuit.work_slot.unwrap_or_else(|| {
                    if circuit.day_venue_slots.is_empty() {
                        home
                    } else {
                        StoreyPosition {
                            point: destination(&circuit.day_venue_slots, home.point),
                            level: 0,
                        }
                    }
                })
            }
            LifeCycleStage::EveningLeisure => {
                let in_dinner_window = minute.abs_diff(dinner_min) <= 30;
                if in_dinner_window {
                    circuit.home_kitchen
                } else if rel < 750
                    && !circuit.errand_slots.is_empty()
                    && minute < dinner_min.saturating_sub(30)
                {
                    StoreyPosition {
                        point: destination(&circuit.errand_slots, circuit.errand_slots[0]),
                        level: 0,
                    }
                } else {
                    home
                }
            }
            LifeCycleStage::BedtimeAndSleep => circuit.home_bed,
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

    /// Advance live AI desires, fixture-level circadian routines, zero-teleport `TierSim`
    /// waypoint goals, grounded toiletry/pantry/dining/entertainment/wage execution,
    /// `CharacterDrivesPacked`, `current_atomic`, `current_desire`, and 24h trajectory rings.
    pub fn step_circadian_routines(&mut self, elapsed_ticks: u64) -> usize {
        if elapsed_ticks == 0 {
            return 0;
        }
        let clock = self.world_clock();
        let minute = clock.minute_of_day;
        let hour = clock.hour();
        let now_tick = clock.total_ticks;
        let day = (now_tick / crate::economy::spoilage::TICKS_PER_DAY) as u32;
        let ticket_day = self.ticket_day();
        let is_weekend = clock.is_weekend();

        self.ai_state.affordances.expire_claims(now_tick);
        let open_venues = self.build_open_venue_availability(minute);
        let dirty_restrooms = self.dirty_restrooms();
        let utility_outages = self.active_utility_outage_districts();
        let has_clinic_any = !self.routines.venues.clinics.is_empty();
        let has_laundromat_any = !self.routines.venues.laundromats.is_empty();
        let has_clothing_shop_any = !self.routines.venues.clothing_shops.is_empty();
        let has_school_any = !self.routines.venues.schools.is_empty();
        let has_civic_any = !self.routines.venues.civic_bank_posts.is_empty()
            || !self.routines.venues.libraries.is_empty();

        let len = self.agents.kinematics().len();
        let large_crowd = self.agents.len() > 512 && elapsed_ticks > 1;
        let mut stepped = 0usize;

        for idx in 0..len {
            if (self.agents.kinematics()[idx].flags & FLAG_ALIVE) == 0 {
                continue;
            }
            let id = AgentId(idx as u32);
            if self.is_active_protagonist(id) {
                // Active protagonist is player-controlled: tick active fixture/needs cleanly
                // without overwriting player movement goals, while any former protagonist
                // (e.g. `AgentId(0)` after `set_active_protagonist`) runs full autonomous AI!
                if self.routines.agents.contains_key(&id) {
                    self.step_agent_routine_tick(id);
                    stepped += 1;
                }
                continue;
            }
            let tier = self.agents.kinematics()[idx].tier;

            if large_crowd
                && tier == 2
                && !(idx as u64 + now_tick / elapsed_ticks.max(1)).is_multiple_of(3)
            {
                let sleeping = self.routines.agents.get(&id).is_some_and(|s| s.sleeping);
                let mut n = self.agents.needs_of(id);
                n.advance_analytical(elapsed_ticks, sleeping);
                self.agents.set_needs(id, n);
                let mut d = self.agents.drives_of(id);
                d.advance_analytical(elapsed_ticks, sleeping);
                self.agents.set_drives(id, d);
                stepped += 1;
                continue;
            }

            let Some(chain_meta) = self.routines.agents.get(&id).and_then(|s| {
                let c = s.chain.as_ref()?;
                Some((
                    c.stage_for_minute(minute, is_weekend),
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
                    self.step_agent_routine_tick(id);
                    stepped += 1;
                }
                continue;
            };

            let (stage, shift, wake_min, lunch_min, variant, vmode, tmedia, leisure, has_wp) =
                chain_meta;
            let (dinner_min, hh_members_len, hh_home_pt, hh_id_opt) =
                self.household_of(id)
                    .map_or((18 * 60 + 30, 1usize, None, None), |h| {
                        (
                            h.dinner_minute,
                            h.members.len(),
                            Some(h.home.point),
                            Some(h.id),
                        )
                    });
            let circuit = self.ensure_circadian_circuit(id);
            let home_pt = hh_home_pt.unwrap_or(circuit.home_slots[0].point);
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
            let is_working = matches!(active_atomic_kind_now, Some(AtomicKind::WorkShift));
            let is_socializing = matches!(
                active_atomic_kind_now,
                Some(AtomicKind::LeisureActivity(
                    LeisureActivity::Partying
                        | LeisureActivity::Karaoke
                        | LeisureActivity::Restaurants
                        | LeisureActivity::Sports
                ))
            );
            let mut drives = self.agents.drives_of(id);
            let prev_bladder = drives.bladder;
            if elapsed_ticks > 1 {
                drives.advance_analytical(elapsed_ticks, was_sleeping);
            } else {
                drives.tick_drives(
                    now_tick,
                    was_sleeping,
                    is_working,
                    is_socializing,
                    cur_indoors,
                );
            }
            // During BedtimeAndSleep while settling indoors before getting into bed, apply
            // realistic nocturnal circadian ~0.45x bladder fill so overnight bathroom transitions
            // never spike toward 100.
            if !was_sleeping
                && stage == LifeCycleStage::BedtimeAndSleep
                && cur_indoors
                && !is_working
                && drives.bladder > prev_bladder
            {
                let delta = drives.bladder.saturating_sub(prev_bladder);
                let nocturnal_delta = if delta == 1 {
                    u8::from((now_tick / 5) % 9 < 4)
                } else {
                    ((u16::from(delta) * 45) / 100) as u8
                };
                drives.bladder = prev_bladder.saturating_add(nocturnal_delta).min(100);
            }
            drives.set_flag(
                CharacterDrivesPacked::DRIVE_FLAG_RESTROOM_URGENT,
                drives.bladder_urgent(),
            );
            drives.set_flag(
                CharacterDrivesPacked::DRIVE_FLAG_WORK_SHIFT_ACTIVE,
                is_working,
            );
            drives.set_flag(
                CharacterDrivesPacked::DRIVE_FLAG_SOCIALIZING,
                is_socializing,
            );

            self.put_away_purchase(id, cur_pos);

            // 3. Evaluate live UtilityScorer::select_goal_with_profile + DesiringMachine from
            //    real needs, conditions, apparel wear, demographics, wallet & unmet-need duties!
            let econ_sid = self.economy_agent_id(id);
            let wallet_cents = self.agent_wallet_cents(econ_sid);
            let needs = self.agents.needs_of(id);
            let conds = self.agents.conditions_of(id);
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

            let pantry_units = self.economy.spoilage.site_food_units(home_pt);
            let pantry_low = pantry_units < (hh_members_len as u32).saturating_mul(4).max(4);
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
            let mut target_pos = Self::circadian_target_for_minute(
                &circuit, stage, minute, now_tick, wake_min, dinner_min,
            );
            let mut venue_override: Option<Point> = None;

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

            // Distance-aware bladder preemption: `threshold = (82 - est_walk_ticks/5).clamp(48, 72)`
            // searching ALL nearby indoor restrooms (home + workplace + shop + diner + civic + public).
            let committed_rr =
                self.routines
                    .agents
                    .get(&id)
                    .and_then(|s| s.committed_restroom)
                    .filter(|rr| {
                        !is_venue_blocked(rr.point) && !active_blocked_venues.iter().any(|&bp| {
                            (*rr != circuit.home_toilet
                                && bp
                                    .x
                                    .abs_diff(rr.point.x)
                                    .saturating_add(bp.y.abs_diff(rr.point.y))
                                    <= 20)
                                || (rr.level == 0
                                    && matches!(self.worldgen(), WorldSource::Region(r)
                                    if r.features().non_grid_towns
                                        && r.non_grid_building_at_door_or_interior(bp)
                                            .map(|b| b.id)
                                            .is_some_and(|bid| {
                                                r.non_grid_building_at_door_or_interior(rr.point)
                                                    .is_some_and(|rb| rb.id == bid)
                                            })))
                        })
                    });
            let best_rr_preview = committed_rr.unwrap_or_else(|| {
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
                if drives.bladder < 40 || returning_for_food {
                    circuit.home_toilet
                } else {
                    self.find_best_nearby_restroom(id, cur_pos, &circuit, None)
                }
            });
            let distance = cur_pos
                .point
                .x
                .abs_diff(best_rr_preview.point.x)
                .saturating_add(cur_pos.point.y.abs_diff(best_rr_preview.point.y));
            // Allow for street detours, stairs and a drink which could
            // otherwise trigger an emergency on the way back.
            let approach = distance
                .saturating_add(distance / 2)
                .saturating_add(u32::from(cur_pos.level.abs_diff(best_rr_preview.level)) * 15);
            let drinking = needs.thirst >= 52 && !was_sleeping && approach >= 60;
            let bladder_urgent_threshold = 82u32
                .saturating_sub(approach / 5)
                .saturating_sub(u32::from(drinking) * 18)
                .clamp(40, 72) as u8;
            let in_medical_care = active_atomic_kind_now == Some(AtomicKind::TreatInjury)
                || active_atomic_code_now == atomic_code::SEEK_MEDICAL;
            // A meal arrives at settlement. Escalating hunger while the
            // kitchen is preparing it must not cancel and restart the order.
            let receiving_meal = matches!(
                active_atomic_kind_now,
                Some(
                    AtomicKind::EatMeal
                        | AtomicKind::LunchBreak
                        | AtomicKind::LeisureActivity(LeisureActivity::Restaurants)
                )
            ) || (prev_goal == AiGoal::ShopGroceries
                && active_atomic_kind_now
                    == Some(AtomicKind::LeisureActivity(LeisureActivity::Shopping)));
            let preempt_for_hunger = needs.hunger >= 80
                && !matches!(
                    active_atomic_kind_now,
                    Some(AtomicKind::UseToilet | AtomicKind::EatMeal | AtomicKind::DrinkWater)
                )
                && (active_atomic_kind_now != Some(AtomicKind::Sleep)
                    || needs.fatigue < 92
                    || needs.hunger >= 88);
            let preempt_for_thirst = needs.thirst >= 80
                && !matches!(
                    active_atomic_kind_now,
                    Some(AtomicKind::UseToilet | AtomicKind::EatMeal | AtomicKind::DrinkWater)
                )
                && (active_atomic_kind_now != Some(AtomicKind::Sleep)
                    || needs.fatigue < 92
                    || needs.thirst >= 88);
            let preempt_for_hygiene = needs.hygiene <= 22
                && !in_medical_care
                && !matches!(
                    active_atomic_kind_now,
                    Some(
                        AtomicKind::UseToilet
                            | AtomicKind::TakeShower
                            | AtomicKind::BrushTeeth
                            | AtomicKind::EatMeal
                            | AtomicKind::DrinkWater
                    )
                )
                && (active_atomic_kind_now != Some(AtomicKind::Sleep)
                    || needs.fatigue < 90
                    || needs.hygiene <= 14);
            // Dry off before leaving shelter again. A simultaneous cold,
            // wet exposure otherwise repeatedly interrupts the very trip
            // which would remove the cause. Serious illness still wins.
            let dry_first = conds.has(ConditionFlags::COLD)
                && conds.has(ConditionFlags::WET)
                && needs.health > 55
                && !in_medical_care;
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
                    )
                );
            let mut preempted_this_tick = false;
            if drives.bladder >= bladder_urgent_threshold && !in_exhaustion_rest {
                if let Some(st) = self.routines.agents.get_mut(&id) {
                    st.active_procedure = None;
                }
                if active_atomic_kind_now != Some(AtomicKind::UseToilet) {
                    preempted_this_tick = self.abort_agent_atomic(id, false);
                }
            } else if !receiving_meal
                && (preempt_for_hunger
                    || preempt_for_thirst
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
            let resting_at_home_overnight =
                stage == LifeCycleStage::BedtimeAndSleep && self.resident_at_home(id, cur_pos);
            // Once a service is chosen, stepping closer must not cancel it
            // just because the remaining journey is shorter. Leave room
            // for acute competing needs. Also use an available fitting
            // before leaving the building on a new errand.
            let finish_trip = committed_rr.is_some()
                && drives.bladder >= 40
                && needs.thirst < 88
                && needs.hunger < 88;
            let before_departure = !was_sleeping
                && cur_indoors
                && active_atomic_kind_now.is_none()
                && drives.bladder >= 40
                && (self.resident_in_reach(id, cur_pos, best_rr_preview)
                    || (drives.bladder >= 48
                        && approach <= 12
                        && cur_pos.level == best_rr_preview.level
                        && best_rr_preview == circuit.home_toilet
                        && self.resident_at_home(id, cur_pos)));
            let urgent_bladder_now =
                drives.bladder >= bladder_urgent_threshold || finish_trip || before_departure;
            let urgent_hygiene_now =
                needs.hygiene <= 24 && (needs.fatigue < 90 || needs.hygiene <= 14);
            let at_home = needs.hunger >= 50 && self.resident_at_home(id, cur_pos);
            let walk_to_meal =
                circuit
                    .home_approach
                    .return_ticks(cur_pos, circuit.home_kitchen, at_home);
            let hunger_active_now = if resting_at_home_overnight || needs.fatigue >= 80 {
                needs.hunger >= 82 || (prev_goal == AiGoal::EatMeal && needs.hunger > 30)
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
                needs.thirst >= 82 || (prev_goal == AiGoal::DrinkWater && needs.thirst > 25)
            } else {
                needs.thirst >= 76
                    || (needs.thirst >= 62 && active_atomic_kind_now.is_none())
                    || (prev_goal == AiGoal::DrinkWater && needs.thirst > 25)
            };
            let has_bag_food = self
                .agents
                .bag_of(id)
                .iter()
                .any(|s| s.item.is_food() && s.quantity > 0);
            let has_home_or_bag_food = pantry_units > 0 || has_bag_food;
            // Once en route, keep the table until the kitchen closes or a
            // higher priority need intervenes. A routine break can wait.
            let dinner_in_progress = prev_goal == AiGoal::DineOut
                && self.routines.journeys.contains_key(&id)
                && prev_venue_target.is_some_and(|site| {
                    !is_venue_blocked(site)
                        && self.can_dine_after_walk(site, cur_pos, minute, econ_sid)
                });
            let mut is_urgent_goal = true;

            if urgent_bladder_now {
                active_goal = AiGoal::UseRestroom;
                desire_tag = DesireTag::Restroom;
                let chosen = best_rr_preview;
                if let Some(st) = self.routines.agents.get_mut(&id) {
                    st.committed_restroom = Some(chosen);
                }
                target_pos = chosen;
                venue_override = Some(if chosen == circuit.home_toilet {
                    home_pt
                } else {
                    self.restroom_address(chosen)
                });
            } else if pending_wash {
                let d_home_v = cur_pos
                    .point
                    .x
                    .abs_diff(circuit.home_vanity.point.x)
                    .saturating_add(cur_pos.point.y.abs_diff(circuit.home_vanity.point.y));
                target_pos = if d_home_v <= 2 {
                    circuit.home_vanity
                } else {
                    cur_pos
                };
                active_goal = AiGoal::WashUp;
                desire_tag = DesireTag::Wash;
            } else if urgent_hygiene_now {
                active_goal = AiGoal::WashUp;
                desire_tag = DesireTag::Wash;
                if d_home_now <= 40 {
                    target_pos = circuit.home_shower;
                    venue_override = Some(home_pt);
                } else {
                    let rr = self.find_best_nearby_restroom(id, cur_pos, &circuit, None);
                    target_pos = rr;
                    venue_override = Some(if rr == circuit.home_toilet {
                        home_pt
                    } else {
                        rr.point
                    });
                }
            } else if carrying_home && needs.hunger < 84 && needs.thirst < 84 && !wants_sleep_now {
                // Carrying a purchase commits the return journey. Leaving
                // the scored goal in place could buy again, or charge for
                // clinic treatment at the kitchen when the shopper arrived.
                active_goal = AiGoal::ReturnHome;
                target_pos = circuit.home_kitchen;
                venue_override = Some(home_pt);
                desire_tag = DesireTag::Commute;
            } else if hunger_active_now {
                // Survival food priority strictly above sleep/errands/laundry/stress so nobody
                // starves overnight over 72h! Keep all venue targets bounded within local town!
                let ignore_blocked = needs.hunger >= 82;
                let near_diner =
                    self.find_open_diner_near(cur_pos, minute, econ_sid)
                        .filter(|&d| {
                            (ignore_blocked || !is_venue_blocked(d))
                                && d.x
                                    .abs_diff(cur_pos.point.x)
                                    .saturating_add(d.y.abs_diff(cur_pos.point.y))
                                    <= 200
                                && d.x
                                    .abs_diff(home_pt.x)
                                    .saturating_add(d.y.abs_diff(home_pt.y))
                                    <= 260
                        });
                let nearer_diner = near_diner
                    .filter(|&d| approach::HomeApproach::service_ticks(cur_pos, d) < walk_to_meal);
                if has_bag_food && walk_to_meal > 48 && cur_indoors {
                    active_goal = AiGoal::EatMeal;
                    desire_tag = DesireTag::Eat;
                    target_pos = cur_pos;
                    venue_override = Some(cur_pos.point);
                } else if !has_bag_food
                    && walk_to_meal > 64
                    && let Some(diner) = nearer_diner
                {
                    active_goal = AiGoal::DineOut;
                    desire_tag = DesireTag::DineOut;
                    target_pos = StoreyPosition {
                        point: diner,
                        level: 0,
                    };
                    venue_override = Some(diner);
                } else if has_home_or_bag_food {
                    active_goal = AiGoal::EatMeal;
                    desire_tag = DesireTag::Eat;
                    target_pos = circuit.home_kitchen;
                    venue_override = Some(home_pt);
                } else if let Some(diner) = near_diner {
                    active_goal = AiGoal::DineOut;
                    desire_tag = DesireTag::DineOut;
                    target_pos = StoreyPosition {
                        point: diner,
                        level: 0,
                    };
                    venue_override = Some(diner);
                } else if let Some((shop, _)) =
                    self.find_stocked_grocery_near(cur_pos.point, minute, &SHOP_GROCERY_ITEMS)
                    && (ignore_blocked || !is_venue_blocked(shop))
                    && shop
                        .x
                        .abs_diff(cur_pos.point.x)
                        .saturating_add(shop.y.abs_diff(cur_pos.point.y))
                        <= GROCERY_WALK_RANGE
                    && shop
                        .x
                        .abs_diff(home_pt.x)
                        .saturating_add(shop.y.abs_diff(home_pt.y))
                        <= 280
                {
                    active_goal = AiGoal::ShopGroceries;
                    desire_tag = DesireTag::ShopFood;
                    target_pos = StoreyPosition {
                        point: shop,
                        level: 0,
                    };
                    venue_override = Some(shop);
                } else {
                    active_goal = AiGoal::EatMeal;
                    desire_tag = DesireTag::Eat;
                    target_pos = circuit.home_kitchen;
                    venue_override = Some(home_pt);
                }
            } else if thirst_active_now {
                active_goal = AiGoal::DrinkWater;
                desire_tag = DesireTag::Drink;
                if cur_indoors && self.agent_water_available(id) {
                    if resting_at_home_overnight || d_home_now > 24 {
                        target_pos = cur_pos;
                        venue_override = Some(if d_home_now <= 24 {
                            home_pt
                        } else {
                            cur_pos.point
                        });
                    } else {
                        target_pos = circuit.home_vanity;
                        venue_override = Some(home_pt);
                    }
                } else {
                    let near_diner =
                        self.find_open_diner_near(cur_pos, minute, econ_sid)
                            .filter(|&d| {
                                !is_venue_blocked(d)
                                    && d.x
                                        .abs_diff(cur_pos.point.x)
                                        .saturating_add(d.y.abs_diff(cur_pos.point.y))
                                        <= 80
                            });
                    if let Some(diner) = near_diner
                        && d_home_now > 32
                    {
                        venue_override = Some(diner);
                        target_pos = StoreyPosition {
                            point: diner,
                            level: 0,
                        };
                    } else if d_home_now > 32 {
                        let rr = self.find_best_nearby_restroom(id, cur_pos, &circuit, None);
                        target_pos = rr;
                        venue_override = Some(if rr == circuit.home_toilet {
                            home_pt
                        } else {
                            rr.point
                        });
                    } else {
                        target_pos = circuit.home_vanity;
                        venue_override = Some(home_pt);
                    }
                }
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
            } else if (drives.bladder >= 54 && !wants_sleep_now)
                || (drives.bladder >= 40 && committed_rr.is_some())
            {
                active_goal = AiGoal::UseRestroom;
                desire_tag = DesireTag::Restroom;
                let chosen = best_rr_preview;
                if let Some(st) = self.routines.agents.get_mut(&id) {
                    st.committed_restroom = Some(chosen);
                }
                target_pos = chosen;
                venue_override = Some(if chosen == circuit.home_toilet {
                    home_pt
                } else {
                    self.restroom_address(chosen)
                });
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
            } else if (needs.hygiene < 45
                || scored.goal == AiGoal::WashUp
                || (prev_goal == AiGoal::WashUp && needs.hygiene < 72))
                && active_atomic_kind_now.is_none()
            {
                active_goal = AiGoal::WashUp;
                desire_tag = DesireTag::Wash;
                if d_home_now <= 48 {
                    target_pos = circuit.home_shower;
                    venue_override = Some(home_pt);
                } else {
                    let rr = self.find_best_nearby_restroom(id, cur_pos, &circuit, None);
                    target_pos = rr;
                    venue_override = Some(if rr == circuit.home_toilet {
                        home_pt
                    } else {
                        rr.point
                    });
                }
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
                } else if (scored.goal == AiGoal::DoLaundry || apparel.needs_laundry())
                    && laundry_cooldown_ok
                    && active_atomic_kind_now.is_none()
                    && !matches!(stage, LifeCycleStage::WorkdayAndReturn)
                {
                    active_goal = AiGoal::DoLaundry;
                    desire_tag = DesireTag::DoLaundry;
                    if let Some(lm) = circuit.laundromat_slot
                        && !is_venue_blocked(lm)
                        && self.building_has_power(lm)
                        && self.building_has_water(lm)
                        && !self.register_closed(lm)
                        && self
                            .resolve_payer_account(
                                econ_sid,
                                player_parity::default_fixture_cost_cents(
                                    PlayerFixtureActionKind::LaundryWash,
                                    Some(FacilityRole::Laundromat),
                                ),
                            )
                            .is_some()
                        && lm
                            .x
                            .abs_diff(home_pt.x)
                            .saturating_add(lm.y.abs_diff(home_pt.y))
                            <= 80
                    {
                        target_pos = StoreyPosition {
                            point: lm,
                            level: 0,
                        };
                        venue_override = Some(lm);
                    } else {
                        target_pos = circuit.home_vanity;
                        venue_override = Some(home_pt);
                    }
                } else if (scored.goal == AiGoal::BuyApparel || apparel.needs_replacement())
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
                    && let Some((shop, _)) = self.find_stocked_grocery_near(
                        cur_pos.point,
                        minute,
                        if bath_low && !pantry_low {
                            &SHOP_TOILETRY_ITEMS
                        } else {
                            &SHOP_GROCERY_ITEMS
                        },
                    )
                    && !is_venue_blocked(shop)
                {
                    let d_shop = shop
                        .x
                        .abs_diff(cur_pos.point.x)
                        .saturating_add(shop.y.abs_diff(cur_pos.point.y));
                    if d_shop <= 220 {
                        active_goal = if bath_low && !pantry_low {
                            AiGoal::ShopToiletries
                        } else {
                            AiGoal::ShopGroceries
                        };
                        desire_tag = active_goal.to_desire_tag();
                        target_pos = StoreyPosition {
                            point: shop,
                            level: 0,
                        };
                        venue_override = Some(shop);
                    }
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
                    // Adult role-specific physical labor shift dispatch (strictly local <= 220m
                    // from home so cross-town LaborMarket transfers NEVER trigger multi-km marches!).
                    let local_member_wp = member_wp.filter(|&w| {
                        w.x.abs_diff(home_pt.x)
                            .saturating_add(w.y.abs_diff(home_pt.y))
                            <= 220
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
                    let near_diner =
                        self.find_open_diner_near(cur_pos, minute, econ_sid)
                            .filter(|&d| {
                                !is_venue_blocked(d)
                                    && d.x
                                        .abs_diff(cur_pos.point.x)
                                        .saturating_add(d.y.abs_diff(cur_pos.point.y))
                                        <= 140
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
                        | AiGoal::DoLaundry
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
            {
                active_goal = prev_goal;
                desire_tag = active_goal.to_desire_tag();
                target_pos = journey.destination;
                venue_override = prev_venue_target;
            } else if let Some(site) = venue_override
                && site != home_pt
                && target_pos.level == 0
                && target_pos.point == site
                && let Some(at) = self.venue_stop(id, site, active_goal)
            {
                target_pos = at;
            }

            // Idle time belongs at a personal place. Clear shared kitchens
            // and bathrooms as soon as the task finishes, including when
            // another member is still completing the same scheduled stage.
            if active_goal == AiGoal::Idle
                && stage == LifeCycleStage::EveningLeisure
                && (shift.bedtime_minute() + 1440 - minute) % 1440 <= 45
            {
                // Wind down at this person's own sleeping place, avoiding
                // a detour to the shared kitchen before bedtime.
                target_pos = circuit.home_bed;
            } else if active_goal == AiGoal::Idle && self.resident_at_home(id, target_pos) {
                target_pos = circuit.home_slots[0];
            }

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

            // Accept the same working side here and at action start. An adjacent
            // landing can be outside the lease even when both cells are indoors.
            let domestic = active_goal == AiGoal::EatMeal && !has_bag_food
                || venue_override == Some(home_pt)
                    && matches!(active_goal, AiGoal::DoLaundry | AiGoal::SeekMedical);
            let in_reach = |world: &Sandbox, here| match active_goal {
                AiGoal::Sleep => here == target_pos,
                AiGoal::DineOut
                | AiGoal::ShopGroceries
                | AiGoal::ShopToiletries
                | AiGoal::BuyApparel
                    if venue_override.is_some_and(|site| world.has_checkout(site)) =>
                {
                    here == target_pos
                }
                AiGoal::Idle
                    if target_pos.level == 0
                        && Some(target_pos) != circuit.work_slot
                        && (circuit.errand_slots.contains(&target_pos.point)
                            || circuit.day_venue_slots.contains(&target_pos.point)) =>
                {
                    world.near_idle_stop(id, here, target_pos)
                }
                AiGoal::ReturnHome => world.resident_at_home(id, here),
                _ => {
                    (!domestic || world.resident_at_home(id, here))
                        && world.resident_in_reach(id, here, target_pos)
                }
            };
            let at_fixture_reach = in_reach(self, cur_pos);
            let home_bathroom_occupied_by_other = active_goal == AiGoal::UseRestroom
                && target_pos == circuit.home_toilet
                && drives.bladder < 88
                && self
                    .households
                    .agent_to_household
                    .get(&id)
                    .and_then(|&hi| self.households.households.get(hi))
                    .is_some_and(|hh| {
                        hh.members.iter().any(|m| {
                            m.agent != id
                                && self.agents.is_alive(m.agent)
                                && self
                                    .routines
                                    .agents
                                    .get(&m.agent)
                                    .and_then(|s| s.active_atomic.as_ref().map(|a| a.kind))
                                    == Some(AtomicKind::UseToilet)
                        })
                    });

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
                        home: StoreyPosition {
                            point: home_pt,
                            level: circuit.home_bed.level,
                        },
                        venue: venue_override,
                        household: hh_id_opt,
                        vehicle: vmode,
                        ticks: if large_crowd && tier == 2 {
                            elapsed_ticks.saturating_mul(3)
                        } else {
                            elapsed_ticks
                        },
                        now: now_tick,
                    },
                );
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

            let at_home_for_sleep = agent_indoors && at_pos == circuit.home_bed;
            let should_sleep = active_goal == AiGoal::Sleep && at_home_for_sleep;
            if let Some(st) = self.routines.agents.get_mut(&id)
                && !should_sleep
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

            if idle_now {
                if pending_wash && arrived_at_target && agent_indoors {
                    let site = self.restroom_site_for_agent(id);
                    let _ = self.consume_toiletry_supply(site, false);
                    drives.apply_wash_hands();
                    let mut n = self.agents.needs_of(id);
                    n.hygiene = n.hygiene.saturating_add(8).min(100);
                    self.agents.set_needs(id, n);
                    if let Some(st) = self.routines.agents.get_mut(&id) {
                        st.pending_wash_hands = false;
                    }
                    self.agents.set_current_atomic(id, atomic_code::WASH_HANDS);
                } else if active_goal == AiGoal::UseRestroom
                    && agent_indoors
                    && arrived_at_target
                    && !home_bathroom_occupied_by_other
                {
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
                    let started = self.agent_water_available(id)
                        && (self.start_agent_atomic(id, AtomicKind::TakeShower).is_ok()
                            || self.start_agent_atomic(id, AtomicKind::BrushTeeth).is_ok());
                    if !started {
                        // Grounded basin wash fallback if bag lacks Soap/Toothbrush or water is out
                        // so hygiene never stalls into neglect.
                        let site = self.restroom_site_for_agent(id);
                        let _ = self.consume_toiletry_supply(site, false);
                        drives.apply_wash_hands();
                        let mut n = self.agents.needs_of(id);
                        n.hygiene = n.hygiene.saturating_add(32).min(100);
                        self.agents.set_needs(id, n);
                        self.agents.set_current_atomic(id, atomic_code::WASH_HANDS);
                    }
                } else if active_goal == AiGoal::RelieveStress && arrived_at_target {
                    let _ = self.start_agent_atomic_with_code(
                        id,
                        AtomicKind::RecreationBreak,
                        Some(atomic_code::RELIEVE_STRESS),
                    );
                } else if active_goal == AiGoal::DoLaundry && arrived_at_target {
                    // Use RecreationBreak carrier (not indoor-only ChangeClothes) so laundromat
                    // threshold arrivals complete cleanly without spurious indoor-abort loops!
                    let _ = self.start_agent_atomic_with_code(
                        id,
                        AtomicKind::RecreationBreak,
                        Some(atomic_code::DO_LAUNDRY),
                    );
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
                    let _ = self.start_agent_atomic(id, AtomicKind::EatMeal);
                } else if active_goal == AiGoal::DrinkWater && arrived_at_target {
                    if self.start_agent_atomic(id, AtomicKind::DrinkWater).is_err()
                        && self.start_agent_atomic(id, AtomicKind::DrinkTea).is_err()
                    {
                        // Outage beverage fallback: consume Milk/OrangeJuice/Apple from bag/pantry
                        // or stored indoor carafe so no resident dehydrates during a water outage.
                        let mut drank_item = false;
                        for bev in [ItemKind::OrangeJuice, ItemKind::Milk, ItemKind::Apple] {
                            if self.agents.remove_bag_item(id, bev, 1) > 0
                                || (self.resident_at_home(id, at_pos)
                                    && self.economy.spoilage.consume_from_site(home_pt, bev, 1) > 0)
                            {
                                drank_item = true;
                                break;
                            }
                        }
                        if drank_item || agent_indoors {
                            drives.record_drink_intake(18);
                            let mut n = self.agents.needs_of(id);
                            n.thirst = n.thirst.saturating_sub(36);
                            self.agents.set_needs(id, n);
                            self.agents.set_current_atomic(id, atomic_code::DRINK_WATER);
                        }
                    }
                } else if needs.hygiene <= 24 && agent_indoors {
                    let started = self.agent_water_available(id)
                        && (self.start_agent_atomic(id, AtomicKind::TakeShower).is_ok()
                            || self.start_agent_atomic(id, AtomicKind::BrushTeeth).is_ok());
                    if !started {
                        let site = self.restroom_site_for_agent(id);
                        let _ = self.consume_toiletry_supply(site, false);
                        drives.apply_wash_hands();
                        let mut n = self.agents.needs_of(id);
                        n.hygiene = n.hygiene.saturating_add(32).min(100);
                        self.agents.set_needs(id, n);
                        self.agents.set_current_atomic(id, atomic_code::WASH_HANDS);
                    }
                } else if needs.thirst >= 52 && agent_indoors && self.agent_water_available(id) {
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
                                        if let Some(s) = self.routines.agents.get_mut(&id) {
                                            s.last_shower_day = Some(day);
                                        }
                                        let started = self.agent_water_available(id)
                                            && (self
                                                .start_agent_atomic(id, AtomicKind::TakeShower)
                                                .is_ok()
                                                || self
                                                    .start_agent_atomic(id, AtomicKind::BrushTeeth)
                                                    .is_ok());
                                        if !started {
                                            let site = self.restroom_site_for_agent(id);
                                            let _ = self.consume_toiletry_supply(site, false);
                                            drives.apply_wash_hands();
                                            let mut n = self.agents.needs_of(id);
                                            n.hygiene = n.hygiene.saturating_add(28).min(100);
                                            self.agents.set_needs(id, n);
                                            self.agents
                                                .set_current_atomic(id, atomic_code::WASH_HANDS);
                                        }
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
                                        if (pantry_units > 0
                                            || self
                                                .agents
                                                .bag_of(id)
                                                .iter()
                                                .any(|s| s.item.is_food() && s.quantity > 0))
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
                                .any(|s| s.item.is_food() && s.quantity > 0)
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
                            if let Some(s) = self.routines.agents.get_mut(&id) {
                                s.last_shower_day = Some(day);
                            }
                            let started = self.agent_water_available(id)
                                && (self.start_agent_atomic(id, AtomicKind::TakeShower).is_ok()
                                    || self.start_agent_atomic(id, AtomicKind::BrushTeeth).is_ok());
                            if !started {
                                let site = self.restroom_site_for_agent(id);
                                let _ = self.consume_toiletry_supply(site, false);
                                drives.apply_wash_hands();
                                let mut n = self.agents.needs_of(id);
                                n.hygiene = n.hygiene.saturating_add(28).min(100);
                                self.agents.set_needs(id, n);
                                self.agents.set_current_atomic(id, atomic_code::WASH_HANDS);
                            }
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

            // Scale active atomic progress cleanly on multi-tick macro slices (`elapsed_ticks > 1`)
            // so 5,000+ agent long-horizon soaks complete actions at exact simulated clock durations.
            if elapsed_ticks > 1 {
                let eff_ticks = if large_crowd && tier == 2 {
                    elapsed_ticks.saturating_mul(3)
                } else {
                    elapsed_ticks
                };
                let pre_step = eff_ticks.saturating_sub(1).min(u64::from(u16::MAX)) as u16;
                if pre_step > 0
                    && let Some(st) = self.routines.agents.get_mut(&id)
                    && let Some(active) = &mut st.active_atomic
                    && active.remaining_ticks > 1
                {
                    let burn = pre_step.min(active.remaining_ticks.saturating_sub(1));
                    let spec = atomic_spec(active.kind);
                    let mut n = self.agents.needs_of(id);
                    for _ in 0..burn.min(12) {
                        n.apply(spec.need_deltas_per_tick);
                    }
                    self.agents.set_needs(id, n);
                    active.remaining_ticks = active.remaining_ticks.saturating_sub(burn);
                }
            }

            self.step_agent_routine_tick(id);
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

            if elapsed_ticks > 1 {
                let extra = elapsed_ticks - 1;
                let sleeping = self.routines.agents.get(&id).is_some_and(|s| s.sleeping);
                let mut n = self.agents.needs_of(id);
                n.advance_analytical(extra, sleeping);
                self.agents.set_needs(id, n);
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
        for _ in 0..20 {
            world.step_agent_routine_tick(worker);
        }
        let work_fx: Vec<_> = world.drain_interaction_fx().collect();
        assert!(
            work_fx
                .iter()
                .any(|e| e.verb == InteractionVerb::Cook && e.item == Some(ItemKind::CastIronPan)),
            "Bakery WorkShift must emit Cook/CastIronPan FX"
        );

        // 2. WarmUp emits ConsumeDrink / BrewedCoffee warm steam FX.
        world
            .start_agent_atomic(worker, AtomicKind::WarmUp)
            .expect("start warm up");
        for _ in 0..10 {
            world.step_agent_routine_tick(worker);
        }
        let warm_fx: Vec<_> = world.drain_interaction_fx().collect();
        assert!(
            warm_fx
                .iter()
                .any(|e| e.item == Some(ItemKind::BrewedCoffee)),
            "WarmUp must emit warm drink steam FX"
        );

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
