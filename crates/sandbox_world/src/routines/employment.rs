//! Keep the employee's daily destination in step with the signed job.
//! Household membership owns the assignment. Cached commutes and working
//! positions are disposable even when the old business remains open.
use super::*;
pub(super) mod callout;
mod counter;
pub use counter::WorkSession;

impl AgentRoutineState {
    /// A new employee needs an opportunity to finish a paid hour before
    /// the next employer can bid. The review follows the shift end, even
    /// for a night shift that crosses midnight.
    pub(crate) fn accept_post(
        &mut self,
        id: AgentId,
        role: Option<FacilityRole>,
        clock: crate::clock::WorldClock,
    ) {
        self.first_shift_end = None;
        let (Some(chain), Some(role)) = (&mut self.chain, role) else {
            return;
        };
        let (open, close) = role.open_hours();
        if close <= 22 * 60 && open >= 6 * 60 {
            chain.shift = if id.0.is_multiple_of(2) {
                crate::clock::ShiftTemplate::Day
            } else {
                crate::clock::ShiftTemplate::Early
            };
            chain.alarm_minute = chain.shift.wake_minute();
            chain.bedtime_minute = chain.shift.bedtime_minute();
            self.alarm_minute = Some(chain.alarm_minute);
        }
        let until = u64::from(clock.ticks_until_minute(chain.shift.end_minute()));
        let extra = if until < 60 {
            crate::economy::TICKS_PER_DAY
        } else {
            0
        };
        self.first_shift_end = Some(clock.total_ticks.saturating_add(until + extra));
    }

    pub(crate) fn available_to_transfer(
        &self,
        clock: crate::clock::WorldClock,
        closed: bool,
    ) -> bool {
        self.active_shift.is_none()
            && (closed
                || (self
                    .first_shift_end
                    .is_none_or(|end| clock.total_ticks >= end)
                    && self
                        .chain
                        .as_ref()
                        .is_none_or(|c| !c.shift.is_work_window(clock.minute_of_day))))
    }
}

impl Sandbox {
    pub(crate) fn sync_employment_routes(&mut self) {
        let clock = self.world_clock();
        let mut changes = Vec::new();
        let mut affected = FxHashSet::default();
        for h in &self.households.households {
            for m in &h.members {
                let Some(chain) = self
                    .routines
                    .agents
                    .get(&m.agent)
                    .and_then(|s| s.chain.as_ref())
                else {
                    continue;
                };
                if chain.workplace != m.workplace {
                    affected.extend(chain.workplace);
                    affected.extend(m.workplace);
                    changes.push((m.agent, m.workplace, m.occupation_role));
                }
            }
        }
        for (id, workplace, role) in changes {
            // Never charge a new employer for part of a previous shift.
            if self.routines.agents.get(&id).is_some_and(|s| {
                s.active_player_fixture.is_none()
                    && s.active_atomic
                        .as_ref()
                        .is_some_and(|a| a.kind == AtomicKind::WorkShift)
            }) {
                self.abort_agent_atomic(id, true);
            }
            self.routines.circuits.remove(&id);
            if let Some(state) = self.routines.agents.get_mut(&id) {
                if let Some(chain) = state.chain.as_mut() {
                    chain.workplace = workplace;
                }
                state.accept_post(id, role, clock);
                if state.active_goal.is_some_and(on_duty) {
                    state.active_goal = None;
                    state.active_venue_target = None;
                    state.goal_hold_until = 0;
                    self.routines.journeys.remove(&id);
                    self.tiers.cancel_reservation(id);
                }
            }
        }
        // A colleague joining or leaving changes the order in which
        // equipment is shared, including for employees who did not move.
        for site in affected {
            if let Some(roster) = self.households.workplace_rosters.get(&site) {
                for id in roster {
                    self.routines.circuits.remove(id);
                }
            }
        }
    }
}

pub(super) fn on_duty(goal: AiGoal) -> bool {
    matches!(
        goal,
        AiGoal::WorkShift
            | AiGoal::CleanRestroom
            | AiGoal::RepairUtility
            | AiGoal::RestockShelf
            | AiGoal::DispatchFreight
            | AiGoal::TreatPatient
    )
}

