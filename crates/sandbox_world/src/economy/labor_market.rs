//! Wave 6 Track 2: Self-Adjusting Multi-Sector Labor Market (`LaborMarketState`),
//! Dynamic Unmet-Need Wage Offers (`[80%, 220%]`), O(unemployed + sampled adults)
//! Hiring & Transfers, Strict Demographic Labor Guard (zero child/retiree factory shifts),
//! Zero-Sum Retiree Pensions, Priority `Blackboard` Tickets, and Bid-Rent Household Relocation.

#![warn(clippy::unwrap_used)]

use std::collections::BTreeMap;

use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};
use worldgen::{Point, regional::TransectZone, storeys::StoreyPosition};

use crate::agents::{AgentId, AgentStore, FLAG_ALIVE};
use crate::ai::blackboard::{Blackboard, BlackboardJobKind, TicketStatus};
use crate::economy::production::{
    DIRTY_CLEANLINESS_THRESHOLD, FacilityRole, ProductionAndClinicLedger, SupplySkuFamily,
    ToiletryStock,
};
use crate::economy::spoilage::SpoilageLedger;
use crate::economy::venue_demand::VenueDemandLedger;
use crate::economy::waste::WasteLedger;
use crate::households::{AgeBracket, HouseholdLedger};
use crate::housing::{HousingMarket, Listing};
use crate::stock::ItemKind;
use crate::urban_demographics::{DwellingOffer, score_relocation_dwelling};
use crate::utilities_sim::UtilitiesSimState;

/// Minimum dynamic wage multiplier in basis points (`80%` of base facility wage).
pub const MIN_WAGE_MULTIPLIER_BPS: u16 = 8_000;
/// Neutral dynamic wage multiplier in basis points (`100%` of base facility wage).
pub const BASE_WAGE_MULTIPLIER_BPS: u16 = 10_000;
/// Maximum dynamic wage multiplier in basis points (`220%` of base facility wage).
pub const MAX_WAGE_MULTIPLIER_BPS: u16 = 22_000;
/// Default daily zero-sum municipal pension paid to `AgeBracket::Retiree` (`age >= 65`).
pub const DEFAULT_DAILY_RETIREE_PENSION_CENTS: i64 = 1_200;
/// Maximum employed adults sampled per market pulse for job transfers (keeps pulse O(1) at scale).
const MAX_TRANSFER_SAMPLE_PER_PULSE: usize = 32;
/// Minimum net utility improvement (`$3.50/hr`) required to transfer an employed adult.
const TRANSFER_HYSTERESIS_CENTS: i64 = 350;
/// The same distance bound governs initial offers, later moves and
/// the routines that dispatch the employee from their home.
pub const MAX_HIRING_COMMUTE_TILES: u32 = 220;
/// Cooldown between household relocations (`1` circadian day = `1440` ticks).
const RELOCATION_COOLDOWN_TICKS: u64 = 1_440;

/// Eight macroeconomic labor sectors partitioning all typed physical facilities.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum LaborSector {
    AgricultureFood,
    #[default]
    ManufacturingApparel,
    LogisticsFreight,
    RetailHospitality,
    HealthcarePharmacy,
    SanitationUtilities,
    EducationCivic,
    EntertainmentLeisure,
}

impl LaborSector {
    pub const ALL: [Self; 8] = [
        Self::AgricultureFood,
        Self::ManufacturingApparel,
        Self::LogisticsFreight,
        Self::RetailHospitality,
        Self::HealthcarePharmacy,
        Self::SanitationUtilities,
        Self::EducationCivic,
        Self::EntertainmentLeisure,
    ];

    pub const fn index(self) -> usize {
        match self {
            Self::AgricultureFood => 0,
            Self::ManufacturingApparel => 1,
            Self::LogisticsFreight => 2,
            Self::RetailHospitality => 3,
            Self::HealthcarePharmacy => 4,
            Self::SanitationUtilities => 5,
            Self::EducationCivic => 6,
            Self::EntertainmentLeisure => 7,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::AgricultureFood => "Agriculture & Food",
            Self::ManufacturingApparel => "Manufacturing & Apparel",
            Self::LogisticsFreight => "Logistics & Freight",
            Self::RetailHospitality => "Retail & Hospitality",
            Self::HealthcarePharmacy => "Healthcare & Pharmacy",
            Self::SanitationUtilities => "Sanitation & Utilities",
            Self::EducationCivic => "Education & Civic",
            Self::EntertainmentLeisure => "Entertainment & Leisure",
        }
    }

    pub const fn from_facility_role(role: FacilityRole) -> Self {
        role.labor_sector()
    }

    pub const fn base_wage_cents_per_hour(self) -> i64 {
        match self {
            Self::AgricultureFood => 1_500,
            Self::ManufacturingApparel => 1_700,
            Self::LogisticsFreight => 1_600,
            Self::RetailHospitality => 1_350,
            Self::HealthcarePharmacy => 2_400,
            Self::SanitationUtilities => 1_650,
            Self::EducationCivic => 1_850,
            Self::EntertainmentLeisure => 1_350,
        }
    }

    /// Canonical 1-byte role code aligned with client workwear & inspector HUDs.
    pub const fn work_role_code(self) -> u8 {
        match self {
            Self::AgricultureFood => 1,
            Self::ManufacturingApparel => 2,
            Self::LogisticsFreight => 3,
            Self::RetailHospitality => 4,
            Self::HealthcarePharmacy => 6,
            Self::SanitationUtilities => 7,
            Self::EducationCivic => 8,
            Self::EntertainmentLeisure => 9,
        }
    }
}

/// Live facility hiring ticket with dynamic wage offer and unmet-need urgency.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct JobOpening {
    pub site: Point,
    pub role: FacilityRole,
    pub sector: LaborSector,
    pub open_shifts: u8,
    pub current_staff: u8,
    pub target_staff: u8,
    pub offered_wage_cents_per_hour: i64,
    pub wage_multiplier_bps: u16,
    pub urgency_01: f32,
}

/// Per-sector labor employment, vacancy, wage index, and shortage pressure summary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SectorLaborSnapshot {
    pub sector: LaborSector,
    pub employed: u32,
    pub open_vacancies: u32,
    pub avg_wage_cents_per_hour: i64,
    pub wage_index_bps: u16,
    pub pressure_01: f32,
}

/// Compact O(1)-consumable regional labor market & civic service telemetry snapshot.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LaborMarketSnapshot {
    pub sectors: Vec<SectorLaborSnapshot>,
    pub total_employed: u32,
    pub total_unemployed_adults: u32,
    pub total_vacancies: u32,
    pub youth_in_school: u32,
    pub retirees_on_pension: u32,
    pub mean_wage_index_bps: u16,
    pub dirty_restrooms_count: u32,
    pub restrooms_cleaned_total: u64,
    pub sick_agents_count: u32,
    pub clinic_patients_treated_total: u64,
    pub apparel_purchases_total: u64,
    pub utility_outages_count: u32,
    pub utility_repairs_total: u64,
    pub total_hires: u64,
    pub total_job_transfers: u64,
    pub total_household_relocations: u64,
    pub total_pensions_paid_cents: i64,
    pub freight_staffing_ratio_01: f32,
    pub active_deliveries_count: u32,
}

