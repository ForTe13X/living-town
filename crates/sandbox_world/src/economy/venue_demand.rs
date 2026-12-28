//! Wave 5 Live Responsive Venue Demand, Rolling 7-Day Telemetry, Dynamic Restock/Hiring
//! Adaptation, District Housing Pressure, and O(1) `WorldSupplySnapshot` for Client Overlays.

#![warn(clippy::unwrap_used)]

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use worldgen::Point;

use crate::economy::accounts::DynamicPriceTable;
use crate::economy::labor_market::LaborMarketSnapshot;
use crate::economy::production::{
    FacilityRole, FreightReplenishmentOrder, SupplySkuFamily, ToiletryStock,
};
use crate::economy::spoilage::SpoilageLedger;
use crate::households::HouseholdLedger;

pub const DEMAND_WINDOW_DAYS: usize = 7;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VenueDailyBucket {
    pub day: u32,
    pub visits: u32,
    pub stockouts: u32,
    pub restroom_uses: u32,
    pub shifts_worked: u32,
    pub revenue_cents: i64,
    pub expense_cents: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VenueDemandState {
    pub site: Point,
    pub role: FacilityRole,
    pub capacity_visits_per_day: u32,
    pub capacity_restroom_per_day: u32,
    pub target_staff_shifts_per_day: u8,
    pub restock_batch_size: u16,
    pub open_minute: u16,
    pub close_minute: u16,
    pub manual_closed: bool,
    pub last_staffed_day: u32,
    pub staffed_workers_today: u8,
    pub buckets: [VenueDailyBucket; DEMAND_WINDOW_DAYS],
}

impl VenueDemandState {
    pub fn new(site: Point, role: FacilityRole) -> Self {
        let (open_minute, close_minute) = role.open_hours();
        let target_staff = role.default_target_staff_shifts_per_day();
        let (cap_visits, cap_restroom, restock_batch) = match role {
            FacilityRole::Grocery => (40, 12, 16),
            FacilityRole::ClothingShop => (28, 10, 14),
            FacilityRole::Laundromat => (24, 10, 12),
            FacilityRole::Diner => (32, 18, 14),
            FacilityRole::Cafe => (28, 14, 12),
            FacilityRole::Entertainment => (45, 24, 12),
            FacilityRole::Clinic => (24, 16, 12),
            FacilityRole::Bookshop | FacilityRole::HardwareStore | FacilityRole::Hotel => {
                (24, 16, 12)
            }
            FacilityRole::PublicRestroom => (48, 36, 10),
            FacilityRole::SanitationDepot => (24, 24, 16),
            FacilityRole::UtilityPlant => (16, 8, 12),
            FacilityRole::School => (48, 28, 12),
            FacilityRole::Library => (36, 16, 10),
            FacilityRole::CivicBankPost => (32, 12, 10),
            FacilityRole::Warehouse => (24, 8, 24),
            _ => (20, 8, 16),
        };
        Self {
            site,
            role,
            capacity_visits_per_day: cap_visits,
            capacity_restroom_per_day: cap_restroom,
            target_staff_shifts_per_day: target_staff,
            restock_batch_size: restock_batch,
            open_minute,
            close_minute,
            manual_closed: false,
            last_staffed_day: 0,
            staffed_workers_today: 0,
            buckets: [VenueDailyBucket::default(); DEMAND_WINDOW_DAYS],
        }
    }

    fn bucket_mut(&mut self, day: u32) -> &mut VenueDailyBucket {
        let slot = (day as usize) % DEMAND_WINDOW_DAYS;
        let b = &mut self.buckets[slot];
        if b.day != day {
            *b = VenueDailyBucket {
                day,
                ..VenueDailyBucket::default()
            };
        }
        b
    }

    /// Aggregate rolling 7-day metrics ending at `current_day`:
    /// `(visits, stockouts, restroom_uses, shifts, net_margin_cents)`.
    pub fn rolling_7d_totals(&self, current_day: u32) -> (u32, u32, u32, u32, i64) {
        let min_day = current_day.saturating_sub((DEMAND_WINDOW_DAYS as u32).saturating_sub(1));
        let mut visits = 0u32;
        let mut stockouts = 0u32;
        let mut restrooms = 0u32;
        let mut shifts = 0u32;
        let mut margin = 0i64;
        for b in &self.buckets {
            if b.day >= min_day && b.day <= current_day && (b.day > 0 || current_day == 0) {
                visits = visits.saturating_add(b.visits);
                stockouts = stockouts.saturating_add(b.stockouts);
                restrooms = restrooms.saturating_add(b.restroom_uses);
                shifts = shifts.saturating_add(b.shifts_worked);
                margin = margin
                    .saturating_add(b.revenue_cents)
                    .saturating_sub(b.expense_cents);
            }
        }
        (visits, stockouts, restrooms, shifts, margin)
    }

    pub fn is_open_and_staffed(
        &self,
        minute_of_day: u16,
        current_day: u32,
        has_power: bool,
        any_shifts_globally: bool,
    ) -> bool {
        if self.manual_closed {
            return false;
        }
        if !has_power && !matches!(self.role, FacilityRole::PublicRestroom | FacilityRole::Farm) {
            return false;
        }
        let m = minute_of_day % 1_440;
        let in_hours = if self.open_minute == 0 && self.close_minute >= 1_440 {
            true
        } else {
            m >= self.open_minute && m < self.close_minute
        };
        if !in_hours {
            return false;
        }
        self.is_staffed(current_day, any_shifts_globally)
    }

    pub fn is_staffed(&self, current_day: u32, any_shifts_globally: bool) -> bool {
        if self.target_staff_shifts_per_day == 0 || self.role == FacilityRole::PublicRestroom {
            return true;
        }
        if self.staffed_workers_today > 0 && self.last_staffed_day == current_day {
            return true;
        }
        if current_day <= self.last_staffed_day.saturating_add(1) {
            return true;
        }
        // Grace period during initial boot before any shifts have been logged anywhere.
        !any_shifts_globally
    }
}

/// Lightweight per-venue live economic demand & stock snapshot for client HUD/overlays & AI.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct VenueDemandSnapshot {
    pub site: Point,
    pub role: FacilityRole,
    pub open_now: bool,
    pub staffed_now: bool,
    pub stock_ratio_01: f32,
    pub stockout_count_7d: u32,
    pub visits_7d: u32,
    pub utilization_01: f32,
    pub restroom_load_01: f32,
    pub avg_price_bps: u16,
    pub restock_batch_size: u16,
    pub hiring_demand: u8,
    pub net_margin_cents_7d: i64,
}