/// A shift binds to both a contract and a physical post. The former
/// determines payroll, the latter determines the only site that can change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Shift {
    employer: Point,
    role: FacilityRole,
    site: Point,
    standing: StoreyPosition,
    post: Option<stops::Post>,
    pub code: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    callout: Option<callout::Callout>,
    /// Rates are agreed at clock-in. Old saves only recorded the worker and post.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) wage: Option<crate::economy::WageHold>,
}

impl Shift {
    pub(super) fn strenuous(self) -> bool {
        use crate::economy::labor_market::LaborSector;
        matches!(
            self.role.labor_sector(),
            LaborSector::AgricultureFood
                | LaborSector::ManufacturingApparel
                | LaborSector::LogisticsFreight
                | LaborSector::SanitationUtilities
        )
    }

    pub(super) fn reserve(self, ledger: &mut crate::economy::AccountLedger) -> bool {
        self.wage
            .is_some_and(|w| w.reserve(ledger, self.role.payroll_account(self.employer)))
    }

    pub(super) fn cancel(self, ledger: &mut crate::economy::AccountLedger) {
        if let Some(w) = self.wage {
            w.cancel(ledger, self.role.payroll_account(self.employer));
        }
    }
}

pub(super) type WorkEffect = (InteractionVerb, Option<ItemKind>, Option<AgentId>, i32);

pub(super) fn duty(role: FacilityRole) -> AiGoal {
    match role {
        FacilityRole::Grocery
        | FacilityRole::Bookshop
        | FacilityRole::HardwareStore
        | FacilityRole::ClothingShop => AiGoal::RestockShelf,
        FacilityRole::Warehouse => AiGoal::DispatchFreight,
        FacilityRole::Clinic => AiGoal::TreatPatient,
        FacilityRole::SanitationDepot | FacilityRole::PublicRestroom => AiGoal::CleanRestroom,
        _ => AiGoal::WorkShift,
    }
}

fn tools_for(role: FacilityRole) -> (InteractionVerb, ItemKind) {
    let (work_verb, work_item) = match role {
        FacilityRole::Bakery | FacilityRole::Diner => {
            (InteractionVerb::Cook, ItemKind::CastIronPan)
        }
        FacilityRole::Cafe => (InteractionVerb::Cook, ItemKind::BrewedCoffee),
        FacilityRole::Clinic => (InteractionVerb::Treat, ItemKind::Bandage),
        FacilityRole::Library | FacilityRole::School => {
            (InteractionVerb::ReadFlip, ItemKind::ReferenceBook)
        }
        FacilityRole::CivicBankPost => (InteractionVerb::ReadFlip, ItemKind::DepositSlip),
        FacilityRole::Grocery | FacilityRole::Warehouse => {
            (InteractionVerb::Pickup, ItemKind::Bread)
        }
        FacilityRole::HardwareStore => (InteractionVerb::Pickup, ItemKind::LightBulb),
        FacilityRole::Bookshop => (InteractionVerb::Pickup, ItemKind::Paperback),
        FacilityRole::Hotel => (InteractionVerb::Pickup, ItemKind::BedLinens),
        FacilityRole::ClothingShop => (InteractionVerb::Pickup, ItemKind::Cloth),
        FacilityRole::SoapPaperWorks
        | FacilityRole::Laundromat
        | FacilityRole::SanitationDepot
        | FacilityRole::PublicRestroom => (InteractionVerb::Wash, ItemKind::Soap),
        FacilityRole::UtilityPlant => (InteractionVerb::ToggleLight, ItemKind::LightBulb),
        FacilityRole::Farm | FacilityRole::Mill | FacilityRole::Dairy => {
            (InteractionVerb::WorkTool, ItemKind::CornGrain)
        }
        FacilityRole::Factory | FacilityRole::TextileApparelWorks | FacilityRole::Entertainment => {
            (InteractionVerb::WorkTool, ItemKind::Wrench)
        }
    };
    (work_verb, work_item)
}

impl Sandbox {
    fn employment_contract(&self, id: AgentId) -> Option<(Point, FacilityRole)> {
        let member = self.households.member_of_agent(id);
        let employer = if let Some(m) = member {
            if m.bracket != AgeBracket::Adult {
                return None;
            }
            m.workplace?
        } else {
            self.routines.agents.get(&id)?.chain.as_ref()?.workplace?
        };
        let role = self
            .economy
            .production
            .role_of(employer)
            .or_else(|| self.routines.facility_roles.get(&employer).copied())?;
        if member
            .and_then(|m| m.occupation_role)
            .is_some_and(|r| r != role)
            || self.register_closed(employer)
        {
            return None;
        }
        Some((employer, role))
    }