/// Summary returned by one `Sandbox::step_labor_market_adjustment` pulse.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaborMarketAdjustmentSummary {
    pub openings_count: usize,
    pub hires: usize,
    pub transfers: usize,
    pub relocations: usize,
    pub pensions_paid_cents: i64,
    pub mean_wage_index_bps: u16,
}

/// Self-adjusting labor market ledger tracking per-facility dynamic wage offers, openings,
/// blackboard work ticket deduplication, hiring/transfer counters, and housing relocations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LaborMarketState {
    pub openings: Vec<JobOpening>,
    #[serde(with = "crate::save::pairs::ordered")]
    pub facility_wage_bps: BTreeMap<Point, u16>,
    #[serde(with = "crate::save::pairs::ordered")]
    pub facility_urgency_01: BTreeMap<Point, f32>,
    pub vacant_dwellings: Vec<DwellingOffer>,
    #[serde(with = "crate::save::pairs::hashed")]
    pub last_relocation_tick: FxHashMap<u64, u64>,
    #[serde(with = "crate::save::pairs::hashed")]
    pub active_tickets: FxHashMap<(Point, u8), u64>,
    pub transfer_cursor: usize,
    pub last_pulse_tick: u64,
    pub last_pension_settlement_day: u32,
    pub restrooms_cleaned_total: u64,
    pub clinic_patients_treated_total: u64,
    pub apparel_purchases_total: u64,
    pub utility_repairs_total: u64,
    pub total_hires: u64,
    pub total_job_transfers: u64,
    pub total_household_relocations: u64,
    pub total_pensions_paid_cents: i64,
    pub last_mean_wage_index_bps: u16,
    pub last_freight_staffing_ratio_01: f32,
}

impl Default for LaborMarketState {
    fn default() -> Self {
        Self {
            openings: Vec::new(),
            facility_wage_bps: BTreeMap::new(),
            facility_urgency_01: BTreeMap::new(),
            vacant_dwellings: Vec::new(),
            last_relocation_tick: FxHashMap::default(),
            active_tickets: FxHashMap::default(),
            transfer_cursor: 0,
            last_pulse_tick: 0,
            last_pension_settlement_day: 0,
            restrooms_cleaned_total: 0,
            clinic_patients_treated_total: 0,
            apparel_purchases_total: 0,
            utility_repairs_total: 0,
            total_hires: 0,
            total_job_transfers: 0,
            total_household_relocations: 0,
            total_pensions_paid_cents: 0,
            last_mean_wage_index_bps: BASE_WAGE_MULTIPLIER_BPS,
            last_freight_staffing_ratio_01: 1.0,
        }
    }
}

#[inline]
const fn mix_u64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Deterministic worker aptitude bonus in `[-150, +350]` cents/hour equivalent for `(stable_id, sector)`.
pub const fn aptitude_fit_cents(stable_id: u64, sector: LaborSector) -> i64 {
    let h = mix_u64(stable_id ^ ((sector.index() as u64 + 1).wrapping_mul(0x517c_c1b7_2722_0a95)));
    let raw = (h % 501) as i64;
    raw - 150
}

/// Hourly commute disutility penalty in integer cents equivalent.
pub fn commute_penalty_cents(home: Point, workplace: Point, has_car: bool) -> i64 {
    let dist_m = i64::from(home.x.abs_diff(workplace.x)) + i64::from(home.y.abs_diff(workplace.y));
    if has_car {
        (dist_m / 8).min(900)
    } else {
        (dist_m / 3).min(1_800)
    }
}

const fn blackboard_kind_tag(kind: BlackboardJobKind) -> u8 {
    match kind {
        BlackboardJobKind::UnloadVan => 1,
        BlackboardJobKind::RestockShelf => 2,
        BlackboardJobKind::ChangeLinen => 3,
        BlackboardJobKind::TreatPatient => 4,
        BlackboardJobKind::KilnFire => 5,
        BlackboardJobKind::DeliverMail => 6,
        BlackboardJobKind::RunLaundry => 7,
        BlackboardJobKind::EmptyLitterBin => 8,
        BlackboardJobKind::RepairRelay => 9,
    }
}

fn agent_is_live(agents: &AgentStore, id: AgentId) -> bool {
    agents.is_empty() || agents.is_alive(id)
}

impl LaborMarketState {
    /// Register an unoccupied residential dwelling available for bid-rent household relocation.
    pub fn register_vacant_dwelling(&mut self, offer: DwellingOffer) {
        if !self
            .vacant_dwellings
            .iter()
            .any(|d| d.building == offer.building)
        {
            self.vacant_dwellings.push(offer);
        }
    }

    /// Current live dynamic hourly wage offered at `site` for `role` (`[80%, 220%]` of base).
    pub fn offered_wage_cents(&self, site: Point, role: FacilityRole) -> i64 {
        let bps = self
            .facility_wage_bps
            .get(&site)
            .copied()
            .unwrap_or(BASE_WAGE_MULTIPLIER_BPS)
            .clamp(MIN_WAGE_MULTIPLIER_BPS, MAX_WAGE_MULTIPLIER_BPS);
        ((role.hourly_wage_cents() * i64::from(bps)) / 10_000).max(500)
    }

    /// Count active sanitation workers currently employed at `PublicRestroom` or `SanitationDepot`.
    pub fn active_sanitation_workers(
        &self,
        households: &HouseholdLedger,
        production: &ProductionAndClinicLedger,
        agents: &AgentStore,
    ) -> usize {
        let mut count = 0usize;
        for hh in &households.households {
            for m in &hh.members {
                if m.bracket != AgeBracket::Adult || !agent_is_live(agents, m.agent) {
                    continue;
                }
                let role = m
                    .occupation_role
                    .or_else(|| m.workplace.and_then(|wp| production.role_of(wp)));
                if matches!(
                    role,
                    Some(FacilityRole::PublicRestroom | FacilityRole::SanitationDepot)
                ) {
                    count += 1;
                }
            }
        }
        count
    }