/// District housing vacancy & dynamic rent pressure derived from live occupancy + job density.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DistrictHousingPressure {
    pub district: Point,
    pub occupied_units: u32,
    pub total_units: u32,
    pub vacancy_rate_01: f32,
    pub rent_multiplier_bps: u16,
}

/// Compact O(1)-consumable regional supply chain, venue demand, and labor market snapshot
/// for `[M]` Atlas, ambient freight van pools, and `[F1]` telemetry.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WorldSupplySnapshot {
    pub tick: u64,
    pub minute_of_day: u16,
    pub active_deliveries: Vec<FreightReplenishmentOrder>,
    pub venues: Vec<VenueDemandSnapshot>,
    pub housing_pressure: Vec<DistrictHousingPressure>,
    pub total_employed_agents: u32,
    pub total_wages_paid_cents: i64,
    pub total_stockout_events: u32,
    pub open_venues_count: u32,
    pub low_stock_venues_count: u32,
    pub mean_price_index_bps: u16,
    #[serde(default)]
    pub labor: LaborMarketSnapshot,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VenueDemandLedger {
    #[serde(with = "crate::save::pairs::ordered")]
    pub venues: BTreeMap<Point, VenueDemandState>,
    #[serde(with = "crate::save::pairs::ordered")]
    pub district_housing: BTreeMap<Point, DistrictHousingPressure>,
    pub total_stockouts_all_time: u32,
    pub any_shifts_recorded: bool,
}