    pub(super) fn begin_shift(
        &mut self,
        id: AgentId,
        kind: AtomicKind,
        code: Option<u8>,
    ) -> Result<Option<Shift>, ActionRejectReason> {
        let unavailable = ActionRejectReason::Unavailable;
        if kind != AtomicKind::WorkShift {
            return Ok(None);
        }
        if let Some(call) = self.relief_call(id)
            && self.agent_routine(id).is_some_and(|s| {
                s.active_goal == Some(AiGoal::RepairUtility)
                    && s.active_venue_target == Some(call.work)
            })
        {
            return self.begin_callout(id, call).map(Some).ok_or(unavailable);
        }
        let (employer, role) = self.employment_contract(id).ok_or(unavailable)?;
        let state = self.routines.agents.get(&id);
        let site = state
            .filter(|s| s.active_goal.is_some_and(on_duty))
            .and_then(|s| s.active_venue_target)
            .unwrap_or(employer);
        let repairing = role == FacilityRole::UtilityPlant
            && self.district_utilities_at(site).outage_reason.is_some();
        let canonical = Self::role_specific_work_atomic_code(role, repairing);
        if code.is_some_and(|c| c != canonical && c != atomic_code::WORK_SHIFT) {
            return Err(unavailable);
        }
        let goal = if repairing {
            AiGoal::RepairUtility
        } else {
            duty(role)
        };
        if site != employer
            && !match goal {
                AiGoal::CleanRestroom => self.dirty_restrooms().contains(&site),
                AiGoal::RepairUtility => self.district_anchor_at(site) == site,
                _ => false,
            }
        {
            return Err(unavailable);
        }
        let standing = self.agent_position(id);
        let post = self.venue_post(id, site, goal);
        if let Some(p) = post {
            if standing != p.at
                || !self.resident_in_reach(id, standing, p.fixture)
                || !self.touches_service(standing, p.fixture, site)
            {
                return Err(unavailable);
            }
        } else if standing.point != site
            || standing.level != 0
            || self.resolve_non_grid_at(site).is_some()
            || goal == AiGoal::CleanRestroom && site != employer
        {
            // Unfitted outdoor posts (fields and district service points)
            // require reaching the site itself.
            return Err(unavailable);
        }
        if let Some(line) = role.production_line() {
            self.offer_line_hour(site, line).map_err(|_| unavailable)?;
        }
        let wage = self
            .quote_hour(employer, role, self.economy_agent_id(id))
            .ok_or(unavailable)?;
        Ok(Some(Shift {
            callout: None,
            wage: Some(wage),
            employer,
            role,
            site,
            standing,
            post,
            code: canonical,
        }))
    }

    pub(super) fn shift_binding(
        &self,
        id: AgentId,
        s: Shift,
        now: u64,
    ) -> Result<Option<(u64, StoreyPosition)>, ActionRejectReason> {
        let unavailable = ActionRejectReason::Unavailable;
        if self.register_closed(s.site) {
            return Err(unavailable);
        }
        let Some(post) = s.post else {
            return Ok(None);
        };
        let ad = self
            .ai_state
            .affordances
            .at_position(post.fixture)
            .find(|a| a.building == s.site && a.kind == post.kind)
            .ok_or(unavailable)?;
        if !ad.is_available_at(now, Some(id))
            || (s.code != atomic_code::REPAIR_UTILITY
                && (ad.requires_power && !self.building_has_power(s.site)
                    || ad.requires_water && !self.building_has_water(s.site)))
        {
            return Err(unavailable);
        }
        // The worker occupies the reserved side. The claim and any work
        // order still name the actual fixture, including after a reload.
        Ok(Some((ad.id, post.fixture)))
    }

