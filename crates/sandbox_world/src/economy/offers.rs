//! Shared price and availability decisions for the ledger, live prompts
//! and residents. Reading a quote has no effect on demand, wallets or stock.
use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Treatment {
    pub item: ItemKind,
    pub copay: i64,
    pub clinician: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Outfit {
    pub item: ItemKind,
    pub units: u16,
    pub total: i64,
}

pub(super) const KITCHEN: [ItemKind; 8] = [
    ItemKind::PreparedBreakfast,
    ItemKind::Bread,
    ItemKind::Meat,
    ItemKind::Beans,
    ItemKind::SaladGreens,
    ItemKind::Apple,
    ItemKind::Milk,
    ItemKind::Tea,
];

impl Sandbox {
    pub(crate) fn register_closed(&self, site: Point) -> bool {
        self.economy
            .venue_demand
            .venues
            .get(&site)
            .is_some_and(|v| v.manual_closed)
    }

    pub(crate) fn treatment_offer(&self, site: Point, patient: u64) -> Option<Treatment> {
        if self.register_closed(site) {
            return None;
        }
        let role = self
            .economy
            .production
            .role_of(site)
            .unwrap_or(FacilityRole::Clinic);
        let clinician = role == FacilityRole::Clinic;
        let clocked = self
            .economy
            .venue_demand
            .venues
            .get(&site)
            .is_some_and(|v| {
                v.last_staffed_day == self.current_economy_day() && v.staffed_workers_today > 0
            });
        if !clocked
            && LaborMarketState::count_facility_staff(
                site,
                &self.households,
                &self.economy.production,
                &self.agents,
            ) == 0
        {
            return None;
        }
        use ItemKind::*;
        let flags = self
            .resolve_agent_slot(patient)
            .map_or(ConditionFlags::NONE, |id| self.agents.conditions_of(id));
        let preferred = if flags.has(ConditionFlags::FEVER) && !flags.has(ConditionFlags::CUT) {
            [ColdMedicine, Bandage, Antiseptic]
        } else {
            [Bandage, ColdMedicine, Antiseptic]
        };
        let item = preferred.into_iter().find(|&item| {
            (item != Antiseptic || clinician) && self.economy.spoilage.site_qty(site, item) > 0
        })?;
        Some(Treatment {
            item,
            copay: self.economy.prices.price_cents(site, item),
            clinician,
        })
    }

    pub(crate) fn outfit_offer(
        &self,
        site: Point,
        customer: u64,
        winter: bool,
        rain: bool,
    ) -> Outfit {
        use ItemKind::*;
        let bulk_units = if winter || rain { 2 } else { 1 };
        let preferred = [(WinterCoat, winter), (Umbrella, rain), (RainBoots, rain)]
            .into_iter()
            .find_map(|(item, ok)| {
                (ok && self.economy.spoilage.site_qty(site, item) > 0).then_some(item)
            });
        let (item, units) = preferred
            .filter(|&item| {
                let price = self.economy.prices.price_cents(site, item);
                self.resolve_payer_account(customer, price).is_some()
                    || self.economy.spoilage.site_qty(site, Cloth) < bulk_units
            })
            .map_or((Cloth, bulk_units), |item| (item, 1));
        let total = self.economy.prices.price_cents(site, item) * i64::from(units);
        Outfit { item, units, total }
    }

    pub(crate) fn meal_price(&self, site: Point, courses: u8) -> Option<i64> {
        let courses = courses.clamp(1, 4);
        let available: u32 = KITCHEN
            .iter()
            .map(|&item| u32::from(self.economy.spoilage.site_qty(site, item)))
            .sum();
        if self.register_closed(site) || available < u32::from(courses) {
            return None;
        }
        let base: i64 = DiningCourseStage::ALL
            .iter()
            .take(usize::from(courses))
            .map(|c| c.price_cents_per_portion())
            .sum();
        let bps = self
            .economy
            .prices
            .multiplier_bps(site, ItemKind::PreparedBreakfast);
        Some(((base * i64::from(bps)) / 10_000).max(100))
    }

    pub(crate) fn admission_price(&self, site: Point, base: i64) -> i64 {
        if base <= 0 {
            return 0;
        }
        let bps = self
            .economy
            .prices
            .multiplier_bps(site, ItemKind::AdmissionTicket);
        ((base.saturating_mul(i64::from(bps))) / 10_000).max(50)
    }
}
