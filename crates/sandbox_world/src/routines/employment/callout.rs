//! A natural network fault can strand an entire settlement without a
//! staffed utility plant. Dispatch a local relief worker to a real street
//! connection. Only clocked work holds wages or survives as a job in a save.
use super::*;
use crate::utilities_sim::UtilityOutageReason as Fault;
use worldgen::regional::UtilityKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::routines) struct Callout {
    district: Point,
    reason: Fault,
    connection: Point,
    pub(in crate::routines) work: Point,
}

#[derive(Clone, Debug, Default)]
pub(in crate::routines) struct Dispatch {
    review_at: u64,
    faults: Vec<(Point, Fault)>,
    assignments: FxHashMap<AgentId, Callout>,
}

impl Callout {
    fn live(self, world: &Sandbox) -> bool {
        let status = world.district_utilities_at(self.work);
        status.district == self.district
            && status.outage_reason == Some(self.reason)
            && matches!(self.reason, Fault::StormDamage | Fault::Overload)
            && world
                .utilities_sim
                .districts
                .get(&self.district)
                .is_some_and(|d| {
                    d.outage_reason == Some(self.reason) && (!d.power_on || !d.water_on)
                })
    }

    fn at_home_connection(
        world: &Sandbox,
        building: Point,
        district: Point,
        reason: Fault,
    ) -> Option<Self> {
        let WorldSource::Region(region) = world.worldgen() else {
            return None;
        };
        let door = if let Some((_, fx)) = world.resolve_non_grid_at(building) {
            fx.door
        } else {
            region
                .buildings_in_chunk(building.chunk())
                .into_iter()
                .find(|b| b.id == building)?
                .door
        };
        let available = |p: Point| {
            world.district_anchor_at(p) == district
                && !world.is_indoor_or_building_tile(p)
                && world.ground_is_walkable(p)
        };
        let water = !world.district_utilities_at(building).water_on;
        let adjacent = |p: Point| {
            [(1, 0), (0, 1), (-1, 0), (0, -1)].map(|(x, y)| Point::new(p.x + x, p.y + y))
        };
        let mut best = None;
        for x in -4i32..=4 {
            for y in -4i32..=4 {
                let connection = Point::new(door.x + x, door.y + y);
                let Some(device) = region.utility_at(connection) else {
                    continue;
                };
                if world.district_anchor_at(connection) != district {
                    continue;
                }
                let priority = match device.kind {
                    UtilityKind::FireHydrant if water => 0,
                    UtilityKind::Transformer => 1,
                    UtilityKind::PowerPole => 2,
                    _ => continue,
                };
                for work in adjacent(connection).into_iter().filter(|&p| available(p)) {
                    let key = (priority, x.abs() + y.abs(), connection, work);
                    best = Some(best.map_or(key, |v| key.min(v)));
                }
            }
        }
        // A property service enters the dwelling at the frontage. Use
        // the outside of the real entrance if street equipment is absent.
        let (connection, work) = match best {
            Some((_, _, connection, work)) => (connection, work),
            None => (door, adjacent(door).into_iter().find(|&p| available(p))?),
        };
        Some(Self {
            district,
            reason,
            connection,
            work,
        })
    }

    fn on_site(self, w: &Sandbox, id: AgentId) -> bool {
        let at = w.agent_position(id);
        self.live(w)
            && at.level == 0
            && at.point == self.work
            && crate::cardinal_neighbors(self.work, self.connection)
            && w.is_adult_worker(id)
            && w.driving_vehicle_for(id).is_none()
    }
}

impl Sandbox {
    pub(in crate::routines) fn relief_call(&self, id: AgentId) -> Option<Callout> {
        self.routines
            .dispatch
            .assignments
            .get(&id)
            .copied()
            .filter(|c| c.live(self))
    }