    /// Compute regional freight/warehouse staffing ratio (`0.0..=1.5`; returns `1.0` when no
    /// `Warehouse` is registered so legacy minimal tests keep baseline transit speed).
    pub fn compute_freight_staffing_ratio(
        &self,
        households: &HouseholdLedger,
        production: &ProductionAndClinicLedger,
        venue_demand: &VenueDemandLedger,
        agents: &AgentStore,
    ) -> f32 {
        let mut target_total = 0u32;
        let mut staff_total = 0u32;
        let mut warehouse_count = 0u32;

        for (&site, &role) in &production.facility_roles {
            if role != FacilityRole::Warehouse {
                continue;
            }
            warehouse_count += 1;
            let target = u32::from(
                venue_demand
                    .venues
                    .get(&site)
                    .map_or(role.default_target_staff_shifts_per_day(), |v| {
                        v.target_staff_shifts_per_day.max(1)
                    }),
            );
            target_total = target_total.saturating_add(target);
            staff_total = staff_total.saturating_add(Self::count_facility_staff(
                site, households, production, agents,
            ));
        }
        if warehouse_count == 0 || target_total == 0 {
            return 1.0;
        }
        (staff_total as f32 / target_total as f32).clamp(0.0, 1.5)
    }

    /// Map `freight_staffing_ratio` (`0.0..=1.5`) onto freight transit speed multiplier (`0.25..=1.50`).
    pub fn freight_speed_multiplier(staffing_ratio: f32) -> f32 {
        let r = if staffing_ratio.is_finite() {
            staffing_ratio.clamp(0.0, 1.5)
        } else {
            1.0
        };
        if r <= 0.01 {
            0.25
        } else if r < 1.0 {
            0.25 + 0.75 * r
        } else {
            1.0 + (r - 1.0)
        }
    }

    /// Count deduplicated live adult staff currently assigned to `site`.
    pub fn count_facility_staff(
        site: Point,
        households: &HouseholdLedger,
        production: &ProductionAndClinicLedger,
        agents: &AgentStore,
    ) -> u32 {
        let mut seen: FxHashSet<AgentId> = FxHashSet::default();
        if let Some(roster) = households.workplace_rosters.get(&site) {
            for &aid in roster {
                if agent_is_live(agents, aid) {
                    seen.insert(aid);
                }
            }
        }
        if let Some(f) = production.factories.get(&site) {
            for &aid in &f.assigned_workers {
                if agent_is_live(agents, aid) {
                    seen.insert(aid);
                }
            }
        }
        seen.len() as u32
    }

    /// Count live agents with medical conditions or low health (`< 65`).
    pub fn count_sick_agents(agents: &AgentStore) -> u32 {
        let mut sick = 0u32;
        for (idx, km) in agents.kinematics().iter().enumerate() {
            if (km.flags & FLAG_ALIVE) == 0 {
                continue;
            }
            let id = AgentId(idx as u32);
            let cond = agents.conditions_of(id);
            let needs = agents.needs_of(id);
            if cond.any_medical() || needs.health < 65 {
                sick = sick.saturating_add(1);
            }
        }
        sick
    }

    /// Count districts currently experiencing a power or water outage.
    pub fn count_utility_outages(
        utilities_sim: &UtilitiesSimState,
        global_power_on: bool,
        global_water_on: bool,
    ) -> u32 {
        let mut outages = utilities_sim
            .districts
            .values()
            .filter(|d| !d.power_on || !d.water_on)
            .count() as u32;
        if (!global_power_on || !global_water_on) && outages == 0 {
            outages = 1;
        }
        outages
    }

    /// Count public/venue restrooms that are dirty (`cleanliness_01 < 0.45`) or out of toiletries.
    pub fn count_dirty_restrooms(
        toiletry_stocks: &BTreeMap<Point, ToiletryStock>,
        production: &ProductionAndClinicLedger,
        venue_demand: &VenueDemandLedger,
    ) -> u32 {
        toiletry_stocks
            .iter()
            .filter(|&(&pt, ts)| {
                let is_venue =
                    production.role_of(pt).is_some() || venue_demand.venues.contains_key(&pt);
                is_venue
                    && (ts.cleanliness_01 < DIRTY_CLEANLINESS_THRESHOLD
                        || ts.toilet_paper_rolls == 0
                        || ts.soap_uses == 0)
            })
            .count() as u32
    }

    fn post_dedup_ticket(
        &mut self,
        blackboard: &mut Blackboard,
        site: Point,
        kind: BlackboardJobKind,
        item: Option<ItemKind>,
        priority: u16,
        now_tick: u64,
    ) {
        let key = (site, blackboard_kind_tag(kind));
        if let Some(&tid) = self.active_tickets.get(&key)
            && blackboard.get(tid).is_some_and(|t| {
                matches!(
                    t.status,
                    TicketStatus::Open | TicketStatus::Claimed(_) | TicketStatus::InProgress(_)
                ) && t.expires_tick > now_tick
            })
        {
            return;
        }
        let tid = blackboard.post_ticket(
            site,
            site,
            kind,
            StoreyPosition {
                point: site,
                level: 0,
            },
            item,
            Some(priority),
            now_tick,
            240,
        );
        self.active_tickets.insert(key, tid);
    }

    /// Enforce strict demographic employment rules:
    /// - Youth (`age < 18`) NEVER hold paid commercial/factory jobs.
    /// - Retirees (`age >= 65`) NEVER hold paid commercial/factory jobs.
    /// - Existing employed adults have `occupation_role`, `work_sector`, and live wage backfilled.
    pub fn enforce_demographics_and_sync_roles(
        &self,
        households: &mut HouseholdLedger,
        production: &mut ProductionAndClinicLedger,
    ) {
        for hh in &mut households.households {
            for m in &mut hh.members {
                m.bracket = AgeBracket::from_age(m.age_years);
                if m.bracket != AgeBracket::Adult {
                    if let Some(old_wp) = m.workplace.take() {
                        if let Some(roster) = households.workplace_rosters.get_mut(&old_wp) {
                            roster.retain(|&id| id != m.agent);
                        }
                        production.unassign_worker(old_wp, m.agent);
                    }
                    m.occupation_role = None;
                    m.work_sector = None;
                    m.wage_cents_per_hour = 0;
                    continue;
                }
                if let Some(wp) = m.workplace {
                    let role = m
                        .occupation_role
                        .or_else(|| production.role_of(wp))
                        .unwrap_or(FacilityRole::Factory);
                    m.occupation_role = Some(role);
                    m.work_sector = Some(role.labor_sector());
                    m.wage_cents_per_hour = self.offered_wage_cents(wp, role);
                    let roster = households.workplace_rosters.entry(wp).or_default();
                    if !roster.contains(&m.agent) {
                        roster.push(m.agent);
                    }
                } else {
                    m.occupation_role = None;
                    m.work_sector = None;
                    m.wage_cents_per_hour = 0;
                }
            }
        }
    }

