//! A journey chooses an address. At the working side, a resident binds an
//! order to that address, level and, for retail, that particular rack.
//! Reaching another shop during a saved action never transfers the order.
use super::*;
use crate::town_business::TownStock;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(super) struct Visit {
    pub site: Point,
    pub at: StoreyPosition,
    pub goal: AiGoal,
    pub item: Option<ItemKind>,
}

fn shopping_list(goal: AiGoal) -> Option<&'static [ItemKind]> {
    match goal {
        AiGoal::ShopGroceries => Some(&SHOP_GROCERY_ITEMS),
        AiGoal::ShopToiletries => Some(&SHOP_TOILETRY_ITEMS),
        _ => None,
    }
}

fn rack_for(
    id: AgentId,
    stock: &TownStock,
    items: &[ItemKind],
) -> Option<(StoreyPosition, ItemKind)> {
    // Split customers among racks carrying the first available choice.
    for &item in items {
        let mut racks = stock.shelves.iter().filter(|s| {
            s.public
                && s.goods
                    .iter()
                    .any(|line| line.item == item && line.quantity > 0)
        });
        let count = racks.clone().count();
        if count != 0 {
            return racks.nth(id.0 as usize % count).map(|s| (s.at, item));
        }
    }
    None
}

impl Sandbox {
    /// The register debits one account. A small personal balance does not
    /// limit a family purchase that the household can cover, and the two
    /// balances cannot be added together to manufacture a larger order.
    fn shopping_budget(&self, id: AgentId) -> i64 {
        use crate::economy::accounts::AccountId;
        let personal = AccountId::for_agent(self.economy_agent_id(id));
        let balance = |key| self.economy.accounts.balance(key);
        let home = self
            .household_of(id)
            .map_or(0, |h| balance(AccountId::Household(h.id)));
        balance(personal).max(home).max(0)
    }

    fn affordable_items(
        &self,
        id: AgentId,
        site: Point,
        items: &[ItemKind],
    ) -> SmallVec<[ItemKind; 10]> {
        let budget = self.shopping_budget(id);
        items
            .iter()
            .copied()
            .filter(|&item| {
                self.economy.spoilage.site_qty(site, item) > 0
                    && (1..=budget).contains(&self.economy.prices.price_cents(site, item))
            })
            .collect()
    }

    pub(super) fn find_stocked_grocery_near(
        &self,
        id: AgentId,
        minute: u16,
        goal: AiGoal,
        allowed: impl Fn(Point) -> bool,
    ) -> Option<Point> {
        let items = shopping_list(goal)?;
        let from = self.agent_position(id).point;
        // Test restrictions before ranking. A nearer shut or inaccessible
        // register does not mask a different shop with a working shelf.
        self.economy
            .grocery_sites
            .iter()
            .copied()
            .filter(|&site| allowed(site) && self.is_venue_open_and_staffed(site, minute))
            .filter(|&site| {
                if self.resolve_non_grid_at(site).is_some() {
                    self.retail_stop(id, site, goal).is_some()
                } else {
                    !self.affordable_items(id, site, items).is_empty()
                }
            })
            .min_by_key(|&shop| (shop.x.abs_diff(from.x) + shop.y.abs_diff(from.y), shop))
    }

    pub(super) fn retail_stop(
        &self,
        id: AgentId,
        site: Point,
        goal: AiGoal,
    ) -> Option<(StoreyPosition, ItemKind)> {
        let items = shopping_list(goal)?;
        let (_, fx) = self.resolve_non_grid_at(site)?;
        rack_for(
            id,
            &self.town_stock(&fx),
            &self.affordable_items(id, site, items),
        )
    }

    fn supports_visit(&self, site: Point, goal: AiGoal) -> bool {
        let venues = &self.routines.venues;
        match goal {
            AiGoal::ShopGroceries | AiGoal::ShopToiletries => {
                self.economy.grocery_sites.contains(&site)
            }
            AiGoal::BuyApparel => venues.clothing_shops.contains(&site),
            AiGoal::SeekMedical => venues.clinics.contains(&site),
            AiGoal::DineOut => venues.diners.contains(&site),
            AiGoal::AttendSchool => venues.schools.contains(&site),
            AiGoal::VisitLibrary => venues.libraries.contains(&site),
            AiGoal::CivicErrand => venues.civic_bank_posts.contains(&site),
            AiGoal::SeekEntertainment(_) | AiGoal::Socialize | AiGoal::EveningLeisure(_) => {
                venues.entertainment_venues.contains(&site)
            }
            _ => false,
        }
    }

