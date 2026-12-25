//! R2/Wave-5 Full Life-Cycle Daily Routines (`atomic`, `procedures`, `chains`, `player_parity`)
//! integrated with `AgentStore`, `CharacterDrivesPacked`, `WorldClock`, `NeedsPacked`,
//! live `UtilityScorer` + `HtnPlanner` + `DesiringMachine` + `AffordanceRegistry`,
//! closed-loop economy/toiletry/dining/entertainment ledgers, `WorkBuffer` conservation,
//! zero-teleport `TierSim` trajectories, and Tier 0 <-> 1 <-> 2 transitions.

#![warn(clippy::unwrap_used)]

pub mod atomic;
pub mod chains;
pub mod player_parity;
pub mod procedures;

pub use player_parity::{
    InspectedAgentLiveSnapshot, PlayerFixtureActionKind, PlayerFixtureActionOutcome,
    PlayerUsableFixture, work_role_code,
};

use crate::actions::ActionRejectReason;
use crate::agents::{
    AgentId, FLAG_ALIVE, FLAG_IN_TRANSIT, FLAG_SEATED, FLAG_SLEEPING, TrajectorySample,
    WARM_FLAG_VEHICLE_BICYCLE, WARM_FLAG_VEHICLE_CAR, WorkOrder, atomic_code, venue_tag,
};
use crate::ai::affordances::AffordanceKind;
use crate::ai::traits::Traits;
use crate::ai::utility::{
    AiGoal, EntertainmentVenue, LeisureActivity, UtilityContext, UtilityProfileExt, UtilityScorer,
};
use crate::ai::{OpenVenueAvailability, evaluate_agent_desire};
use crate::economy::FacilityRole;
use crate::economy::accounts::AccountId;
use crate::households::AgeBracket;
use crate::interaction_fx::{InteractionVerb, SkuInteractionEvent};
use crate::nav::local_astar_toward_weighted;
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

/// Cached validated walkable daily circuit for an inhabited citizen:
/// distinct indoor home fixture slots + stair portal + sidewalk commute waypoints +
/// real indoor work/shop/diner/entertainment/restroom/school/clinic/library/civic anchors.
#[derive(Clone, Debug)]
pub struct AgentCircadianCircuit {
    pub home_slots: SmallVec<[StoreyPosition; 4]>,
    pub outbound_walk: SmallVec<[Point; 24]>,
    pub day_venue_slots: SmallVec<[Point; 5]>,
    pub errand_walk: SmallVec<[Point; 16]>,
    pub errand_slots: SmallVec<[Point; 5]>,
    pub home_building: Point,
    pub home_bed: StoreyPosition,
    pub home_toilet: StoreyPosition,
    pub home_shower: StoreyPosition,
    pub home_vanity: StoreyPosition,
    pub home_kitchen: StoreyPosition,
    pub stair_tile: Point,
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
            outbound_walk: SmallVec::new(),
            day_venue_slots: SmallVec::new(),
            errand_walk: SmallVec::new(),
            errand_slots: SmallVec::new(),
            home_building: Point::new(0, 0),
            home_bed: zero,
            home_toilet: zero,
            home_shower: zero,
            home_vanity: zero,
            home_kitchen: zero,
            stair_tile: Point::new(0, 0),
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
    pub diners: Vec<Point>,
    pub entertainment_venues: Vec<Point>,
    pub public_restrooms: Vec<Point>,
    pub clinics: Vec<Point>,
    pub clothing_shops: Vec<Point>,
    pub laundromats: Vec<Point>,
    pub schools: Vec<Point>,
    pub libraries: Vec<Point>,
    pub civic_bank_posts: Vec<Point>,
    pub utility_plants: Vec<Point>,
    pub sanitation_depots: Vec<Point>,
    pub available_dwellings: Vec<crate::urban_demographics::DwellingOffer>,
    pub facility_roles: FxHashMap<Point, FacilityRole>,
    pub non_grid_building_ids: FxHashMap<Point, u64>,
    pub stair_portals: FxHashMap<Point, Point>,
    pub opened_interior_floors: FxHashSet<(Point, i8)>,
    pub opened_home_floors: FxHashSet<(Point, i8)>,
    pub detour_paths: FxHashMap<AgentId, (Point, std::collections::VecDeque<Point>)>,
    pub detour_cooldowns: FxHashMap<AgentId, u64>,
    pub recently_exited_doors: FxHashMap<AgentId, (Point, u64)>,
    pub last_labor_pulse_tick: u64,
    pub last_relocation_tick: u64,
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

    fn ensure_agent_can_afford(&mut self, agent: AgentId, min_cents: i64) {
        let sid = self.economy_agent_id(agent);
        if sid == 0 || min_cents <= 0 {
            return;
        }
        if self.agent_wallet_cents(sid) >= min_cents {
            return;
        }
        if let Some(hid) = self.household_of(agent).map(|h| h.id) {
            let need = min_cents.saturating_sub(self.agent_wallet_cents(sid));
            let transfer_amt = need.max(1_200);
            if self.economy.accounts.balance(AccountId::Household(hid)) >= transfer_amt {
                let _ = self.economy.accounts.transfer(
                    AccountId::Household(hid),
                    AccountId::Agent(sid),
                    transfer_amt,
                );
            }
        }
    }

