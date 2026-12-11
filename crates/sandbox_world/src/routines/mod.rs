//! R2 Full Life-Cycle Daily Routines (`atomic`, `procedures`, `chains`) integrated with
//! `AgentStore`, `WorldClock`, `NeedsPacked`, `WorkBuffer` conservation, and Tier 0 <-> 1 <-> 2 transitions.

#![warn(clippy::unwrap_used)]

pub mod atomic;
pub mod chains;
pub mod procedures;

use crate::actions::ActionRejectReason;
use crate::agents::{AgentId, FLAG_ALIVE, FLAG_SLEEPING, WorkOrder};
use crate::ai::affordances::AffordanceKind;
use crate::ai::traits::Traits;
use crate::needs::ConditionFlags;
use crate::ontology::{ActorObjectAssemblage, AssemblageObject, IcatusDivision, IsicSection};
use crate::stock::ItemKind;
use crate::{Sandbox, WorldSource};
use atomic::{
    ActiveAtomic, AgentMediaState, AtomicKind, ClothingState, InterruptPolicy, MediaChannel,
    atomic_spec, default_target, refund_work_buffer_to_agent, reserve_inputs_for_agent,
};
use chains::{DailyActionChain, LifeCycleStage};
use procedures::{ProcedureCondition, ProcedureStep, RoutineProcedure};
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use worldgen::Point;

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
}

#[derive(Clone, Debug, Default)]
pub struct RoutineWorldState {
    pub utilities: UtilityDistrictState,
    pub agents: FxHashMap<AgentId, AgentRoutineState>,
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

    /// Start an `AtomicAction`, reserving inputs into `WorkBuffer` and rejecting overlapping actions.
    pub fn start_agent_atomic(
        &mut self,
        agent: AgentId,
        kind: AtomicKind,
    ) -> Result<(), ActionRejectReason> {
        if agent == AgentId(0) && !self.agents.is_alive(AgentId(0)) {
            self.ensure_player_agent();
        } else if !self.agents.is_alive(agent) {
            return Err(ActionRejectReason::InvalidAgent);
        }

        // Reject overlapping active atomics cleanly!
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
            // Check if WaterMeasure item is in bag as alternative for piped water!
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

        let target = spec
            .required_affordance
            .and_then(|ak| {
                self.ai_state
                    .affordances
                    .find_nearest(ak, self.agent_position(agent), None)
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

        let now = self.inhabitant_tick();
        let due = now.saturating_add(u64::from(spec.duration_ticks));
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
        });
        Ok(())
    }

    /// Abort an in-progress `AtomicAction` and refund ALL unconsumed items in `WorkBuffer`
    /// back to the agent's bag (`sum(items) == const` at every tick!).
    pub fn abort_agent_atomic(&mut self, agent: AgentId, force: bool) -> bool {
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
        // Only refund WorkBuffer if TierSim has NOT already settled/refunded the mirrored WorkOrder.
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
        true
    }