    /// Aggregate live unmet-need signals across the entire town, recompute dynamic per-facility
    /// wage offers (`[80%, 220%]`), rebuild `self.openings`, and post priority `Blackboard` tickets.
    #[allow(clippy::too_many_arguments)]
    pub fn recompute_openings_and_wages(
        &mut self,
        now_tick: u64,
        current_day: u32,
        households: &HouseholdLedger,
        agents: &AgentStore,
        production: &mut ProductionAndClinicLedger,
        venue_demand: &mut VenueDemandLedger,
        spoilage: &SpoilageLedger,
        toiletry_stocks: &BTreeMap<Point, ToiletryStock>,
        waste: &WasteLedger,
        utilities_sim: &UtilitiesSimState,
        global_power_on: bool,
        global_water_on: bool,
        blackboard: &mut Blackboard,
    ) {
        self.last_pulse_tick = now_tick;
        blackboard.expire_stale(now_tick);

        let dirty_restrooms =
            Self::count_dirty_restrooms(toiletry_stocks, production, venue_demand);
        let full_bins = waste.full_bins_count();
        let sick_agents = Self::count_sick_agents(agents);
        let active_admissions = production.admissions.len() as u32;
        let utility_outages =
            Self::count_utility_outages(utilities_sim, global_power_on, global_water_on);
        let active_freight = production
            .freight_orders
            .iter()
            .filter(|o| o.in_transit)
            .count() as u32;
        let (youth_count, _adult_count, _retiree_count) = households.demographic_counts();

        // Collect all registered facilities deterministically.
        let mut facilities: BTreeMap<Point, FacilityRole> = BTreeMap::new();
        for (&pt, &role) in &production.facility_roles {
            facilities.insert(pt, role);
        }
        for (&pt, v) in &venue_demand.venues {
            facilities.entry(pt).or_insert(v.role);
        }

        // Count citywide stockouts & apparel shortages for upstream producer demand signals.
        let mut city_stockouts = 0u32;
        let mut apparel_shortages = 0u32;
        for (&site, &role) in &facilities {
            if let Some(v) = venue_demand.venues.get(&site) {
                let (_, so, _, _, _) = v.rolling_7d_totals(current_day);
                city_stockouts = city_stockouts.saturating_add(so);
            }
            if matches!(
                role,
                FacilityRole::ClothingShop | FacilityRole::TextileApparelWorks
            ) && spoilage.site_qty(site, ItemKind::Cloth) < 8
            {
                apparel_shortages = apparel_shortages.saturating_add(1);
            }
        }

        self.openings.clear();
        let mut bps_sum = 0u64;
        let mut facility_count = 0u64;

        for (site, role) in facilities {
            if venue_demand
                .venues
                .get(&site)
                .is_some_and(|v| v.manual_closed)
            {
                continue;
            }
            let current_staff =
                Self::count_facility_staff(site, households, production, agents).min(255) as u8;
            let mut target_staff = venue_demand.staffing_target(site, role);
            let (visits_7d, stockouts_7d, margin_7d) =
                venue_demand.venues.get(&site).map_or((0, 0, 0), |v| {
                    let (vis, so, _, _, margin) = v.rolling_7d_totals(current_day);
                    (vis, so, margin)
                });
            let stock_ratio = venue_demand.venues.get(&site).map_or(1.0, |v| {
                VenueDemandLedger::venue_stock_ratio(v, spoilage, toiletry_stocks)
            });

            let mut bonus_bps: i32 = 0;
            let mut urgency: f32 = 0.0;

            // Sector-specific unmet-need feedback signals -> dynamic target staffing & wage spikes!
            match role {
                FacilityRole::PublicRestroom | FacilityRole::SanitationDepot => {
                    let local_dirty = toiletry_stocks.get(&site).is_some_and(|t| {
                        t.cleanliness_01 < DIRTY_CLEANLINESS_THRESHOLD
                            || t.toilet_paper_rolls <= 2
                            || t.soap_uses <= 3
                    });
                    if local_dirty || dirty_restrooms > 0 || full_bins > 0 {
                        let severity = u32::from(local_dirty) * 2 + dirty_restrooms + full_bins;
                        target_staff = target_staff.clamp(2, 4);
                        bonus_bps += (3_500 + (severity as i32) * 1_100).min(8_500);
                        urgency = (urgency + 0.45 + (severity as f32) * 0.15).min(1.0);
                        self.post_dedup_ticket(
                            blackboard,
                            site,
                            BlackboardJobKind::EmptyLitterBin,
                            Some(ItemKind::Soap),
                            90,
                            now_tick,
                        );
                    }
                }
                FacilityRole::UtilityPlant => {
                    if utility_outages > 0 {
                        target_staff = target_staff.clamp(3, 4);
                        bonus_bps += (5_500 + (utility_outages as i32) * 2_000).min(10_000);
                        urgency = 1.0;
                        self.post_dedup_ticket(
                            blackboard,
                            site,
                            BlackboardJobKind::RepairRelay,
                            Some(ItemKind::Wrench),
                            95,
                            now_tick,
                        );
                    }
                }
                FacilityRole::Clinic => {
                    let medical_load = sick_agents.saturating_add(active_admissions);
                    if medical_load > 0 {
                        if medical_load >= 2 {
                            target_staff = target_staff.clamp(3, 5);
                        }
                        bonus_bps += (3_000 + (medical_load as i32) * 900).min(9_000);
                        urgency = (urgency + 0.40 + (medical_load as f32) * 0.15).min(1.0);
                        self.post_dedup_ticket(
                            blackboard,
                            site,
                            BlackboardJobKind::TreatPatient,
                            Some(ItemKind::Bandage),
                            98,
                            now_tick,
                        );
                    }
                }
                FacilityRole::Warehouse => {
                    if active_freight > 0 || city_stockouts > 0 {
                        if active_freight >= 2 {
                            target_staff = target_staff.clamp(3, 5);
                        }
                        let pressure = active_freight.saturating_add(city_stockouts);
                        bonus_bps += (2_500 + (pressure as i32) * 950).min(8_500);
                        urgency = (urgency + 0.35 + (pressure as f32) * 0.14).min(1.0);
                        self.post_dedup_ticket(
                            blackboard,
                            site,
                            BlackboardJobKind::UnloadVan,
                            None,
                            85,
                            now_tick,
                        );
                    }
                }
                FacilityRole::ClothingShop | FacilityRole::TextileApparelWorks => {
                    let local_cloth = spoilage.site_qty(site, ItemKind::Cloth);
                    if local_cloth < 8 || stockouts_7d > 0 || apparel_shortages > 0 {
                        let sev = u32::from(local_cloth < 8) + stockouts_7d + apparel_shortages;
                        bonus_bps += (2_500 + (sev as i32) * 900).min(7_500);
                        urgency = (urgency + 0.30 + (sev as f32) * 0.15).min(1.0);
                        self.post_dedup_ticket(
                            blackboard,
                            site,
                            BlackboardJobKind::RestockShelf,
                            Some(ItemKind::Cloth),
                            75,
                            now_tick,
                        );
                    }
                }
                FacilityRole::Laundromat => {
                    if stock_ratio < 0.45 || visits_7d > 6 {
                        bonus_bps += 2_000;
                        urgency = (urgency + 0.30).min(1.0);
                        self.post_dedup_ticket(
                            blackboard,
                            site,
                            BlackboardJobKind::RunLaundry,
                            Some(ItemKind::Soap),
                            65,
                            now_tick,
                        );
                    }
                }
                FacilityRole::Bookshop
                | FacilityRole::HardwareStore
                | FacilityRole::Grocery
                | FacilityRole::Diner
                | FacilityRole::Cafe => {
                    if stockouts_7d > 0 || stock_ratio < 0.38 {
                        let sev = stockouts_7d + u32::from(stock_ratio < 0.38) * 2;
                        bonus_bps += (2_200 + (sev as i32) * 900).min(7_500);
                        urgency = (urgency + 0.30 + (sev as f32) * 0.14).min(1.0);
                        self.post_dedup_ticket(
                            blackboard,
                            site,
                            BlackboardJobKind::RestockShelf,
                            Some(role.default_output_item()),
                            75,
                            now_tick,
                        );
                    }
                }
                FacilityRole::School => {
                    let needed_teachers = (youth_count / 6).clamp(1, 4) as u8;
                    target_staff = target_staff.max(needed_teachers);
                    if current_staff < target_staff && youth_count > 0 {
                        bonus_bps += 2_600;
                        urgency = (urgency + 0.45).min(1.0);
                    }
                }
                FacilityRole::Library | FacilityRole::CivicBankPost => {
                    if current_staff < target_staff {
                        bonus_bps += 1_800;
                        urgency = (urgency + 0.25).min(1.0);
                        if role == FacilityRole::CivicBankPost {
                            self.post_dedup_ticket(
                                blackboard,
                                site,
                                BlackboardJobKind::DeliverMail,
                                Some(ItemKind::DepositSlip),
                                65,
                                now_tick,
                            );
                        }
                    }
                }
                FacilityRole::Farm
                | FacilityRole::Mill
                | FacilityRole::Bakery
                | FacilityRole::Dairy
                | FacilityRole::SoapPaperWorks
                | FacilityRole::Factory => {
                    let soap_pressure = dirty_restrooms > 0 && role == FacilityRole::SoapPaperWorks;
                    if city_stockouts > 0 || soap_pressure {
                        let sev = city_stockouts + u32::from(soap_pressure) * 2;
                        bonus_bps += (1_800 + (sev as i32) * 750).min(6_500);
                        urgency = (urgency + 0.25 + (sev as f32) * 0.12).min(1.0);
                    }
                }
                FacilityRole::Hotel | FacilityRole::Entertainment => {
                    if visits_7d > 10 && current_staff < target_staff {
                        bonus_bps += 1_600;
                        urgency = (urgency + 0.25).min(1.0);
                    }
                }
            }

            // General vacancy pressure or overstaffing wage softening (`[80%, 220%]`).
            let open_shifts = target_staff.saturating_sub(current_staff);
            if open_shifts > 0 {
                bonus_bps += (i32::from(open_shifts) * 1_600).min(4_500);
                urgency = (urgency + 0.20 + f32::from(open_shifts) * 0.12).min(1.0);
            } else if bonus_bps == 0 {
                if current_staff > target_staff {
                    bonus_bps -= 1_400;
                } else if margin_7d < -5_000 && visits_7d < 4 {
                    bonus_bps -= 1_000;
                }
            }

            let wage_bps = (i32::from(BASE_WAGE_MULTIPLIER_BPS) + bonus_bps).clamp(
                i32::from(MIN_WAGE_MULTIPLIER_BPS),
                i32::from(MAX_WAGE_MULTIPLIER_BPS),
            ) as u16;
            let offered_wage = ((role.hourly_wage_cents() * i64::from(wage_bps)) / 10_000).max(500);

            self.facility_wage_bps.insert(site, wage_bps);
            self.facility_urgency_01.insert(site, urgency);
            if let Some(factory) = production.factories.get_mut(&site) {
                factory.wage_per_worker_cents = offered_wage;
            }
            if let Some(v) = venue_demand.venues.get_mut(&site) {
                v.target_staff_shifts_per_day = target_staff;
            }

            bps_sum = bps_sum.saturating_add(u64::from(wage_bps));
            facility_count = facility_count.saturating_add(1);

            if open_shifts > 0 {
                self.openings.push(JobOpening {
                    site,
                    role,
                    sector: role.labor_sector(),
                    open_shifts,
                    current_staff,
                    target_staff,
                    offered_wage_cents_per_hour: offered_wage,
                    wage_multiplier_bps: wage_bps,
                    urgency_01: urgency,
                });
            }
        }

        // Also post a repair ticket directly at each district outage anchor so utility technicians
        // can claim and walk to the actual faulted district.
        for (&district, ov) in &utilities_sim.districts {
            if !ov.power_on || !ov.water_on {
                self.post_dedup_ticket(
                    blackboard,
                    district,
                    BlackboardJobKind::RepairRelay,
                    Some(ItemKind::Wrench),
                    98,
                    now_tick,
                );
            }
        }

        self.openings.sort_by(|a, b| {
            let ua = (a.urgency_01 * 10_000.0).round() as i32;
            let ub = (b.urgency_01 * 10_000.0).round() as i32;
            ub.cmp(&ua)
                .then_with(|| {
                    b.offered_wage_cents_per_hour
                        .cmp(&a.offered_wage_cents_per_hour)
                })
                .then_with(|| b.open_shifts.cmp(&a.open_shifts))
                .then_with(|| a.site.x.cmp(&b.site.x))
                .then_with(|| a.site.y.cmp(&b.site.y))
        });

        self.last_mean_wage_index_bps =
            bps_sum
                .checked_div(facility_count)
                .map_or(BASE_WAGE_MULTIPLIER_BPS, |avg| {
                    avg.clamp(
                        u64::from(MIN_WAGE_MULTIPLIER_BPS),
                        u64::from(MAX_WAGE_MULTIPLIER_BPS),
                    ) as u16
                });
        self.last_freight_staffing_ratio_01 =
            self.compute_freight_staffing_ratio(households, production, venue_demand, agents);
    }

