//! `P5.6` Active Tier 1/2 off-site factory production scaled by staffed healthy workers,
//! and clinic admission / treatment / discharge loop.

#![warn(clippy::unwrap_used)]

use crate::agents::{AgentId, AgentStore, FLAG_ALIVE};
use crate::economy::accounts::{AccountId, AccountLedger};
use crate::economy::spoilage::SpoilageLedger;
use crate::needs::ConditionFlags;
use crate::stock::ItemKind;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use worldgen::{Point, storeys::StoreyPosition};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OffsiteFactoryState {
    pub site: Point,
    pub output_item: ItemKind,
    pub base_units_per_day: u16,
    pub wage_per_worker_cents: i64,
    pub assigned_workers: Vec<AgentId>,
    pub assigned_household_ids: Vec<u64>,
    pub supply_destination: Option<Point>,
    pub delivery_blocked_until_tick: u64,
    pub progress_milli_units: u64,
    pub total_produced: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClinicPhase {
    Admitted,
    Treated,
    Discharged,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClinicAdmission {
    pub agent: AgentId,
    pub hospital: Point,
    pub bed: StoreyPosition,
    pub admitted_tick: u64,
    pub treated_tick: Option<u64>,
    pub phase: ClinicPhase,
}

#[derive(Clone, Debug, Default)]
pub struct ProductionAndClinicLedger {
    pub factories: FxHashMap<Point, OffsiteFactoryState>,
    pub admissions: FxHashMap<AgentId, ClinicAdmission>,
    pub total_discharged: u64,
}

impl ProductionAndClinicLedger {
    pub fn register_factory(
        &mut self,
        site: Point,
        output_item: ItemKind,
        base_units_per_day: u16,
        wage_per_worker_cents: i64,
        supply_destination: Option<Point>,
    ) {
        self.factories.entry(site).or_insert(OffsiteFactoryState {
            site,
            output_item,
            base_units_per_day: base_units_per_day.max(1),
            wage_per_worker_cents: wage_per_worker_cents.max(100),
            assigned_workers: Vec::new(),
            assigned_household_ids: Vec::new(),
            supply_destination,
            delivery_blocked_until_tick: 0,
            progress_milli_units: 0,
            total_produced: 0,
        });
    }

    pub fn assign_worker(&mut self, site: Point, agent: AgentId, household_id: Option<u64>) {
        if let Some(f) = self.factories.get_mut(&site) {
            if !f.assigned_workers.contains(&agent) {
                f.assigned_workers.push(agent);
            }
            if let Some(hid) = household_id
                && !f.assigned_household_ids.contains(&hid)
            {
                f.assigned_household_ids.push(hid);
            }
        }
    }

    pub fn healthy_worker_ratio(factory: &OffsiteFactoryState, agents: &AgentStore) -> f32 {
        if factory.assigned_workers.is_empty() {
            return 1.0;
        }
        let mut healthy = 0usize;
        for &w in &factory.assigned_workers {
            if !agents.is_alive(w) {
                continue;
            }
            let conds = agents.conditions_of(w);
            let needs = agents.needs_of(w);
            if !conds.any_medical() && needs.health >= 50 && needs.hunger < 90 {
                healthy += 1;
            }
        }
        healthy as f32 / factory.assigned_workers.len() as f32
    }

    /// Step Tier 1/2 off-site factory production over `elapsed_ticks` and route output to
    /// `supply_destination` (unless delivery truck is blocked!).
    pub fn step_factories(
        &mut self,
        elapsed_ticks: u64,
        now_tick: u64,
        agents: &AgentStore,
        spoilage: &mut SpoilageLedger,
        accounts: &mut AccountLedger,
        has_power: impl Fn(Point) -> bool,
    ) -> u64 {
        if elapsed_ticks == 0 {
            return 0;
        }
        let mut produced_total = 0u64;
        for factory in self.factories.values_mut() {
            if !has_power(factory.site) {
                continue;
            }
            let ratio = Self::healthy_worker_ratio(factory, agents);
            if ratio <= 0.0 {
                continue;
            }
            // base_units_per_day * 1000 milli-units per 1440 ticks
            let rate_milli_per_tick =
                ((u64::from(factory.base_units_per_day) * 1_000) as f32 * ratio / 1_440.0) as u64;
            factory.progress_milli_units = factory
                .progress_milli_units
                .saturating_add(rate_milli_per_tick.saturating_mul(elapsed_ticks).max(1));
            let whole = (factory.progress_milli_units / 1_000) as u16;
            if whole == 0 {
                continue;
            }
            factory.progress_milli_units %= 1_000;
            factory.total_produced = factory.total_produced.saturating_add(u64::from(whole));
            produced_total += u64::from(whole);

            let dest = match factory.supply_destination {
                Some(d) if now_tick >= factory.delivery_blocked_until_tick => d,
                _ => factory.site,
            };
            spoilage.record_produced(dest, factory.output_item, whole, true);

            // Pay wage share on production completion if business has funds.
            if !factory.assigned_household_ids.is_empty() {
                let per_hh = factory.wage_per_worker_cents / 4;
                let wages: Vec<(AccountId, i64)> = factory
                    .assigned_household_ids
                    .iter()
                    .map(|&hid| (AccountId::Household(hid), per_hh))
                    .collect();
                accounts.pay_payroll(AccountId::Business(factory.site), &wages);
            }
        }
        produced_total
    }

    pub fn admit_patient(
        &mut self,
        agent: AgentId,
        hospital: Point,
        bed: StoreyPosition,
        now_tick: u64,
        agents: &mut AgentStore,
    ) -> bool {
        if !agents.is_alive(agent) {
            return false;
        }
        if let Some(km) = agents.get_kinematic_mut(agent) {
            km.pos_x = bed.point.x;
            km.pos_y = bed.point.y;
            km.level = bed.level;
        }
        self.admissions.insert(
            agent,
            ClinicAdmission {
                agent,
                hospital,
                bed,
                admitted_tick: now_tick,
                treated_tick: None,
                phase: ClinicPhase::Admitted,
            },
        );
        true
    }

    /// Advance clinic admission -> treatment (using clinic Bandage/Antiseptic if stocked) -> discharge.
    pub fn step_clinic(
        &mut self,
        now_tick: u64,
        agents: &mut AgentStore,
        spoilage: &mut SpoilageLedger,
    ) -> usize {
        // Auto-admit nearby sick/injured agents if they are not yet admitted and a clinic is registered.
        let mut discharged = 0usize;
        for admission in self.admissions.values_mut() {
            if (agents
                .kinematics()
                .get(admission.agent.0 as usize)
                .map_or(0, |k| k.flags)
                & FLAG_ALIVE)
                == 0
            {
                continue;
            }
            match admission.phase {
                ClinicPhase::Admitted => {
                    if now_tick.saturating_sub(admission.admitted_tick) >= 4 {
                        let _ =
                            spoilage.consume_from_site(admission.hospital, ItemKind::Bandage, 1);
                        let mut n = agents.needs_of(admission.agent);
                        n.health = n.health.saturating_add(45).min(100);
                        n.stress = n.stress.saturating_sub(20);
                        agents.set_needs(admission.agent, n);
                        let mut c = agents.conditions_of(admission.agent);
                        c.set(ConditionFlags::SPRAIN, false);
                        c.set(ConditionFlags::CUT, false);
                        c.set(ConditionFlags::FEVER, false);
                        agents.set_conditions(admission.agent, c);
                        admission.treated_tick = Some(now_tick);
                        admission.phase = ClinicPhase::Treated;
                    }
                }
                ClinicPhase::Treated => {
                    if let Some(tt) = admission.treated_tick
                        && now_tick.saturating_sub(tt) >= 4
                    {
                        let mut n = agents.needs_of(admission.agent);
                        n.health = 100;
                        agents.set_needs(admission.agent, n);
                        admission.phase = ClinicPhase::Discharged;
                        self.total_discharged = self.total_discharged.saturating_add(1);
                        discharged += 1;
                    }
                }
                ClinicPhase::Discharged => {}
            }
        }
        self.admissions
            .retain(|_, a| a.phase != ClinicPhase::Discharged);
        discharged
    }
}