impl VenueDemandLedger {
    /// The initial roster and subsequent recruitment start from the
    /// same number of daily shifts. A demand pulse may add urgent posts.
    pub(crate) fn staffing_target(&self, site: Point, role: FacilityRole) -> u8 {
        self.venues
            .get(&site)
            .map_or_else(
                || role.default_target_staff_shifts_per_day(),
                |v| v.target_staff_shifts_per_day,
            )
            .max(1)
    }

    pub fn register_venue(&mut self, site: Point, role: FacilityRole) {
        self.venues
            .entry(site)
            .or_insert_with(|| VenueDemandState::new(site, role));
    }

    pub fn record_visit(&mut self, site: Point, role: FacilityRole, day: u32, revenue_cents: i64) {
        let v = self
            .venues
            .entry(site)
            .or_insert_with(|| VenueDemandState::new(site, role));
        let b = v.bucket_mut(day);
        b.visits = b.visits.saturating_add(1);
        if revenue_cents > 0 {
            b.revenue_cents = b.revenue_cents.saturating_add(revenue_cents);
        }
    }

    pub fn record_stockout(&mut self, site: Point, role: FacilityRole, day: u32) {
        let v = self
            .venues
            .entry(site)
            .or_insert_with(|| VenueDemandState::new(site, role));
        let b = v.bucket_mut(day);
        b.stockouts = b.stockouts.saturating_add(1);
        self.total_stockouts_all_time = self.total_stockouts_all_time.saturating_add(1);
    }

    pub fn record_restroom_use(&mut self, site: Point, day: u32) {
        let v = self
            .venues
            .entry(site)
            .or_insert_with(|| VenueDemandState::new(site, FacilityRole::PublicRestroom));
        let b = v.bucket_mut(day);
        b.restroom_uses = b.restroom_uses.saturating_add(1);
    }

    pub fn record_staff_shift(
        &mut self,
        site: Point,
        role: FacilityRole,
        day: u32,
        wage_cents: i64,
    ) {
        self.any_shifts_recorded = true;
        let v = self
            .venues
            .entry(site)
            .or_insert_with(|| VenueDemandState::new(site, role));
        if v.last_staffed_day != day {
            v.staffed_workers_today = 0;
            v.last_staffed_day = day;
        }
        v.staffed_workers_today = v.staffed_workers_today.saturating_add(1);
        let b = v.bucket_mut(day);
        b.shifts_worked = b.shifts_worked.saturating_add(1);
        if wage_cents > 0 {
            b.expense_cents = b.expense_cents.saturating_add(wage_cents);
        }
    }

    pub fn record_wholesale_expense(&mut self, site: Point, day: u32, expense_cents: i64) {
        if expense_cents <= 0 {
            return;
        }
        if let Some(v) = self.venues.get_mut(&site) {
            let b = v.bucket_mut(day);
            b.expense_cents = b.expense_cents.saturating_add(expense_cents);
        }
    }

    pub fn is_venue_open_and_staffed(
        &self,
        site: Point,
        minute_of_day: u16,
        current_day: u32,
        has_power: bool,
    ) -> bool {
        match self.venues.get(&site) {
            Some(v) => v.is_open_and_staffed(
                minute_of_day,
                current_day,
                has_power,
                self.any_shifts_recorded,
            ),
            None => has_power,
        }
    }

    pub fn restock_batch_for(&self, site: Point, role: FacilityRole, sku: SupplySkuFamily) -> u16 {
        self.venues
            .get(&site)
            .map_or_else(|| role.target_stock(sku), |v| v.restock_batch_size)
            .clamp(6, 48)
    }

    pub fn rent_multiplier_bps_for_district(&self, district: Point) -> u16 {
        self.district_housing
            .get(&district)
            .map_or(10_000, |p| p.rent_multiplier_bps)
    }