    /// Tick one agent's active `AtomicAction`, concurrent `MediaChannel`, `RoutineProcedure`,
    /// and `NeedsPacked` baseline drift. Enforces exact `ItemKind` conservation on utility
    /// outages, mid-action completion, or step timeout (`max_wait_ticks`).
    pub fn step_agent_routine_tick(&mut self, agent: AgentId) {
        if !self.agents.is_alive(agent) {
            return;
        }
        let now = self.inhabitant_tick();
        let ambient = self.weather().ambient_temp_c_tenths;
        let sheltered = self.active_building_plan().is_some();
        let sleeping = self.routines.agents.get(&agent).is_some_and(|s| s.sleeping);
        let insulated = self
            .routines
            .agents
            .get(&agent)
            .is_some_and(|s| s.clothing.is_insulated());

        let mut needs = self.agents.needs_of(agent);
        let mut conds = self.agents.conditions_of(agent);
        needs.tick_baseline(&mut conds, now, ambient, sheltered, sleeping, insulated);

        // If TierSim already settled this agent's WorkOrder while in Tier 2, clear active_atomic cleanly without double-refunding!
        if let Some(state) = self.routines.agents.get_mut(&agent)
            && let Some(active) = &state.active_atomic
            && !active.work_buffer.is_empty()
            && self.agents.work_order(agent).is_none()
        {
            state.active_atomic = None;
        }

        // Tier 2 agents are governed by TierSim's BinaryHeap event loop rather than per-tick stepping.
        if self
            .agents
            .get_kinematic(agent)
            .is_some_and(|k| k.tier == 2)
        {
            return;
        }

        // Step active atomic action if present.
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

        if utility_aborted {
            self.abort_agent_atomic(agent, true);
        } else if atomic_finished
            && let Some(state) = self.routines.agents.get_mut(&agent)
            && let Some(mut finished) = state.active_atomic.take()
        {
            // Transform WorkBuffer inputs -> outputs deterministically.
            finished.work_buffer.reserved.clear();
            for &(out_item, out_qty) in &finished.outputs {
                self.agents.add_bag_item(agent, out_item, out_qty);
            }
            self.agents.set_work_order(agent, None);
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
            let mut recorded_leisure_sale = false;
            if finished.kind == AtomicKind::Sleep {
                state.sleeping = false;
                if let Some(k) = self.agents.get_kinematic_mut(agent) {
                    k.flags &= !FLAG_SLEEPING;
                }
            } else if finished.kind == AtomicKind::ChangeClothes
                && let Some(chain) = &state.chain
            {
                let in_bedtime_proc = state
                    .active_procedure
                    .as_ref()
                    .is_some_and(|p| p.name == "bedtime_prep");
                state.clothing = if in_bedtime_proc || state.clothing == chain.work_clothing {
                    ClothingState::Sleepwear
                } else {
                    chain.work_clothing
                };
            } else if let AtomicKind::LeisureActivity(act) = finished.kind {
                let venue_fallback = state.chain.as_ref().map(|c| c.home);
                let payer = self
                    .households
                    .agent_to_household
                    .get(&agent)
                    .and_then(|&idx| self.households.households.get(idx))
                    .map(|h| crate::economy::accounts::AccountId::Household(h.id))
                    .unwrap_or_else(|| self.npc_account(agent));
                let agent_pt = self.agent_position(agent).point;
                match act {
                    crate::ai::utility::LeisureActivity::Shopping => {
                        let candidate = self
                            .economy
                            .grocery_sites
                            .iter()
                            .copied()
                            .min_by_key(|&s| s.x.abs_diff(agent_pt.x) + s.y.abs_diff(agent_pt.y))
                            .or_else(|| self.economy.spoilage.site_stocks.keys().copied().next());
                        if let Some(shop) = candidate {
                            for item in [
                                ItemKind::Bread,
                                ItemKind::Apple,
                                ItemKind::ConvenienceSandwich,
                                ItemKind::Milk,
                                ItemKind::Beans,
                                ItemKind::Egg,
                                ItemKind::Ham,
                            ] {
                                let avail = self.economy.spoilage.site_qty(shop, item);
                                if avail > 0 {
                                    let price = self.economy.prices.price_cents(shop, item);
                                    if self
                                        .economy
                                        .accounts
                                        .transfer(
                                            payer,
                                            crate::economy::accounts::AccountId::Business(shop),
                                            price,
                                        )
                                        .is_ok()
                                        && self.economy.spoilage.consume_from_site(shop, item, 1)
                                            == 1
                                    {
                                        self.agents.add_bag_item(agent, item, 1);
                                        let rem = self.economy.spoilage.site_qty(shop, item);
                                        self.economy
                                            .prices
                                            .update_from_stock_ratio(shop, item, rem, 15);
                                        recorded_leisure_sale = true;
                                        self.record_assemblage_event(ActorObjectAssemblage {
                                            tick: self.inhabitant_tick(),
                                            actor: agent,
                                            object: AssemblageObject::Item(item),
                                            icatus: IcatusDivision::UnpaidDomestic,
                                            isic: Some(IsicSection::G),
                                            affordance: AffordanceKind::RetailShelf,
                                            stock_delta: Some((item, 1)),
                                            cents_delta: price,
                                            outcome_tag: "leisure_shopping".to_string(),
                                        });
                                    }
                                    break;
                                }
                            }
                        }
                    }
                    crate::ai::utility::LeisureActivity::Restaurants => {
                        let venue = self
                            .economy
                            .grocery_sites
                            .iter()
                            .copied()
                            .min_by_key(|&s| s.x.abs_diff(agent_pt.x) + s.y.abs_diff(agent_pt.y))
                            .or(venue_fallback)
                            .unwrap_or(agent_pt);
                        let meal_cents = 850i64;
                        if self
                            .economy
                            .accounts
                            .transfer(
                                payer,
                                crate::economy::accounts::AccountId::Business(venue),
                                meal_cents,
                            )
                            .is_ok()
                        {
                            needs.hunger = needs.hunger.saturating_sub(30);
                            needs.morale = needs.morale.saturating_add(5).min(100);
                            recorded_leisure_sale = true;
                            self.record_assemblage_event(ActorObjectAssemblage {
                                tick: self.inhabitant_tick(),
                                actor: agent,
                                object: AssemblageObject::Fixture(
                                    worldgen::config::FixtureKind::DiningTable,
                                ),
                                icatus: IcatusDivision::SelfCareMaintenance,
                                isic: Some(IsicSection::I),
                                affordance: AffordanceKind::RestaurantTable,
                                stock_delta: None,
                                cents_delta: meal_cents,
                                outcome_tag: "leisure_restaurant".to_string(),
                            });
                        }
                    }
                    _ => {}
                }
            }
            if !recorded_leisure_sale {
                self.record_assemblage_event(ActorObjectAssemblage {
                    tick: self.inhabitant_tick(),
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

        // Advance active RoutineProcedure if idle from atomics.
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
                    let aff = self
                        .ai_state
                        .affordances
                        .find_nearest(kind, pos, None)
                        .cloned();
                    if let Some(aff) = aff {
                        if let Some(km) = self.agents.get_kinematic_mut(agent) {
                            km.pos_x = aff.at.point.x;
                            km.pos_y = aff.at.point.y;
                            km.level = aff.at.level;
                        }
                        if let Some(state) = self.routines.agents.get_mut(&agent)
                            && let Some(proc) = &mut state.active_procedure
                        {
                            proc.advance_step();
                        }
                    } else if let Some(state) = self.routines.agents.get_mut(&agent)
                        && let Some(proc) = &mut state.active_procedure
                    {
                        if proc.record_wait_tick(max_wait_ticks) {
                            return;
                        }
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
                    // Could not start atomic (e.g. missing power/item) -> abort/advance cleanly without deadlock!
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
        let clock = self.world_clock();
        let minute = clock.minute_of_day;
        let is_weekend = clock.is_weekend();
        let len = self.agents.kinematics().len();
        let mut stepped = 0usize;
        for idx in 0..len {
            if (self.agents.kinematics()[idx].flags & FLAG_ALIVE) == 0 {
                continue;
            }
            let id = AgentId(idx as u32);
            let pending_stage = self.routines.agents.get(&id).and_then(|s| {
                if s.active_atomic.is_none() && s.active_procedure.is_none() {
                    let chain = s.chain.as_ref()?;
                    let stage = chain.stage_for_minute(minute, is_weekend);
                    let reset = stage == LifeCycleStage::MorningWakeUpHygiene
                        && s.completed_stages_today
                            .contains(&LifeCycleStage::BedtimeAndSleep);
                    if reset || !s.completed_stages_today.contains(&stage) {
                        Some((
                            stage,
                            reset,
                            chain.breakfast_variant,
                            chain.vehicle_mode,
                            chain.transit_media,
                            chain.evening_leisure,
                        ))
                    } else {
                        None
                    }
                } else {
                    None
                }
            });
            if let Some((stage, reset, variant, vmode, tmedia, leisure)) = pending_stage {
                if let Some(s) = self.routines.agents.get_mut(&id) {
                    if reset {
                        s.completed_stages_today.clear();
                    }
                    s.completed_stages_today.push(stage);
                }
                match stage {
                    LifeCycleStage::MorningWakeUpHygiene => {
                        self.start_agent_procedure(id, procedures::make_coffee_procedure());
                    }
                    LifeCycleStage::BreakfastAndMedia => {
                        self.start_agent_procedure(
                            id,
                            procedures::prepare_breakfast_procedure(variant),
                        );
                    }
                    LifeCycleStage::DressingAndCommute => {
                        if self
                            .start_agent_atomic(id, AtomicKind::ChangeClothes)
                            .is_err()
                        {
                            self.start_agent_procedure(
                                id,
                                procedures::commute_with_media_procedure(vmode, tmedia),
                            );
                        }
                    }
                    LifeCycleStage::WorkdayAndReturn => {
                        let _ = self.start_agent_atomic(id, AtomicKind::WorkShift);
                    }
                    LifeCycleStage::EveningLeisure => {
                        let _ = self.start_agent_atomic(id, AtomicKind::LeisureActivity(leisure));
                    }
                    LifeCycleStage::BedtimeAndSleep => {
                        self.start_agent_procedure(id, procedures::bedtime_prep_procedure());
                    }
                }
            }
            if self.routines.agents.contains_key(&id) {
                self.step_agent_routine_tick(id);
                stepped += 1;
            }
        }
        stepped
    }

    pub fn set_agent_clothing(&mut self, agent: AgentId, clothing: ClothingState) {
        if agent == AgentId(0) && !self.agents.is_alive(AgentId(0)) {
            self.ensure_player_agent();
        }
        let state = self.routines.agents.entry(agent).or_default();
        state.clothing = clothing;
    }

    pub fn mark_routine_stage_completed(&mut self, agent: AgentId, stage: LifeCycleStage) {
        if agent == AgentId(0) && !self.agents.is_alive(AgentId(0)) {
            self.ensure_player_agent();
        }
        let state = self.routines.agents.entry(agent).or_default();
        if !state.completed_stages_today.contains(&stage) {
            state.completed_stages_today.push(stage);
        }
    }

    /// Launch a genuine `AtomicKind` step for the player (`AgentId(0)`), topping up any
    /// required recipe inputs first so strict `WorkBuffer` conservation holds while ensuring
    /// showcase/tutorial sessions exercise the real routine state machine and media hooks.
    pub fn start_player_routine_step(
        &mut self,
        kind: AtomicKind,
        media: MediaChannel,
        clothing: ClothingState,
    ) {
        self.ensure_player_agent();
        let _ = self.abort_agent_atomic(AgentId(0), true);
        let spec = atomic_spec(kind);
        for &(item, qty) in &spec.item_inputs {
            let have: u32 = self
                .agents
                .bag_of(AgentId(0))
                .iter()
                .filter(|s| s.item == item)
                .map(|s| u32::from(s.quantity))
                .sum();
            let need = u32::from(qty);
            if have < need {
                self.agents
                    .add_bag_item(AgentId(0), item, (need - have) as u16);
            }
        }
        if spec.requires_water && !self.agent_water_available(AgentId(0)) {
            self.agents
                .add_bag_item(AgentId(0), ItemKind::WaterMeasure, 1);
        }
        self.set_agent_clothing(AgentId(0), clothing);
        if self.start_agent_atomic(AgentId(0), kind).is_err() {
            let now = self.inhabitant_tick();
            let state = self.routines.agents.entry(AgentId(0)).or_default();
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
            });
        }
        let state = self.routines.agents.entry(AgentId(0)).or_default();
        if media == MediaChannel::None {
            state.media.stop();
        } else {
            state.media.start(media);
        }
    }

    pub fn set_player_needs(&mut self, needs: crate::needs::NeedsPacked) {
        self.ensure_player_agent();
        self.agents.set_needs(AgentId(0), needs);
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