    /// A library is a useful alternative to a closed school, but reading
    /// there cannot confer attendance or complete a banking errand.
    pub(super) fn civic_stop(
        &mut self,
        id: AgentId,
        circuit: &AgentCircadianCircuit,
        preference: AiGoal,
        blocked: impl Fn(Point) -> bool,
    ) -> Option<(AiGoal, Point, StoreyPosition)> {
        let bank = (AiGoal::CivicErrand, circuit.civic_slot);
        let books = (AiGoal::VisitLibrary, circuit.library_slot);
        let options = match preference {
            AiGoal::AttendSchool => [(preference, circuit.school_slot), books],
            AiGoal::CivicErrand => [bank, books],
            AiGoal::VisitLibrary => [books, bank],
            _ => return None,
        };
        options.into_iter().find_map(|(goal, site)| {
            let site = site?;
            if blocked(site) || self.register_closed(site) || !self.supports_visit(site, goal) {
                return None;
            }
            Some((goal, site, self.venue_stop(id, site, goal)?))
        })
    }

    fn local_service(&mut self, id: AgentId, site: Point, goal: AiGoal) -> Option<Visit> {
        if self.register_closed(site) || !self.supports_visit(site, goal) {
            return None;
        }
        let here = self.agent_position(id);
        let (at, item) = if let Some((at, item)) = self.retail_stop(id, site, goal) {
            (at, Some(item))
        } else {
            // Some older grid shops have a single counter at their address
            // with no rack plan. No such fallback exists in a fitted town.
            let fitted = self.resolve_non_grid_at(site).is_some();
            let item = match shopping_list(goal) {
                Some(_) if fitted => return None,
                Some(items) => Some(*self.affordable_items(id, site, items).first()?),
                None => None,
            };
            let at = match self.venue_stop(id, site, goal) {
                Some(at) => at,
                None if !fitted
                    && !self.has_checkout(site)
                    && !matches!(
                        goal,
                        AiGoal::AttendSchool | AiGoal::VisitLibrary | AiGoal::CivicErrand
                    ) =>
                {
                    StoreyPosition {
                        point: site,
                        level: 0,
                    }
                }
                None => return None,
            };
            (at, item)
        };
        if self.has_checkout(site) && here != at {
            return None;
        }
        if !self.resident_in_reach(id, here, at) || !self.touches_service(here, at, site) {
            return None;
        }
        Some(Visit {
            site,
            at,
            goal,
            item,
        })
    }

    pub(super) fn begin_visit(
        &mut self,
        id: AgentId,
        kind: AtomicKind,
        code: Option<u8>,
    ) -> Result<Option<Visit>, ActionRejectReason> {
        let st = self.routines.agents.get(&id);
        let goal = st.and_then(|s| s.active_goal);
        let site = st.and_then(|s| s.active_venue_target);
        let here = self.agent_position(id);
        let unavailable = ActionRejectReason::Unavailable;
        let intent = match (code, kind) {
            (Some(atomic_code::SEEK_MEDICAL), _) => AiGoal::SeekMedical,
            (Some(atomic_code::BUY_APPAREL), _) => AiGoal::BuyApparel,
            (Some(atomic_code::ATTEND_SCHOOL), _) => AiGoal::AttendSchool,
            (Some(atomic_code::VISIT_LIBRARY), _) => AiGoal::VisitLibrary,
            (Some(atomic_code::CIVIC_ERRAND), _) => AiGoal::CivicErrand,
            (None, AtomicKind::LeisureActivity(LeisureActivity::Restaurants)) => AiGoal::DineOut,
            (None, AtomicKind::LeisureActivity(LeisureActivity::Shopping)) => goal
                .filter(|&g| shopping_list(g).is_some())
                .ok_or(unavailable)?,
            (
                None,
                AtomicKind::LeisureActivity(_) | AtomicKind::WatchShow | AtomicKind::SitQuietly,
            ) => {
                let Some(
                    g @ (AiGoal::SeekEntertainment(_)
                    | AiGoal::Socialize
                    | AiGoal::EveningLeisure(_)),
                ) = goal
                else {
                    return Ok(None);
                };
                if st.is_some_and(|s| s.last_admission_day == Some(self.ticket_day())) {
                    return Err(unavailable);
                }
                g
            }
            _ => return Ok(None),
        };
        if intent == AiGoal::SeekMedical
            && self
                .household_of(id)
                .is_some_and(|h| Some(h.home.point) == site)
            && self.resident_at_home(id, here)
        {
            return Ok(None);
        }
        let site = site.filter(|_| goal == Some(intent)).ok_or(unavailable)?;
        let visit = self.local_service(id, site, intent).ok_or(unavailable)?;
        if intent == AiGoal::DineOut && self.meal_price(site, 2).is_none() {
            return Err(unavailable);
        }
        Ok(Some(visit))
    }