    /// O(unemployed + sampled adults) hiring & job-transfer pass for Adults (`18..65`).
    /// Returns `(hires, transfers)`.
    pub fn evaluate_hiring_and_transfers(
        &mut self,
        households: &mut HouseholdLedger,
        agents: &AgentStore,
        production: &mut ProductionAndClinicLedger,
    ) -> (usize, usize) {
        self.fill_openings(households, agents, production, |_, _| true)
    }

    pub(super) fn fill_openings(
        &mut self,
        households: &mut HouseholdLedger,
        agents: &AgentStore,
        production: &mut ProductionAndClinicLedger,
        ready: impl Fn(AgentId, Point) -> bool,
    ) -> (usize, usize) {
        // Strict demographic guard: zero child/retiree paid shifts + backfill employed roles.
        self.enforce_demographics_and_sync_roles(households, production);

        if self.openings.is_empty() {
            return (0, 0);
        }

        let mut unemployed: Vec<(usize, usize)> = Vec::new();
        let mut employed: Vec<(usize, usize)> = Vec::new();
        for (h_idx, hh) in households.households.iter().enumerate() {
            for (m_idx, m) in hh.members.iter().enumerate() {
                if m.bracket != AgeBracket::Adult || !agent_is_live(agents, m.agent) {
                    continue;
                }
                if let Some(site) = m.workplace {
                    if ready(m.agent, site) {
                        employed.push((h_idx, m_idx));
                    }
                } else {
                    unemployed.push((h_idx, m_idx));
                }
            }
        }

        let mut hires = 0usize;
        let mut transfers = 0usize;

        // 1. Hire all unemployed working-age adults into the best net-utility open shift.
        for (h_idx, m_idx) in unemployed {
            let (home_pt, hh_id, has_car, agent_id, stable_id) = {
                let hh = &households.households[h_idx];
                let m = hh.members[m_idx];
                let has_car = households
                    .demographics
                    .get(&hh.id)
                    .is_some_and(|d| d.has_car);
                (hh.home.point, hh.id, has_car, m.agent, m.stable_id)
            };

            let mut best: Option<(usize, i64)> = None;
            for (o_idx, op) in self.openings.iter().enumerate() {
                let commute_tiles = home_pt
                    .x
                    .abs_diff(op.site.x)
                    .saturating_add(home_pt.y.abs_diff(op.site.y));
                if op.open_shifts == 0 || commute_tiles > MAX_HIRING_COMMUTE_TILES {
                    continue;
                }
                let score = op.offered_wage_cents_per_hour
                    - commute_penalty_cents(home_pt, op.site, has_car)
                    + aptitude_fit_cents(stable_id, op.sector)
                    + (op.urgency_01 * 450.0).round() as i64;
                if best.is_none_or(|(_, best_s)| score > best_s) {
                    best = Some((o_idx, score));
                }
            }

            if let Some((o_idx, _)) = best {
                let op = &mut self.openings[o_idx];
                let new_site = op.site;
                let new_role = op.role;
                let new_wage = op.offered_wage_cents_per_hour;
                op.open_shifts = op.open_shifts.saturating_sub(1);
                op.current_staff = op.current_staff.saturating_add(1);

                let _ = households.assign_member_job(
                    agent_id,
                    Some(new_site),
                    Some(new_role),
                    new_wage,
                );
                production.assign_worker(new_site, agent_id, Some(hh_id));
                hires = hires.saturating_add(1);
                self.total_hires = self.total_hires.saturating_add(1);
            }
        }

        // 2. Sample up to `MAX_TRANSFER_SAMPLE_PER_PULSE` employed adults for shortage transfers.
        let has_open_shift = self.openings.iter().any(|o| o.open_shifts > 0);
        if has_open_shift && !employed.is_empty() {
            let sample_len = employed.len().min(MAX_TRANSFER_SAMPLE_PER_PULSE);
            let start = self.transfer_cursor % employed.len();
            self.transfer_cursor = (start + sample_len) % employed.len();

            for step in 0..sample_len {
                let (h_idx, m_idx) = employed[(start + step) % employed.len()];
                let (home_pt, hh_id, has_car, m) = {
                    let hh = &households.households[h_idx];
                    let has_car = households
                        .demographics
                        .get(&hh.id)
                        .is_some_and(|d| d.has_car);
                    (hh.home.point, hh.id, has_car, hh.members[m_idx])
                };
                let Some(cur_wp) = m.workplace else {
                    continue;
                };
                let cur_role = m
                    .occupation_role
                    .or_else(|| production.role_of(cur_wp))
                    .unwrap_or(FacilityRole::Factory);
                let cur_sector = m.work_sector.unwrap_or_else(|| cur_role.labor_sector());
                let cur_wage = if m.wage_cents_per_hour > 0 {
                    m.wage_cents_per_hour
                } else {
                    self.offered_wage_cents(cur_wp, cur_role)
                };
                let cur_urgency = self
                    .facility_urgency_01
                    .get(&cur_wp)
                    .copied()
                    .unwrap_or(0.0);
                let cur_staff = Self::count_facility_staff(cur_wp, households, production, agents);

                let cur_utility = cur_wage - commute_penalty_cents(home_pt, cur_wp, has_car)
                    + aptitude_fit_cents(m.stable_id, cur_sector);

                let mut best: Option<(usize, i64)> = None;
                for (o_idx, op) in self.openings.iter().enumerate() {
                    let commute_tiles = home_pt
                        .x
                        .abs_diff(op.site.x)
                        .saturating_add(home_pt.y.abs_diff(op.site.y));
                    if op.open_shifts == 0
                        || op.site == cur_wp
                        || commute_tiles > MAX_HIRING_COMMUTE_TILES
                    {
                        continue;
                    }
                    // Do not strip the sole worker off a facility unless the destination has a
                    // markedly higher unmet-need urgency.
                    if cur_staff <= 1 && op.urgency_01 < cur_urgency + 0.25 {
                        continue;
                    }
                    let cand_utility = op.offered_wage_cents_per_hour
                        - commute_penalty_cents(home_pt, op.site, has_car)
                        + aptitude_fit_cents(m.stable_id, op.sector);
                    if cand_utility >= cur_utility.saturating_add(TRANSFER_HYSTERESIS_CENTS)
                        && best.is_none_or(|(_, best_u)| cand_utility > best_u)
                    {
                        best = Some((o_idx, cand_utility));
                    }
                }

                if let Some((o_idx, _)) = best {
                    let op = &mut self.openings[o_idx];
                    let new_site = op.site;
                    let new_role = op.role;
                    let new_wage = op.offered_wage_cents_per_hour;
                    op.open_shifts = op.open_shifts.saturating_sub(1);
                    op.current_staff = op.current_staff.saturating_add(1);

                    production.unassign_worker(cur_wp, m.agent);
                    let _ = households.assign_member_job(
                        m.agent,
                        Some(new_site),
                        Some(new_role),
                        new_wage,
                    );
                    production.assign_worker(new_site, m.agent, Some(hh_id));
                    transfers = transfers.saturating_add(1);
                    self.total_job_transfers = self.total_job_transfers.saturating_add(1);
                }
            }
        }

        (hires, transfers)
    }