    /// Rebalance dynamic prices (`[50%, 200%]`), restock batch sizes, and hiring demand
    /// from rolling 7-day visits, stockouts, utilization, and net margins.
    pub fn rebalance_prices_and_restock(
        &mut self,
        current_day: u32,
        spoilage: &SpoilageLedger,
        prices: &mut DynamicPriceTable,
        toiletry_stocks: &BTreeMap<Point, ToiletryStock>,
        regional_price_bps: u16,
    ) {
        for v in self.venues.values_mut() {
            let (visits_7d, stockouts_7d, restrooms_7d, shifts_7d, margin_7d) =
                v.rolling_7d_totals(current_day);

            // Adapt restock batch size to observed stockouts & traffic velocity.
            let weekly_cap = v.capacity_visits_per_day.saturating_mul(7).max(1);
            if stockouts_7d > 0 || visits_7d > (weekly_cap * 3) / 4 {
                v.restock_batch_size = v.restock_batch_size.saturating_add(4).min(48);
            } else if stockouts_7d == 0 && visits_7d < weekly_cap / 5 {
                v.restock_batch_size = v.restock_batch_size.saturating_sub(2).max(6);
            }

            // Adapt staffing target from utilization and profitability.
            if v.role == FacilityRole::PublicRestroom {
                let restroom_cap = v.capacity_restroom_per_day.saturating_mul(7).max(1);
                let restroom_util = (restrooms_7d as f32) / (restroom_cap as f32);
                let dirty = toiletry_stocks
                    .get(&v.site)
                    .is_some_and(ToiletryStock::is_dirty);
                if dirty || restroom_util > 0.65 || stockouts_7d >= 1 {
                    v.target_staff_shifts_per_day =
                        v.target_staff_shifts_per_day.saturating_add(1).clamp(1, 3);
                } else if restroom_util < 0.20 && stockouts_7d == 0 {
                    v.target_staff_shifts_per_day = 1;
                }
            } else {
                let util = (visits_7d as f32) / (weekly_cap as f32);
                if (util > 0.75 || stockouts_7d >= 2) && margin_7d >= 0 {
                    v.target_staff_shifts_per_day =
                        v.target_staff_shifts_per_day.saturating_add(1).min(6);
                } else if util < 0.15 && margin_7d < -5_000 && shifts_7d > 7 {
                    v.target_staff_shifts_per_day =
                        v.target_staff_shifts_per_day.saturating_sub(1).max(1);
                }
            }

            // Update dynamic prices for every SKU stocked by this venue.
            for &sku in v.role.stocked_families() {
                let item = sku.to_item_kind();
                let target = v.role.target_stock(sku);
                let qty = if v.role == FacilityRole::PublicRestroom {
                    toiletry_stocks.get(&v.site).map_or(0, |t| match sku {
                        SupplySkuFamily::ToiletPaper => t.toilet_paper_rolls,
                        SupplySkuFamily::Soap => t.soap_uses,
                        _ => 0,
                    })
                } else {
                    spoilage.site_qty(v.site, item)
                };
                prices.update_from_demand_and_stock(
                    v.site,
                    item,
                    qty,
                    target,
                    stockouts_7d,
                    visits_7d,
                    regional_price_bps,
                );
            }
        }
    }