    pub(in crate::routines) fn dispatch_relief(&mut self, faults: &[(Point, Fault)], now: u64) {
        let prior = &self.routines.dispatch;
        if faults == prior.faults && (faults.is_empty() || now < prior.review_at) {
            return;
        }
        let mut book = Dispatch {
            review_at: now.saturating_add(60),
            faults: faults.to_vec(),
            ..Default::default()
        };
        if faults.is_empty() {
            self.routines.dispatch = book;
            return;
        }
        let mut districts: FxHashMap<_, _> = faults
            .iter()
            .copied()
            .filter(|(_, r)| matches!(r, Fault::StormDamage | Fault::Overload))
            .collect();
        // A clocked job is authoritative, including the first tick after load.
        for (&id, state) in &self.routines.agents {
            if let Some(call) = state.active_shift.and_then(|s| s.callout)
                && call.on_site(self, id)
            {
                districts.remove(&call.district);
                book.assignments.insert(id, call);
            }
        }
        if districts.is_empty() {
            self.routines.dispatch = book;
            return;
        }
        // Existing utility rosters have first responsibility in their
        // catchment. Relief contracts never create an employer or a hire.
        for (&site, workers) in &self.household_ledger().workplace_rosters {
            if !workers.is_empty()
                && self.economy.production.role_of(site) == Some(FacilityRole::UtilityPlant)
                && !self.register_closed(site)
            {
                districts.remove(&self.district_anchor_at(site));
            }
        }
        let mut candidates = Vec::new();
        for h in self.households() {
            let district = self.district_anchor_at(h.building);
            if !districts.contains_key(&district) {
                continue;
            }
            for m in &h.members {
                let id = m.agent;
                if m.bracket != AgeBracket::Adult
                    || self.is_active_protagonist(id)
                    || !self.agents.is_alive(id)
                    || self.driving_vehicle_for(id).is_some()
                    || self
                        .agent_routine(id)
                        .is_none_or(|s| s.active_shift.is_some() || s.chain.is_none())
                {
                    continue;
                }
                let here = self.agent_position(id);
                let distance = here.point.x.abs_diff(h.building.x)
                    + here.point.y.abs_diff(h.building.y)
                    + u32::from(here.level.unsigned_abs()) * 6;
                if distance > 120 {
                    continue;
                }
                let needs = self.agents.needs_of(id);
                let risk = needs.hunger.max(needs.fatigue);
                if risk > 78 || needs.health <= 55 {
                    continue;
                }
                let continuing = self.relief_call(id).is_some_and(|c| c.district == district)
                    && self
                        .agent_routine(id)
                        .is_some_and(|s| s.active_goal == Some(AiGoal::RepairUtility));
                candidates.push((
                    district,
                    !continuing,
                    m.workplace.is_some(),
                    distance + u32::from(risk),
                    self.economy_agent_id(id),
                    id.0,
                    h.building,
                ));
            }
        }
        candidates.sort_unstable();
        for (district, _, _, _, _, slot, building) in candidates {
            let Some(&reason) = districts.get(&district) else {
                continue;
            };
            let id = AgentId(slot);
            let Some(call) = Callout::at_home_connection(self, building, district, reason) else {
                continue;
            };
            if self
                .agent_routine(id)
                .is_some_and(|s| s.collect_active_blocked_venues(now).contains(&call.work))
            {
                continue;
            }
            districts.remove(&district);
            book.assignments.insert(id, call);
        }
        self.routines.dispatch = book;
    }

    pub(super) fn begin_callout(&self, id: AgentId, call: Callout) -> Option<Shift> {
        if !call.on_site(self, id) {
            return None;
        }
        let role = FacilityRole::UtilityPlant;
        let wage = self.quote_hour(call.work, role, self.economy_agent_id(id))?;
        Some(Shift {
            employer: call.work,
            site: call.work,
            role,
            post: None,
            standing: self.agent_position(id),
            wage: Some(wage),
            code: atomic_code::REPAIR_UTILITY,
            callout: Some(call),
        })
    }
}

impl Shift {
    pub(super) fn live_callout(self, world: &Sandbox, id: AgentId) -> bool {
        self.callout.is_some_and(|c| {
            self.code == atomic_code::REPAIR_UTILITY
                && self.role == FacilityRole::UtilityPlant
                && self.site == c.work
                && self.employer == c.work
                && self.post.is_none()
                && c.on_site(world, id)
        })
    }
}

#[cfg(test)]
mod tests;