    pub(super) fn visit_binding(
        &self,
        id: AgentId,
        visit: Visit,
        now: u64,
    ) -> Result<Option<(u64, StoreyPosition)>, ActionRejectReason> {
        let kind = if let Some((_, fx)) = self.resolve_non_grid_at(visit.site) {
            AffordanceKind::town_service(&fx, visit.at).ok_or(ActionRejectReason::Unavailable)?
        } else if self.has_checkout(visit.site) {
            if self.agent_position(id) != visit.at {
                return Err(ActionRejectReason::Unavailable);
            }
            match visit.goal {
                AiGoal::DineOut => AffordanceKind::CafeTable,
                AiGoal::BuyApparel | AiGoal::ShopGroceries | AiGoal::ShopToiletries => {
                    AffordanceKind::ShopCounter
                }
                _ => return Ok(None),
            }
        } else {
            return Ok(None);
        };
        let binding = self
            .ai_state
            .affordances
            .at_position(visit.at)
            .find(|a| a.building == visit.site && a.kind == kind)
            .ok_or(ActionRejectReason::Unavailable)?;
        if !binding.is_available_at(now, Some(id))
            || (binding.requires_power && !self.building_has_power(visit.site))
            || (binding.requires_water && !self.building_has_water(visit.site))
        {
            return Err(ActionRejectReason::Unavailable);
        }
        Ok(Some((binding.id, visit.at)))
    }

    /// A resident chooses a leisure activity, but the venue sets the
    /// ticket price. A successful admission covers the evening session.
    pub(super) fn settle_leisure(
        &mut self,
        id: AgentId,
        reserved: Option<Visit>,
        confirmed: Option<Visit>,
        now: u64,
    ) -> Option<(Option<Point>, i64)> {
        let Some(ticket) = reserved else {
            return Some((None, 0));
        };
        let site = ticket.site;
        let base = player_parity::default_fixture_cost_cents(
            PlayerFixtureActionKind::EntertainmentSeat,
            self.economy.production.role_of(site),
        );
        let accepted = confirmed
            .filter(|&v| v == ticket)
            .and_then(|_| self.admit_guest(id, site, base).ok());
        let Some(fee) = accepted else {
            let st = self.routines.agents.get_mut(&id)?;
            st.record_blocked_venue(site, now.saturating_add(90), now);
            return None;
        };
        Some((Some(site), fee))
    }

    pub(super) fn finish_visit(&mut self, id: AgentId) -> Option<Visit> {
        let visit = self.routines.agents.get_mut(&id)?.active_visit.take()?;
        let here = self.agent_position(id);
        if self
            .visit_binding(id, visit, self.inhabitant_tick())
            .is_err()
            || !self.supports_visit(visit.site, visit.goal)
            || self.register_closed(visit.site)
            || !self.resident_in_reach(id, here, visit.at)
            || !self.touches_service(here, visit.at, visit.site)
        {
            return None;
        }
        if let Some(item) = visit.item {
            let items = shopping_list(visit.goal)?;
            if !items.contains(&item) || self.displayed_units(visit, item) == 0 {
                return None;
            }
        } else if self.local_service(id, visit.site, visit.goal) != Some(visit) {
            return None;
        }
        Some(visit)
    }

    pub(super) fn displayed_units(&self, visit: Visit, item: ItemKind) -> u16 {
        let Some((_, fx)) = self.resolve_non_grid_at(visit.site) else {
            return self.economy.spoilage.site_qty(visit.site, item);
        };
        self.town_stock(&fx)
            .shelf_at(visit.at)
            .filter(|rack| rack.public)
            .and_then(|rack| rack.goods.iter().find(|line| line.item == item))
            .map_or(0, |line| line.quantity)
    }
}