    /// Keep the actual work surface exclusively leased throughout a job.
    /// Availability alone also includes an empty or recently released post.
    pub(super) fn shift_continues(&self, id: AgentId, s: Shift, casual: bool, now: u64) -> bool {
        if self.agent_position(id) != s.standing
            || !self.agents.is_alive(id)
            || self.driving_vehicle_for(id).is_some()
            || !self.is_adult_worker(id)
        {
            return false;
        }
        if s.callout.is_some() {
            return !casual && s.live_callout(self, id);
        }
        if casual {
            if self.economy.production.role_of(s.site) != Some(s.role)
                || s.post.is_none()
                || (s.code == atomic_code::CLEAN_RESTROOM
                    && !self.dirty_restrooms().contains(&s.site))
                || (s.code == atomic_code::REPAIR_UTILITY
                    && self.district_utilities_at(s.site).outage_reason.is_none())
            {
                return false;
            }
        } else if self.employment_contract(id) != Some((s.employer, s.role)) {
            return false;
        }
        // At settlement, count work already paid but still awaiting the
        // production tick. An unearned later booking cannot displace this
        // worker when some stock has spoiled during the hour.
        if let Some(line) = s.role.production_line()
            && self.line_ready(s.site, line, 0).is_err()
        {
            return false;
        }
        match self.shift_binding(id, s, now) {
            Ok(None) => !casual && s.standing.point == s.site && s.standing.level == 0,
            Ok(Some((key, at))) => {
                self.agent_routine(id)
                    .is_some_and(|r| r.claimed_affordance == Some(key))
                    && self
                        .ai_affordances()
                        .get(key)
                        .is_some_and(|ad| ad.claimed_by.contains(&id))
                    && self.touches_service(s.standing, at, s.site)
                    && self.resident_in_reach(id, s.standing, at)
            }
            Err(_) => false,
        }
    }

    pub(super) fn finish_shift(&mut self, id: AgentId, now: u64) -> Option<WorkEffect> {
        let state = self.routines.agents.get_mut(&id)?;
        let s = state.active_shift.take()?;
        let casual = state.active_player_fixture.take().is_some();
        if casual {
            self.agents.set_current_atomic(id, atomic_code::NONE);
        }
        let cleaned = s.code == atomic_code::CLEAN_RESTROOM;
        let repaired = s.code == atomic_code::REPAIR_UTILITY;
        if !self.shift_continues(id, s, casual, now)
            || (repaired && self.district_utilities_at(s.site).outage_reason.is_none())
        {
            s.cancel(&mut self.economy.accounts);
            return None;
        }
        let sid = self.economy_agent_id(id);
        let pay = if s.callout.is_some() {
            self.settle_field_hour(sid, s.wage)
        } else {
            self.settle_work_hours(s.employer, sid, 1.0, s.role, s.wage)
        };
        let Ok(wage) = pay else {
            s.cancel(&mut self.economy.accounts);
            return None;
        };
        if repaired {
            self.perform_repair(s.site);
        }
        if cleaned {
            self.perform_cleaning(s.site);
        }
        if let Some(st) = self.routines.agents.get_mut(&id) {
            if cleaned {
                st.restrooms_cleaned = st.restrooms_cleaned.saturating_add(1);
            }
            if repaired {
                st.utilities_repaired = st.utilities_repaired.saturating_add(1);
            }
            st.work_shifts_completed = st.work_shifts_completed.saturating_add(1);
            st.workday_blocks_completed = st.workday_blocks_completed.saturating_add(1);
        }
        if let Some(w) = self.agents.get_warm_mut(id) {
            w.jobs = w.jobs.saturating_add(1);
        }
        let (verb, item) = tools_for(s.role);
        Some((
            verb,
            Some(item),
            None,
            wage.clamp(0, i64::from(i32::MAX)) as i32,
        ))
    }
}

impl Sandbox {
    /// Pair a handoff only with an employee working at this outlet and
    /// on the customer's level. A venue target also belongs to customers
    /// and delivery drivers, so it cannot prove staffing.
    pub fn nearest_on_duty_staff_at(&self, site: Point, customer: AgentId) -> Option<AgentId> {
        let here = self.agent_position(customer);
        self.households
            .workplace_rosters
            .get(&site)?
            .iter()
            .copied()
            .filter_map(|id| {
                if id == customer || !self.agents.is_alive(id) {
                    return None;
                }
                let shift = self.routines.agents.get(&id)?.active_shift?;
                let at = self.agent_position(id);
                if shift.site != site
                    || shift.employer != site
                    || shift.standing != at
                    || here.level != at.level
                    || !self.shift_continues(id, shift, false, self.inhabitant_tick())
                {
                    return None;
                }
                let dist = at
                    .point
                    .x
                    .abs_diff(here.point.x)
                    .saturating_add(at.point.y.abs_diff(here.point.y));
                Some((dist, id.0))
            })
            .min()
            .map(|(_, id)| AgentId(id))
    }
}
