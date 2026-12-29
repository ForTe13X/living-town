//! Physical work is independent of the contract paying for it. A paid shift
//! uses payroll, while a stand-alone callout pays one municipal fee.
use super::*;

impl Sandbox {
    fn sanitation_goods(
        &mut self,
        sources: &[Point],
        sku: SupplySkuFamily,
        shortfall: u16,
        per_pack: u16,
    ) -> u16 {
        let wanted = shortfall.div_ceil(per_pack);
        let mut remaining = wanted;
        for &src in sources {
            if remaining == 0 {
                break;
            }
            let got = self
                .economy
                .spoilage
                .consume_from_site(src, sku.to_item_kind(), remaining);
            if got > 0
                && self
                    .economy
                    .production
                    .role_of(src)
                    .is_some_and(|r| !r.is_municipal_employer())
            {
                self.purchase_maintenance_supplies(AccountId::Business(src), sku, got);
            }
            remaining -= got;
        }
        let imported = self
            .economy
            .supply_engine
            .take_packages(sku.hs_family_id(), remaining);
        if imported > 0 {
            self.purchase_maintenance_supplies(AccountId::BankReserve, sku, imported);
        }
        (wanted - remaining + imported).saturating_mul(per_pack)
    }

    fn purchase_maintenance_supplies(
        &mut self,
        seller: AccountId,
        sku: SupplySkuFamily,
        count: u16,
    ) {
        let cost = sku.wholesale_unit_cents().saturating_mul(i64::from(count));
        let _ = self.economy.accounts.transfer_with_reserve_credit(
            AccountId::Municipality,
            seller,
            cost,
        );
    }

    pub(crate) fn perform_cleaning(&mut self, venue_pt: Point) -> ToiletryStock {
        let now = self.inhabitant_tick();

        // Draw reserve paper & soap from venue, nearest SanitationDepot / Warehouse / SoapPaperWorks.
        let mut supply_sources: Vec<Point> = vec![venue_pt];
        for (&pt, &role) in &self.economy.production.facility_roles {
            if pt != venue_pt
                && matches!(
                    role,
                    FacilityRole::SanitationDepot
                        | FacilityRole::Warehouse
                        | FacilityRole::SoapPaperWorks
                )
            {
                supply_sources.push(pt);
            }
        }
        supply_sources.sort_by_key(|&p| {
            (
                p.x.abs_diff(venue_pt.x)
                    .saturating_add(p.y.abs_diff(venue_pt.y)),
                p,
            )
        });
        let (cur_tp, cur_soap) = self.venue_toiletry_units(venue_pt);
        let added_tp = self.sanitation_goods(
            &supply_sources,
            SupplySkuFamily::ToiletPaper,
            12u16.saturating_sub(cur_tp),
            ROLLS_PER_TISSUE_PACK,
        );
        let added_soap = self.sanitation_goods(
            &supply_sources,
            SupplySkuFamily::Soap,
            18u16.saturating_sub(cur_soap),
            USES_PER_SOAP_BAR,
        );

        let updated = {
            let entry = self.economy.toiletry_stocks.entry(venue_pt).or_default();
            entry.toilet_paper_rolls = entry.toilet_paper_rolls.saturating_add(added_tp);
            entry.soap_uses = entry.soap_uses.saturating_add(added_soap);
            entry.cleanliness_01 = 1.0;
            entry.last_cleaned_tick = now;
            *entry
        };

        // Empty adjacent litter bins and record sanitation labor completion.
        let _ = self.economy.waste.empty_bins_near(venue_pt, 8, now);
        self.economy.labor_market.restrooms_cleaned_total = self
            .economy
            .labor_market
            .restrooms_cleaned_total
            .saturating_add(1);
        updated
    }

    pub(crate) fn perform_repair(&mut self, site: Point) -> bool {
        if !self.repair_district_utility(site) {
            return false;
        }
        let count = &mut self.economy.labor_market.utility_repairs_total;
        *count = count.saturating_add(1);
        true
    }

    /// A temporary callout can pay a worker without opening a new venue or
    /// adding production capacity at the damaged street connection.
    pub(crate) fn settle_field_hour(
        &mut self,
        worker: u64,
        hold: Option<WageHold>,
    ) -> Result<i64, EconomyError> {
        let wage = hold.ok_or(EconomyError::InvalidAmount)?;
        wage.pay(&mut self.economy.accounts, worker)?;
        let ledger = &mut self.economy.production;
        ledger.total_wages_paid_cents = ledger.total_wages_paid_cents.saturating_add(wage.cents);
        ledger.total_shift_hours_logged += 1.0;
        Ok(wage.cents)
    }