    /// Evaluate periodic household relocation toward work or lower rent pressure using
    /// `score_dwelling_bid_rent` + `DistrictHousingPressure`. Conserves pantry & toiletry
    /// inventory 1:1 on move and NEVER teleports living agents (routines walk to the new home).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn evaluate_household_relocations(
        &mut self,
        now_tick: u64,
        market: HousingMarket,
        households: &mut HouseholdLedger,
        venue_demand: &VenueDemandLedger,
        spoilage: &mut SpoilageLedger,
        toiletry_stocks: &mut BTreeMap<Point, ToiletryStock>,
    ) -> Vec<usize> {
        let mut relocated = Vec::new();
        let HousingMarket { mut pool, in_use } = market;
        if pool.is_empty() || households.households.is_empty() {
            return relocated;
        }
        let max_moves_per_pulse = 8usize;

        for h_idx in 0..households.households.len() {
            if relocated.len() >= max_moves_per_pulse || pool.is_empty() {
                break;
            }
            let hh_id = households.households[h_idx].id;
            if let Some(&last_t) = self.last_relocation_tick.get(&hh_id)
                && now_tick.saturating_sub(last_t) < RELOCATION_COOLDOWN_TICKS
            {
                continue;
            }

            let cur_building = households.households[h_idx].building;
            let cur_home = households.households[h_idx].home;
            if in_use.contains(&cur_home) {
                continue;
            }
            let cur_district = households.households[h_idx].district;
            let cur_beds = households.households[h_idx].bedroom_count.max(1);
            let member_count = households.households[h_idx].members.len().max(1);
            let has_kids = households.households[h_idx]
                .members
                .iter()
                .any(|m| m.bracket == AgeBracket::Youth);
            let primary_workplace = households.households[h_idx].members.iter().find_map(|m| {
                (m.bracket == AgeBracket::Adult)
                    .then_some(m.workplace)
                    .flatten()
            });

            let (monthly_income, has_car, hh_culture) = households
                .demographics
                .get(&hh_id)
                .map_or((3_600u32, false, 0u8), |d| {
                    (d.monthly_income.max(1_200), d.has_car, d.culture_tag)
                });

            let cur_commute = primary_workplace.map_or(0u32, |wp| {
                cur_building
                    .x
                    .abs_diff(wp.x)
                    .saturating_add(cur_building.y.abs_diff(wp.y))
            });
            let commute_threshold = if has_car { 420u32 } else { 150u32 };
            let cur_rent_bps = venue_demand.rent_multiplier_bps_for_district(cur_district);

            // Only evaluate relocation when commute exceeds threshold or rent pressure is elevated.
            if cur_commute <= commute_threshold && cur_rent_bps <= 12_500 {
                continue;
            }

            let current_offer = DwellingOffer {
                building: cur_building,
                bedrooms: cur_beds,
                // Quote the rent in cents first. Multiplication by 0.28
                // can leave a sub-cent residue in the vacant unit's save.
                monthly_rent_usd: (f64::from(monthly_income) * 28.0).max(65_000.0) / 100.0,
                transect: TransectZone::T4GeneralUrban,
                dist_transit_m: 220.0,
                dist_school_m: 320.0,
                dist_park_m: 260.0,
                culture_tag: hh_culture,
            };
            let current_score = score_relocation_dwelling(
                monthly_income,
                cur_beds,
                has_kids,
                has_car,
                hh_culture,
                0.50,
                &current_offer,
                cur_rent_bps,
                primary_workplace,
                0.0,
            );

            let mut best_cand: Option<(usize, f64, Point)> = None;
            for (c_idx, Listing { offer, unit }) in pool.iter().enumerate() {
                if offer.building == cur_building
                    || in_use.contains(&unit.home)
                    || !unit.fits(member_count)
                    || households.home_to_household.contains_key(&unit.home)
                    || spoilage
                        .site_stocks
                        .get(&unit.home.point)
                        .is_some_and(|s| s.values().any(|&q| q > 0))
                    || toiletry_stocks
                        .get(&unit.home.point)
                        .is_some_and(|s| s.soap_uses > 0 || s.toilet_paper_rolls > 0)
                {
                    continue;
                }
                let cand_district = unit.district;
                // A distant relocation includes moving costs, expressed in
                // the same travel units as the ongoing commute.
                // A move is paid once. Compare it with the daily commute
                // over one rent period, not another daily round trip.
                let commute_scale = if has_car { 550.0 } else { 220.0 };
                const COMMUTE_LEGS_PER_MONTH: f64 = 2.0 * 22.0;
                let move_cost = f64::from(cur_home.point.x - unit.home.point.x)
                    .hypot(f64::from(cur_home.point.y - unit.home.point.y))
                    / (commute_scale * COMMUTE_LEGS_PER_MONTH);
                let cand_rent_bps = venue_demand.rent_multiplier_bps_for_district(cand_district);
                let cand_score = score_relocation_dwelling(
                    monthly_income,
                    cur_beds,
                    has_kids,
                    has_car,
                    hh_culture,
                    0.50,
                    offer,
                    cand_rent_bps,
                    primary_workplace,
                    0.0,
                ) - move_cost;
                if cand_score >= current_score + 0.75
                    && best_cand.is_none_or(|(_, s, _)| cand_score > s)
                {
                    best_cand = Some((c_idx, cand_score, cand_district));
                }
            }

            if let Some((c_idx, _, new_district)) = best_cand {
                let Listing {
                    offer: chosen,
                    unit,
                } = pool.swap_remove(c_idx);
                let new_home = unit.home;
                let new_slots = unit.slots.into_iter().take(member_count).collect();

                // Update household records cleanly without teleporting agent kinematic positions.
                households.home_to_household.remove(&cur_home);
                households.home_to_household.insert(new_home, h_idx);
                households.pantry_to_household.remove(&cur_home.point);
                households.pantry_to_household.insert(new_home.point, h_idx);
                let hh = &mut households.households[h_idx];
                hh.building = chosen.building;
                hh.home = new_home;
                hh.district = new_district;
                hh.bedroom_count = chosen.bedrooms.clamp(1, 4);
                hh.member_slots = new_slots;

                if let Some(prof) = households.demographics.get_mut(&hh_id)
                    && let Some(wp) = primary_workplace
                {
                    prof.mean_commute_m = chosen
                        .building
                        .x
                        .abs_diff(wp.x)
                        .saturating_add(chosen.building.y.abs_diff(wp.y));
                }

                // Move every SKU, including commodities introduced after
                // the household was formed. Preserve the spoilage ledger.
                if let Some(pantry) = spoilage.site_stocks.get(&cur_home.point).cloned() {
                    for (item, qty) in pantry {
                        let refrigerated = SupplySkuFamily::from_item_kind(item).is_refrigerated();
                        let moved = spoilage.transfer_site_item(
                            cur_home.point,
                            new_home.point,
                            item,
                            qty,
                            refrigerated,
                        );
                        debug_assert_eq!(moved, qty);
                    }
                }
                if let Some(ts) = toiletry_stocks.remove(&cur_home.point) {
                    toiletry_stocks.insert(new_home.point, ts);
                }
                // The previous unit goes back on the market next pulse.
                if !pool.iter().any(|l| l.offer.building == chosen.building) {
                    self.vacant_dwellings
                        .retain(|o| o.building != chosen.building);
                }
                self.register_vacant_dwelling(current_offer);

                self.last_relocation_tick.insert(hh_id, now_tick);
                self.total_household_relocations =
                    self.total_household_relocations.saturating_add(1);
                relocated.push(h_idx);
            }
        }

        relocated
    }

    /// Build the live `LaborMarketSnapshot` attached to `WorldSupplySnapshot::labor`.
    #[allow(clippy::too_many_arguments)]
    pub fn build_snapshot(
        &self,
        households: &HouseholdLedger,
        agents: &AgentStore,
        production: &ProductionAndClinicLedger,
        venue_demand: &VenueDemandLedger,
        toiletry_stocks: &BTreeMap<Point, ToiletryStock>,
        utilities_sim: &UtilitiesSimState,
        global_power_on: bool,
        global_water_on: bool,
    ) -> LaborMarketSnapshot {
        let mut sector_employed = [0u32; 8];
        let mut sector_vacancies = [0u32; 8];
        let mut sector_wage_sum = [0i64; 8];
        let mut sector_wage_bps_sum = [0u64; 8];
        let mut sector_facility_count = [0u32; 8];
        let mut sector_pressure_sum = [0.0f32; 8];

        let mut total_employed = 0u32;
        let mut total_unemployed_adults = 0u32;
        let mut youth_in_school = 0u32;
        let mut retirees_on_pension = 0u32;

        for hh in &households.households {
            for m in &hh.members {
                if !agent_is_live(agents, m.agent) {
                    continue;
                }
                match m.bracket {
                    AgeBracket::Youth => youth_in_school = youth_in_school.saturating_add(1),
                    AgeBracket::Retiree => {
                        retirees_on_pension = retirees_on_pension.saturating_add(1)
                    }
                    AgeBracket::Adult => {
                        if let Some(wp) = m.workplace {
                            let sector = m
                                .work_sector
                                .or_else(|| m.occupation_role.map(FacilityRole::labor_sector))
                                .or_else(|| production.role_of(wp).map(FacilityRole::labor_sector))
                                .unwrap_or(LaborSector::ManufacturingApparel);
                            sector_employed[sector.index()] =
                                sector_employed[sector.index()].saturating_add(1);
                            total_employed = total_employed.saturating_add(1);
                        } else {
                            total_unemployed_adults = total_unemployed_adults.saturating_add(1);
                        }
                    }
                }
            }
        }

        let mut total_vacancies = 0u32;
        for op in &self.openings {
            let idx = op.sector.index();
            sector_vacancies[idx] = sector_vacancies[idx].saturating_add(u32::from(op.open_shifts));
            total_vacancies = total_vacancies.saturating_add(u32::from(op.open_shifts));
        }

        for (&site, &role) in &production.facility_roles {
            let idx = role.labor_sector().index();
            let bps = self
                .facility_wage_bps
                .get(&site)
                .copied()
                .unwrap_or(BASE_WAGE_MULTIPLIER_BPS);
            let wage = self.offered_wage_cents(site, role);
            let urg = self.facility_urgency_01.get(&site).copied().unwrap_or(0.0);
            sector_wage_sum[idx] = sector_wage_sum[idx].saturating_add(wage);
            sector_wage_bps_sum[idx] = sector_wage_bps_sum[idx].saturating_add(u64::from(bps));
            sector_facility_count[idx] = sector_facility_count[idx].saturating_add(1);
            sector_pressure_sum[idx] += urg;
        }

        let mut sectors = Vec::with_capacity(LaborSector::ALL.len());
        let mut global_bps_sum = 0u64;
        let mut global_fac = 0u64;
        for sector in LaborSector::ALL {
            let idx = sector.index();
            let n = sector_facility_count[idx];
            let (avg_wage, wage_index_bps, pressure_01) = if n > 0 {
                global_bps_sum = global_bps_sum.saturating_add(sector_wage_bps_sum[idx]);
                global_fac = global_fac.saturating_add(u64::from(n));
                (
                    sector_wage_sum[idx] / i64::from(n),
                    (sector_wage_bps_sum[idx] / u64::from(n)).clamp(
                        u64::from(MIN_WAGE_MULTIPLIER_BPS),
                        u64::from(MAX_WAGE_MULTIPLIER_BPS),
                    ) as u16,
                    (sector_pressure_sum[idx] / (n as f32)).clamp(0.0, 1.0),
                )
            } else {
                (
                    sector.base_wage_cents_per_hour(),
                    BASE_WAGE_MULTIPLIER_BPS,
                    0.0,
                )
            };
            sectors.push(SectorLaborSnapshot {
                sector,
                employed: sector_employed[idx],
                open_vacancies: sector_vacancies[idx],
                avg_wage_cents_per_hour: avg_wage,
                wage_index_bps,
                pressure_01,
            });
        }

        let mean_wage_index_bps =
            global_bps_sum
                .checked_div(global_fac)
                .map_or(self.last_mean_wage_index_bps, |avg| {
                    avg.clamp(
                        u64::from(MIN_WAGE_MULTIPLIER_BPS),
                        u64::from(MAX_WAGE_MULTIPLIER_BPS),
                    ) as u16
                });

        let freight_ratio =
            self.compute_freight_staffing_ratio(households, production, venue_demand, agents);
        let active_deliveries_count = production
            .freight_orders
            .iter()
            .filter(|o| o.in_transit)
            .count() as u32;

        LaborMarketSnapshot {
            sectors,
            total_employed,
            total_unemployed_adults,
            total_vacancies,
            youth_in_school,
            retirees_on_pension,
            mean_wage_index_bps,
            dirty_restrooms_count: Self::count_dirty_restrooms(
                toiletry_stocks,
                production,
                venue_demand,
            ),
            restrooms_cleaned_total: self.restrooms_cleaned_total,
            sick_agents_count: Self::count_sick_agents(agents),
            clinic_patients_treated_total: self.clinic_patients_treated_total,
            apparel_purchases_total: self.apparel_purchases_total,
            utility_outages_count: Self::count_utility_outages(
                utilities_sim,
                global_power_on,
                global_water_on,
            ),
            utility_repairs_total: self.utility_repairs_total,
            total_hires: self.total_hires,
            total_job_transfers: self.total_job_transfers,
            total_household_relocations: self.total_household_relocations,
            total_pensions_paid_cents: self.total_pensions_paid_cents,
            freight_staffing_ratio_01: freight_ratio,
            active_deliveries_count,
        }
    }
}