    /// Recompute district housing vacancy rates and rent pressure multipliers (`[75%, 160%]`).
    pub fn recompute_housing_pressure(&mut self, households: &HouseholdLedger) {
        let mut occupied_by_district: BTreeMap<Point, u32> = BTreeMap::new();
        for h in &households.households {
            *occupied_by_district.entry(h.district).or_default() += 1;
        }
        // Tally active commercial/industrial hiring demand per nearby district anchor.
        let mut hiring_near_district: BTreeMap<Point, u32> = BTreeMap::new();
        for v in self.venues.values() {
            if let Some(&nearest_d) = occupied_by_district.keys().min_by_key(|d| {
                d.x.abs_diff(v.site.x)
                    .saturating_add(d.y.abs_diff(v.site.y))
            }) {
                *hiring_near_district.entry(nearest_d).or_default() +=
                    u32::from(v.target_staff_shifts_per_day);
            }
        }
        self.district_housing.clear();
        for (district, occupied) in occupied_by_district {
            let job_pull = hiring_near_district.get(&district).copied().unwrap_or(0);
            // Tighter vacancy in job-dense districts, looser vacancy in quiet suburbs.
            let buffer = if job_pull > occupied {
                (occupied / 16).max(1)
            } else {
                (occupied / 6).max(2)
            };
            let total = occupied.saturating_add(buffer).max(1);
            let vacancy = ((total.saturating_sub(occupied)) as f32 / total as f32).clamp(0.0, 1.0);
            // Low vacancy (< 10%) pushes rent multiplier up to 160%; high vacancy (> 25%) softens to 75%.
            let rent_bps = if vacancy < 0.10 {
                let tightness = (0.10 - vacancy) / 0.10;
                (10_000.0 + tightness * 6_000.0).round() as u16
            } else if vacancy > 0.25 {
                let slack = ((vacancy - 0.25) / 0.50).min(1.0);
                (10_000.0 - slack * 2_500.0).round() as u16
            } else {
                10_000
            };
            self.district_housing.insert(
                district,
                DistrictHousingPressure {
                    district,
                    occupied_units: occupied,
                    total_units: total,
                    vacancy_rate_01: vacancy,
                    rent_multiplier_bps: rent_bps.clamp(7_500, 16_000),
                },
            );
        }
    }