    fn restroom_site_for_agent(&self, agent: AgentId) -> Point {
        let pos = self.agent_position(agent).point;
        if let Some(hh) = self.household_of(agent) {
            let d_home = pos
                .x
                .abs_diff(hh.home.point.x)
                .saturating_add(pos.y.abs_diff(hh.home.point.y));
            if d_home <= 14 {
                return hh.home.point;
            }
        }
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

        let now = self.inhabitant_tick();
        let target = spec
            .required_affordance
            .and_then(|ak| {
                self.ai_state
                    .affordances
                    .find_nearest_available(ak, self.agent_position(agent), None, now, Some(agent))
                    .map(|a| a.at)
            })
            .unwrap_or_else(default_target);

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

        let due = now.saturating_add(u64::from(spec.duration_ticks));
        if !wb.is_empty() {
            self.agents
                .set_work_order(agent, Some(wb.to_work_order(now, due)));
        }

        if let Some(ak) = spec.required_affordance
            && let Some(aff_id) = self
                .ai_state
                .affordances
                .find_nearest_available(ak, self.agent_position(agent), None, now, Some(agent))
                .filter(|a| {
                    a.at.level == self.agent_position(agent).level
                        && a.at
                            .point
                            .x
                            .abs_diff(self.agent_position(agent).point.x)
                            .saturating_add(
                                a.at.point.y.abs_diff(self.agent_position(agent).point.y),
                            )
                            <= 2
                })
                .map(|a| a.id)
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
                    AtomicKind::UseToilet | AtomicKind::EatMeal | AtomicKind::LunchBreak
                )
            {
                k.flags |= FLAG_SEATED;
            }
        }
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
                    | AtomicKind::EatMeal
                    | AtomicKind::LunchBreak
                    | AtomicKind::RecreationBreak
            )
            && let Some(k) = self.agents.get_kinematic_mut(agent)
        {
            k.flags &= !FLAG_SEATED;
        }
        if is_protag {
            state.active_player_fixture = None;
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
        if let Some((_, shop, item)) = best {
            return Some((shop, item));
        }
        // Fallback ignoring open-hour check if all shops are in off-hours but stocked.
        for &shop in &self.economy.grocery_sites {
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

    fn diner_has_serviceable_food(&self, d: Point) -> bool {
        const DINER_KITCHEN_ITEMS: [ItemKind; 8] = [
            ItemKind::PreparedBreakfast,
            ItemKind::Bread,
            ItemKind::Meat,
            ItemKind::Beans,
            ItemKind::SaladGreens,
            ItemKind::Apple,
            ItemKind::Milk,
            ItemKind::Tea,
        ];
        DINER_KITCHEN_ITEMS
            .iter()
            .any(|&it| self.economy.spoilage.site_qty(d, it) > 0)
    }

    fn find_open_diner_near(&self, from: Point, minute: u16) -> Option<Point> {
        self.routines
            .diners
            .iter()
            .copied()
            .filter(|&d| {
                self.is_venue_open_and_staffed(d, minute) && self.diner_has_serviceable_food(d)
            })
            .min_by_key(|&d| d.x.abs_diff(from.x).saturating_add(d.y.abs_diff(from.y)))
            .or_else(|| {
                self.routines
                    .diners
                    .iter()
                    .copied()
                    .filter(|&d| self.diner_has_serviceable_food(d))
                    .min_by_key(|&d| d.x.abs_diff(from.x).saturating_add(d.y.abs_diff(from.y)))
            })
    }

    fn find_open_entertainment_near(
        &self,
        from: Point,
        minute: u16,
        novelty_seed: u8,
    ) -> Option<Point> {
        let mut open: Vec<(u32, Point)> = self
            .routines
            .entertainment_venues
            .iter()
            .copied()
            .filter(|&v| self.is_venue_open_and_staffed(v, minute))
            .map(|v| (v.x.abs_diff(from.x).saturating_add(v.y.abs_diff(from.y)), v))
            .collect();
        if open.is_empty() {
            open = self
                .routines
                .entertainment_venues
                .iter()
                .copied()
                .map(|v| (v.x.abs_diff(from.x).saturating_add(v.y.abs_diff(from.y)), v))
                .collect();
        }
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
        if let Some((home, building)) = home_info {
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
            FacilityRole::Grocery | FacilityRole::ClothingShop => atomic_code::RESTOCK_SHELF,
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
        let Some(b) = region.non_grid_building_at_door_or_interior(door) else {
            return true;
        };
        let dpt = b.door_world;
        let mut visited: FxHashSet<Point> = FxHashSet::default();
        let mut queue: std::collections::VecDeque<Point> = std::collections::VecDeque::new();
        for &(ox, oy, _) in &crate::nav::grid::DIRS {
            let nb = Point::new(dpt.x + ox, dpt.y + oy);
            if nb.in_bounds()
                && !self.is_indoor_or_building_tile(nb)
                && !self.is_blocked_by_non_grid_building(nb)
                && !matches!(
                    self.base_tile(nb).terrain,
                    worldgen::Terrain::Water | worldgen::Terrain::Rock
                )
                && self.agent_ground_step_cost_for_goal(nb, dpt, dpt).is_some()
                && self.agent_ground_step_cost_for_goal(dpt, nb, dpt).is_some()
                && visited.insert(nb)
            {
                queue.push_back(nb);
            }
        }
        while let Some(cur) = queue.pop_front() {
            if visited.len() >= 24 {
                return true;
            }
            for &(ox, oy, _) in &crate::nav::grid::DIRS {
                let nxt = Point::new(cur.x + ox, cur.y + oy);
                if nxt.in_bounds()
                    && !self.is_indoor_or_building_tile(nxt)
                    && !visited.contains(&nxt)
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

    fn resolve_v400_stair_portal(
        &self,
        home_building: Point,
        home_pt: Point,
    ) -> Option<(u64, Point)> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        if !region.features().non_grid_towns {
            return None;
        }
        let b = region
            .non_grid_building_at_door_or_interior(home_pt)
            .or_else(|| region.non_grid_building_at_door_or_interior(home_building))?;
        let fx = region.non_grid_interior_fixtures(b.id);
        let raw = fx.as_ref().map_or(b.door_world, |f| f.stair_tile);
        let portal =
            if !self.is_blocked_by_non_grid_building(raw) && self.is_indoor_or_building_tile(raw) {
                raw
            } else {
                b.door_world
            };
        Some((b.id, portal))
    }

    fn find_building_entrance_for_tile(&self, target: Point) -> Option<(Point, Point)> {
        if let WorldSource::Region(region) = self.worldgen()
            && region.features().non_grid_towns
            && let Some(b) = region.non_grid_building_at_door_or_interior(target)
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

    fn is_other_household_private_home(&self, agent: AgentId, building: Point) -> bool {
        if self.routines.facility_roles.contains_key(&building) {
            return false;
        }
        self.households
            .households
            .iter()
            .any(|h| h.building == building && !h.members.iter().any(|m| m.agent == agent))
    }

    /// Search ALL nearby indoor restrooms (own home + workplace + shops + diners + civic +
    /// clinics + public restrooms + non-residential `Toilet` affordances), strongly preferring
    /// clean & stocked restrooms while strictly never trespassing into a neighbor's private home.
    fn find_best_nearby_restroom(
        &self,
        id: AgentId,
        cur_pos: StoreyPosition,
        circuit: &AgentCircadianCircuit,
        excluded: Option<StoreyPosition>,
    ) -> StoreyPosition {
        let now_tick = self.world_clock().total_ticks;
        let blocked_venues: SmallVec<[Point; 16]> = self
            .routines
            .agents
            .get(&id)
            .map(|s| s.collect_active_blocked_venues(now_tick))
            .unwrap_or_default();
        let ng_id_at = |pt: Point| -> Option<u64> {
            match self.worldgen() {
                WorldSource::Region(r) if r.features().non_grid_towns => {
                    r.non_grid_building_at_door_or_interior(pt).map(|b| b.id)
                }
                _ => None,
            }
        };
        // For non-home v400 `NonGridBuilding` restrooms, target `b.door_world` on the open
        // street side rather than a deep interior tile on the far back wall of the OBB!
        let normalize_non_home_rr = |cand: StoreyPosition| -> StoreyPosition {
            if cand.level == 0
                && cand != circuit.home_toilet
                && let WorldSource::Region(r) = self.worldgen()
                && r.features().non_grid_towns
                && let Some(b) = r.non_grid_building_at_door_or_interior(cand.point)
                && !self.is_blocked_by_non_grid_building(b.door_world)
            {
                return StoreyPosition {
                    point: b.door_world,
                    level: 0,
                };
            }
            cand
        };
        let blocked_ng_ids: SmallVec<[u64; 16]> = blocked_venues
            .iter()
            .filter_map(|&bp| ng_id_at(bp))
            .collect();
        let excluded_ng_id = excluded
            .filter(|e| e.level == 0)
            .and_then(|e| ng_id_at(e.point));
        let score_candidate = |cand: StoreyPosition, site: Point| -> u32 {
            let dist = cur_pos
                .point
                .x
                .abs_diff(cand.point.x)
                .saturating_add(cur_pos.point.y.abs_diff(cand.point.y))
                .saturating_add(if cand.level != cur_pos.level { 4 } else { 0 });
            let clean = self.restroom_cleanliness_at(site);
            let (tp, soap) = self.venue_toiletry_units(site);
            let dirty_pen = if clean < 0.45 {
                36
            } else if clean < 0.70 {
                10
            } else {
                0
            };
            let stock_pen = u32::from(tp == 0) * 16 + u32::from(soap == 0) * 8;
            let cand_ng_id = (cand.level == 0).then(|| ng_id_at(cand.point)).flatten();
            let same_as_excl = excluded == Some(cand)
                || (excluded_ng_id.is_some() && cand_ng_id == excluded_ng_id)
                || (cand != circuit.home_toilet
                    && excluded.is_some_and(|ex| {
                        ex.point
                            .x
                            .abs_diff(cand.point.x)
                            .saturating_add(ex.point.y.abs_diff(cand.point.y))
                            <= 20
                    }));
            let same_as_blk = blocked_venues.iter().any(|&bp| {
                bp == cand.point
                    || bp == site
                    || (cand != circuit.home_toilet
                        && bp
                            .x
                            .abs_diff(cand.point.x)
                            .saturating_add(bp.y.abs_diff(cand.point.y))
                            <= 20)
            }) || cand_ng_id.is_some_and(|cid| blocked_ng_ids.contains(&cid));
            // Prefer restrooms on the same side of an unbridged river so citizens never
            // stall repeatedly at a river bank when a same-bank restroom is nearby.
            let crosses_unbridged_water = dist > 4
                && (1..=6).any(|k| {
                    let px = cur_pos.point.x + ((cand.point.x - cur_pos.point.x) * k) / 7;
                    let py = cur_pos.point.y + ((cand.point.y - cur_pos.point.y) * k) / 7;
                    let pt = Point::new(px, py);
                    pt.in_bounds()
                        && self.base_tile(pt).terrain == worldgen::Terrain::Water
                        && !self.is_bridge_tile(pt)
                });
            let river_pen = if crosses_unbridged_water { 120 } else { 0 };
            let excl_pen = if same_as_excl { 240 } else { 0 };
            let blk_pen = if same_as_blk { 600 } else { 0 };
            dist.saturating_add(dirty_pen)
                .saturating_add(stock_pen)
                .saturating_add(river_pen)
                .saturating_add(excl_pen)
                .saturating_add(blk_pen)
        };

        let cur_ng_id = (cur_pos.level == 0)
            .then(|| ng_id_at(cur_pos.point))
            .flatten();
        let cand_accessible = |cand: StoreyPosition| -> bool {
            cand == circuit.home_toilet
                || cand.level != 0
                || (cur_ng_id.is_some() && ng_id_at(cand.point) == cur_ng_id)
                || self.is_non_grid_door_street_connected(cand.point)
        };

        let home_site = self
            .household_of(id)
            .map_or(circuit.home_building, |h| h.home.point);
        let mut best_pos = circuit.home_toilet;
        let mut best_score = score_candidate(circuit.home_toilet, home_site);

        // 1. Workplace restroom (Toilet affordance inside workplace or workplace indoor tile),
        //    strictly bounded within local walking distance (`<= 180m`) so nobody marches cross-county!
        if let Some(wb) = circuit.work_building
            && wb
                .x
                .abs_diff(cur_pos.point.x)
                .saturating_add(wb.y.abs_diff(cur_pos.point.y))
                <= 180
            && wb
                .x
                .abs_diff(home_site.x)
                .saturating_add(wb.y.abs_diff(home_site.y))
                <= 240
        {
            let wp_cand = self
                .ai_state
                .affordances
                .find_nearest(
                    AffordanceKind::Toilet,
                    StoreyPosition {
                        point: wb,
                        level: 0,
                    },
                    Some(wb),
                )
                .map(|a| a.at)
                .or_else(|| {
                    (self.is_indoor_or_building_tile(wb)
                        && !self.is_blocked_by_non_grid_building(wb))
                    .then_some(StoreyPosition {
                        point: wb,
                        level: 0,
                    })
                });
            if let Some(raw_cand) = wp_cand
                && (raw_cand.level != 0
                    || (self.is_indoor_or_building_tile(raw_cand.point)
                        && !self.is_blocked_by_non_grid_building(raw_cand.point)))
            {
                let cand = normalize_non_home_rr(raw_cand);
                let sc = score_candidate(cand, wb);
                if sc < best_score && cand_accessible(cand) {
                    best_score = sc;
                    best_pos = cand;
                }
            }
        }

        // 2. All registered public / commercial / civic / shop / diner / clinic restrooms.
        for &rr in &self.routines.public_restrooms {
            let d = cur_pos
                .point
                .x
                .abs_diff(rr.x)
                .saturating_add(cur_pos.point.y.abs_diff(rr.y));
            if d > 140 {
                continue;
            }
            if !self.is_indoor_or_building_tile(rr) || self.is_blocked_by_non_grid_building(rr) {
                continue;
            }
            let cand = normalize_non_home_rr(StoreyPosition {
                point: rr,
                level: 0,
            });
            let sc = score_candidate(cand, rr);
            if sc < best_score && cand_accessible(cand) {
                best_score = sc;
                best_pos = cand;
            }
        }

        // 3. Nearest non-residential indexed Toilet affordance within 96m.
        if let Some(aff) =
            self.ai_state
                .affordances
                .find_nearest(AffordanceKind::Toilet, cur_pos, None)
        {
            let d = cur_pos
                .point
                .x
                .abs_diff(aff.at.point.x)
                .saturating_add(cur_pos.point.y.abs_diff(aff.at.point.y));
            if d <= 96
                && !self.is_other_household_private_home(id, aff.building)
                && (aff.at.level != 0
                    || (self.is_indoor_or_building_tile(aff.at.point)
                        && !self.is_blocked_by_non_grid_building(aff.at.point)))
            {
                let cand = normalize_non_home_rr(aff.at);
                let sc = score_candidate(cand, aff.building);
                if sc < best_score && cand_accessible(cand) {
                    best_score = sc;
                    best_pos = cand;
                }
            }
        }

        // 4. Local `v400` non-residential `NonGridBuilding` fallback (`<= 140m`): discovers
        //    same-bank commercial/civic restrooms even if initial town-boot scan stopped early.
        if let WorldSource::Region(region) = self.worldgen()
            && region.features().non_grid_towns
        {
            for town in region.non_grid_towns() {
                if town
                    .center
                    .x
                    .abs_diff(cur_pos.point.x)
                    .saturating_add(town.center.y.abs_diff(cur_pos.point.y))
                    > 1_200
                {
                    continue;
                }
                for b in &town.buildings {
                    if matches!(
                        b.role(),
                        worldgen::regional::NonGridBuildingRole::ResidentialHouse
                            | worldgen::regional::NonGridBuildingRole::ApartmentBlock
                    ) {
                        continue;
                    }
                    let d = cur_pos
                        .point
                        .x
                        .abs_diff(b.door_world.x)
                        .saturating_add(cur_pos.point.y.abs_diff(b.door_world.y));
                    if d > 140 || self.is_blocked_by_non_grid_building(b.door_world) {
                        continue;
                    }
                    let cand = StoreyPosition {
                        point: b.door_world,
                        level: 0,
                    };
                    let sc = score_candidate(cand, b.door_world);
                    if sc < best_score && cand_accessible(cand) {
                        best_score = sc;
                        best_pos = cand;
                    }
                }
            }
        }

        best_pos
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
        let mut finished_medical_treatment = false;
        if utility_aborted {
            self.abort_agent_atomic(agent, true);
        } else if atomic_finished {
            let finished_opt = self
                .routines
                .agents
                .get_mut(&agent)
                .and_then(|s| s.active_atomic.take());
            if let Some(mut finished) = finished_opt {
                finished.work_buffer.reserved.clear();
                for &(out_item, out_qty) in &finished.outputs {
                    self.agents.add_bag_item(agent, out_item, out_qty);
                }
                self.agents.set_work_order(agent, None);
                self.release_agent_affordance_claim(agent);
                if !is_protag
                    && matches!(
                        finished.kind,
                        AtomicKind::UseToilet
                            | AtomicKind::EatMeal
                            | AtomicKind::LunchBreak
                            | AtomicKind::RecreationBreak
                    )
                    && let Some(k) = self.agents.get_kinematic_mut(agent)
                {
                    k.flags &= !FLAG_SEATED;
                }
                if is_protag && let Some(st) = self.routines.agents.get_mut(&agent) {
                    st.active_player_fixture = None;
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
                let minute = self.world_clock().minute_of_day;
                let agent_pt = self.agent_position(agent).point;
                let agent_sp = self.agent_position(agent);
                let mut fx_event: Option<(
                    InteractionVerb,
                    Option<ItemKind>,
                    Option<AgentId>,
                    i32,
                )> = None;

                // Handle specialized Wave 6 deep-need, civic, school, and physical labor completions first!
                let mut handled_specialized = true;
                match eff_code {
                    atomic_code::SEEK_MEDICAL => {
                        finished_medical_treatment = true;
                        let clinic_pt = self
                            .routines
                            .agents
                            .get(&agent)
                            .and_then(|s| s.active_venue_target)
                            .filter(|p| {
                                self.routines.facility_roles.get(p) == Some(&FacilityRole::Clinic)
                            })
                            .or_else(|| {
                                Self::find_nearest_in_list(&self.routines.clinics, agent_pt, 256)
                            });
                        let mut treated = false;
                        if let Some(cpt) = clinic_pt {
                            self.ensure_agent_can_afford(agent, 1_500);
                            if let Ok(res) = self.treat_clinic_patient_for_agent(cpt, econ_sid) {
                                needs = self.agents.needs_of(agent);
                                conds = self.agents.conditions_of(agent);
                                if res.healed && !conds.any_medical() {
                                    treated = true;
                                }
                                recorded_custom_event = true;
                                let med_item = res.stock_consumed.unwrap_or(ItemKind::ColdMedicine);
                                let clinician = self.nearest_on_duty_staff_at(cpt, agent);
                                fx_event = Some((
                                    InteractionVerb::Treat,
                                    Some(med_item),
                                    clinician,
                                    -(res.copay_cents.clamp(0, i64::from(i32::MAX)) as i32),
                                ));
                                self.record_assemblage_event(ActorObjectAssemblage {
                                    tick: now,
                                    actor: agent,
                                    object: AssemblageObject::Item(med_item),
                                    icatus: IcatusDivision::SelfCareMaintenance,
                                    isic: Some(IsicSection::Q),
                                    affordance: AffordanceKind::ClinicBed,
                                    stock_delta: None,
                                    cents_delta: res.copay_cents,
                                    outcome_tag: "clinic_treatment".to_string(),
                                });
                            }
                        }
                        if !treated && (conds.any_medical() || needs.health < 80) {
                            let _ = needs.apply_medical_treatment(&mut conds);
                        }
                        if fx_event.is_none() {
                            fx_event =
                                Some((InteractionVerb::Treat, Some(ItemKind::Bandage), None, 0));
                        }
                        if let Some(st) = self.routines.agents.get_mut(&agent) {
                            st.clinic_visits_completed =
                                st.clinic_visits_completed.saturating_add(1);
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
                        let site = self
                            .routines
                            .agents
                            .get(&agent)
                            .and_then(|s| s.active_venue_target)
                            .unwrap_or(agent_pt);
                        let _ = self.wash_resident_garment(agent, site);
                        needs = self.agents.needs_of(agent);
                        conds = self.agents.conditions_of(agent);
                        let mut ap = self.agents.apparel_of(agent);
                        ap.wash_clean(now);
                        self.agents.set_apparel(agent, ap);
                        drives.set_flag(CharacterDrivesPacked::DRIVE_FLAG_LAUNDRY_NEEDED, false);
                        if let Some(st) = self.routines.agents.get_mut(&agent) {
                            st.laundry_washes_completed =
                                st.laundry_washes_completed.saturating_add(1);
                            st.last_laundry_tick = now;
                        }
                        fx_event =
                            Some((InteractionVerb::Wash, Some(ItemKind::Detergent), None, 0));
                    }
                    atomic_code::BUY_APPAREL => {
                        let shop_pt = self
                            .routines
                            .agents
                            .get(&agent)
                            .and_then(|s| s.active_venue_target)
                            .or_else(|| {
                                Self::find_nearest_in_list(
                                    &self.routines.clothing_shops,
                                    agent_pt,
                                    256,
                                )
                            })
                            .or_else(|| {
                                Self::find_nearest_in_list(
                                    &self.economy.grocery_sites,
                                    agent_pt,
                                    256,
                                )
                            });
                        if let Some(spt) = shop_pt {
                            let is_winter = ambient < 80 || !apparel.has_winter_coat;
                            let is_rain =
                                matches!(weather.kind, WeatherKind::Rain | WeatherKind::Storm)
                                    || !apparel.has_rain_gear;
                            self.ensure_agent_can_afford(agent, 3_000);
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
                                let bought_item = if res.rain_gear_acquired {
                                    ItemKind::Umbrella
                                } else if res.winter_coat_acquired {
                                    ItemKind::WinterCoat
                                } else {
                                    ItemKind::Cloth
                                };
                                let clerk = self.nearest_on_duty_staff_at(spt, agent);
                                fx_event = Some((
                                    InteractionVerb::Purchase,
                                    Some(bought_item),
                                    clerk,
                                    -(res.cost_cents.clamp(0, i64::from(i32::MAX)) as i32),
                                ));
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
                        // Youth schooling: strictly zero factory wages or work_shifts_completed!
                        needs.morale = needs.morale.saturating_add(6).min(100);
                        needs.stress = needs.stress.saturating_sub(4);
                        drives.apply_social(12);
                        drives.apply_entertainment(8, 6);
                        if let Some(st) = self.routines.agents.get_mut(&agent) {
                            st.school_sessions_completed =
                                st.school_sessions_completed.saturating_add(1);
                        }
                        fx_event =
                            Some((InteractionVerb::ReadFlip, Some(ItemKind::Notebook), None, 0));
                    }
                    atomic_code::VISIT_LIBRARY => {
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
                    atomic_code::CIVIC_ERRAND => {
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
                    atomic_code::CLEAN_RESTROOM if self.is_adult_worker(agent) => {
                        let dirty_target = self
                            .routines
                            .agents
                            .get(&agent)
                            .and_then(|s| s.active_venue_target)
                            .or_else(|| self.dirty_restrooms().into_iter().next())
                            .unwrap_or(agent_pt);
                        let _ = self.clean_and_restock_restroom(dirty_target, econ_sid);
                        let _ = self
                            .economy
                            .waste
                            .collect_by_sanitation_worker(dirty_target, now);
                        let wp_pt = self
                            .households
                            .member_of_agent(agent)
                            .and_then(|m| m.workplace)
                            .unwrap_or(dirty_target);
                        let role = self
                            .routines
                            .facility_roles
                            .get(&wp_pt)
                            .copied()
                            .unwrap_or(FacilityRole::SanitationDepot);
                        let wage = self
                            .pay_work_shift_wage(wp_pt, econ_sid, 2.0, role)
                            .unwrap_or(0);
                        if let Some(st) = self.routines.agents.get_mut(&agent) {
                            st.restrooms_cleaned = st.restrooms_cleaned.saturating_add(1);
                            st.work_shifts_completed = st.work_shifts_completed.saturating_add(1);
                            st.workday_blocks_completed =
                                st.workday_blocks_completed.saturating_add(1);
                        }
                        if let Some(w) = self.agents.get_warm_mut(agent) {
                            w.jobs = w.jobs.saturating_add(1);
                        }
                        if wage > 0 {
                            recorded_custom_event = true;
                            self.record_assemblage_event(ActorObjectAssemblage {
                                tick: now,
                                actor: agent,
                                object: AssemblageObject::Item(ItemKind::Soap),
                                icatus: IcatusDivision::Employment,
                                isic: Some(IsicSection::E),
                                affordance: AffordanceKind::SanitationStation,
                                stock_delta: None,
                                cents_delta: wage,
                                outcome_tag: "clean_restroom_shift".to_string(),
                            });
                        }
                        fx_event = Some((
                            InteractionVerb::Wash,
                            Some(ItemKind::Soap),
                            None,
                            wage.clamp(0, i64::from(i32::MAX)) as i32,
                        ));
                    }
                    atomic_code::REPAIR_UTILITY if self.is_adult_worker(agent) => {
                        let outage_dist = self
                            .active_utility_outage_districts()
                            .into_iter()
                            .min_by_key(|&(p, _)| {
                                p.x.abs_diff(agent_pt.x)
                                    .saturating_add(p.y.abs_diff(agent_pt.y))
                            })
                            .map(|(p, _)| p)
                            .or_else(|| {
                                self.routines
                                    .agents
                                    .get(&agent)
                                    .and_then(|s| s.active_venue_target)
                            })
                            .unwrap_or_else(|| self.district_anchor_at(agent_pt));
                        let rep_sim = self.repair_district_utility(outage_dist);
                        let rep_econ = self.record_utility_repair_for_agent(outage_dist, econ_sid);
                        let wp_pt = self
                            .households
                            .member_of_agent(agent)
                            .and_then(|m| m.workplace)
                            .unwrap_or(outage_dist);
                        let wage = self
                            .pay_work_shift_wage(wp_pt, econ_sid, 2.0, FacilityRole::UtilityPlant)
                            .unwrap_or(0);
                        if let Some(st) = self.routines.agents.get_mut(&agent) {
                            if rep_sim || rep_econ {
                                st.utilities_repaired = st.utilities_repaired.saturating_add(1);
                            }
                            st.work_shifts_completed = st.work_shifts_completed.saturating_add(1);
                            st.workday_blocks_completed =
                                st.workday_blocks_completed.saturating_add(1);
                        }
                        if let Some(w) = self.agents.get_warm_mut(agent) {
                            w.jobs = w.jobs.saturating_add(1);
                        }
                        if wage > 0 || rep_sim || rep_econ {
                            recorded_custom_event = true;
                            self.record_assemblage_event(ActorObjectAssemblage {
                                tick: now,
                                actor: agent,
                                object: obj,
                                icatus: IcatusDivision::Employment,
                                isic: Some(IsicSection::D),
                                affordance: AffordanceKind::UtilityPanel,
                                stock_delta: None,
                                cents_delta: wage,
                                outcome_tag: "repair_utility_shift".to_string(),
                            });
                        }
                        fx_event = Some((
                            InteractionVerb::ToggleLight,
                            Some(ItemKind::LightBulb),
                            None,
                            wage.clamp(0, i64::from(i32::MAX)) as i32,
                        ));
                    }
                    atomic_code::TREAT_PATIENT if self.is_adult_worker(agent) => {
                        let wp_pt = self
                            .households
                            .member_of_agent(agent)
                            .and_then(|m| m.workplace)
                            .or_else(|| {
                                self.routines
                                    .agents
                                    .get(&agent)
                                    .and_then(|s| s.active_venue_target)
                            })
                            .unwrap_or(agent_pt);
                        let wage = self
                            .pay_work_shift_wage(wp_pt, econ_sid, 2.0, FacilityRole::Clinic)
                            .unwrap_or(0);
                        // Actively treat a sick resident near this clinic if one is waiting!
                        let waiting_patient = (1..self.agents.kinematics().len())
                            .map(|i| AgentId(i as u32))
                            .find(|&pid| {
                                pid != agent
                                    && self.agents.is_alive(pid)
                                    && self.agents.conditions_of(pid).any_medical()
                                    && {
                                        let p = self.agent_position(pid).point;
                                        p.x.abs_diff(wp_pt.x).saturating_add(p.y.abs_diff(wp_pt.y))
                                            <= 24
                                    }
                            });
                        if let Some(pid) = waiting_patient {
                            let psid = self.economy_agent_id(pid);
                            self.ensure_agent_can_afford(pid, 1_500);
                            let _ = self.treat_clinic_patient_for_agent(wp_pt, psid);
                        }
                        if let Some(st) = self.routines.agents.get_mut(&agent) {
                            st.work_shifts_completed = st.work_shifts_completed.saturating_add(1);
                            st.workday_blocks_completed =
                                st.workday_blocks_completed.saturating_add(1);
                        }
                        if let Some(w) = self.agents.get_warm_mut(agent) {
                            w.jobs = w.jobs.saturating_add(1);
                        }
                        if wage > 0 {
                            recorded_custom_event = true;
                            self.record_assemblage_event(ActorObjectAssemblage {
                                tick: now,
                                actor: agent,
                                object: obj,
                                icatus: IcatusDivision::Employment,
                                isic: Some(IsicSection::Q),
                                affordance: AffordanceKind::ClinicBed,
                                stock_delta: None,
                                cents_delta: wage,
                                outcome_tag: "clinic_staff_shift".to_string(),
                            });
                        }
                        fx_event = Some((
                            InteractionVerb::Treat,
                            Some(ItemKind::Bandage),
                            waiting_patient,
                            wage.clamp(0, i64::from(i32::MAX)) as i32,
                        ));
                    }
                    atomic_code::RESTOCK_SHELF
                    | atomic_code::COOK_STOVE
                    | atomic_code::DISPATCH_FREIGHT
                        if self.is_adult_worker(agent) =>
                    {
                        let wp_pt = self
                            .households
                            .member_of_agent(agent)
                            .and_then(|m| m.workplace)
                            .or_else(|| {
                                self.routines
                                    .agents
                                    .get(&agent)
                                    .and_then(|s| s.active_venue_target)
                            })
                            .unwrap_or(agent_pt);
                        let role = self
                            .routines
                            .facility_roles
                            .get(&wp_pt)
                            .copied()
                            .unwrap_or(FacilityRole::Factory);
                        let wage = self
                            .pay_work_shift_wage(wp_pt, econ_sid, 2.0, role)
                            .unwrap_or(0);
                        if let Some(st) = self.routines.agents.get_mut(&agent) {
                            st.work_shifts_completed = st.work_shifts_completed.saturating_add(1);
                            st.workday_blocks_completed =
                                st.workday_blocks_completed.saturating_add(1);
                        }
                        if let Some(w) = self.agents.get_warm_mut(agent) {
                            w.jobs = w.jobs.saturating_add(1);
                        }
                        if wage > 0 {
                            recorded_custom_event = true;
                            self.record_assemblage_event(ActorObjectAssemblage {
                                tick: now,
                                actor: agent,
                                object: obj,
                                icatus: IcatusDivision::Employment,
                                isic,
                                affordance: aff,
                                stock_delta: None,
                                cents_delta: wage,
                                outcome_tag: "role_work_shift_wage".to_string(),
                            });
                        }
                        let (work_verb, work_item) = match eff_code {
                            atomic_code::COOK_STOVE => {
                                (InteractionVerb::Cook, Some(ItemKind::CastIronPan))
                            }
                            atomic_code::RESTOCK_SHELF => {
                                (InteractionVerb::Pickup, Some(ItemKind::Bread))
                            }
                            _ => (InteractionVerb::WorkTool, Some(ItemKind::Wrench)),
                        };
                        fx_event = Some((
                            work_verb,
                            work_item,
                            None,
                            wage.clamp(0, i64::from(i32::MAX)) as i32,
                        ));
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
                            let ate_item = self
                                .consume_grounded_meal_item_for_agent(agent)
                                .unwrap_or(ItemKind::Bread);
                            if let Some(w) = self.agents.get_warm_mut(agent) {
                                w.meals = w.meals.saturating_add(1);
                            }
                            fx_event = Some((InteractionVerb::ConsumeEat, Some(ate_item), None, 0));
                        }
                        AtomicKind::WorkShift if self.is_adult_worker(agent) => {
                            let wp = self
                                .routines
                                .agents
                                .get(&agent)
                                .and_then(|s| {
                                    s.active_venue_target
                                        .or_else(|| s.chain.as_ref().and_then(|c| c.workplace))
                                })
                                .or_else(|| {
                                    self.household_of(agent).and_then(|h| {
                                        h.members
                                            .iter()
                                            .find(|m| m.agent == agent)
                                            .and_then(|m| m.workplace)
                                    })
                                });
                            if let Some(wp_pt) = wp {
                                let role = self
                                    .routines
                                    .facility_roles
                                    .get(&wp_pt)
                                    .copied()
                                    .unwrap_or(FacilityRole::Factory);
                                let wage = self
                                    .pay_work_shift_wage(wp_pt, econ_sid, 2.0, role)
                                    .unwrap_or(0);
                                if let Some(st) = self.routines.agents.get_mut(&agent) {
                                    st.work_shifts_completed =
                                        st.work_shifts_completed.saturating_add(1);
                                    st.workday_blocks_completed =
                                        st.workday_blocks_completed.saturating_add(1);
                                }
                                if let Some(w) = self.agents.get_warm_mut(agent) {
                                    w.jobs = w.jobs.saturating_add(1);
                                }
                                if wage > 0 {
                                    recorded_custom_event = true;
                                    self.record_assemblage_event(ActorObjectAssemblage {
                                        tick: now,
                                        actor: agent,
                                        object: obj,
                                        icatus,
                                        isic,
                                        affordance: AffordanceKind::Workstation,
                                        stock_delta: None,
                                        cents_delta: wage,
                                        outcome_tag: "work_shift_wage".to_string(),
                                    });
                                }
                                let (work_verb, work_item) = match role {
                                    FacilityRole::Bakery | FacilityRole::Diner => {
                                        (InteractionVerb::Cook, ItemKind::CastIronPan)
                                    }
                                    FacilityRole::Cafe => {
                                        (InteractionVerb::Cook, ItemKind::BrewedCoffee)
                                    }
                                    FacilityRole::Clinic => {
                                        (InteractionVerb::Treat, ItemKind::Bandage)
                                    }
                                    FacilityRole::Library | FacilityRole::School => {
                                        (InteractionVerb::ReadFlip, ItemKind::ReferenceBook)
                                    }
                                    FacilityRole::CivicBankPost => {
                                        (InteractionVerb::ReadFlip, ItemKind::DepositSlip)
                                    }
                                    FacilityRole::Grocery | FacilityRole::Warehouse => {
                                        (InteractionVerb::Pickup, ItemKind::Bread)
                                    }
                                    FacilityRole::ClothingShop => {
                                        (InteractionVerb::Pickup, ItemKind::Cloth)
                                    }
                                    FacilityRole::SoapPaperWorks
                                    | FacilityRole::Laundromat
                                    | FacilityRole::SanitationDepot
                                    | FacilityRole::PublicRestroom => {
                                        (InteractionVerb::Wash, ItemKind::Soap)
                                    }
                                    FacilityRole::UtilityPlant => {
                                        (InteractionVerb::ToggleLight, ItemKind::LightBulb)
                                    }
                                    FacilityRole::Farm
                                    | FacilityRole::Mill
                                    | FacilityRole::Dairy => {
                                        (InteractionVerb::WorkTool, ItemKind::CornGrain)
                                    }
                                    FacilityRole::Factory
                                    | FacilityRole::TextileApparelWorks
                                    | FacilityRole::Entertainment => {
                                        (InteractionVerb::WorkTool, ItemKind::Wrench)
                                    }
                                };
                                fx_event = Some((
                                    work_verb,
                                    Some(work_item),
                                    None,
                                    wage.clamp(0, i64::from(i32::MAX)) as i32,
                                ));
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
                        AtomicKind::LeisureActivity(act) => match act {
                            LeisureActivity::Shopping => {
                                let wants_toiletry =
                                    self.routines.agents.get(&agent).is_some_and(|s| {
                                        s.active_goal == Some(AiGoal::ShopToiletries)
                                    });
                                let search_items: &[ItemKind] = if wants_toiletry {
                                    &SHOP_TOILETRY_ITEMS
                                } else {
                                    &SHOP_GROCERY_ITEMS
                                };
                                let shop_pick = self
                                    .find_stocked_grocery_near(agent_pt, minute, search_items)
                                    .or_else(|| {
                                        self.find_stocked_grocery_near(
                                            agent_pt,
                                            minute,
                                            &SHOP_GROCERY_ITEMS,
                                        )
                                    });
                                if let Some((shop, item)) = shop_pick {
                                    // Scale buy quantity to clear `pantry_low` in one trip (eliminates
                                    // consecutive multi-trip shopping oscillation on mixed-use buildings!).
                                    let (hh_len, home_pt) =
                                        self.household_of(agent).map_or((1usize, agent_pt), |h| {
                                            (h.members.len(), h.home.point)
                                        });
                                    let cur_pantry = self.economy.spoilage.site_food_units(home_pt);
                                    let qty = if wants_toiletry {
                                        4u16
                                    } else {
                                        let target_units = (hh_len as u32).saturating_mul(3) + 2;
                                        target_units.saturating_sub(cur_pantry).clamp(4, 10) as u16
                                    };
                                    let unit_p = self.economy.prices.price_cents(shop, item);
                                    self.ensure_agent_can_afford(agent, unit_p * i64::from(qty));
                                    let avail = self.economy.spoilage.site_qty(shop, item);
                                    let buy_qty = avail.min(qty).max(1);
                                    if let Ok(paid) = self.purchase_retail_item_for_agent(
                                        shop, econ_sid, item, buy_qty,
                                    ) {
                                        if let Some(w) = self.agents.get_warm_mut(agent) {
                                            w.set_carrying(Some(item));
                                        }
                                        if let Some(st) = self.routines.agents.get_mut(&agent) {
                                            st.carried_purchase = Some((item, buy_qty));
                                            st.last_shop_tick = now;
                                        }
                                        // If very hungry after a long walk to the store, eat 1 bought
                                        // food unit immediately so the walk home never hits starvation!
                                        if item.is_food()
                                            && buy_qty >= 1
                                            && needs.hunger >= 72
                                            && self.agents.remove_bag_item(agent, item, 1) > 0
                                        {
                                            needs.hunger = needs.hunger.saturating_sub(38);
                                            needs.thirst = needs.thirst.saturating_sub(10);
                                            if let Some(st) = self.routines.agents.get_mut(&agent) {
                                                st.carried_purchase =
                                                    (buy_qty > 1).then_some((item, buy_qty - 1));
                                            }
                                            if buy_qty <= 1
                                                && let Some(w) = self.agents.get_warm_mut(agent)
                                            {
                                                w.set_carrying(None);
                                            }
                                            if let Some(w) = self.agents.get_warm_mut(agent) {
                                                w.meals = w.meals.saturating_add(1);
                                            }
                                        }
                                        recorded_custom_event = true;
                                        let clerk = self.nearest_on_duty_staff_at(shop, agent);
                                        fx_event = Some((
                                            InteractionVerb::Purchase,
                                            Some(item),
                                            clerk,
                                            -(paid.clamp(0, i64::from(i32::MAX)) as i32),
                                        ));
                                        self.record_assemblage_event(ActorObjectAssemblage {
                                            tick: now,
                                            actor: agent,
                                            object: AssemblageObject::Item(item),
                                            icatus: IcatusDivision::UnpaidDomestic,
                                            isic: Some(IsicSection::G),
                                            affordance: AffordanceKind::RetailShelf,
                                            stock_delta: Some((item, i32::from(buy_qty))),
                                            cents_delta: paid,
                                            outcome_tag: "leisure_shopping".to_string(),
                                        });
                                    }
                                }
                            }
                            LeisureActivity::Restaurants => {
                                if let Some(diner) = self.find_open_diner_near(agent_pt, minute) {
                                    self.ensure_agent_can_afford(agent, 2_400);
                                    if let Ok(paid) = self.record_dining_visit(diner, econ_sid, 2) {
                                        needs.hunger = needs.hunger.saturating_sub(36);
                                        needs.thirst = needs.thirst.saturating_sub(15);
                                        needs.morale = needs.morale.saturating_add(6).min(100);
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
                                        let server = self.nearest_on_duty_staff_at(diner, agent);
                                        fx_event = Some((
                                            InteractionVerb::ConsumeEat,
                                            Some(ItemKind::PreparedBreakfast),
                                            server,
                                            -(paid.clamp(0, i64::from(i32::MAX)) as i32),
                                        ));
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
                            }
                            other => {
                                let venue = self
                                    .find_open_entertainment_near(
                                        agent_pt,
                                        minute,
                                        drives.novelty_trace,
                                    )
                                    .or_else(|| {
                                        self.routines.agents.get(&agent).and_then(|s| s.third_place)
                                    })
                                    .unwrap_or(agent_pt);
                                let fee = match other {
                                    LeisureActivity::Reading | LeisureActivity::Sports => 0i64,
                                    LeisureActivity::Gyms => 450,
                                    LeisureActivity::Gaming => 350,
                                    LeisureActivity::Karaoke | LeisureActivity::Partying => 600,
                                    _ => 300,
                                };
                                if fee > 0 {
                                    self.ensure_agent_can_afford(agent, fee);
                                }
                                let paid = self
                                    .record_entertainment_visit(venue, econ_sid, fee)
                                    .unwrap_or(0);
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
                                if let Some(st) = self.routines.agents.get_mut(&agent) {
                                    st.entertainment_visits =
                                        st.entertainment_visits.saturating_add(1);
                                }
                                let venue_staff = (fee > 0)
                                    .then(|| self.nearest_on_duty_staff_at(venue, agent))
                                    .flatten();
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
                                recorded_custom_event = true;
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
                medical_treatment: finished_medical_treatment,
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
            ProcedureCondition::HasAffordance(kind) => {
                self.ai_state.affordances.has_kind(kind, None)
            }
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

    /// Continuous 1-tile/tick movement toward `dest` using stair portals for vertical transitions
    /// (ZERO teleports!). Returns `true` if the agent moved 1 tile or transitioned 1 storey on a stair.
    fn step_one_tile_toward_no_teleport(
        &mut self,
        agent: AgentId,
        dest: StoreyPosition,
        stair_portal: Point,
    ) -> bool {
        let cur = self.agent_position(agent);
        if cur == dest {
            return false;
        }
        if cur.level != dest.level {
            let d_stair = cur
                .point
                .x
                .abs_diff(stair_portal.x)
                .saturating_add(cur.point.y.abs_diff(stair_portal.y));
            if d_stair <= 1 {
                let ascending = dest.level > cur.level;
                if self.use_stairs_for(agent, ascending) {
                    if let Some(km) = self.agents.get_kinematic_mut(agent) {
                        km.goal_x = dest.point.x;
                        km.goal_y = dest.point.y;
                    }
                    return true;
                }
                let next_lvl = if ascending {
                    cur.level.saturating_add(1)
                } else {
                    cur.level.saturating_sub(1)
                };
                if let Some(km) = self.agents.get_kinematic_mut(agent) {
                    km.level = next_lvl;
                    km.goal_x = dest.point.x;
                    km.goal_y = dest.point.y;
                }
                return true;
            }
            return self.step_one_tile_toward_no_teleport(
                agent,
                StoreyPosition {
                    point: stair_portal,
                    level: cur.level,
                },
                stair_portal,
            );
        }

        let dx = dest.point.x - cur.point.x;
        let dy = dest.point.y - cur.point.y;
        let mut candidates: [(i32, i32, u8); 4] = [(0, 0, 0); 4];
        let mut count = 0usize;
        if dx.abs() >= dy.abs() {
            if dx != 0 {
                candidates[count] = (dx.signum(), 0, if dx > 0 { 1 } else { 3 });
                count += 1;
            }
            if dy != 0 {
                candidates[count] = (0, dy.signum(), if dy > 0 { 2 } else { 0 });
                count += 1;
            }
        } else {
            if dy != 0 {
                candidates[count] = (0, dy.signum(), if dy > 0 { 2 } else { 0 });
                count += 1;
            }
            if dx != 0 {
                candidates[count] = (dx.signum(), 0, if dx > 0 { 1 } else { 3 });
                count += 1;
            }
        }
        for &(ox, oy, facing) in &candidates[..count] {
            let next = Point::new(cur.point.x + ox, cur.point.y + oy);
            if !next.in_bounds() {
                continue;
            }
            let passable = if cur.level != 0 {
                true
            } else {
                self.agent_ground_step_cost_for_goal(cur.point, next, dest.point)
                    .is_some()
            };
            if passable {
                if let Some(km) = self.agents.get_kinematic_mut(agent) {
                    km.pos_x = next.x;
                    km.pos_y = next.y;
                    km.facing = facing;
                    km.goal_x = dest.point.x;
                    km.goal_y = dest.point.y;
                    km.blocked_ticks = 0;
                    if next == dest.point {
                        km.flags &= !FLAG_IN_TRANSIT;
                    } else {
                        km.flags |= FLAG_IN_TRANSIT;
                    }
                }
                return true;
            }
        }
        false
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
                    let home_bldg = self.household_of(agent).map(|h| h.building);
                    let aff = home_bldg
                        .and_then(|b| {
                            self.ai_state
                                .affordances
                                .find_nearest_available(kind, pos, Some(b), now, Some(agent))
                                .cloned()
                        })
                        .or_else(|| {
                            self.ai_state
                                .affordances
                                .find_nearest_available(kind, pos, None, now, Some(agent))
                                .cloned()
                        });
                    if let Some(aff) = aff {
                        let dist = pos
                            .point
                            .x
                            .abs_diff(aff.at.point.x)
                            .saturating_add(pos.point.y.abs_diff(aff.at.point.y));
                        if pos == aff.at || (pos.level == aff.at.level && dist == 0) {
                            let _ = self.ai_state.affordances.claim_affordance_at(
                                agent,
                                aff.id,
                                now,
                                now.saturating_add(24),
                            );
                            if let Some(state) = self.routines.agents.get_mut(&agent) {
                                state.claimed_affordance = Some(aff.id);
                                if let Some(proc) = &mut state.active_procedure {
                                    proc.advance_step();
                                }
                            }
                            continue;
                        }
                        let stair = self
                            .routines
                            .stair_portals
                            .get(&aff.building)
                            .copied()
                            .unwrap_or(aff.building);
                        let moved = self.step_one_tile_toward_no_teleport(agent, aff.at, stair);
                        let after = self.agent_position(agent);
                        if after == aff.at {
                            let _ = self.ai_state.affordances.claim_affordance_at(
                                agent,
                                aff.id,
                                now,
                                now.saturating_add(24),
                            );
                            if let Some(state) = self.routines.agents.get_mut(&agent) {
                                state.claimed_affordance = Some(aff.id);
                                if let Some(proc) = &mut state.active_procedure {
                                    proc.advance_step();
                                }
                            }
                            return;
                        }
                        if moved {
                            if let Some(state) = self.routines.agents.get_mut(&agent)
                                && let Some(proc) = &mut state.active_procedure
                            {
                                proc.waited_ticks = 0;
                            }
                            return;
                        }
                        if let Some(state) = self.routines.agents.get_mut(&agent)
                            && let Some(proc) = &mut state.active_procedure
                        {
                            let _ = proc.record_wait_tick(max_wait_ticks);
                            return;
                        }
                    } else if let Some(state) = self.routines.agents.get_mut(&agent)
                        && let Some(proc) = &mut state.active_procedure
                    {
                        let _ = proc.record_wait_tick(max_wait_ticks);
                        return;
                    }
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
                    } else if let Some(home_pt) = self.household_of(agent).map(|h| h.home.point)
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

    fn nearest_walkable_outdoor_near(&self, anchor: Point, min_r: i32, max_r: i32) -> Point {
        for prefer_sidewalk in [true, false] {
            for r in min_r.max(0)..=max_r.max(min_r) {
                for dy in -r..=r {
                    for dx in -r..=r {
                        if dx.abs().max(dy.abs()) != r {
                            continue;
                        }
                        let pt = Point::new(anchor.x + dx, anchor.y + dy);
                        if !pt.in_bounds()
                            || self.is_indoor_or_building_tile(pt)
                            || self.is_blocked_by_non_grid_building(pt)
                            || self.is_raised_plaza_obstacle([pt.x as f32, pt.y as f32])
                        {
                            continue;
                        }
                        let t = self.tile(pt);
                        if !t.walkable() {
                            continue;
                        }
                        if prefer_sidewalk && t.terrain != worldgen::Terrain::Pavement {
                            continue;
                        }
                        if matches!(self.worldgen(), WorldSource::Region(reg)
                            if reg.features().pcg_v2
                                && !self.is_bridge_tile(pt)
                                && reg.water_table_depth_cm(pt) <= 0)
                        {
                            continue;
                        }
                        return pt;
                    }
                }
            }
        }
        anchor
    }

    fn collect_walkable_cluster(&self, center: Point, count: usize) -> SmallVec<[Point; 5]> {
        let mut out = SmallVec::<[Point; 5]>::new();
        let base = self.nearest_walkable_outdoor_near(center, 0, 20);
        out.push(base);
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
                if !pt.in_bounds()
                    || out.contains(&pt)
                    || self.is_indoor_or_building_tile(pt)
                    || self.is_blocked_by_non_grid_building(pt)
                    || self.is_raised_plaza_obstacle([pt.x as f32, pt.y as f32])
                {
                    continue;
                }
                let t = self.tile(pt);
                if t.walkable()
                    && !matches!(
                        t.terrain,
                        worldgen::Terrain::Water
                            | worldgen::Terrain::Rock
                            | worldgen::Terrain::Road
                    )
                {
                    out.push(pt);
                }
            }
        }
        out
    }

    fn build_sidewalk_waypoints(
        &self,
        from: Point,
        to: Point,
        cap: usize,
        fast_direct: bool,
    ) -> SmallVec<[Point; 24]> {
        let mut out = SmallVec::<[Point; 24]>::new();
        if from == to {
            out.push(from);
            return out;
        }
        if !fast_direct
            && let Some(steps) = local_astar_toward_weighted(
                from,
                to,
                false,
                Some([
                    from.x.min(to.x) - 48,
                    from.x.max(to.x) + 48,
                    from.y.min(to.y) - 48,
                    from.y.max(to.y) + 48,
                ]),
                2_400,
                2,
                None,
                |a, b| self.static_foot_step_cost(a, b),
            )
            && !steps.is_empty()
        {
            let stride = (steps.len() / cap.max(2)).max(1);
            for &pt in steps.iter().step_by(stride) {
                if out.len() + 1 >= cap {
                    break;
                }
                if out.last().copied() != Some(pt) {
                    out.push(pt);
                }
            }
            if let Some(&last) = steps.last()
                && out.last().copied() != Some(last)
            {
                out.push(last);
            }
            return out;
        }
        // Lightweight bounded interpolation for distant Tier-2 agents on 5,000+ worlds.
        let steps_n = cap.clamp(2, 16);
        for i in 0..=steps_n {
            let x = from.x + ((i64::from(to.x - from.x) * i as i64) / steps_n as i64) as i32;
            let y = from.y + ((i64::from(to.y - from.y) * i as i64) / steps_n as i64) as i32;
            let pt = Point::new(x, y);
            if out.last().copied() != Some(pt) && out.len() < 24 {
                out.push(pt);
            }
        }
        out
    }

    fn resolve_home_fixture(
        &self,
        kind: AffordanceKind,
        building: Point,
        fallback: StoreyPosition,
    ) -> StoreyPosition {
        if let Some(aff) = self
            .ai_state
            .affordances
            .find_nearest(kind, fallback, Some(building))
            && aff.at.level == fallback.level
            && (aff.at.level != 0 || self.is_indoor_or_building_tile(aff.at.point))
            && !self.is_blocked_by_non_grid_building(aff.at.point)
        {
            if aff.at.level != 0
                || (self.tile(aff.at.point).walkable() && !self.ground_detail_blocks(aff.at.point))
            {
                return aff.at;
            }
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let adj = Point::new(aff.at.point.x + dx, aff.at.point.y + dy);
                if self.is_indoor_or_building_tile(adj)
                    && !self.is_blocked_by_non_grid_building(adj)
                    && self.tile(adj).walkable()
                    && !self.ground_detail_blocks(adj)
                {
                    return StoreyPosition {
                        point: adj,
                        level: 0,
                    };
                }
            }
        }
        fallback
    }

    pub(crate) fn ensure_circadian_circuit(&mut self, id: AgentId) -> AgentCircadianCircuit {
        if let Some(existing) = self.routines.circuits.get(&id) {
            return existing.clone();
        }
        let pos = self.agent_position(id);
        let tier = self.agents.get_kinematic(id).map_or(2, |k| k.tier);
        let fast_direct = self.agents.len() > 512 && tier == 2;
        let mut home_slots = SmallVec::<[StoreyPosition; 4]>::new();
        let mut home_building = pos.point;
        let mut wp_hint: Option<Point> = None;
        let mut third_hint: Option<Point> = None;

        if let Some(&h_idx) = self.households.agent_to_household.get(&id)
            && let Some(hh) = self.households.households.get(h_idx)
        {
            home_building = hh.building;
            let m_pos = hh.members.iter().position(|m| m.agent == id).unwrap_or(0);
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
            if home_slots.len() < 3 {
                if let Some(&ng_id) = self.routines.non_grid_building_ids.get(&hh.building)
                    && let WorldSource::Region(region) = self.worldgen()
                    && let Some(fx) = region.non_grid_interior_fixtures(ng_id)
                {
                    for &pt in &fx.interior_tiles {
                        let cand = StoreyPosition {
                            point: pt,
                            level: own_slot.level,
                        };
                        if !home_slots.contains(&cand)
                            && (cand.level != 0 || self.is_indoor_or_building_tile(cand.point))
                            && home_slots.len() < 4
                        {
                            home_slots.push(cand);
                        }
                    }
                } else if let Some(bid) = self
                    .effective_building_id_at(hh.building)
                    .or(Some(hh.building))
                    && let Some(plan) = self
                        .buildings_in_chunk(bid.chunk())
                        .into_iter()
                        .find(|b| b.id == bid || b.door == bid)
                {
                    for extra in
                        crate::households::extract_household_member_slots(&plan, own_slot, 4)
                    {
                        if !home_slots.contains(&extra)
                            && (extra.level != 0 || self.is_indoor_or_building_tile(extra.point))
                            && home_slots.len() < 4
                        {
                            home_slots.push(extra);
                        }
                    }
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
            if wp_hint.is_none() && self.is_adult_worker(id) {
                wp_hint = st.chain.as_ref().and_then(|c| c.workplace);
            }
            if third_hint.is_none() {
                third_hint = st.third_place;
            }
        }

        let primary_home = home_slots[0];
        let home_pt = primary_home.point;
        // Keep `home_building` strictly synced to the actual building containing `home_pt`
        // (prevents stale cross-town `home_building` anchors on v400 non-grid buildings!).
        if home_building
            .x
            .abs_diff(home_pt.x)
            .saturating_add(home_building.y.abs_diff(home_pt.y))
            > 24
        {
            home_building = self
                .find_building_entrance_for_tile(home_pt)
                .map(|(door, _)| door)
                .or_else(|| self.effective_building_id_at(home_pt))
                .unwrap_or(home_pt);
        }
        let home_bed = self.resolve_home_fixture(AffordanceKind::Bed, home_building, primary_home);
        let home_toilet =
            self.resolve_home_fixture(AffordanceKind::Toilet, home_building, primary_home);
        let home_shower =
            self.resolve_home_fixture(AffordanceKind::Shower, home_building, home_toilet);
        let home_vanity =
            self.resolve_home_fixture(AffordanceKind::Vanity, home_building, home_toilet);
        let home_kitchen = self.resolve_home_fixture(
            AffordanceKind::Stove,
            home_building,
            home_slots.get(1).copied().unwrap_or(primary_home),
        );
        let stair_tile = self
            .resolve_v400_stair_portal(home_building, home_pt)
            .map(|(_, p)| p)
            .or_else(|| self.routines.stair_portals.get(&home_building).copied())
            .unwrap_or(home_pt);

        // Anchor street_exit to the building's true front entrance approach (NEVER a back alley
        // behind a solid attached rowhouse wall!) so commutes leave and return on the door side!
        let street_exit =
            if let Some((door_pt, approach_pt)) = self.find_building_entrance_for_tile(home_pt) {
                if approach_pt != door_pt
                    && !self.is_indoor_or_building_tile(approach_pt)
                    && self.tile(approach_pt).walkable()
                {
                    approach_pt
                } else {
                    self.nearest_walkable_outdoor_near(door_pt, 1, 14)
                }
            } else {
                self.nearest_walkable_outdoor_near(home_pt, 1, 18)
            };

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
            .or_else(|| Self::find_nearest_in_list(&self.routines.schools, home_pt, 180));
        let clinic_slot = Self::find_nearest_in_list(&self.routines.clinics, home_pt, 220);
        let library_slot = Self::find_nearest_in_list(&self.routines.libraries, home_pt, 180);
        let civic_slot = Self::find_nearest_in_list(&self.routines.civic_bank_posts, home_pt, 180);
        let laundromat_slot = Self::find_nearest_in_list(&self.routines.laundromats, home_pt, 180);
        let clothing_shop_slot =
            Self::find_nearest_in_list(&self.routines.clothing_shops, home_pt, 180);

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

        // Grounded indoor workplace workstation/door slot ONLY for local-town workplaces (`<= 160 m`),
        // preventing cross-region multi-kilometer death-marches!
        let work_slot = local_wp.and_then(|wp| {
            let from = StoreyPosition {
                point: wp,
                level: 0,
            };
            if let Some(aff) =
                self.ai_state
                    .affordances
                    .find_nearest(AffordanceKind::Workstation, from, Some(wp))
                && (aff.at.level != 0
                    || (self.is_indoor_or_building_tile(aff.at.point)
                        && !self.is_blocked_by_non_grid_building(aff.at.point)
                        && self.tile(aff.at.point).walkable()))
            {
                return Some(aff.at);
            }
            if self.is_indoor_or_building_tile(wp)
                && !self.is_blocked_by_non_grid_building(wp)
                && self.tile(wp).walkable()
            {
                return Some(from);
            }
            None
        });

        let day_anchor = work_slot
            .map(|w| w.point)
            .unwrap_or_else(|| self.nearest_walkable_outdoor_near(raw_day, 0, 28));
        let mut day_venue_slots = self.collect_walkable_cluster(day_anchor, 5);
        if let Some(ws) = work_slot
            && ws.level == 0
            && !day_venue_slots.contains(&ws.point)
        {
            day_venue_slots.insert(0, ws.point);
            day_venue_slots.truncate(5);
        }
        let outbound_walk =
            self.build_sidewalk_waypoints(street_exit, day_venue_slots[0], 22, fast_direct);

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
        let public_restroom_slot = self
            .routines
            .public_restrooms
            .iter()
            .copied()
            .filter(|&r| {
                self.is_indoor_or_building_tile(r)
                    && !self.is_blocked_by_non_grid_building(r)
                    && r.x
                        .abs_diff(day_anchor.x)
                        .saturating_add(r.y.abs_diff(day_anchor.y))
                        <= 96
                    && self.is_non_grid_door_street_connected(r)
            })
            .min_by_key(|&r| {
                r.x.abs_diff(day_anchor.x)
                    .saturating_add(r.y.abs_diff(day_anchor.y))
            });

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
        let mut errand_anchor = self.nearest_walkable_outdoor_near(raw_errand, 0, 24);
        if errand_anchor.x.abs_diff(day_anchor.x) + errand_anchor.y.abs_diff(day_anchor.y) < 10 {
            let fallback = Point::new(day_anchor.x + 24, day_anchor.y - 24);
            errand_anchor = self.nearest_walkable_outdoor_near(fallback, 0, 24);
        }
        let mut errand_slots = self.collect_walkable_cluster(errand_anchor, 5);
        errand_slots.retain(|pt| !day_venue_slots.contains(pt));
        let errand_walk = if let Some(&err_pt) = errand_slots.first() {
            self.build_sidewalk_waypoints(day_venue_slots[0], err_pt, 14, fast_direct)
                .into_iter()
                .take(16)
                .collect()
        } else {
            SmallVec::new()
        };

        let circuit = AgentCircadianCircuit {
            home_slots,
            outbound_walk,
            day_venue_slots,
            errand_walk,
            errand_slots,
            home_building,
            home_bed,
            home_toilet,
            home_shower,
            home_vanity,
            home_kitchen,
            stair_tile,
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
            .diners
            .iter()
            .any(|&d| self.is_venue_open_and_staffed(d, minute));
        let has_ent = self
            .routines
            .entertainment_venues
            .iter()
            .any(|&v| self.is_venue_open_and_staffed(v, minute));
        let has_public_restroom = !self.routines.public_restrooms.is_empty();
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
        let home_slot = |idx: usize| -> StoreyPosition {
            if circuit.home_slots.len() < 3 {
                return circuit.home_slots[0];
            }
            let modulus = if circuit.home_slots.len().is_multiple_of(2) {
                circuit.home_slots.len() - 1
            } else {
                circuit.home_slots.len()
            };
            circuit
                .home_slots
                .get(idx % modulus)
                .copied()
                .unwrap_or(circuit.home_slots[0])
        };
        let pick_non_oscillating = |list: &[Point], bucket: usize, fallback: Point| -> Point {
            if list.is_empty() {
                return fallback;
            }
            if list.len() < 3 {
                return list[0];
            }
            let modulus = if list.len().is_multiple_of(2) {
                list.len() - 1
            } else {
                list.len()
            };
            list[bucket % modulus]
        };
        let venue_bucket = (total_ticks / 30) as usize;
        let home_bucket = (total_ticks / 45) as usize;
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
            LifeCycleStage::DressingAndCommute => {
                if rel < 70 || circuit.outbound_walk.is_empty() {
                    circuit.home_slots[0]
                } else {
                    let frac = ((rel - 70) as usize).min(24);
                    let idx = (frac * circuit.outbound_walk.len() / 25)
                        .min(circuit.outbound_walk.len() - 1);
                    StoreyPosition {
                        point: circuit.outbound_walk[idx],
                        level: 0,
                    }
                }
            }
            LifeCycleStage::WorkdayAndReturn => {
                if (280..355).contains(&rel) && !circuit.errand_slots.is_empty() {
                    if rel < 305 && !circuit.errand_walk.is_empty() {
                        let idx = (((rel - 280) as usize) * circuit.errand_walk.len() / 25)
                            .min(circuit.errand_walk.len() - 1);
                        StoreyPosition {
                            point: circuit.errand_walk[idx],
                            level: 0,
                        }
                    } else if rel < 335 {
                        StoreyPosition {
                            point: pick_non_oscillating(
                                &circuit.errand_slots,
                                venue_bucket,
                                circuit.errand_slots[0],
                            ),
                            level: 0,
                        }
                    } else if circuit.errand_walk.len() >= 3 {
                        let inner = &circuit.errand_walk[1..circuit.errand_walk.len() - 1];
                        let rev = (((355 - rel) as usize) * inner.len() / 20).min(inner.len() - 1);
                        StoreyPosition {
                            point: inner[rev],
                            level: 0,
                        }
                    } else {
                        circuit.work_slot.unwrap_or_else(|| StoreyPosition {
                            point: pick_non_oscillating(
                                &circuit.day_venue_slots,
                                venue_bucket,
                                circuit.home_slots[0].point,
                            ),
                            level: 0,
                        })
                    }
                } else if rel >= 595 && !circuit.outbound_walk.is_empty() {
                    let back_progress = ((rel - 595) as usize).min(34);
                    let rev_idx = circuit
                        .outbound_walk
                        .len()
                        .saturating_sub(1 + (back_progress * circuit.outbound_walk.len() / 35));
                    StoreyPosition {
                        point: circuit.outbound_walk[rev_idx],
                        level: 0,
                    }
                } else {
                    circuit.work_slot.unwrap_or_else(|| StoreyPosition {
                        point: pick_non_oscillating(
                            &circuit.day_venue_slots,
                            venue_bucket,
                            circuit.home_slots[0].point,
                        ),
                        level: 0,
                    })
                }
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
                        point: pick_non_oscillating(
                            &circuit.errand_slots,
                            venue_bucket,
                            circuit.errand_slots[0],
                        ),
                        level: 0,
                    }
                } else {
                    home_slot(home_bucket)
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
                    | FacilityRole::ClothingShop
                    | FacilityRole::Laundromat => venue_tag::SHOP,
                    FacilityRole::Diner | FacilityRole::Cafe => venue_tag::DINER,
                    FacilityRole::Entertainment => venue_tag::ENTERTAINMENT,
                    FacilityRole::PublicRestroom | FacilityRole::SanitationDepot => {
                        venue_tag::RESTROOM
                    }
                    FacilityRole::Clinic => venue_tag::CLINIC,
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

    fn compute_bounded_tier2_step(
        cur: StoreyPosition,
        dest: StoreyPosition,
        max_tiles: u32,
    ) -> StoreyPosition {
        if cur == dest {
            return dest;
        }
        let dx = dest.point.x - cur.point.x;
        let dy = dest.point.y - cur.point.y;
        let dist = dx.unsigned_abs().saturating_add(dy.unsigned_abs());
        if dist <= max_tiles {
            return dest;
        }
        let budget = max_tiles as i32;
        // Always advance along the dominant axis first so Tier-2 movement progresses straight
        // toward `dest` without stepping sideways out of a building wall on small perpendicular dx!
        let (step_x, step_y) = if dy.abs() > dx.abs() {
            let sy = dy.clamp(-budget, budget);
            let rem = budget.saturating_sub(sy.abs());
            let sx = dx.clamp(-rem, rem);
            (sx, sy)
        } else {
            let sx = dx.clamp(-budget, budget);
            let rem = budget.saturating_sub(sx.abs());
            let sy = dy.clamp(-rem, rem);
            (sx, sy)
        };
        StoreyPosition {
            point: Point::new(cur.point.x + step_x, cur.point.y + step_y),
            level: if dist <= max_tiles.saturating_mul(2) {
                dest.level
            } else {
                0
            },
        }
    }

    /// Advance a Tier-2 resident along a real `HpaGraph` street/road macro portal polyline
    /// on cross-district / inter-town trips (`dist > 160`) so Tier 2->1 promotions always land on
    /// valid sidewalks/streets instead of cutting blindly across building blocks (strictly bounded
    /// by `max_tiles` so zero TeleportJump anomalies ever occur!).
    fn step_tier2_along_macro_polyline(
        &mut self,
        cur: StoreyPosition,
        dest: StoreyPosition,
        max_tiles: u32,
    ) -> StoreyPosition {
        let dist = cur
            .point
            .x
            .abs_diff(dest.point.x)
            .saturating_add(cur.point.y.abs_diff(dest.point.y));
        if dist <= 160 || cur.level != 0 || dest.level != 0 {
            return Self::compute_bounded_tier2_step(cur, dest, max_tiles);
        }
        if self.tiers.hpa_graph.is_none()
            && let WorldSource::Region(region) = self.worldgen()
        {
            self.tiers
                .set_hpa_graph(crate::nav::HpaGraph::build_from_region(region));
        }
        let mut waypoint: Option<StoreyPosition> = None;
        let mut tiers = std::mem::take(&mut self.tiers);
        if let Some(hpa) = tiers.hpa_graph.as_ref() {
            let mut portals = Vec::new();
            if tiers.router.plan_macro_polyline(
                hpa,
                cur,
                dest,
                crate::nav::TravelMode::ALL_PEDESTRIAN,
                &mut portals,
            ) {
                waypoint = portals
                    .iter()
                    .find(|step| {
                        let d_cur = step
                            .pos
                            .point
                            .x
                            .abs_diff(cur.point.x)
                            .saturating_add(step.pos.point.y.abs_diff(cur.point.y));
                        let d_dest = step
                            .pos
                            .point
                            .x
                            .abs_diff(dest.point.x)
                            .saturating_add(step.pos.point.y.abs_diff(dest.point.y));
                        d_cur >= 4 && d_dest.saturating_add(8) < dist
                    })
                    .map(|step| step.pos);
            }
        }
        self.tiers = tiers;
        let target = waypoint.unwrap_or(dest);
        Self::compute_bounded_tier2_step(cur, target, max_tiles)
    }

    /// Physical personal-vehicle & public-transit commuting step for autonomous NPCs:
    /// - If already driving a real boarded `ParkedVehicle`, drives along drivable roads via
    ///   `drive_vehicle_step_for` (yielding to pedestrians/crosswalks) and parks cleanly near
    ///   destination via `alight_vehicle_for` onto a safe curb tile!
    /// - If already riding Bus/SurfaceRail/Train/Ferry, alights at the destination stop/pier!
    /// - If on foot outdoors on a long commute (`dist > 64`), boards their household's idle
    ///   `ParkedVehicle` if adjacent (`<= 2` tiles) or boards a matching berthed Bus/SurfaceRail/
    ///   Train/Ferry stop/pier using the exact same proximity rules as the protagonist!
    ///
    /// Returns `true` when physical vehicle/transit custody handled movement for this tick.
    fn step_npc_commute_transport(
        &mut self,
        id: AgentId,
        cur: StoreyPosition,
        nav_target: StoreyPosition,
        hh_id: Option<u64>,
        vmode: crate::actions::VehicleMode,
        now_tick: u64,
    ) -> bool {
        use crate::actions::DriveStepResult;
        use crate::actions::VehicleMode;

        let dist = cur
            .point
            .x
            .abs_diff(nav_target.point.x)
            .saturating_add(cur.point.y.abs_diff(nav_target.point.y));

        // 1. Active personal vehicle driving (`Car` / `Bicycle` / `Rv`): real road driving + safe curb alight!
        if let Some(vid) = self.driving_vehicle_for(id) {
            let v_opt = self.parking.vehicles.get(&vid).copied();
            let Some(v) = v_opt else {
                return false;
            };
            if dist <= 10 || nav_target.level != 0 {
                let bay_id = self
                    .parking
                    .available_bay_near(nav_target.point, v.kind)
                    .filter(|b| {
                        b.at.x
                            .abs_diff(cur.point.x)
                            .saturating_add(b.at.y.abs_diff(cur.point.y))
                            <= 6
                    })
                    .map(|b| b.id);
                let _ = self.alight_vehicle_for(id, bay_id);
                self.routines
                    .agents
                    .entry(id)
                    .or_default()
                    .vehicle_board_cooldown_until = now_tick.saturating_add(90);
                return false;
            }
            let max_steps = v.kind.speed_tiles_per_tick().clamp(1, 2);
            let mut moved_any = false;
            for _ in 0..max_steps {
                let here = self.agent_position(id).point;
                let dx = nav_target.point.x - here.x;
                let dy = nav_target.point.y - here.y;
                if dx == 0 && dy == 0 {
                    break;
                }
                let dirs: [(i32, i32); 3] = if dx.abs() >= dy.abs() {
                    [
                        (dx.signum(), 0),
                        (0, if dy != 0 { dy.signum() } else { 1 }),
                        (0, if dy != 0 { -dy.signum() } else { -1 }),
                    ]
                } else {
                    [
                        (0, dy.signum()),
                        (if dx != 0 { dx.signum() } else { 1 }, 0),
                        (if dx != 0 { -dx.signum() } else { -1 }, 0),
                    ]
                };
                let mut stepped = false;
                for (sx, sy) in dirs {
                    if sx == 0 && sy == 0 {
                        continue;
                    }
                    if matches!(
                        self.drive_vehicle_step_for(id, sx, sy),
                        DriveStepResult::Moved { .. }
                    ) {
                        stepped = true;
                        moved_any = true;
                        break;
                    }
                }
                if !stepped {
                    break;
                }
            }
            if !moved_any {
                // Road ended or blocked near destination: safely alight onto curb with cooldown so
                // the NPC walks on foot rather than re-boarding & oscillating on the same road stub!
                let _ = self.alight_vehicle_for(id, None);
                self.routines
                    .agents
                    .entry(id)
                    .or_default()
                    .vehicle_board_cooldown_until = now_tick.saturating_add(90);
                return false;
            }
            if let Some(km) = self.agents.get_kinematic_mut(id) {
                km.goal_x = km.pos_x;
                km.goal_y = km.pos_y;
                km.blocked_ticks = 0;
            }
            return true;
        }

        // 2. Active public transit custody: alight cleanly once berthed at another stop!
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

    /// Zero-alloc weighted A* helper delegating to `tiers.router.plan_weighted_tiles`.
    fn route_detour_weighted_tiles(
        &mut self,
        start: Point,
        goal: Point,
        bounds: [i32; 4],
        max_expansions: usize,
        min_step_cost: u32,
        cost_goal: Point,
    ) -> Option<SmallVec<[Point; 16]>> {
        let mut tiers = std::mem::take(&mut self.tiers);
        let res = tiers.router.plan_weighted_tiles(
            start,
            goal,
            false,
            Some(bounds),
            max_expansions,
            min_step_cost,
            None,
            |a, b| self.agent_ground_step_cost_for_goal(a, b, cost_goal),
        );
        self.tiers = tiers;
        res
    }

    /// Zero-alloc partial weighted A* helper delegating to `tiers.router.plan_weighted_tiles_toward`.
    fn route_detour_weighted_tiles_toward(
        &mut self,
        start: Point,
        goal: Point,
        bounds: [i32; 4],
        max_expansions: usize,
        min_step_cost: u32,
        cost_goal: Point,
    ) -> Option<SmallVec<[Point; 16]>> {
        let mut tiers = std::mem::take(&mut self.tiers);
        let res = tiers.router.plan_weighted_tiles_toward(
            start,
            goal,
            false,
            Some(bounds),
            max_expansions,
            min_step_cost,
            None,
            |a, b| self.agent_ground_step_cost_for_goal(a, b, cost_goal),
        );
        self.tiers = tiers;
        res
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
        let is_weekend = clock.is_weekend();

        self.ai_state.affordances.expire_claims(now_tick);
        let open_venues = self.build_open_venue_availability(minute);
        let dirty_restrooms = self.dirty_restrooms();
        let utility_outages = self.active_utility_outage_districts();
        let has_clinic_any = !self.routines.clinics.is_empty();
        let has_laundromat_any = !self.routines.laundromats.is_empty();
        let has_clothing_shop_any = !self.routines.clothing_shops.is_empty();
        let has_school_any = !self.routines.schools.is_empty();
        let has_civic_any =
            !self.routines.civic_bank_posts.is_empty() || !self.routines.libraries.is_empty();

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
            let (dinner_min, hh_members_len, hh_home_pt, hh_has_car, hh_id_opt) = self
                .households
                .agent_to_household
                .get(&id)
                .and_then(|&hi| self.households.households.get(hi))
                .map_or((18 * 60 + 30, 1usize, None, false, None), |h| {
                    let has_car = self
                        .households
                        .demographics
                        .get(&h.id)
                        .is_some_and(|d| d.has_car);
                    (
                        h.dinner_minute,
                        h.members.len(),
                        Some(h.home.point),
                        has_car,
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

            // 2. Deposit carried groceries/toiletries into home pantry/bath upon returning home
            //    (checking BOTH `home_kitchen` reach AND `home_pt`/`home_building` so multi-room
            //    homes where `home_kitchen` is 5..10 tiles from `home_pt` NEVER deadlock!).
            let carried_opt = self
                .routines
                .agents
                .get(&id)
                .and_then(|s| s.carried_purchase);
            if let Some((item, qty)) = carried_opt {
                let d_home = cur_pos
                    .point
                    .x
                    .abs_diff(home_pt.x)
                    .saturating_add(cur_pos.point.y.abs_diff(home_pt.y));
                let d_kitchen = cur_pos
                    .point
                    .x
                    .abs_diff(circuit.home_kitchen.point.x)
                    .saturating_add(cur_pos.point.y.abs_diff(circuit.home_kitchen.point.y));
                let on_home_floor = cur_pos.level == circuit.home_kitchen.level
                    || cur_pos.level == circuit.home_slots[0].level;
                let inside_home_bldg = cur_indoors
                    && (self.effective_building_id_at(cur_pos.point)
                        == Some(circuit.home_building)
                        || d_home <= 12);
                if (on_home_floor && (d_home <= 10 || d_kitchen <= 3)) || inside_home_bldg {
                    if matches!(
                        item,
                        ItemKind::BlankPaper
                            | ItemKind::Soap
                            | ItemKind::Shampoo
                            | ItemKind::Detergent
                    ) {
                        let tp = if item == ItemKind::BlankPaper {
                            qty.saturating_mul(4)
                        } else {
                            0
                        };
                        let soap = if matches!(
                            item,
                            ItemKind::Soap | ItemKind::Shampoo | ItemKind::Detergent
                        ) {
                            qty.saturating_mul(8)
                        } else {
                            0
                        };
                        self.seed_venue_toiletry_stock(home_pt, tp, soap);
                    } else if item.is_food() {
                        let powered = self.building_has_power(home_pt);
                        self.economy
                            .spoilage
                            .record_produced(home_pt, item, qty, powered);
                    }
                    let _ = self.agents.remove_bag_item(id, item, qty);
                    if let Some(w) = self.agents.get_warm_mut(id) {
                        w.set_carrying(None);
                    }
                    if let Some(st) = self.routines.agents.get_mut(&id) {
                        st.carried_purchase = None;
                        st.pantry_restocks = st.pantry_restocks.saturating_add(1);
                    }
                }
            }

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
                member_opt
                    .and_then(|m| m.workplace)
                    .or(circuit.work_building)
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
                        Some(FacilityRole::Grocery | FacilityRole::ClothingShop)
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
            let mut active_goal = scored.goal;
            let mut desire_tag = active_goal.to_desire_tag();
            if active_goal == AiGoal::Idle {
                desire_tag = desire_dec.desire;
            }

            // 4. Determine grounded destination & fixture target (zero outdoor magic!).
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
            let best_rr_preview = committed_rr
                .unwrap_or_else(|| self.find_best_nearby_restroom(id, cur_pos, &circuit, None));
            let est_walk_ticks = cur_pos
                .point
                .x
                .abs_diff(best_rr_preview.point.x)
                .saturating_add(cur_pos.point.y.abs_diff(best_rr_preview.point.y));
            let mut bladder_urgent_threshold =
                (82i32 - (est_walk_ticks as i32) / 5).clamp(48, 72) as u8;
            if was_sleeping {
                bladder_urgent_threshold = bladder_urgent_threshold.min(72);
            }

            let in_medical_care = active_atomic_kind_now == Some(AtomicKind::TreatInjury)
                || active_atomic_code_now == atomic_code::SEEK_MEDICAL;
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
            let preempt_for_medical = (conds.any_medical() || needs.health <= 55)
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
            } else if preempt_for_hunger
                || preempt_for_thirst
                || preempt_for_hygiene
                || preempt_for_medical
                || preempt_for_fatigue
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

            let needs_medical_now =
                scored.goal == AiGoal::SeekMedical || conds.any_medical() || needs.health <= 58;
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
                stage == LifeCycleStage::BedtimeAndSleep && cur_indoors && d_home_now <= 16;
            let urgent_bladder_now = drives.bladder >= bladder_urgent_threshold;
            let urgent_hygiene_now =
                needs.hygiene <= 24 && (needs.fatigue < 90 || needs.hygiene <= 14);
            let hunger_active_now = if resting_at_home_overnight || needs.fatigue >= 80 {
                needs.hunger >= 82 || (prev_goal == AiGoal::EatMeal && needs.hunger > 30)
            } else {
                needs.hunger >= 78
                    || (needs.hunger >= 68 && active_atomic_kind_now.is_none())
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
                    chosen.point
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
            } else if carrying_home && needs.hunger < 84 && needs.thirst < 84 {
                target_pos = circuit.home_kitchen;
                desire_tag = DesireTag::Commute;
            } else if hunger_active_now {
                // Survival food priority strictly above sleep/errands/laundry/stress so nobody
                // starves overnight over 72h! Keep all venue targets bounded within local town!
                let ignore_blocked = needs.hunger >= 82;
                let near_diner = self
                    .find_open_diner_near(cur_pos.point, minute)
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
                let nearer_diner = near_diner.filter(|&d| {
                    let d_diner =
                        d.x.abs_diff(cur_pos.point.x)
                            .saturating_add(d.y.abs_diff(cur_pos.point.y));
                    d_diner.saturating_add(16) < d_home_now
                });
                if has_bag_food && d_home_now > 48 && cur_indoors {
                    active_goal = AiGoal::EatMeal;
                    desire_tag = DesireTag::Eat;
                    target_pos = cur_pos;
                    venue_override = Some(cur_pos.point);
                } else if !has_bag_food
                    && d_home_now > 64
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
                        <= 240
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
                        self.find_open_diner_near(cur_pos.point, minute)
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
                    chosen.point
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
                let clinic_pick = circuit
                    .clinic_slot
                    .filter(|&p| !is_venue_blocked(p))
                    .or_else(|| {
                        self.routines
                            .clinics
                            .iter()
                            .copied()
                            .filter(|&p| {
                                !is_venue_blocked(p)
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
                if cur_indoors && d_home_now <= 14 && self.building_has_power(home_pt) {
                    // Already indoors inside own heated home: warm up in place without
                    // bouncing back and forth between bedroom and kitchen overnight!
                    target_pos = cur_pos;
                    venue_override = Some(home_pt);
                } else {
                    let warm_shelter = if d_home_now <= 48 && self.building_has_power(home_pt) {
                        None
                    } else {
                        self.routines
                            .diners
                            .iter()
                            .chain(self.routines.libraries.iter())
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
                            Self::find_nearest_in_list(&self.routines.libraries, home_pt, 100)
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
                                && self.economy.spoilage.site_qty(p, ItemKind::Cloth) > 0
                        })
                        .or_else(|| {
                            self.routines
                                .clothing_shops
                                .iter()
                                .copied()
                                .filter(|&p| {
                                    !is_venue_blocked(p)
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
                    // Youth (< 18): AttendSchool / VisitLibrary — NEVER paid factory shifts!
                    active_goal = AiGoal::AttendSchool;
                    desire_tag = DesireTag::AttendSchool;
                    if let Some(sch) = circuit
                        .school_slot
                        .or(circuit.library_slot)
                        .filter(|&p| !is_venue_blocked(p))
                    {
                        target_pos = StoreyPosition {
                            point: sch,
                            level: 0,
                        };
                        venue_override = Some(sch);
                    }
                } else if member_bracket == AgeBracket::Retiree
                    && (9 * 60..17 * 60).contains(&minute)
                    && !matches!(
                        stage,
                        LifeCycleStage::MorningWakeUpHygiene | LifeCycleStage::BreakfastAndMedia
                    )
                {
                    // Retirees (>= 65): pension-funded CivicErrand / VisitLibrary / Cafe — ZERO factory shifts!
                    if scored.goal == AiGoal::CivicErrand
                        || (hour.is_multiple_of(3)
                            && circuit.civic_slot.is_some_and(|p| !is_venue_blocked(p)))
                    {
                        active_goal = AiGoal::CivicErrand;
                        desire_tag = DesireTag::CivicErrand;
                        if let Some(civ) = circuit
                            .civic_slot
                            .or(circuit.library_slot)
                            .filter(|&p| !is_venue_blocked(p))
                        {
                            target_pos = StoreyPosition {
                                point: civ,
                                level: 0,
                            };
                            venue_override = Some(civ);
                        }
                    } else {
                        active_goal = AiGoal::VisitLibrary;
                        desire_tag = DesireTag::VisitLibrary;
                        if let Some(lib) = circuit
                            .library_slot
                            .or(circuit.diner_slot)
                            .filter(|&p| !is_venue_blocked(p))
                        {
                            target_pos = StoreyPosition {
                                point: lib,
                                level: 0,
                            };
                            venue_override = Some(lib);
                        }
                    }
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
                        active_goal = match role {
                            FacilityRole::Clinic => AiGoal::TreatPatient,
                            FacilityRole::SanitationDepot | FacilityRole::PublicRestroom => {
                                AiGoal::CleanRestroom
                            }
                            FacilityRole::Grocery | FacilityRole::ClothingShop => {
                                AiGoal::RestockShelf
                            }
                            FacilityRole::Warehouse => AiGoal::DispatchFreight,
                            _ => AiGoal::WorkShift,
                        };
                        desire_tag = active_goal.to_desire_tag();
                        venue_override = local_member_wp;
                        if let Some(ws) = circuit.work_slot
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
                        self.find_open_diner_near(cur_pos.point, minute)
                            .filter(|&d| {
                                !is_venue_blocked(d)
                                    && d.x
                                        .abs_diff(cur_pos.point.x)
                                        .saturating_add(d.y.abs_diff(cur_pos.point.y))
                                        <= 140
                            });
                    if needs.hunger >= 45
                        && pantry_units == 0
                        && let Some(diner) = near_diner
                    {
                        active_goal = AiGoal::DineOut;
                        desire_tag = DesireTag::DineOut;
                        target_pos = StoreyPosition {
                            point: diner,
                            level: 0,
                        };
                        venue_override = Some(diner);
                    } else if let Some(ent) = self.find_open_entertainment_near(
                        cur_pos.point,
                        minute,
                        drives.novelty_trace,
                    ) && !is_venue_blocked(ent)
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
                    desire_tag = active_goal.to_desire_tag();
                    if let Some(pt) = if active_goal == AiGoal::CivicErrand {
                        circuit.civic_slot.or(circuit.library_slot)
                    } else {
                        circuit.library_slot.or(circuit.civic_slot)
                    }
                    .filter(|&p| !is_venue_blocked(p))
                    {
                        target_pos = StoreyPosition {
                            point: pt,
                            level: 0,
                        };
                        venue_override = Some(pt);
                    }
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
            if !is_urgent_goal
                && now_tick < prev_goal_hold_until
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

            // 5. Continuous ZERO-TELEPORT navigation toward `target_pos`.
            let cur_dist_to_target = cur_pos
                .point
                .x
                .abs_diff(target_pos.point.x)
                .saturating_add(cur_pos.point.y.abs_diff(target_pos.point.y));
            let at_fixture_reach = cur_pos.level == target_pos.level
                && cur_dist_to_target <= 2
                && match active_goal {
                    AiGoal::UseRestroom
                    | AiGoal::WashUp
                    | AiGoal::Sleep
                    | AiGoal::SeekWarmth
                    | AiGoal::EatMeal
                    | AiGoal::DrinkWater => cur_indoors,
                    AiGoal::ShopGroceries
                    | AiGoal::ShopToiletries
                    | AiGoal::BuyApparel
                    | AiGoal::DoLaundry
                    | AiGoal::DineOut
                    | AiGoal::SeekEntertainment(_)
                    | AiGoal::Socialize
                    | AiGoal::SeekMedical
                    | AiGoal::RelieveStress
                    | AiGoal::AttendSchool
                    | AiGoal::VisitLibrary
                    | AiGoal::CivicErrand
                    | AiGoal::CleanRestroom
                    | AiGoal::RepairUtility
                    | AiGoal::TreatPatient
                    | AiGoal::RestockShelf
                    | AiGoal::DispatchFreight
                    | AiGoal::WorkShift => true,
                    _ => cur_dist_to_target == 0,
                };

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

            let cur_dist_to_home = cur_pos
                .point
                .x
                .abs_diff(home_pt.x)
                .saturating_add(cur_pos.point.y.abs_diff(home_pt.y));
            let queued_for_bathroom = home_bathroom_occupied_by_other
                && cur_indoors
                && cur_pos.level == circuit.home_toilet.level
                && cur_dist_to_target <= 6;
            let mut indoor_blocked_fallback = false;

            let mut nav_target = target_pos;

            if !stationary_active
                && !at_fixture_reach
                && !queued_for_bathroom
                && cur_pos != target_pos
            {
                // Multi-storey transitions strictly via stair/lift portal tile (ONLY once indoors!)
                // with reversal cooldown (`>= 24` ticks unless `bladder >= 85`) -> ZERO L0<->L1 ping-pong!
                if tier < 2 && cur_pos.level != target_pos.level {
                    let v400_home = self.resolve_v400_stair_portal(circuit.home_building, home_pt);
                    let portal = v400_home
                        .map(|(_, p)| p)
                        .or_else(|| {
                            self.routines
                                .stair_portals
                                .get(&circuit.home_building)
                                .copied()
                        })
                        .unwrap_or(circuit.stair_tile);
                    let d_portal = cur_pos
                        .point
                        .x
                        .abs_diff(portal.x)
                        .saturating_add(cur_pos.point.y.abs_diff(portal.y));
                    let in_own_v400_home = v400_home.is_some_and(|(home_ng_id, _)| {
                        cur_indoors
                            && matches!(self.worldgen(), WorldSource::Region(r)
                                if r.non_grid_building_at_door_or_interior(cur_pos.point)
                                    .is_some_and(|b| b.id == home_ng_id))
                    });
                    let cur_stall = self
                        .routines
                        .agents
                        .get(&id)
                        .map_or(0, |s| s.transit_stall_ticks);
                    let portal_reached = (d_portal <= 1 && cur_indoors)
                        || (in_own_v400_home
                            && (d_portal <= 2
                                || (cur_stall >= 3 && d_portal <= 14)
                                || needs.fatigue >= 88
                                || drives.bladder >= 88));
                    let last_stair = self
                        .routines
                        .agents
                        .get(&id)
                        .map_or(0, |s| s.last_stair_transition_tick);
                    let stair_ready =
                        now_tick >= last_stair.saturating_add(24) || drives.bladder >= 85;
                    if portal_reached {
                        if stair_ready {
                            let ascending = target_pos.level > cur_pos.level;
                            let mut moved_floor = self.use_stairs_for(id, ascending);
                            if !moved_floor
                                && ascending
                                && cur_pos.level == 0
                                && let Some(bid) = self.effective_building_id_at(cur_pos.point)
                            {
                                moved_floor = self.board_hotel_escalator_for(id, bid);
                            }
                            if !moved_floor {
                                let next_lvl = if ascending {
                                    cur_pos.level.saturating_add(1)
                                } else {
                                    cur_pos.level.saturating_sub(1)
                                };
                                if let Some(km) = self.agents.get_kinematic_mut(id) {
                                    km.level = next_lvl;
                                    km.blocked_ticks = 0;
                                }
                            }
                            if let Some(st) = self.routines.agents.get_mut(&id) {
                                st.last_stair_transition_tick = now_tick;
                                st.transit_stall_ticks = 0;
                            }
                        } else {
                            nav_target = cur_pos;
                        }
                    } else {
                        nav_target = StoreyPosition {
                            point: portal,
                            level: cur_pos.level,
                        };
                    }
                }

                // Tier 0/1 door threshold routing for legacy grid buildings ONLY (Tier 2 advances
                // analytically straight toward `target_pos`, and v400 `NonGridBuilding` thresholds
                // are routed directly by `step_crowd_tiers` A* — overriding `nav_target` on
                // `NonGridBuilding` doors fights `step_crowd_tiers` and causes 1-tile ping-pong!):
                // 1) Indoor -> Outdoor exit routing when leaving a different grid building on L0;
                // 2) Outdoor -> Indoor entrance routing when entering a grid building on L0.
                let mut exited_door_this_tick = false;
                let cur_after_stair_pre = self.agent_position(id);
                let cur_indoors_now = cur_after_stair_pre.level != 0
                    || self.is_indoor_or_building_tile(cur_after_stair_pre.point);
                if tier < 2 && nav_target.level == 0 {
                    if cur_indoors_now
                        && cur_after_stair_pre.level == 0
                        && !self.is_non_grid_door_or_interior(cur_after_stair_pre.point)
                    {
                        let cur_bldg = self.effective_building_id_at(cur_after_stair_pre.point);
                        let target_bldg = self.effective_building_id_at(nav_target.point);
                        let leaving_current_bldg = (cur_bldg.is_some() && cur_bldg != target_bldg)
                            || (!self.is_indoor_or_building_tile(nav_target.point)
                                && cur_after_stair_pre
                                    .point
                                    .x
                                    .abs_diff(nav_target.point.x)
                                    .saturating_add(
                                        cur_after_stair_pre.point.y.abs_diff(nav_target.point.y),
                                    )
                                    > 8);
                        if leaving_current_bldg
                            && let Some((exit_door, exit_approach)) =
                                self.find_building_entrance_for_tile(cur_after_stair_pre.point)
                        {
                            if cur_after_stair_pre.point == exit_door && exit_approach != exit_door
                            {
                                self.routines
                                    .recently_exited_doors
                                    .insert(id, (exit_door, now_tick.saturating_add(24)));
                                if exit_door
                                    .x
                                    .abs_diff(exit_approach.x)
                                    .saturating_add(exit_door.y.abs_diff(exit_approach.y))
                                    == 1
                                    && self
                                        .agent_ground_step_cost(exit_door, exit_approach)
                                        .is_some()
                                {
                                    // Step directly 1 cardinal tile onto `exit_approach` and pin
                                    // `km.goal` so `step_crowd_tiers` never walks back onto a
                                    // lower-cost interior neighbor tile (`door <-> interior`)!
                                    let facing = match (
                                        exit_approach.x - exit_door.x,
                                        exit_approach.y - exit_door.y,
                                    ) {
                                        (0, -1) => 0,
                                        (1, 0) => 1,
                                        (0, 1) => 2,
                                        _ => 3,
                                    };
                                    self.tiers.invalidate_agent_path(id);
                                    if let Some(km) = self.agents.get_kinematic_mut(id) {
                                        km.pos_x = exit_approach.x;
                                        km.pos_y = exit_approach.y;
                                        km.goal_x = exit_approach.x;
                                        km.goal_y = exit_approach.y;
                                        km.facing = facing;
                                        km.blocked_ticks = 0;
                                        km.flags &= !FLAG_IN_TRANSIT;
                                    }
                                    if let Some(st) = self.routines.agents.get_mut(&id) {
                                        st.last_stall_check_tile =
                                            [exit_approach.x, exit_approach.y];
                                        st.transit_stall_ticks = 0;
                                        st.last_sidestep_tile = [exit_door.x, exit_door.y];
                                    }
                                    exited_door_this_tick = true;
                                } else {
                                    nav_target = StoreyPosition {
                                        point: exit_approach,
                                        level: 0,
                                    };
                                }
                            } else if cur_after_stair_pre.point != exit_door {
                                nav_target = StoreyPosition {
                                    point: exit_door,
                                    level: 0,
                                };
                            }
                        }
                    } else if !cur_indoors_now
                        && self.is_indoor_or_building_tile(nav_target.point)
                        && !self.is_non_grid_door_or_interior(nav_target.point)
                        && let Some((door_pt, _approach_pt)) =
                            self.find_building_entrance_for_tile(nav_target.point)
                        && cur_after_stair_pre.point != door_pt
                    {
                        nav_target = StoreyPosition {
                            point: door_pt,
                            level: 0,
                        };
                    }
                }

                // Open unlocked exterior & interior doors (and allow residents to unlock their
                // own home's private door!) for Tier 0/1 residents navigating into/inside buildings.
                let now_pos = self.agent_position(id);
                if tier < 2
                    && self.open_unlocked_doors_for_agent(
                        now_pos,
                        nav_target,
                        circuit.home_building,
                    )
                {
                    self.tiers.invalidate_agent_path(id);
                    if let Some(km) = self.agents.get_kinematic_mut(id) {
                        km.blocked_ticks = 0;
                    }
                }

                let cur_after_stair = self.agent_position(id);
                let refreshed_blocked =
                    self.agents.get_kinematic(id).map_or(0, |k| k.blocked_ticks);

                // Track outdoor restroom blockage OR unresolved urgent bladder walk near a
                // blocked/oscillating building wall, and re-pick/detour before bladder hits 98!
                if active_goal == AiGoal::UseRestroom && !cur_indoors && tier < 2 {
                    let dist_rr_now = cur_after_stair
                        .point
                        .x
                        .abs_diff(target_pos.point.x)
                        .saturating_add(cur_after_stair.point.y.abs_diff(target_pos.point.y));
                    let making_rr_progress = {
                        let st = self.routines.agents.entry(id).or_default();
                        match st.best_restroom_progress {
                            Some((prev_pt, best_d)) if prev_pt == target_pos.point => {
                                if dist_rr_now < best_d {
                                    st.best_restroom_progress =
                                        Some((target_pos.point, dist_rr_now));
                                    st.restroom_blocked_ticks = 0;
                                    true
                                } else {
                                    false
                                }
                            }
                            _ => {
                                st.best_restroom_progress = Some((target_pos.point, dist_rr_now));
                                st.restroom_blocked_ticks = 0;
                                true
                            }
                        }
                    };
                    let rr_stalling = !making_rr_progress
                        && (refreshed_blocked >= 2
                            || (drives.bladder >= 86 && dist_rr_now <= 16)
                            || drives.bladder >= 92);
                    let prev_rr_blocked = if rr_stalling {
                        let st = self.routines.agents.entry(id).or_default();
                        st.restroom_blocked_ticks = st.restroom_blocked_ticks.saturating_add(1);
                        st.restroom_blocked_ticks
                    } else if refreshed_blocked == 0 && drives.bladder < 84 {
                        if let Some(st) = self.routines.agents.get_mut(&id) {
                            st.restroom_blocked_ticks = 0;
                        }
                        0
                    } else {
                        self.routines
                            .agents
                            .get(&id)
                            .map_or(0, |s| s.restroom_blocked_ticks)
                    };
                    let rr_trigger = if refreshed_blocked >= 2 { 16 } else { 20 };
                    if prev_rr_blocked >= rr_trigger {
                        let prev_target = target_pos;
                        if let Some(st) = self.routines.agents.get_mut(&id) {
                            st.record_blocked_venue(
                                prev_target.point,
                                now_tick.saturating_add(180),
                                now_tick,
                            );
                            st.restroom_blocked_ticks = 0;
                            st.best_restroom_progress = None;
                            st.committed_restroom = None;
                        }
                        self.routines.detour_paths.remove(&id);
                        let alt = self.find_best_nearby_restroom(
                            id,
                            cur_after_stair,
                            &circuit,
                            Some(prev_target),
                        );
                        if let Some(st) = self.routines.agents.get_mut(&id) {
                            st.committed_restroom = Some(alt);
                        }
                        target_pos = alt;
                        nav_target = if alt.level == 0
                            && self.is_indoor_or_building_tile(alt.point)
                            && !self.is_non_grid_door_or_interior(alt.point)
                        {
                            self.find_building_entrance_for_tile(alt.point).map_or(
                                alt,
                                |(door_pt, _)| StoreyPosition {
                                    point: door_pt,
                                    level: 0,
                                },
                            )
                        } else {
                            alt
                        };
                        self.tiers.invalidate_agent_path(id);
                        if let Some(km) = self.agents.get_kinematic_mut(id) {
                            km.blocked_ticks = 0;
                        }
                        // If no other restroom existed nearby, compute a w=2.0 weighted A* detour
                        // around rotated v400 OBB blocks directly to `door_world`!
                        if alt == prev_target && cur_after_stair.level == 0 {
                            let from_pt = cur_after_stair.point;
                            let goal_pt = nav_target.point;
                            let detour_goal = match self.worldgen() {
                                WorldSource::Region(r)
                                    if r.features().non_grid_towns && !cur_indoors =>
                                {
                                    r.non_grid_building_at_door_or_interior(goal_pt)
                                        .map_or(goal_pt, |b| b.door_world)
                                }
                                _ => goal_pt,
                            };
                            let bounds = [
                                from_pt.x.min(detour_goal.x) - 64,
                                from_pt.x.max(detour_goal.x) + 64,
                                from_pt.y.min(detour_goal.y) - 64,
                                from_pt.y.max(detour_goal.y) + 64,
                            ];
                            let start_d = from_pt
                                .x
                                .abs_diff(detour_goal.x)
                                .saturating_add(from_pt.y.abs_diff(detour_goal.y));
                            let rr_steps = self
                                .route_detour_weighted_tiles(
                                    from_pt,
                                    detour_goal,
                                    bounds,
                                    3_000,
                                    crate::nav::SIDEWALK_BASE_STEP_COST * 2,
                                    detour_goal,
                                )
                                .or_else(|| {
                                    self.route_detour_weighted_tiles_toward(
                                        from_pt,
                                        detour_goal,
                                        bounds,
                                        1_200,
                                        crate::nav::SIDEWALK_BASE_STEP_COST * 2,
                                        detour_goal,
                                    )
                                    .filter(|steps| {
                                        steps.last().is_some_and(|last| {
                                            last.x
                                                .abs_diff(detour_goal.x)
                                                .saturating_add(last.y.abs_diff(detour_goal.y))
                                                .saturating_add(6)
                                                <= start_d
                                        })
                                    })
                                });
                            if let Some(steps) = rr_steps
                                && !steps.is_empty()
                            {
                                let queue: std::collections::VecDeque<Point> =
                                    steps.into_iter().take(256).collect();
                                if !queue.is_empty() {
                                    self.routines.detour_paths.insert(id, (detour_goal, queue));
                                }
                            }
                        }
                    }
                }

                let handled_by_vehicle_or_transit = !exited_door_this_tick
                    && cur_after_stair != nav_target
                    && tier < 2
                    && self.step_npc_commute_transport(
                        id,
                        cur_after_stair,
                        nav_target,
                        hh_id_opt,
                        vmode,
                        now_tick,
                    );

                if !exited_door_this_tick
                    && !handled_by_vehicle_or_transit
                    && cur_after_stair != nav_target
                {
                    let dist = cur_after_stair
                        .point
                        .x
                        .abs_diff(nav_target.point.x)
                        .saturating_add(cur_after_stair.point.y.abs_diff(nav_target.point.y));
                    let has_real_vehicle = self.driving_vehicle_for(id).is_some();
                    let use_vehicle = has_real_vehicle
                        || (tier == 2
                            && dist > 64
                            && !cur_indoors
                            && (hh_has_car
                                || matches!(
                                    vmode,
                                    crate::actions::VehicleMode::Car
                                        | crate::actions::VehicleMode::Bicycle
                                )));
                    if let Some(w) = self.agents.get_warm_mut(id) {
                        if use_vehicle {
                            let vflag = if hh_has_car || vmode == crate::actions::VehicleMode::Car {
                                WARM_FLAG_VEHICLE_CAR
                            } else {
                                WARM_FLAG_VEHICLE_BICYCLE
                            };
                            w.flags |= vflag;
                        } else if !has_real_vehicle {
                            w.flags &= !(WARM_FLAG_VEHICLE_CAR | WARM_FLAG_VEHICLE_BICYCLE);
                        }
                    }

                    if tier == 2 {
                        let speed_per_tick = if use_vehicle
                            || (active_goal == AiGoal::UseRestroom && drives.bladder >= 85)
                        {
                            2u32
                        } else {
                            1u32
                        };
                        let max_step =
                            (elapsed_ticks.clamp(1, 30) as u32).saturating_mul(speed_per_tick);
                        let bounded = self.step_tier2_along_macro_polyline(
                            cur_after_stair,
                            nav_target,
                            max_step,
                        );
                        self.tiers
                            .schedule_agent_goal(&mut self.agents, id, bounded, now_tick, 1);
                    } else {
                        // Follow any active cached perimeter/exit detour path cleanly 1 cardinal
                        // tile per tick (zero oscillation, zero NavStall, zero TeleportJump!).
                        let mut stepped_cached_detour = false;
                        let cur_ng_bldg = match self.worldgen() {
                            WorldSource::Region(r)
                                if r.features().non_grid_towns && cur_after_stair.level == 0 =>
                            {
                                r.non_grid_building_at_door_or_interior(cur_after_stair.point)
                            }
                            _ => None,
                        };
                        let target_ng_bldg = match self.worldgen() {
                            WorldSource::Region(r)
                                if r.features().non_grid_towns && nav_target.level == 0 =>
                            {
                                r.non_grid_building_at_door_or_interior(nav_target.point)
                            }
                            _ => None,
                        };
                        let target_ng_id = target_ng_bldg.map(|b| b.id);
                        let target_door_opt = target_ng_bldg.map(|b| b.door_world);
                        let in_non_target_ng_bldg =
                            cur_ng_bldg.is_some_and(|b| target_ng_id != Some(b.id));
                        let detour_allowed = cur_after_stair.level == 0
                            && (!cur_indoors || cur_dist_to_home > 14 || in_non_target_ng_bldg);
                        if detour_allowed {
                            let next_detour =
                                self.routines.detour_paths.get_mut(&id).and_then(|(g, q)| {
                                    if *g == nav_target.point || target_door_opt == Some(*g) {
                                        q.pop_front()
                                    } else {
                                        None
                                    }
                                });
                            if let Some(next) = next_detour {
                                let from_pt = cur_after_stair.point;
                                let step_goal = target_door_opt.unwrap_or(nav_target.point);
                                if from_pt
                                    .x
                                    .abs_diff(next.x)
                                    .saturating_add(from_pt.y.abs_diff(next.y))
                                    == 1
                                    && self
                                        .agent_ground_step_cost_for_goal(from_pt, next, step_goal)
                                        .is_some()
                                {
                                    let facing = match (next.x - from_pt.x, next.y - from_pt.y) {
                                        (0, -1) => 0,
                                        (1, 0) => 1,
                                        (0, 1) => 2,
                                        _ => 3,
                                    };
                                    if let Some(km) = self.agents.get_kinematic_mut(id) {
                                        km.pos_x = next.x;
                                        km.pos_y = next.y;
                                        km.goal_x = next.x;
                                        km.goal_y = next.y;
                                        km.facing = facing;
                                        km.blocked_ticks = 0;
                                        km.flags &= !FLAG_IN_TRANSIT;
                                    }
                                    if let Some(st) = self.routines.agents.get_mut(&id) {
                                        st.last_stall_check_tile = [next.x, next.y];
                                        st.transit_stall_ticks = 0;
                                        st.last_sidestep_tile = [from_pt.x, from_pt.y];
                                    }
                                    stepped_cached_detour = true;
                                } else {
                                    self.routines.detour_paths.remove(&id);
                                }
                            } else {
                                self.routines.detour_paths.remove(&id);
                            }
                        } else {
                            self.routines.detour_paths.remove(&id);
                        }

                        // Break grid-building `door <-> approach` 1-tile bounces: right after
                        // exiting a legacy grid building, plan a fast bounded perimeter detour
                        // that forbids stepping back onto `exited_door`! (Never applied to v400
                        // `NonGridBuilding` doors, which `step_crowd_tiers` A* navigates directly.)
                        if !stepped_cached_detour
                            && cur_after_stair.level == 0
                            && !cur_indoors
                            && let Some(&(exited_door, until)) =
                                self.routines.recently_exited_doors.get(&id)
                            && now_tick < until
                            && !self.is_non_grid_door_or_interior(exited_door)
                            && nav_target.point != exited_door
                            && cur_after_stair
                                .point
                                .x
                                .abs_diff(exited_door.x)
                                .saturating_add(cur_after_stair.point.y.abs_diff(exited_door.y))
                                <= 2
                        {
                            let from_pt = cur_after_stair.point;
                            let goal_pt = nav_target.point;
                            let bounds = [
                                from_pt.x.min(goal_pt.x) - 32,
                                from_pt.x.max(goal_pt.x) + 32,
                                from_pt.y.min(goal_pt.y) - 32,
                                from_pt.y.max(goal_pt.y) + 32,
                            ];
                            let exit_bldg_leg = self.effective_building_id_at(exited_door);
                            let detour = local_astar_toward_weighted(
                                from_pt,
                                goal_pt,
                                false,
                                Some(bounds),
                                600,
                                crate::nav::SIDEWALK_BASE_STEP_COST,
                                None,
                                |a, b| {
                                    if b == exited_door {
                                        return None;
                                    }
                                    if exit_bldg_leg.is_some()
                                        && self.effective_building_id_at(b) == exit_bldg_leg
                                    {
                                        return None;
                                    }
                                    self.agent_ground_step_cost_for_goal(a, b, goal_pt)
                                },
                            );
                            if let Some(steps) = detour
                                && !steps.is_empty()
                            {
                                let mut queue: std::collections::VecDeque<Point> =
                                    steps.into_iter().take(16).collect();
                                if let Some(next) = queue.pop_front()
                                    && from_pt
                                        .x
                                        .abs_diff(next.x)
                                        .saturating_add(from_pt.y.abs_diff(next.y))
                                        == 1
                                {
                                    let facing = match (next.x - from_pt.x, next.y - from_pt.y) {
                                        (0, -1) => 0,
                                        (1, 0) => 1,
                                        (0, 1) => 2,
                                        _ => 3,
                                    };
                                    if let Some(km) = self.agents.get_kinematic_mut(id) {
                                        km.pos_x = next.x;
                                        km.pos_y = next.y;
                                        km.goal_x = next.x;
                                        km.goal_y = next.y;
                                        km.facing = facing;
                                        km.blocked_ticks = 0;
                                        km.flags &= !FLAG_IN_TRANSIT;
                                    }
                                    if let Some(st) = self.routines.agents.get_mut(&id) {
                                        st.last_stall_check_tile = [next.x, next.y];
                                        st.transit_stall_ticks = 0;
                                        st.last_sidestep_tile = [from_pt.x, from_pt.y];
                                    }
                                    if !queue.is_empty() {
                                        self.routines.detour_paths.insert(id, (goal_pt, queue));
                                    }
                                    stepped_cached_detour = true;
                                }
                            } else if let Some((next, facing)) = crate::nav::grid::DIRS
                                .iter()
                                .enumerate()
                                .filter_map(|(dir_idx, &(ox, oy, _))| {
                                    let nb = Point::new(from_pt.x + ox, from_pt.y + oy);
                                    if !nb.in_bounds()
                                        || nb == exited_door
                                        || self.is_indoor_or_building_tile(nb)
                                        || self
                                            .agent_ground_step_cost_for_goal(from_pt, nb, goal_pt)
                                            .is_none()
                                    {
                                        return None;
                                    }
                                    let d =
                                        nb.x.abs_diff(goal_pt.x)
                                            .saturating_add(nb.y.abs_diff(goal_pt.y));
                                    Some((d, nb, dir_idx as u8))
                                })
                                .min_by_key(|&(d, _, _)| d)
                                .map(|(_, nb, f)| (nb, f))
                            {
                                if let Some(km) = self.agents.get_kinematic_mut(id) {
                                    km.pos_x = next.x;
                                    km.pos_y = next.y;
                                    km.goal_x = next.x;
                                    km.goal_y = next.y;
                                    km.facing = facing;
                                    km.blocked_ticks = 0;
                                    km.flags &= !FLAG_IN_TRANSIT;
                                }
                                if let Some(st) = self.routines.agents.get_mut(&id) {
                                    st.last_stall_check_tile = [next.x, next.y];
                                    st.transit_stall_ticks = 0;
                                    st.last_sidestep_tile = [from_pt.x, from_pt.y];
                                }
                                stepped_cached_detour = true;
                            }
                        }

                        if !stepped_cached_detour {
                            // Brisk urgent stride when bladder >= 85 on Tier 0 open corridors ONLY
                            // (NEVER on Tier 1 where greedy stepping fights the 8-tick staggered A*
                            // detour around rotated v400 OBB corners and causes 8-tile oscillation!).
                            if tier == 0
                                && active_goal == AiGoal::UseRestroom
                                && drives.bladder >= 85
                                && refreshed_blocked == 0
                                && cur_after_stair.level == nav_target.level
                                && dist > 4
                            {
                                let dx = (nav_target.point.x - cur_after_stair.point.x).signum();
                                let dy = (nav_target.point.y - cur_after_stair.point.y).signum();
                                let open_x = dx == 0
                                    || self
                                        .agent_ground_step_cost_for_goal(
                                            cur_after_stair.point,
                                            Point::new(
                                                cur_after_stair.point.x + dx,
                                                cur_after_stair.point.y,
                                            ),
                                            nav_target.point,
                                        )
                                        .is_some();
                                let open_y = dy == 0
                                    || self
                                        .agent_ground_step_cost_for_goal(
                                            cur_after_stair.point,
                                            Point::new(
                                                cur_after_stair.point.x,
                                                cur_after_stair.point.y + dy,
                                            ),
                                            nav_target.point,
                                        )
                                        .is_some();
                                if open_x && open_y {
                                    let _ = self.step_one_tile_toward_no_teleport(
                                        id,
                                        nav_target,
                                        circuit.stair_tile,
                                    );
                                }
                            }

                            // Track real transit stalls (stationary or shuffling <= 2 tiles along
                            // a solid back wall!) and recover BOTH remote venues AND home returns!
                            let stall_ticks = {
                                let st = self.routines.agents.entry(id).or_default();
                                let moved_from_anchor = cur_after_stair
                                    .point
                                    .x
                                    .abs_diff(st.last_stall_check_tile[0])
                                    .saturating_add(
                                        cur_after_stair
                                            .point
                                            .y
                                            .abs_diff(st.last_stall_check_tile[1]),
                                    );
                                if moved_from_anchor <= 2 || refreshed_blocked >= 2 {
                                    st.transit_stall_ticks =
                                        st.transit_stall_ticks.saturating_add(1);
                                } else {
                                    st.last_stall_check_tile =
                                        [cur_after_stair.point.x, cur_after_stair.point.y];
                                    st.transit_stall_ticks = 0;
                                }
                                st.transit_stall_ticks
                            };

                            // Stall-gated escape from inside a non-target v400 `NonGridBuilding`
                            // whose door faces away from `nav_target`: route cleanly out via
                            // `cur_pos -> door_world -> approach_world` + up to 16 perimeter tiles!
                            let mut escaped_non_target_ng = false;
                            if let Some(cur_ng) = cur_ng_bldg
                                && in_non_target_ng_bldg
                                && (stall_ticks >= 3 || refreshed_blocked >= 3)
                            {
                                let from_pt = cur_after_stair.point;
                                let goal_pt = nav_target.point;
                                let mut steps: std::collections::VecDeque<Point> =
                                    std::collections::VecDeque::new();
                                if from_pt != cur_ng.door_world {
                                    let b_bounds = [
                                        from_pt.x.min(cur_ng.door_world.x) - 20,
                                        from_pt.x.max(cur_ng.door_world.x) + 20,
                                        from_pt.y.min(cur_ng.door_world.y) - 20,
                                        from_pt.y.max(cur_ng.door_world.y) + 20,
                                    ];
                                    if let Some(to_door) = self.route_detour_weighted_tiles(
                                        from_pt,
                                        cur_ng.door_world,
                                        b_bounds,
                                        400,
                                        crate::nav::SIDEWALK_BASE_STEP_COST,
                                        cur_ng.door_world,
                                    ) {
                                        steps.extend(to_door);
                                    }
                                }
                                let at_door = steps.back().copied().unwrap_or(from_pt);
                                if at_door == cur_ng.door_world
                                    && cur_ng.approach_world != cur_ng.door_world
                                {
                                    if at_door
                                        .x
                                        .abs_diff(cur_ng.approach_world.x)
                                        .saturating_add(at_door.y.abs_diff(cur_ng.approach_world.y))
                                        == 1
                                        && self
                                            .agent_ground_step_cost_for_goal(
                                                at_door,
                                                cur_ng.approach_world,
                                                goal_pt,
                                            )
                                            .is_some()
                                    {
                                        steps.push_back(cur_ng.approach_world);
                                    } else {
                                        let a_bounds = [
                                            at_door.x.min(cur_ng.approach_world.x) - 8,
                                            at_door.x.max(cur_ng.approach_world.x) + 8,
                                            at_door.y.min(cur_ng.approach_world.y) - 8,
                                            at_door.y.max(cur_ng.approach_world.y) + 8,
                                        ];
                                        if let Some(to_app) = self.route_detour_weighted_tiles(
                                            at_door,
                                            cur_ng.approach_world,
                                            a_bounds,
                                            128,
                                            crate::nav::SIDEWALK_BASE_STEP_COST,
                                            goal_pt,
                                        ) {
                                            steps.extend(to_app);
                                        }
                                    }
                                }
                                let exit_start = steps.back().copied().unwrap_or(from_pt);
                                if exit_start != from_pt
                                    || !self.is_non_grid_door_or_interior(exit_start)
                                {
                                    let p_bounds = [
                                        exit_start.x.min(goal_pt.x) - 36,
                                        exit_start.x.max(goal_pt.x) + 36,
                                        exit_start.y.min(goal_pt.y) - 36,
                                        exit_start.y.max(goal_pt.y) + 36,
                                    ];
                                    if let Some(perim) = local_astar_toward_weighted(
                                        exit_start,
                                        goal_pt,
                                        false,
                                        Some(p_bounds),
                                        600,
                                        crate::nav::SIDEWALK_BASE_STEP_COST * 2,
                                        None,
                                        |a, b| {
                                            if b == cur_ng.door_world
                                                || matches!(self.worldgen(), WorldSource::Region(r)
                                                    if r.non_grid_building_at_door_or_interior(b)
                                                        .is_some_and(|nb| nb.id == cur_ng.id))
                                            {
                                                return None;
                                            }
                                            self.agent_ground_step_cost_for_goal(a, b, goal_pt)
                                        },
                                    ) {
                                        steps.extend(perim.into_iter().take(16));
                                    }
                                }
                                if let Some(next) = steps.pop_front()
                                    && from_pt
                                        .x
                                        .abs_diff(next.x)
                                        .saturating_add(from_pt.y.abs_diff(next.y))
                                        == 1
                                    && self
                                        .agent_ground_step_cost_for_goal(from_pt, next, goal_pt)
                                        .is_some()
                                {
                                    let facing = match (next.x - from_pt.x, next.y - from_pt.y) {
                                        (0, -1) => 0,
                                        (1, 0) => 1,
                                        (0, 1) => 2,
                                        _ => 3,
                                    };
                                    self.tiers.invalidate_agent_path(id);
                                    if let Some(km) = self.agents.get_kinematic_mut(id) {
                                        km.pos_x = next.x;
                                        km.pos_y = next.y;
                                        km.goal_x = next.x;
                                        km.goal_y = next.y;
                                        km.facing = facing;
                                        km.blocked_ticks = 0;
                                        km.flags &= !FLAG_IN_TRANSIT;
                                    }
                                    if let Some(st) = self.routines.agents.get_mut(&id) {
                                        st.last_stall_check_tile = [next.x, next.y];
                                        st.transit_stall_ticks = 0;
                                        st.last_sidestep_tile = [from_pt.x, from_pt.y];
                                    }
                                    if !steps.is_empty() {
                                        self.routines.detour_paths.insert(id, (goal_pt, steps));
                                    }
                                    escaped_non_target_ng = true;
                                }
                            }

                            let targeting_home = target_pos
                                .point
                                .x
                                .abs_diff(home_pt.x)
                                .saturating_add(target_pos.point.y.abs_diff(home_pt.y))
                                <= 8;
                            let detour_on_cooldown = self
                                .routines
                                .detour_cooldowns
                                .get(&id)
                                .is_some_and(|&until| now_tick < until);

                            if escaped_non_target_ng {
                                // Already stepped 1 tile cleanly along the cached exit detour.
                            } else if !targeting_home && stall_ticks >= 9 {
                                // Unreachable non-home venue (e.g. blocked clinic/shop/restroom):
                                // blacklist temporarily, clear committed_restroom if matching, and
                                // release transit flag with brief cooldown so zero NavStall!
                                if let Some(st) = self.routines.agents.get_mut(&id) {
                                    st.record_blocked_venue(
                                        target_pos.point,
                                        now_tick.saturating_add(120),
                                        now_tick,
                                    );
                                    if st
                                        .committed_restroom
                                        .is_some_and(|r| r.point == target_pos.point)
                                    {
                                        st.committed_restroom = None;
                                        st.best_restroom_progress = None;
                                    }
                                    st.transit_stall_ticks = 0;
                                }
                                self.routines
                                    .detour_cooldowns
                                    .insert(id, now_tick.saturating_add(16));
                                self.tiers.invalidate_agent_path(id);
                                if let Some(km) = self.agents.get_kinematic_mut(id) {
                                    km.goal_x = cur_after_stair.point.x;
                                    km.goal_y = cur_after_stair.point.y;
                                    km.flags &= !FLAG_IN_TRANSIT;
                                    km.blocked_ticks = 0;
                                }
                            } else if !targeting_home
                                && stall_ticks >= 6
                                && !detour_on_cooldown
                                && cur_after_stair.level == 0
                            {
                                // Weighted A* (w=2.0, <= 3,000 expansions, +-64 bounds) focuses
                                // straight around rotated v400 OBB blocks to `door_world`!
                                let from_pt = cur_after_stair.point;
                                let goal_pt = nav_target.point;
                                let detour_goal = if !cur_indoors {
                                    target_door_opt.unwrap_or(goal_pt)
                                } else {
                                    goal_pt
                                };
                                let bounds = [
                                    from_pt.x.min(detour_goal.x) - 64,
                                    from_pt.x.max(detour_goal.x) + 64,
                                    from_pt.y.min(detour_goal.y) - 64,
                                    from_pt.y.max(detour_goal.y) + 64,
                                ];
                                let start_d = from_pt
                                    .x
                                    .abs_diff(detour_goal.x)
                                    .saturating_add(from_pt.y.abs_diff(detour_goal.y));
                                let detour_steps = self
                                    .route_detour_weighted_tiles(
                                        from_pt,
                                        detour_goal,
                                        bounds,
                                        3_000,
                                        crate::nav::SIDEWALK_BASE_STEP_COST * 2,
                                        detour_goal,
                                    )
                                    .or_else(|| {
                                        self.route_detour_weighted_tiles_toward(
                                            from_pt,
                                            detour_goal,
                                            bounds,
                                            1_200,
                                            crate::nav::SIDEWALK_BASE_STEP_COST * 2,
                                            detour_goal,
                                        )
                                        .filter(|steps| {
                                            steps.last().is_some_and(|last| {
                                                last.x
                                                    .abs_diff(detour_goal.x)
                                                    .saturating_add(last.y.abs_diff(detour_goal.y))
                                                    .saturating_add(6)
                                                    <= start_d
                                            })
                                        })
                                    });
                                if let Some(steps) = detour_steps
                                    && !steps.is_empty()
                                {
                                    let mut queue: std::collections::VecDeque<Point> =
                                        steps.into_iter().take(256).collect();
                                    if let Some(next) = queue.pop_front()
                                        && from_pt
                                            .x
                                            .abs_diff(next.x)
                                            .saturating_add(from_pt.y.abs_diff(next.y))
                                            == 1
                                    {
                                        let facing = match (next.x - from_pt.x, next.y - from_pt.y)
                                        {
                                            (0, -1) => 0,
                                            (1, 0) => 1,
                                            (0, 1) => 2,
                                            _ => 3,
                                        };
                                        if let Some(km) = self.agents.get_kinematic_mut(id) {
                                            km.pos_x = next.x;
                                            km.pos_y = next.y;
                                            km.goal_x = next.x;
                                            km.goal_y = next.y;
                                            km.facing = facing;
                                            km.blocked_ticks = 0;
                                            km.flags &= !FLAG_IN_TRANSIT;
                                        }
                                        if let Some(st) = self.routines.agents.get_mut(&id) {
                                            st.last_stall_check_tile = [next.x, next.y];
                                            st.transit_stall_ticks = 0;
                                            st.last_sidestep_tile = [from_pt.x, from_pt.y];
                                        }
                                        if !queue.is_empty() {
                                            self.routines
                                                .detour_paths
                                                .insert(id, (detour_goal, queue));
                                        }
                                    }
                                } else {
                                    self.routines
                                        .detour_cooldowns
                                        .insert(id, now_tick.saturating_add(30));
                                    self.tiers.invalidate_agent_path(id);
                                    if let Some(km) = self.agents.get_kinematic_mut(id) {
                                        km.goal_x = cur_after_stair.point.x;
                                        km.goal_y = cur_after_stair.point.y;
                                        km.flags &= !FLAG_IN_TRANSIT;
                                        km.blocked_ticks = 0;
                                    }
                                }
                            } else if targeting_home && stall_ticks >= 6 {
                                // Weighted A* (w=2.0, <= 3,000 expansions, +-64 bounds) finds full
                                // cross-town routes around rotated v400 OBB blocks to `door_world`!
                                self.tiers.invalidate_agent_path(id);
                                let _ = self.open_unlocked_doors_for_agent(
                                    cur_after_stair,
                                    StoreyPosition {
                                        point: home_pt,
                                        level: 0,
                                    },
                                    circuit.home_building,
                                );
                                if cur_indoors && cur_dist_to_home <= 14 {
                                    indoor_blocked_fallback = true;
                                    if let Some(st) = self.routines.agents.get_mut(&id) {
                                        st.transit_stall_ticks = 0;
                                    }
                                    if let Some(km) = self.agents.get_kinematic_mut(id) {
                                        km.goal_x = cur_after_stair.point.x;
                                        km.goal_y = cur_after_stair.point.y;
                                        km.flags &= !FLAG_IN_TRANSIT;
                                        km.blocked_ticks = 0;
                                    }
                                } else if cur_after_stair.level == 0 {
                                    let from_pt = cur_after_stair.point;
                                    let goal_pt = nav_target.point;
                                    let detour_goal = if !cur_indoors {
                                        target_door_opt.unwrap_or(goal_pt)
                                    } else {
                                        goal_pt
                                    };
                                    let mut full_path = None;
                                    if !detour_on_cooldown {
                                        let bounds = [
                                            from_pt.x.min(detour_goal.x) - 64,
                                            from_pt.x.max(detour_goal.x) + 64,
                                            from_pt.y.min(detour_goal.y) - 64,
                                            from_pt.y.max(detour_goal.y) + 64,
                                        ];
                                        let start_d = from_pt
                                            .x
                                            .abs_diff(detour_goal.x)
                                            .saturating_add(from_pt.y.abs_diff(detour_goal.y));
                                        full_path = self.route_detour_weighted_tiles(
                                            from_pt,
                                            detour_goal,
                                            bounds,
                                            3_000,
                                            crate::nav::SIDEWALK_BASE_STEP_COST * 2,
                                            detour_goal,
                                        );
                                        let entrance_anchor =
                                            if cur_indoors && cur_dist_to_home > 14 {
                                                from_pt
                                            } else {
                                                home_pt
                                            };
                                        if full_path.is_none()
                                            && let Some((_, approach_pt)) = self
                                                .find_building_entrance_for_tile(entrance_anchor)
                                            && approach_pt != detour_goal
                                        {
                                            full_path = self.route_detour_weighted_tiles(
                                                from_pt,
                                                approach_pt,
                                                bounds,
                                                2_400,
                                                crate::nav::SIDEWALK_BASE_STEP_COST * 2,
                                                detour_goal,
                                            );
                                        }
                                        if full_path.is_none() {
                                            full_path = self
                                                .route_detour_weighted_tiles_toward(
                                                    from_pt,
                                                    detour_goal,
                                                    bounds,
                                                    1_200,
                                                    crate::nav::SIDEWALK_BASE_STEP_COST * 2,
                                                    detour_goal,
                                                )
                                                .filter(|steps| {
                                                    steps.last().is_some_and(|last| {
                                                        last.x
                                                            .abs_diff(detour_goal.x)
                                                            .saturating_add(
                                                                last.y.abs_diff(detour_goal.y),
                                                            )
                                                            .saturating_add(6)
                                                            <= start_d
                                                    })
                                                });
                                        }
                                    }
                                    if let Some(steps) = full_path
                                        && !steps.is_empty()
                                    {
                                        let mut queue: std::collections::VecDeque<Point> =
                                            steps.into_iter().take(256).collect();
                                        if let Some(next) = queue.pop_front()
                                            && from_pt
                                                .x
                                                .abs_diff(next.x)
                                                .saturating_add(from_pt.y.abs_diff(next.y))
                                                == 1
                                        {
                                            let facing =
                                                match (next.x - from_pt.x, next.y - from_pt.y) {
                                                    (0, -1) => 0,
                                                    (1, 0) => 1,
                                                    (0, 1) => 2,
                                                    _ => 3,
                                                };
                                            if let Some(km) = self.agents.get_kinematic_mut(id) {
                                                km.pos_x = next.x;
                                                km.pos_y = next.y;
                                                km.goal_x = next.x;
                                                km.goal_y = next.y;
                                                km.facing = facing;
                                                km.blocked_ticks = 0;
                                                km.flags &= !FLAG_IN_TRANSIT;
                                            }
                                            if let Some(st) = self.routines.agents.get_mut(&id) {
                                                st.last_stall_check_tile = [next.x, next.y];
                                                st.transit_stall_ticks = 0;
                                                st.last_sidestep_tile = [from_pt.x, from_pt.y];
                                            }
                                            if !queue.is_empty() {
                                                self.routines
                                                    .detour_paths
                                                    .insert(id, (detour_goal, queue));
                                            }
                                        }
                                    } else {
                                        if !detour_on_cooldown {
                                            self.routines
                                                .detour_cooldowns
                                                .insert(id, now_tick.saturating_add(30));
                                        }
                                        // Release FLAG_IN_TRANSIT cleanly (never looping
                                        // `transit_stall_ticks = 0` + `FLAG_IN_TRANSIT = 1`!).
                                        if matches!(
                                            active_goal,
                                            AiGoal::UseRestroom
                                                | AiGoal::WashUp
                                                | AiGoal::DrinkWater
                                        ) && !detour_on_cooldown
                                        {
                                            if let Some(st) = self.routines.agents.get_mut(&id) {
                                                st.record_blocked_venue(
                                                    target_pos.point,
                                                    now_tick.saturating_add(120),
                                                    now_tick,
                                                );
                                                st.committed_restroom = None;
                                                st.best_restroom_progress = None;
                                            }
                                            let alt = self.find_best_nearby_restroom(
                                                id,
                                                cur_after_stair,
                                                &circuit,
                                                Some(circuit.home_toilet),
                                            );
                                            if alt != circuit.home_toilet
                                                && !is_venue_blocked(alt.point)
                                                && let Some(st) = self.routines.agents.get_mut(&id)
                                            {
                                                st.committed_restroom = Some(alt);
                                            }
                                        }
                                        if let Some(km) = self.agents.get_kinematic_mut(id) {
                                            km.goal_x = from_pt.x;
                                            km.goal_y = from_pt.y;
                                            km.flags &= !FLAG_IN_TRANSIT;
                                            km.blocked_ticks = 0;
                                        }
                                        if stall_ticks >= 24
                                            && let Some(st) = self.routines.agents.get_mut(&id)
                                        {
                                            st.transit_stall_ticks = 0;
                                        }
                                    }
                                }
                            } else if detour_on_cooldown && stall_ticks >= 6 {
                                if let Some(km) = self.agents.get_kinematic_mut(id) {
                                    km.goal_x = cur_after_stair.point.x;
                                    km.goal_y = cur_after_stair.point.y;
                                    km.flags &= !FLAG_IN_TRANSIT;
                                    km.blocked_ticks = 0;
                                }
                            } else {
                                if refreshed_blocked >= 8 {
                                    self.tiers.invalidate_agent_path(id);
                                    if cur_indoors
                                        && (active_goal == AiGoal::UseRestroom
                                            || ((cur_dist_to_home <= 14
                                                || cur_dist_to_target <= 10)
                                                && matches!(
                                                    active_goal,
                                                    AiGoal::Sleep
                                                        | AiGoal::WashUp
                                                        | AiGoal::EatMeal
                                                        | AiGoal::DrinkWater
                                                        | AiGoal::SeekWarmth
                                                        | AiGoal::SeekMedical
                                                        | AiGoal::DoLaundry
                                                        | AiGoal::RelieveStress
                                                        | AiGoal::VisitLibrary
                                                        | AiGoal::CivicErrand
                                                )))
                                    {
                                        indoor_blocked_fallback = true;
                                    } else if !cur_indoors && cur_after_stair.level == 0 {
                                        let prev_step = self.routines.agents.get(&id).map(|s| {
                                            Point::new(
                                                s.last_sidestep_tile[0],
                                                s.last_sidestep_tile[1],
                                            )
                                        });
                                        let cur_d = cur_after_stair
                                            .point
                                            .x
                                            .abs_diff(nav_target.point.x)
                                            .saturating_add(
                                                cur_after_stair
                                                    .point
                                                    .y
                                                    .abs_diff(nav_target.point.y),
                                            );
                                        let mut best: Option<(u32, Point, u8)> = None;
                                        for (dir_idx, &(ox, oy, _)) in
                                            crate::nav::grid::DIRS.iter().enumerate()
                                        {
                                            let next = Point::new(
                                                cur_after_stair.point.x + ox,
                                                cur_after_stair.point.y + oy,
                                            );
                                            if !next.in_bounds() || prev_step == Some(next) {
                                                continue;
                                            }
                                            if self
                                                .agent_ground_step_cost_for_goal(
                                                    cur_after_stair.point,
                                                    next,
                                                    nav_target.point,
                                                )
                                                .is_some()
                                            {
                                                let d_next = next
                                                    .x
                                                    .abs_diff(nav_target.point.x)
                                                    .saturating_add(
                                                        next.y.abs_diff(nav_target.point.y),
                                                    );
                                                if d_next < cur_d
                                                    && best.is_none_or(|(bd, _, _)| d_next < bd)
                                                {
                                                    best = Some((d_next, next, dir_idx as u8));
                                                }
                                            }
                                        }
                                        if let Some((_, next, facing)) = best {
                                            if let Some(km) = self.agents.get_kinematic_mut(id) {
                                                km.pos_x = next.x;
                                                km.pos_y = next.y;
                                                km.facing = facing;
                                            }
                                            if let Some(st) = self.routines.agents.get_mut(&id) {
                                                st.last_sidestep_tile = [
                                                    cur_after_stair.point.x,
                                                    cur_after_stair.point.y,
                                                ];
                                            }
                                        }
                                    }
                                    if let Some(km) = self.agents.get_kinematic_mut(id) {
                                        km.blocked_ticks = 0;
                                    }
                                }
                                self.tiers.schedule_agent_goal(
                                    &mut self.agents,
                                    id,
                                    nav_target,
                                    now_tick,
                                    4,
                                );
                            }
                        }
                    }
                }
            } else {
                self.routines.detour_paths.remove(&id);
                if let Some(km) = self.agents.get_kinematic_mut(id) {
                    km.goal_x = cur_pos.point.x;
                    km.goal_y = cur_pos.point.y;
                    km.flags &= !FLAG_IN_TRANSIT;
                    if queued_for_bathroom {
                        km.blocked_ticks = 0;
                    }
                    if let Some(w) = self.agents.get_warm_mut(id) {
                        w.flags &= !(WARM_FLAG_VEHICLE_CAR | WARM_FLAG_VEHICLE_BICYCLE);
                    }
                }
            }

            let at_pos = self.agent_position(id);
            let agent_indoors = at_pos.level != 0 || self.is_indoor_or_building_tile(at_pos.point);
            let dist_to_target = at_pos
                .point
                .x
                .abs_diff(target_pos.point.x)
                .saturating_add(at_pos.point.y.abs_diff(target_pos.point.y));
            let dist_to_home_now = at_pos
                .point
                .x
                .abs_diff(home_pt.x)
                .saturating_add(at_pos.point.y.abs_diff(home_pt.y));
            let arrived_at_target = at_pos.level == target_pos.level && dist_to_target <= 2;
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

            // Sleep is STRICTLY home-only on the resident's home bedroom floor (eliminates
            // sleeping on shop floors 66m/85m from home & L0<->L1 bedroom stair ping-pong!).
            let at_home_for_sleep = agent_indoors
                && at_pos.level == circuit.home_bed.level
                && (arrived_at_target || dist_to_home_now <= 8);
            let should_sleep = wants_sleep_now && at_home_for_sleep;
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
                let same_ng_bldg_as_target = at_pos.level == 0
                    && target_pos.level == 0
                    && matches!(
                        self.worldgen(),
                        WorldSource::Region(r)
                            if r.features().non_grid_towns
                                && r.non_grid_building_at_door_or_interior(at_pos.point)
                                    .zip(r.non_grid_building_at_door_or_interior(target_pos.point))
                                    .is_some_and(|(a, b)| a.id == b.id)
                    );
                let urgent_indoor_restroom = active_goal == AiGoal::UseRestroom
                    && agent_indoors
                    && ((drives.bladder >= 85 && same_ng_bldg_as_target)
                        || (drives.bladder >= 88 && dist_to_target <= 6)
                        || drives.bladder >= 92);
                if pending_wash
                    && (arrived_at_target
                        || indoor_blocked_fallback
                        || (agent_indoors && dist_to_target <= 8))
                {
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
                    && (arrived_at_target || indoor_blocked_fallback || urgent_indoor_restroom)
                    && !home_bathroom_occupied_by_other
                {
                    if self.start_agent_atomic(id, AtomicKind::UseToilet).is_ok()
                        && let Some(km) = self.agents.get_kinematic_mut(id)
                    {
                        km.blocked_ticks = 0;
                    }
                } else if active_goal == AiGoal::SeekMedical
                    && (arrived_at_target || indoor_blocked_fallback)
                {
                    // Start clinic treatment (using RecreationBreak/TreatInjury without requiring
                    // personal Bandage in bag so clinic pharmacy stock serves the patient!).
                    let _ = self.start_agent_atomic_with_code(
                        id,
                        AtomicKind::RecreationBreak,
                        Some(atomic_code::SEEK_MEDICAL),
                    );
                } else if active_goal == AiGoal::SeekWarmth
                    && agent_indoors
                    && (arrived_at_target || indoor_blocked_fallback || dist_to_target <= 4)
                {
                    let _ = self.start_agent_atomic_with_code(
                        id,
                        AtomicKind::WarmUp,
                        Some(atomic_code::SEEK_WARMTH),
                    );
                } else if active_goal == AiGoal::Sleep && at_home_for_sleep {
                    if self.start_agent_atomic(id, AtomicKind::Sleep).is_err() {
                        if let Some(st) = self.routines.agents.get_mut(&id) {
                            st.sleeping = true;
                        }
                        if let Some(km) = self.agents.get_kinematic_mut(id) {
                            km.flags |= FLAG_SLEEPING;
                        }
                    }
                    if let Some(km) = self.agents.get_kinematic_mut(id) {
                        km.blocked_ticks = 0;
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
                } else if active_goal == AiGoal::WashUp
                    && agent_indoors
                    && (arrived_at_target
                        || indoor_blocked_fallback
                        || (needs.hygiene <= 24 && dist_to_target <= 8))
                {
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
                } else if active_goal == AiGoal::RelieveStress
                    && (arrived_at_target || indoor_blocked_fallback)
                {
                    let _ = self.start_agent_atomic_with_code(
                        id,
                        AtomicKind::RecreationBreak,
                        Some(atomic_code::RELIEVE_STRESS),
                    );
                } else if active_goal == AiGoal::DoLaundry
                    && (arrived_at_target || indoor_blocked_fallback)
                {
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
                } else if active_goal == AiGoal::VisitLibrary
                    && (arrived_at_target || indoor_blocked_fallback)
                {
                    let _ = self.start_agent_atomic_with_code(
                        id,
                        AtomicKind::LeisureActivity(LeisureActivity::Reading),
                        Some(atomic_code::VISIT_LIBRARY),
                    );
                } else if active_goal == AiGoal::CivicErrand
                    && (arrived_at_target || indoor_blocked_fallback)
                {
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
                    let role = member_role.unwrap_or(FacilityRole::Factory);
                    let work_code = match active_goal {
                        AiGoal::CleanRestroom => atomic_code::CLEAN_RESTROOM,
                        AiGoal::RepairUtility => atomic_code::REPAIR_UTILITY,
                        AiGoal::TreatPatient => atomic_code::TREAT_PATIENT,
                        AiGoal::RestockShelf => atomic_code::RESTOCK_SHELF,
                        AiGoal::DispatchFreight => atomic_code::DISPATCH_FREIGHT,
                        _ => {
                            Self::role_specific_work_atomic_code(role, !utility_outages.is_empty())
                        }
                    };
                    let _ = self.start_agent_atomic_with_code(
                        id,
                        AtomicKind::WorkShift,
                        Some(work_code),
                    );
                } else if active_goal == AiGoal::EatMeal
                    && (arrived_at_target
                        || indoor_blocked_fallback
                        || (agent_indoors && needs.hunger >= 80 && dist_to_home_now <= 10))
                {
                    let _ = self.start_agent_atomic(id, AtomicKind::EatMeal);
                } else if active_goal == AiGoal::DrinkWater
                    && (arrived_at_target
                        || indoor_blocked_fallback
                        || (agent_indoors && needs.thirst >= 76 && dist_to_target <= 8))
                {
                    if self.start_agent_atomic(id, AtomicKind::DrinkWater).is_err()
                        && self.start_agent_atomic(id, AtomicKind::DrinkTea).is_err()
                    {
                        // Outage beverage fallback: consume Milk/OrangeJuice/Apple from bag/pantry
                        // or stored indoor carafe so no resident dehydrates during a water outage.
                        let mut drank_item = false;
                        for bev in [ItemKind::OrangeJuice, ItemKind::Milk, ItemKind::Apple] {
                            if self.agents.remove_bag_item(id, bev, 1) > 0
                                || self.economy.spoilage.consume_from_site(home_pt, bev, 1) > 0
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
                    } else {
                        leisure
                    };
                    let _ =
                        self.start_agent_atomic(id, AtomicKind::LeisureActivity(chosen_leisure));
                } else {
                    // Stage-driven grounded domestic & work actions (completed_stages_today is
                    // cleanly reset at every simulated day rollover via `last_stage_reset_day`).
                    let pending_stage = self
                        .routines
                        .agents
                        .get(&id)
                        .is_some_and(|s| !s.completed_stages_today.contains(&stage));
                    if pending_stage {
                        let requires_indoors = matches!(
                            stage,
                            LifeCycleStage::MorningWakeUpHygiene
                                | LifeCycleStage::BreakfastAndMedia
                                | LifeCycleStage::BedtimeAndSleep
                        );
                        let stage_place_ok = if stage == LifeCycleStage::BedtimeAndSleep {
                            at_home_for_sleep
                        } else {
                            !requires_indoors || agent_indoors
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
                                        let role = member_role.unwrap_or(FacilityRole::Factory);
                                        let work_code = Self::role_specific_work_atomic_code(
                                            role,
                                            !utility_outages.is_empty(),
                                        );
                                        let _ = self.start_agent_atomic_with_code(
                                            id,
                                            AtomicKind::WorkShift,
                                            Some(work_code),
                                        );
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
                                LifeCycleStage::BedtimeAndSleep => {
                                    if drives.bladder >= 30 {
                                        let _ = self.start_agent_atomic(id, AtomicKind::UseToilet);
                                    } else if self
                                        .start_agent_atomic(id, AtomicKind::Sleep)
                                        .is_err()
                                    {
                                        if let Some(st) = self.routines.agents.get_mut(&id) {
                                            st.sleeping = true;
                                        }
                                        if let Some(km) = self.agents.get_kinematic_mut(id) {
                                            km.flags |= FLAG_SLEEPING;
                                        }
                                    }
                                }
                            }
                        }
                    } else if should_sleep {
                        if self.start_agent_atomic(id, AtomicKind::Sleep).is_err() {
                            if let Some(st) = self.routines.agents.get_mut(&id) {
                                st.sleeping = true;
                            }
                            if let Some(km) = self.agents.get_kinematic_mut(id) {
                                km.flags |= FLAG_SLEEPING;
                            }
                        }
                    } else if minute.abs_diff(lunch_min) <= 15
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
                        if self.find_open_diner_near(at_pos.point, minute).is_some() {
                            let _ = self.start_agent_atomic(
                                id,
                                AtomicKind::LeisureActivity(LeisureActivity::Restaurants),
                            );
                        } else if pantry_units > 0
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
            !world.routines.public_restrooms.is_empty(),
            "v400-seed731 must register live public restrooms"
        );
        let non_grid_restrooms: Vec<Point> = match world.worldgen() {
            WorldSource::Region(region) => world
                .routines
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