    fn settle_callout(&mut self, site: Point, agent: u64, role: FacilityRole, fee: i64) {
        if agent != 0
            && self
                .resolve_agent_slot(agent)
                .and_then(|s| self.households.member_of_agent(s))
                .is_some_and(|m| m.bracket != AgeBracket::Adult)
        {
            return;
        }
        let paid = if self
            .economy
            .accounts
            .transfer_with_reserve_credit(AccountId::Municipality, AccountId::for_agent(agent), fee)
            .is_ok()
        {
            let total = &mut self.economy.production.total_wages_paid_cents;
            *total = total.saturating_add(fee);
            fee
        } else {
            0
        };
        self.economy
            .venue_demand
            .record_staff_shift(site, role, self.current_economy_day(), paid);
    }

    /// Physical sanitation cleaning action: restores `cleanliness_01 = 1.0`, refills `ToiletPaper`
    /// and `Soap` from municipal/depot stock, empties adjacent `LitterBin`s, updates labor market
    /// metrics, and settles zero-sum sanitation compensation (`Municipality -> Agent`).
    pub fn clean_and_restock_restroom(
        &mut self,
        venue_pt: Point,
        cleaner_agent_id: u64,
    ) -> ToiletryStock {
        let updated = self.perform_cleaning(venue_pt);
        let role = self
            .economy
            .production
            .role_of(venue_pt)
            .unwrap_or(FacilityRole::PublicRestroom);
        let fee = (self
            .economy
            .labor_market
            .offered_wage_cents(venue_pt, FacilityRole::PublicRestroom)
            / 2)
        .max(250);
        self.settle_callout(venue_pt, cleaner_agent_id, role, fee);
        updated
    }

    /// Record a utility technician repair at `district_pt`, restoring district power & water if
    /// currently offline, incrementing `utility_repairs_total`, and paying zero-sum repair wages.
    pub fn record_utility_repair_for_agent(
        &mut self,
        district_pt: Point,
        tech_agent_id: u64,
    ) -> bool {
        if !self.perform_repair(district_pt) {
            return false;
        }
        let fee = self
            .economy
            .labor_market
            .offered_wage_cents(district_pt, FacilityRole::UtilityPlant);
        self.settle_callout(district_pt, tech_agent_id, FacilityRole::UtilityPlant, fee);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortages_leave_empty_dispenser_and_only_delivered_packages_are_paid_for() {
        let mut w = Sandbox::new(42);
        w.seed_economy_baseline(25_000);
        let site = Point::new(10, 10);
        for sku in [SupplySkuFamily::ToiletPaper, SupplySkuFamily::Soap] {
            w.economy
                .supply_engine
                .draw_regional_wholesale_stock(sku.hs_family_id(), f32::MAX);
        }
        let funds = w.economy.accounts.balance(AccountId::Municipality);
        w.perform_cleaning(site);
        assert_eq!(w.venue_toiletry_units(site), (0, 0));
        assert_eq!(w.economy.accounts.balance(AccountId::Municipality), funds);
        let depot = Point::new(21, 10);
        w.register_economy_facility(depot, FacilityRole::Warehouse, None);
        for sku in [SupplySkuFamily::ToiletPaper, SupplySkuFamily::Soap] {
            let item = sku.to_item_kind();
            w.economy.spoilage.consume_from_site(depot, item, u16::MAX);
            w.economy.spoilage.record_produced(depot, item, 1, false);
        }
        let till = AccountId::Business(depot);
        let before = w.economy.accounts.balance(till);
        let wages = w.economy.production.total_wages_paid_cents;
        w.perform_cleaning(site);
        assert_eq!(
            w.venue_toiletry_units(site),
            (ROLLS_PER_TISSUE_PACK, USES_PER_SOAP_BAR)
        );
        let price = SupplySkuFamily::ToiletPaper.wholesale_unit_cents()
            + SupplySkuFamily::Soap.wholesale_unit_cents();
        assert_eq!(w.economy.accounts.balance(till) - before, price);
        assert_eq!(
            w.economy.accounts.balance(AccountId::Municipality),
            funds - price
        );
        assert_eq!(w.economy.production.total_wages_paid_cents, wages);
    }
}