    pub fn venue_stock_ratio(
        v: &VenueDemandState,
        spoilage: &SpoilageLedger,
        toiletry_stocks: &BTreeMap<Point, ToiletryStock>,
    ) -> f32 {
        let families = v.role.stocked_families();
        if families.is_empty() {
            let out = v.role.default_output_item();
            let qty = spoilage.site_qty(v.site, out);
            return (f32::from(qty) / 24.0).clamp(0.0, 1.0);
        }
        let mut have = 0u32;
        let mut target = 0u32;
        for &sku in families {
            let t = u32::from(v.role.target_stock(sku));
            target = target.saturating_add(t);
            let q = if v.role == FacilityRole::PublicRestroom {
                u32::from(toiletry_stocks.get(&v.site).map_or(0, |ts| match sku {
                    SupplySkuFamily::ToiletPaper => ts.toilet_paper_rolls,
                    SupplySkuFamily::Soap => ts.soap_uses,
                    _ => 0,
                }))
            } else {
                u32::from(spoilage.site_qty(v.site, sku.to_item_kind()))
            };
            have = have.saturating_add(q.min(t));
        }
        if target == 0 {
            1.0
        } else {
            (have as f32 / target as f32).clamp(0.0, 1.0)
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build_world_supply_snapshot(
        &self,
        tick: u64,
        minute_of_day: u16,
        current_day: u32,
        active_deliveries: &[FreightReplenishmentOrder],
        spoilage: &SpoilageLedger,
        prices: &DynamicPriceTable,
        toiletry_stocks: &BTreeMap<Point, ToiletryStock>,
        total_employed_agents: u32,
        total_wages_paid_cents: i64,
        has_power: impl Fn(Point) -> bool,
    ) -> WorldSupplySnapshot {
        let mut venues = Vec::with_capacity(self.venues.len());
        let mut open_venues_count = 0u32;
        let mut low_stock_venues_count = 0u32;
        let mut price_sum = 0u64;

        for v in self.venues.values() {
            let (visits_7d, stockouts_7d, restrooms_7d, _shifts_7d, margin_7d) =
                v.rolling_7d_totals(current_day);
            let powered = has_power(v.site);
            let staffed_now = v.is_staffed(current_day, self.any_shifts_recorded);
            let open_now = v.is_open_and_staffed(
                minute_of_day,
                current_day,
                powered,
                self.any_shifts_recorded,
            );
            let stock_ratio_01 = Self::venue_stock_ratio(v, spoilage, toiletry_stocks);
            let weekly_cap = v.capacity_visits_per_day.saturating_mul(7).max(1);
            let utilization_01 = (visits_7d as f32 / weekly_cap as f32).clamp(0.0, 1.0);
            let restroom_cap = v.capacity_restroom_per_day.saturating_mul(7).max(1);
            let restroom_load_01 = (restrooms_7d as f32 / restroom_cap as f32).clamp(0.0, 1.0);
            let avg_price_bps = prices.average_multiplier_bps_at(v.site);
            let active_staff_today = if v.last_staffed_day == current_day {
                v.staffed_workers_today
            } else {
                0
            };
            let hiring_demand = v
                .target_staff_shifts_per_day
                .saturating_sub(active_staff_today);

            if open_now {
                open_venues_count = open_venues_count.saturating_add(1);
            }
            if stock_ratio_01 < 0.35 {
                low_stock_venues_count = low_stock_venues_count.saturating_add(1);
            }
            price_sum = price_sum.saturating_add(u64::from(avg_price_bps));

            venues.push(VenueDemandSnapshot {
                site: v.site,
                role: v.role,
                open_now,
                staffed_now,
                stock_ratio_01,
                stockout_count_7d: stockouts_7d,
                visits_7d,
                utilization_01,
                restroom_load_01,
                avg_price_bps,
                restock_batch_size: v.restock_batch_size,
                hiring_demand,
                net_margin_cents_7d: margin_7d,
            });
        }

        let mean_price_index_bps = if venues.is_empty() {
            DynamicPriceTable::BASE_BPS
        } else {
            (price_sum / venues.len() as u64).clamp(
                u64::from(DynamicPriceTable::MIN_BPS),
                u64::from(DynamicPriceTable::MAX_BPS),
            ) as u16
        };

        WorldSupplySnapshot {
            tick,
            minute_of_day,
            active_deliveries: active_deliveries.to_vec(),
            venues,
            housing_pressure: self.district_housing.values().copied().collect(),
            total_employed_agents,
            total_wages_paid_cents,
            total_stockout_events: self.total_stockouts_all_time,
            open_venues_count,
            low_stock_venues_count,
            mean_price_index_bps,
            labor: LaborMarketSnapshot::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stock::ItemKind;

    #[test]
    fn venue_demand_adapts_prices_restock_batch_and_open_staffed_state() {
        let mut demand = VenueDemandLedger::default();
        let shop = Point::new(12, 18);
        demand.register_venue(shop, FacilityRole::Grocery);

        // Open at 10:00, closed at 03:00.
        assert!(demand.is_venue_open_and_staffed(shop, 10 * 60, 0, true));
        assert!(!demand.is_venue_open_and_staffed(shop, 3 * 60, 0, true));
        assert!(!demand.is_venue_open_and_staffed(shop, 10 * 60, 0, false));

        // Record shift on day 1 -> stays staffed on day 1-2, closes if unstaffed by day 4.
        demand.record_staff_shift(shop, FacilityRole::Grocery, 1, 10_800);
        assert!(demand.is_venue_open_and_staffed(shop, 10 * 60, 1, true));
        assert!(demand.is_venue_open_and_staffed(shop, 10 * 60, 2, true));
        assert!(!demand.is_venue_open_and_staffed(shop, 10 * 60, 4, true));

        // Stockouts increase restock batch size and drive bounded dynamic price surge.
        let initial_batch =
            demand.restock_batch_for(shop, FacilityRole::Grocery, SupplySkuFamily::Bread);
        for _ in 0..3 {
            demand.record_stockout(shop, FacilityRole::Grocery, 2);
        }
        let spoilage = SpoilageLedger::default();
        let mut prices = DynamicPriceTable::default();
        let toiletries = BTreeMap::new();
        demand.rebalance_prices_and_restock(2, &spoilage, &mut prices, &toiletries, 10_500);
        assert!(
            demand.restock_batch_for(shop, FacilityRole::Grocery, SupplySkuFamily::Bread)
                > initial_batch
        );
        assert!(prices.multiplier_bps(shop, ItemKind::Bread) > DynamicPriceTable::BASE_BPS);
        assert!(prices.multiplier_bps(shop, ItemKind::Bread) <= DynamicPriceTable::MAX_BPS);
    }
}