impl Sandbox {
    /// Debit only an operating public machine. The same transaction handles
    /// hand washing at home without inventing a business at a residence.
    pub(super) fn laundry_service(
        &mut self,
        id: AgentId,
        site: Point,
    ) -> Result<(i64, u8), &'static str> {
        use crate::economy::accounts::AccountId;
        use crate::laundry::ResidentLaundryOutcome;
        if !self.agents.is_alive(id) || !self.building_has_water(site) {
            return Err("No running water for laundry");
        }
        let role = self
            .economy
            .production
            .role_of(site)
            .or_else(|| self.routines.facility_roles.get(&site).copied());
        let fee =
            player_parity::default_fixture_cost_cents(PlayerFixtureActionKind::LaundryWash, role);
        if fee > 0 {
            if self.register_closed(site) || !self.building_has_power(site) {
                return Err("Laundry unavailable");
            }
            let account = self
                .resolve_payer_account(self.economy_agent_id(id), fee)
                .ok_or("Insufficient funds")?;
            self.economy
                .accounts
                .transfer(account, AccountId::Business(site), fee)
                .map_err(|_| "Laundry payment failed")?;
            let day = (self.inhabitant_tick() / crate::economy::TICKS_PER_DAY) as u32;
            self.economy
                .venue_demand
                .record_visit(site, FacilityRole::Laundromat, day, fee);
        }
        let now = self.inhabitant_tick();
        let hygiene_gain = match self.wash_resident_garment(id, site) {
            ResidentLaundryOutcome::Washed { hygiene_gain, .. } => hygiene_gain,
            ResidentLaundryOutcome::NotSoiled => {
                let mut apparel = self.agents.apparel_of(id);
                apparel.wash_clean(now);
                self.agents.set_apparel(id, apparel);
                let mut n = self.agents.needs_of(id);
                n.hygiene = n.hygiene.saturating_add(4).min(100);
                n.morale = n.morale.saturating_add(3).min(100);
                self.agents.set_needs(id, n);
                4
            }
            _ => unreachable!("agent and running water were checked in this transaction"),
        };
        self.note_laundry(id);
        Ok((fee, hygiene_gain))
    }

    pub(super) fn settle_groceries(
        &mut self,
        agent: AgentId,
        visit: Visit,
        needs: &mut crate::needs::NeedsPacked,
    ) -> bool {
        let Some(item) = visit.item else { return false };
        let Some(h) = self.household_of(agent) else {
            return false;
        };
        let qty = if visit.goal == AiGoal::ShopToiletries {
            4
        } else {
            let target = (h.members.len() as u32).saturating_mul(3) + 2;
            let pantry = self.economy.spoilage.ready_servings(h.home.point);
            target.saturating_sub(pantry).clamp(4, 10) as u16
        };
        let unit_price = self.economy.prices.price_cents(visit.site, item);
        if unit_price <= 0 {
            return false;
        }
        let affordable = (self.shopping_budget(agent) / unit_price).min(i64::from(qty));
        let units = self.displayed_units(visit, item).min(affordable as u16);
        if units == 0 {
            return false;
        }
        let Ok(paid) = self.purchase_retail_item_for_agent(
            visit.site,
            self.economy_agent_id(agent),
            item,
            units,
        ) else {
            return false;
        };
        let ate = item.ready_to_eat()
            && needs.hunger >= 72
            && self.remove_agent_bag_item(agent, item, 1) > 0;
        if ate {
            needs.hunger = needs.hunger.saturating_sub(38);
            needs.thirst = needs.thirst.saturating_sub(10);
        }
        let left = units - u16::from(ate);
        if let Some(w) = self.agents.get_warm_mut(agent) {
            w.set_carrying((left > 0).then_some(item));
            w.meals = w.meals.saturating_add(u32::from(ate));
        }
        let now = self.inhabitant_tick();
        if let Some(st) = self.routines.agents.get_mut(&agent) {
            st.carried_purchase = (left > 0).then_some((item, left));
            st.last_shop_tick = now;
        }
        self.record_assemblage_event(ActorObjectAssemblage {
            tick: now,
            actor: agent,
            object: AssemblageObject::Item(item),
            icatus: IcatusDivision::UnpaidDomestic,
            isic: Some(IsicSection::G),
            affordance: AffordanceKind::RetailShelf,
            stock_delta: Some((item, i32::from(units))),
            cents_delta: paid,
            outcome_tag: "leisure_shopping".to_string(),
        });
        true
    }
}

#[cfg(test)]
mod tests;
