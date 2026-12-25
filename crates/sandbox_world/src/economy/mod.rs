//! `P5.6` / Wave 5 Closed-Loop `i64` Cent Economy, Per-Agent Wallets, WorkShift Payroll,
//! Multi-Tier Food/Toiletry/Pharmacy Supply Chain (`RegionalSupplyEngine`, `InterTownTradeTreaties`,
//! `FourTierSkuCustodyLedger`, `DiningServiceLedger`, `StockContainer`), Spoilage (`4x` slower in
//! powered fridge), `LitterBin` Waste & Municipal Collection, Live Venue Demand & Housing Pressure.

#![warn(clippy::unwrap_used)]

pub mod accounts;
pub mod labor_market;
pub mod production;
pub mod spoilage;
pub mod venue_demand;
pub mod waste;

pub use accounts::{AccountId, AccountLedger, DynamicPriceTable, EconomyError, base_price_cents};
pub use labor_market::{
    BASE_WAGE_MULTIPLIER_BPS, DEFAULT_DAILY_RETIREE_PENSION_CENTS, JobOpening,
    LaborMarketAdjustmentSummary, LaborMarketSnapshot, LaborMarketState, LaborSector,
    MAX_WAGE_MULTIPLIER_BPS, MIN_WAGE_MULTIPLIER_BPS, SectorLaborSnapshot,
};
pub use production::{
    ClinicAdmission, ClinicPhase, DIRTY_CLEANLINESS_THRESHOLD, FacilityRole, FreightOrderMeta,
    FreightReplenishmentOrder, OffsiteFactoryState, ProductionAndClinicLedger, SupplySkuFamily,
    ToiletryConsumptionResult, ToiletryStock,
};
pub use spoilage::{PerishableBatch, SpoilageLedger, TICKS_PER_DAY};
pub use venue_demand::{
    DistrictHousingPressure, VenueDemandLedger, VenueDemandSnapshot, WorldSupplySnapshot,
};
pub use waste::{LitterBinState, WasteLedger};

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::Sandbox;
use crate::agents::{AgentId, FLAG_ALIVE};
use crate::ai::affordances::AffordanceKind;
use crate::dining_v53::DiningCourseStage;
use crate::households::AgeBracket;
use crate::interaction_fx::{InteractionVerb, SkuInteractionEvent};
use crate::needs::ConditionFlags;
use crate::ontology::{ActorObjectAssemblage, AssemblageObject, IcatusDivision, IsicSection};
use crate::stock::ItemKind;
use crate::supply_network::RegionalSupplyEngine;
use worldgen::{Point, storeys::StoreyPosition};

/// Outcome of a grounded clinic or OTC pharmacy treatment via `Sandbox::treat_clinic_patient_for_agent`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClinicTreatmentResult {
    pub healed: bool,
    pub conditions_cleared: u8,
    pub health_after: u8,
    pub copay_cents: i64,
    pub stock_consumed: Option<ItemKind>,
    pub staffed_by_clinician: bool,
}

/// Outcome of a grounded apparel purchase via `Sandbox::purchase_apparel_for_agent`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApparelPurchaseResult {
    pub cost_cents: i64,
    pub winter_coat_acquired: bool,
    pub rain_gear_acquired: bool,
    pub cloth_units_consumed: u16,
}

/// Default toilet paper rolls unpacked from one `ItemKind::BlankPaper` bundle.
const ROLLS_PER_TISSUE_PACK: u16 = 4;
/// Default hand-wash/shower uses unpacked from one `ItemKind::Soap` bar.
const USES_PER_SOAP_BAR: u16 = 6;
/// Reorder threshold for toiletry stocks at public/commercial restrooms.
const RESTROOM_TP_REORDER: u16 = 2;
const RESTROOM_SOAP_REORDER: u16 = 3;

#[derive(Clone, Debug, Default)]
pub struct EconomyState {
    pub accounts: AccountLedger,
    pub prices: DynamicPriceTable,
    pub spoilage: SpoilageLedger,
    pub waste: WasteLedger,
    pub production: ProductionAndClinicLedger,
    pub grocery_sites: Vec<Point>,
    pub blocked_grocery_trucks: Vec<Point>,
    pub last_economy_tick: u64,
    /// Open-economy regional supply kernel bridged with inter-town treaties & embargoes.
    pub supply_engine: RegionalSupplyEngine,
    /// Rolling 7-day venue demand, stockout, staffing, and housing pressure engine.
    pub venue_demand: VenueDemandLedger,
    /// Consumable `ToiletPaper` + `Soap` inventory and cleanliness state per residential bath
    /// and public restroom.
    pub toiletry_stocks: BTreeMap<Point, ToiletryStock>,
    /// Wave 6 self-adjusting multi-sector labor market, dynamic wage offers, and relocations.
    pub labor_market: LaborMarketState,
    pub last_regional_day: u32,
    pub last_custody_day: u32,
    pub last_rent_settlement_day: u32,
    /// Cached net tariff pressure (`bps`) from active treaties (negative) and embargoes (positive).
    pub cached_regional_tariff_bps: i32,
}

impl EconomyState {
    pub fn ensure_player_account(&mut self, default_cents: i64) {
        if !self.accounts.balances.contains_key(&AccountId::Player) {
            self.accounts.seed_account(AccountId::Player, default_cents);
        }
    }

    pub fn block_grocery_truck(&mut self, shop: Point, blocked: bool) {
        if blocked {
            if !self.blocked_grocery_trucks.contains(&shop) {
                self.blocked_grocery_trucks.push(shop);
            }
        } else {
            self.blocked_grocery_trucks.retain(|&p| p != shop);
        }
    }

    pub fn is_grocery_truck_blocked(&self, shop: Point) -> bool {
        self.blocked_grocery_trucks.contains(&shop)
    }

    /// Read live consumable `(toilet_paper_rolls, soap_uses)` for a home bath or public restroom.
    pub fn toiletry_units(&self, venue_pt: Point) -> (u16, u16) {
        self.toiletry_stocks
            .get(&venue_pt)
            .map_or((0, 0), |t| (t.toilet_paper_rolls, t.soap_uses))
    }
}

impl Sandbox {
    /// Resolve any `AgentId` to its stable economic identity (`0` maps to `AccountId::Player`
    /// when slot `0` has `stable_id == 0`; all other agents map deterministically to a nonzero ID).
    pub fn economy_agent_id(&self, agent: AgentId) -> u64 {
        if let Some(warm) = self.agents.get_warm(agent) {
            if warm.stable_id != 0 {
                return warm.stable_id;
            }
            if agent == AgentId(0) {
                return 0;
            }
            return u64::from(agent.0).max(1);
        }
        if agent == AgentId(0) {
            0
        } else {
            u64::from(agent.0).max(1)
        }
    }

    /// Economic stable ID of the currently active protagonist.
    pub fn protagonist_economy_id(&self) -> u64 {
        self.economy_agent_id(self.active_protagonist_id())
    }

    /// Wallet `AccountId` of the currently active protagonist (`AccountId::for_agent(0) == AccountId::Player`).
    pub fn protagonist_account_id(&self) -> AccountId {
        AccountId::for_agent(self.protagonist_economy_id())
    }

    pub fn player_cents(&self) -> i64 {
        self.economy.accounts.balance(self.protagonist_account_id())
    }

    /// Personal wallet balance in integer cents (`agent_stable_id == 0` maps to `AccountId::Player`).
    pub fn agent_wallet_cents(&self, agent_stable_id: u64) -> i64 {
        self.economy
            .accounts
            .balance(AccountId::for_agent(agent_stable_id))
    }

    /// Idempotently seed an agent's personal wallet (`0` maps to `AccountId::Player`).
    pub fn ensure_agent_wallet(&mut self, agent_stable_id: u64, default_cents: i64) {
        self.economy
            .accounts
            .ensure_account(AccountId::for_agent(agent_stable_id), default_cents);
    }

    pub fn economy(&self) -> &EconomyState {
        &self.economy
    }

    pub fn economy_mut(&mut self) -> &mut EconomyState {
        &mut self.economy
    }

    #[inline]
    fn current_economy_day(&self) -> u32 {
        (self.inhabitant_tick() / TICKS_PER_DAY) as u32
    }

    /// Resolve an agent's stable ID to a live `AgentId` slot (if spawned in `AgentStore`).
    fn resolve_agent_slot(&self, agent_stable_id: u64) -> Option<AgentId> {
        if agent_stable_id == 0 {
            return self.agents.is_alive(AgentId(0)).then_some(AgentId(0));
        }
        self.agents.slot_for_stable_id(agent_stable_id).or_else(|| {
            u32::try_from(agent_stable_id)
                .ok()
                .map(AgentId)
                .filter(|&id| self.agents.is_alive(id))
        })
    }

    /// Resolve a payer account for an agent spending `cost`: checks personal wallet first, then
    /// falls back to the agent's household account symmetrically for any agent belonging to a
    /// household (preserving no-fallback for unattached `agent_stable_id == 0`).
    fn resolve_payer_account(&self, agent_stable_id: u64, cost: i64) -> Option<AccountId> {
        let personal = AccountId::for_agent(agent_stable_id);
        if self.economy.accounts.balance(personal) >= cost {
            return Some(personal);
        }
        if let Some(slot) = self.resolve_agent_slot(agent_stable_id)
            && let Some(&h_idx) = self.households.agent_to_household.get(&slot)
            && let Some(h) = self.households.households.get(h_idx)
        {
            let hh = AccountId::Household(h.id);
            if self.economy.accounts.balance(hh) >= cost {
                return Some(hh);
            }
        }
        if agent_stable_id == 0 {
            return None;
        }
        // Fallback scan by stable_id in case `agent_to_household` was not yet populated for a synthetic test.
        for h in &self.households.households {
            if h.members.iter().any(|m| m.stable_id == agent_stable_id) {
                let hh = AccountId::Household(h.id);
                if self.economy.accounts.balance(hh) >= cost {
                    return Some(hh);
                }
            }
        }
        None
    }

    /// Seed initial `i64` cents for households, per-agent wallets, municipality, bank reserve,
    /// and player (`AgentId(0)`). Strictly idempotent on existing accounts.
    pub fn seed_economy_baseline(&mut self, player_cents: i64) {
        self.economy.ensure_player_account(player_cents);
        if self.economy.accounts.balance(AccountId::BankReserve) == 0 {
            self.economy
                .accounts
                .seed_account(AccountId::BankReserve, 5_000_000);
        }
        if self.economy.accounts.balance(AccountId::Municipality) == 0 {
            self.economy
                .accounts
                .seed_account(AccountId::Municipality, 2_000_000);
        }
        struct HouseholdSeed {
            id: u64,
            home_pt: Point,
            members: Vec<(u64, AgeBracket)>,
        }
        let household_seeds: Vec<HouseholdSeed> = self
            .households
            .households
            .iter()
            .map(|h| HouseholdSeed {
                id: h.id,
                home_pt: h.home.point,
                members: h.members.iter().map(|m| (m.stable_id, m.bracket)).collect(),
            })
            .collect();
        for HouseholdSeed {
            id: hid,
            home_pt,
            members,
        } in household_seeds
        {
            let acc = AccountId::Household(hid);
            self.economy.accounts.ensure_account(acc, 50_000);
            for (stable_id, bracket) in members {
                if stable_id != 0 {
                    let starter = match bracket {
                        AgeBracket::Adult => 8_500,
                        AgeBracket::Retiree => 6_500,
                        AgeBracket::Youth => 1_800,
                    };
                    self.economy
                        .accounts
                        .ensure_account(AccountId::Agent(stable_id), starter);
                }
            }
            // Seed starter home bathroom toiletries if not yet tracked.
            self.economy
                .toiletry_stocks
                .entry(home_pt)
                .or_insert_with(|| ToiletryStock::new(6, 12));
        }
    }

    /// Zero-sum settlement of household rent/utilities (`Household -> Municipality`), adult wage
    /// pooling (`Agent -> Household` when personal surplus exists), and member personal allowances
    /// (`Household -> Agent`). Returns total integer cents settled.
    pub fn settle_household_rent_and_allowance(
        &mut self,
        household_id: u64,
        rent_cents: i64,
        allowance_per_member_cents: i64,
    ) -> i64 {
        let Some(h) = self
            .households
            .households
            .iter()
            .find(|h| h.id == household_id)
            .cloned()
        else {
            return 0;
        };
        let hh_acc = AccountId::Household(h.id);
        let mut settled_total = 0i64;

        // 1. Working members with surplus personal cash contribute 25% of excess above $25 to household.
        for m in &h.members {
            if m.stable_id == 0 || m.bracket == AgeBracket::Youth {
                continue;
            }
            let a_acc = AccountId::Agent(m.stable_id);
            let bal = self.economy.accounts.balance(a_acc);
            if bal > 2_500 {
                let contrib = ((bal - 2_500) / 4).min(4_000);
                if contrib > 0
                    && self
                        .economy
                        .accounts
                        .transfer(a_acc, hh_acc, contrib)
                        .is_ok()
                {
                    settled_total = settled_total.saturating_add(contrib);
                }
            }
        }

        // 2. Household pays district-adjusted rent & utilities to Municipality (zero-sum).
        if rent_cents > 0 {
            let mult_bps = self
                .economy
                .venue_demand
                .rent_multiplier_bps_for_district(h.district);
            let adjusted_rent = ((rent_cents * i64::from(mult_bps)) / 10_000).max(1);
            let payable = adjusted_rent.min(self.economy.accounts.balance(hh_acc));
            if payable > 0
                && self
                    .economy
                    .accounts
                    .transfer(hh_acc, AccountId::Municipality, payable)
                    .is_ok()
            {
                settled_total = settled_total.saturating_add(payable);
            }
        }

        // 3. Household distributes pocket allowance to members with low personal cash (zero-sum).
        if allowance_per_member_cents > 0 {
            for m in &h.members {
                if m.stable_id == 0 {
                    continue;
                }
                let a_acc = AccountId::Agent(m.stable_id);
                if self.economy.accounts.balance(a_acc) < allowance_per_member_cents * 2 {
                    let hh_bal = self.economy.accounts.balance(hh_acc);
                    let keep_reserve = rent_cents.max(500);
                    if hh_bal > keep_reserve {
                        let payout = allowance_per_member_cents.min(hh_bal - keep_reserve);
                        if payout > 0
                            && self
                                .economy
                                .accounts
                                .transfer(hh_acc, a_acc, payout)
                                .is_ok()
                        {
                            settled_total = settled_total.saturating_add(payout);
                        }
                    }
                }
            }
        }
        settled_total
    }

    /// Register a typed physical facility (`Farm`, `Mill`, `Bakery`, `Dairy`, `SoapPaperWorks`,
    /// `Factory`, `Warehouse`, `Grocery`, `Diner`, `Cafe`, `Entertainment`, `Clinic`,
    /// `PublicRestroom`) into the closed-loop supply chain, demand ledger, and working-capital accounts.
    pub fn register_economy_facility(
        &mut self,
        site: Point,
        role: FacilityRole,
        supply_destination: Option<Point>,
    ) {
        self.economy.production.register_typed_facility(
            site,
            role,
            role.default_output_item(),
            role.default_base_units_per_day(),
            role.hourly_wage_cents(),
            supply_destination,
        );
        self.economy.venue_demand.register_venue(site, role);

        // Ensure business operating account exists (idempotent; never mints if already funded).
        if !role.is_municipal_employer() {
            let capital = match role {
                FacilityRole::Warehouse
                | FacilityRole::Factory
                | FacilityRole::TextileApparelWorks => 1_000_000,
                FacilityRole::Grocery | FacilityRole::Clinic | FacilityRole::ClothingShop => {
                    500_000
                }
                _ => 300_000,
            };
            self.economy
                .accounts
                .ensure_account(AccountId::Business(site), capital);
        }

        if role == FacilityRole::Grocery && !self.economy.grocery_sites.contains(&site) {
            self.economy.grocery_sites.push(site);
        }

        // Seed opening operational inventory ONLY if the site currently has zero stock so fresh
        // worlds start playable while all ongoing replenishment comes from real freight orders.
        match role {
            FacilityRole::Warehouse => {
                for &sku in &SupplySkuFamily::ALL {
                    let item = sku.to_item_kind();
                    if self.economy.spoilage.site_qty(site, item) == 0 {
                        self.economy
                            .spoilage
                            .seed_site_item(site, item, 24, sku.is_refrigerated());
                    }
                }
            }
            FacilityRole::Grocery => {
                for &(sku, qty) in &[
                    (SupplySkuFamily::Bread, 24u16),
                    (SupplySkuFamily::Milk, 18),
                    (SupplySkuFamily::FreshProduce, 18),
                    (SupplySkuFamily::ButcherSeafood, 12),
                    (SupplySkuFamily::BakeryPastry, 12),
                    (SupplySkuFamily::DryPantry, 14),
                    (SupplySkuFamily::Soap, 14),
                    (SupplySkuFamily::PersonalCare, 10),
                    (SupplySkuFamily::CleaningSupplies, 10),
                    (SupplySkuFamily::ToiletPaper, 14),
                    (SupplySkuFamily::Medicine, 10),
                    (SupplySkuFamily::Beverage, 12),
                    (SupplySkuFamily::HardwareElectrical, 8),
                    (SupplySkuFamily::HomewareLinens, 6),
                    (SupplySkuFamily::FloristGarden, 8),
                ] {
                    let item = sku.to_item_kind();
                    if self.economy.spoilage.site_qty(site, item) == 0 {
                        self.economy.spoilage.seed_site_item(
                            site,
                            item,
                            qty,
                            sku.is_refrigerated(),
                        );
                    }
                }
                for &(item, qty, refrig) in &[
                    (ItemKind::CraftSoda, 12u16, false),
                    (ItemKind::OliveOil, 8, false),
                    (ItemKind::ColdMedicine, 10, false),
                    (ItemKind::BatteryPack, 10, false),
                ] {
                    if self.economy.spoilage.site_qty(site, item) == 0 {
                        self.economy
                            .spoilage
                            .seed_site_item(site, item, qty, refrig);
                    }
                }
            }
            FacilityRole::Diner => {
                for &(sku, qty) in &[
                    (SupplySkuFamily::CookedMeal, 16u16),
                    (SupplySkuFamily::Bread, 12),
                    (SupplySkuFamily::ButcherSeafood, 10),
                    (SupplySkuFamily::DryPantry, 10),
                    (SupplySkuFamily::FreshProduce, 12),
                    (SupplySkuFamily::Milk, 10),
                    (SupplySkuFamily::Beverage, 12),
                ] {
                    let item = sku.to_item_kind();
                    if self.economy.spoilage.site_qty(site, item) == 0 {
                        self.economy.spoilage.seed_site_item(
                            site,
                            item,
                            qty,
                            sku.is_refrigerated(),
                        );
                    }
                }
            }
            FacilityRole::Cafe => {
                for &(sku, qty) in &[
                    (SupplySkuFamily::Beverage, 18u16),
                    (SupplySkuFamily::Bread, 12),
                    (SupplySkuFamily::BakeryPastry, 12),
                    (SupplySkuFamily::Milk, 10),
                ] {
                    let item = sku.to_item_kind();
                    if self.economy.spoilage.site_qty(site, item) == 0 {
                        self.economy.spoilage.seed_site_item(
                            site,
                            item,
                            qty,
                            sku.is_refrigerated(),
                        );
                    }
                }
                if self.economy.spoilage.site_qty(site, ItemKind::CraftSoda) == 0 {
                    self.economy
                        .spoilage
                        .seed_site_item(site, ItemKind::CraftSoda, 10, false);
                }
            }
            FacilityRole::Entertainment => {
                for &(item, qty) in &[
                    (ItemKind::Popcorn, 16u16),
                    (ItemKind::Tea, 14),
                    (ItemKind::CraftSoda, 12),
                    (ItemKind::PastryBox, 10),
                    (ItemKind::AdmissionTicket, 24),
                ] {
                    if self.economy.spoilage.site_qty(site, item) == 0 {
                        self.economy.spoilage.seed_site_item(site, item, qty, false);
                    }
                }
            }
            FacilityRole::Clinic => {
                for &(item, qty) in &[
                    (ItemKind::Bandage, 20u16),
                    (ItemKind::Antiseptic, 14),
                    (ItemKind::ColdMedicine, 16),
                    (ItemKind::Soap, 12),
                ] {
                    if self.economy.spoilage.site_qty(site, item) == 0 {
                        self.economy.spoilage.seed_site_item(site, item, qty, false);
                    }
                }
            }
            FacilityRole::ClothingShop => {
                for &(item, qty) in &[
                    (ItemKind::Cloth, 18u16),
                    (ItemKind::Spool, 10),
                    (ItemKind::Soap, 8),
                    (ItemKind::WinterCoat, 8),
                    (ItemKind::RainBoots, 8),
                    (ItemKind::Umbrella, 10),
                    (ItemKind::BedLinens, 8),
                ] {
                    if self.economy.spoilage.site_qty(site, item) == 0 {
                        self.economy.spoilage.seed_site_item(site, item, qty, false);
                    }
                }
            }
            FacilityRole::TextileApparelWorks => {
                for &(item, qty) in &[
                    (ItemKind::Cloth, 16u16),
                    (ItemKind::Fiber, 12),
                    (ItemKind::WinterCoat, 6),
                    (ItemKind::BedLinens, 6),
                ] {
                    if self.economy.spoilage.site_qty(site, item) == 0 {
                        self.economy.spoilage.seed_site_item(site, item, qty, false);
                    }
                }
            }
            FacilityRole::Laundromat => {
                for &(item, qty) in &[(ItemKind::Soap, 18u16), (ItemKind::Detergent, 14)] {
                    if self.economy.spoilage.site_qty(site, item) == 0 {
                        self.economy.spoilage.seed_site_item(site, item, qty, false);
                    }
                }
            }
            FacilityRole::SanitationDepot => {
                for &(item, qty) in &[(ItemKind::BlankPaper, 18u16), (ItemKind::Soap, 20)] {
                    if self.economy.spoilage.site_qty(site, item) == 0 {
                        self.economy.spoilage.seed_site_item(site, item, qty, false);
                    }
                }
            }
            FacilityRole::Bakery
                if self.economy.spoilage.site_qty(site, ItemKind::CornGrain) == 0 =>
            {
                self.economy
                    .spoilage
                    .seed_site_item(site, ItemKind::CornGrain, 16, false);
            }
            _ => {}
        }

        // Every public/commercial venue and public restroom tracks consumable toiletries.
        if role.is_retail_or_service() {
            let (tp, soap) = match role {
                FacilityRole::PublicRestroom | FacilityRole::SanitationDepot => (12, 18),
                _ => (8, 12),
            };
            self.economy
                .toiletry_stocks
                .entry(site)
                .or_insert_with(|| ToiletryStock::new(tp, soap));
        }
    }

    /// Pay real wages for completed `WorkShift` hours (`Business(business_pt) -> Agent(agent_id)`
    /// or `Municipality -> Agent(agent_id)` for civic/sanitation/utility roles, or `Player` for
    /// `agent_id == 0`), record completed worker-hours to drive BoM production, and update live
    /// venue staffing & margin metrics. Strictly zero-sum! Refuses paid shifts for Youth (`< 18`)
    /// and Retirees (`>= 65`).
    pub fn pay_work_shift_wage(
        &mut self,
        business_pt: Point,
        agent_id: u64,
        shift_hours: f32,
        role: FacilityRole,
    ) -> Result<i64, EconomyError> {
        if !shift_hours.is_finite() || shift_hours <= 0.0 {
            return Err(EconomyError::InvalidAmount);
        }
        // Strict demographic labor guard: Youth (<18) and Retirees (>=65) never work paid shifts.
        if agent_id != 0
            && let Some(slot) = self.resolve_agent_slot(agent_id)
            && let Some(member) = self.households.member_of_agent(slot)
            && member.bracket != AgeBracket::Adult
        {
            return Err(EconomyError::InvalidAmount);
        }

        let clamped_hours = shift_hours.clamp(0.1, 16.0);
        let hourly = if self
            .economy
            .labor_market
            .facility_wage_bps
            .contains_key(&business_pt)
        {
            self.economy
                .labor_market
                .offered_wage_cents(business_pt, role)
        } else {
            self.economy
                .production
                .factories
                .get(&business_pt)
                .map_or_else(|| role.hourly_wage_cents(), |f| f.wage_per_worker_cents)
        };
        let wage_cents = ((hourly as f64) * f64::from(clamped_hours)).round() as i64;
        if wage_cents <= 0 {
            return Err(EconomyError::InvalidAmount);
        }

        let employer = if role.is_municipal_employer() {
            AccountId::Municipality
        } else {
            AccountId::Business(business_pt)
        };
        let payee = AccountId::for_agent(agent_id);

        self.economy
            .accounts
            .transfer_with_reserve_credit(employer, payee, wage_cents)?;

        self.economy
            .production
            .record_completed_shift_hours(business_pt, role, clamped_hours);
        self.economy.production.total_wages_paid_cents = self
            .economy
            .production
            .total_wages_paid_cents
            .saturating_add(wage_cents);

        let day = self.current_economy_day();
        self.economy
            .venue_demand
            .record_staff_shift(business_pt, role, day, wage_cents);

        // Active sanitation shifts physically collect waste around their assigned facility/route.
        if matches!(
            role,
            FacilityRole::PublicRestroom | FacilityRole::SanitationDepot
        ) {
            let now = self.inhabitant_tick();
            let _ = self
                .economy
                .waste
                .collect_by_sanitation_worker(business_pt, now);
        }

        if let Some(slot) = self.resolve_agent_slot(agent_id) {
            let tick = self.inhabitant_tick();
            self.record_assemblage_event(ActorObjectAssemblage {
                tick,
                actor: slot,
                object: AssemblageObject::Item(role.default_output_item()),
                icatus: IcatusDivision::Employment,
                isic: Some(IsicSection::C),
                affordance: AffordanceKind::Workstation,
                stock_delta: None,
                cents_delta: wage_cents,
                outcome_tag: "work_shift_payroll".to_string(),
            });
        }
        Ok(wage_cents)
    }

    /// Resolve the nearest alive on-duty clerk, clinician, server, or venue staff `AgentId`
    /// stationed at or immediately serving `venue_pt` (excluding `exclude_actor`) so live
    /// `Purchase` / `OfferHandoff` / `Treat` events populate `target_actor` for two-actor handoffs.
    pub fn nearest_on_duty_staff_at(
        &self,
        venue_pt: Point,
        exclude_actor: AgentId,
    ) -> Option<AgentId> {
        let venue_bldg = self.effective_building_id_at(venue_pt);
        let mut best: Option<(u8, u32, u32)> = None;
        for slot in 1..self.agents.kinematics().len() {
            let aid = AgentId(slot as u32);
            if aid == exclude_actor || !self.agents.is_alive(aid) {
                continue;
            }
            let pos = self.agent_position(aid);
            let dist = pos
                .point
                .x
                .abs_diff(venue_pt.x)
                .saturating_add(pos.point.y.abs_diff(venue_pt.y));
            if dist > 18 {
                continue;
            }
            let member = self.households.member_of_agent(aid);
            let is_adult_worker = member.is_some_and(|m| m.bracket == AgeBracket::Adult);
            let assigned_here = member.is_some_and(|m| m.workplace == Some(venue_pt))
                || self.routines.agents.get(&aid).is_some_and(|s| {
                    s.active_venue_target == Some(venue_pt)
                        || s.chain.as_ref().and_then(|c| c.workplace) == Some(venue_pt)
                });
            let same_bldg =
                venue_bldg.is_some() && self.effective_building_id_at(pos.point) == venue_bldg;
            let tier = if assigned_here {
                0u8
            } else if is_adult_worker && same_bldg {
                1u8
            } else if is_adult_worker && dist <= 8 {
                2u8
            } else {
                continue;
            };
            let cand = (tier, dist, aid.0);
            if best.is_none_or(|b| cand < b) {
                best = Some(cand);
            }
        }
        best.map(|(_, _, id)| AgentId(id))
    }

    /// Physical retail purchase for any agent (`agent_id == 0` -> `Player`, deposits into player
    /// `inventory()`; `agent_id > 0` -> `Agent(agent_id)` with household fallback, adds to agent
    /// bag & `carrying`). Synchronizes `SpoilageLedger`, active `StockContainer` shelves,
    /// `FourTierSkuCustodyLedger`, `VenueDemandLedger`, and triggers `FreightReplenishmentOrder`
    /// when remaining stock drops below reorder threshold!
    pub fn purchase_retail_item_for_agent(
        &mut self,
        shop_pt: Point,
        agent_id: u64,
        item: ItemKind,
        qty: u16,
    ) -> Result<i64, EconomyError> {
        if qty == 0 {
            return Err(EconomyError::InvalidAmount);
        }
        let day = self.current_economy_day();
        let role = self
            .economy
            .production
            .role_of(shop_pt)
            .unwrap_or(FacilityRole::Grocery);
        let sku = SupplySkuFamily::from_item_kind(item);

        // Respect explicit manual closure on registered venues.
        if self
            .economy
            .venue_demand
            .venues
            .get(&shop_pt)
            .is_some_and(|v| v.manual_closed)
        {
            return Err(EconomyError::InvalidAmount);
        }

        let avail = self.economy.spoilage.site_qty(shop_pt, item);
        if avail < qty {
            self.economy
                .venue_demand
                .record_stockout(shop_pt, role, day);
            let _ = self.maybe_enqueue_replenishment(shop_pt, role, sku);
            return Err(EconomyError::InvalidAmount);
        }

        let unit_price = self.economy.prices.price_cents(shop_pt, item);
        let total_cost = unit_price
            .checked_mul(i64::from(qty))
            .ok_or(EconomyError::InvalidAmount)?;
        let payer = self
            .resolve_payer_account(agent_id, total_cost)
            .ok_or(EconomyError::InsufficientFunds)?;

        self.economy
            .accounts
            .transfer(payer, AccountId::Business(shop_pt), total_cost)?;

        // Deduct from shop stock (conserved) and deliver physically into buyer custody.
        let taken = self.economy.spoilage.consume_from_site(shop_pt, item, qty);
        debug_assert_eq!(taken, qty);

        let buyer_slot = self.resolve_agent_slot(agent_id);
        if let Some(slot) = buyer_slot {
            let _ = self.add_agent_bag_item(slot, item, qty);
            if let Some(warm) = self.agents.get_warm_mut(slot) {
                warm.set_carrying(Some(item));
            }
            if self.is_active_protagonist(slot) {
                self.sync_player_to_agent();
            }
        } else if agent_id == 0 {
            let entry = self.stock.pocket.entry(item).or_default();
            *entry = entry.saturating_add(qty);
            self.stock.revision = self.stock.revision.wrapping_add(1);
            self.sync_player_to_agent();
        }

        // Synchronize live active retail shelf container + 4-tier SKU custody 1:1.
        let delta = i16::try_from(qty).unwrap_or(i16::MAX).saturating_neg();
        let _ = self.adjust_active_retail_shelf(shop_pt, item, delta);
        let _ = self.sync_economy_trade_to_sku_custody(shop_pt, item, qty, false);

        self.economy
            .venue_demand
            .record_visit(shop_pt, role, day, total_cost);

        // Trigger real freight replenishment order if remaining shelf stock dipped below threshold!
        let remaining = self.economy.spoilage.site_qty(shop_pt, item);
        if remaining < role.reorder_threshold(sku) {
            let _ = self.maybe_enqueue_replenishment(shop_pt, role, sku);
        }

        if let Some(slot) = buyer_slot {
            let tick = self.inhabitant_tick();
            let pos = self.agent_position(slot);
            let clerk = self.nearest_on_duty_staff_at(shop_pt, slot);
            self.push_interaction_fx(SkuInteractionEvent::for_item(
                tick,
                slot,
                clerk,
                pos,
                InteractionVerb::Purchase,
                item,
                -SkuInteractionEvent::clamp_cents(total_cost),
            ));
            self.record_assemblage_event(ActorObjectAssemblage {
                tick,
                actor: slot,
                object: AssemblageObject::Item(item),
                icatus: IcatusDivision::UnpaidDomestic,
                isic: Some(IsicSection::G),
                affordance: AffordanceKind::RetailShelf,
                stock_delta: Some((item, -i32::from(qty))),
                cents_delta: total_cost,
                outcome_tag: "agent_retail_purchase".to_string(),
            });
        }

        Ok(total_cost)
    }

    /// Seed or top up consumable toiletry stock (`toilet_paper_rolls`, `soap_uses`) at a home bath
    /// or public restroom venue.
    pub fn seed_venue_toiletry_stock(
        &mut self,
        venue_pt: Point,
        toilet_paper_rolls: u16,
        soap_uses: u16,
    ) {
        let entry = self.economy.toiletry_stocks.entry(venue_pt).or_default();
        entry.toilet_paper_rolls = entry.toilet_paper_rolls.saturating_add(toilet_paper_rolls);
        entry.soap_uses = entry.soap_uses.saturating_add(soap_uses);
    }

    /// Query remaining `(toilet_paper_rolls, soap_uses)` at a home bath or public restroom.
    pub fn venue_toiletry_units(&self, venue_pt: Point) -> (u16, u16) {
        self.economy.toiletry_units(venue_pt)
    }

    /// Query live restroom cleanliness in `[0.0, 1.0]` (`1.0` = spotless, `< 0.45` = dirty).
    pub fn restroom_cleanliness_at(&self, venue_pt: Point) -> f32 {
        self.economy
            .toiletry_stocks
            .get(&venue_pt)
            .map_or(1.0, |t| t.cleanliness_01)
    }

    /// List all public/venue restrooms currently dirty (`cleanliness_01 < 0.45`) or low on toiletries.
    pub fn dirty_restrooms(&self) -> Vec<Point> {
        self.economy
            .toiletry_stocks
            .iter()
            .filter_map(|(&pt, ts)| {
                let is_venue = self.economy.production.role_of(pt).is_some()
                    || self.economy.venue_demand.venues.contains_key(&pt);
                (is_venue
                    && (ts.is_dirty()
                        || ts.toilet_paper_rolls <= RESTROOM_TP_REORDER
                        || ts.soap_uses <= RESTROOM_SOAP_REORDER))
                    .then_some(pt)
            })
            .collect()
    }

    /// Draw real `ToiletPaper` + `Soap` stock on every restroom visit (`is_shower == false`:
    /// `1` toilet paper roll + `1` hand-wash soap use) or shower (`is_shower == true`: `2` soap
    /// uses). Decays `cleanliness_01`, flags dirty penalties when `< 0.45` or unstocked, unpacks
    /// reserve `BlankPaper`/`Soap` from `SpoilageLedger` if needed, updates restroom load &
    /// stockouts in `VenueDemandLedger`, and triggers municipal/retail freight restock orders!
    pub fn consume_toiletry_supply(
        &mut self,
        venue_pt: Point,
        is_shower: bool,
    ) -> ToiletryConsumptionResult {
        let day = self.current_economy_day();
        let need_tp: u16 = if is_shower { 0 } else { 1 };
        let need_soap: u16 = if is_shower { 2 } else { 1 };

        // Unpack reserve tissue / soap from site spoilage inventory if local dispenser is empty.
        let current = self.economy.toiletry_stocks.entry(venue_pt).or_default();
        if need_tp > 0 && current.toilet_paper_rolls < need_tp {
            let unpacked =
                self.economy
                    .spoilage
                    .consume_from_site(venue_pt, ItemKind::BlankPaper, 1);
            if unpacked > 0 {
                current.toilet_paper_rolls = current
                    .toilet_paper_rolls
                    .saturating_add(unpacked.saturating_mul(ROLLS_PER_TISSUE_PACK));
            }
        }
        if need_soap > 0 && current.soap_uses < need_soap {
            let unpacked = self
                .economy
                .spoilage
                .consume_from_site(venue_pt, ItemKind::Soap, 1);
            if unpacked > 0 {
                current.soap_uses = current
                    .soap_uses
                    .saturating_add(unpacked.saturating_mul(USES_PER_SOAP_BAR));
            }
        }

        let tp_used = current.toilet_paper_rolls.min(need_tp);
        current.toilet_paper_rolls -= tp_used;
        let soap_used = current.soap_uses.min(need_soap);
        current.soap_uses -= soap_used;
        let rem_tp = current.toilet_paper_rolls;
        let rem_soap = current.soap_uses;
        let stocked = tp_used == need_tp && soap_used == need_soap;

        // Every visit soils the restroom; unstocked visits degrade cleanliness faster.
        let base_decay = if is_shower { 0.06f32 } else { 0.10f32 };
        let extra_decay = if stocked { 0.0f32 } else { 0.06f32 };
        current.cleanliness_01 =
            (current.cleanliness_01 - base_decay - extra_decay).clamp(0.0, 1.0);
        let cleanliness_01 = current.cleanliness_01;
        let dirty_penalty_applied = cleanliness_01 < DIRTY_CLEANLINESS_THRESHOLD || !stocked;

        let is_public_or_venue = self.economy.production.role_of(venue_pt).is_some()
            || self.economy.venue_demand.venues.contains_key(&venue_pt);
        let role = self
            .economy
            .production
            .role_of(venue_pt)
            .unwrap_or(FacilityRole::PublicRestroom);

        if is_public_or_venue {
            self.economy.venue_demand.record_restroom_use(venue_pt, day);
            if !stocked {
                self.economy
                    .venue_demand
                    .record_stockout(venue_pt, role, day);
            }
        }

        let mut reorder_triggered = false;
        if rem_tp <= RESTROOM_TP_REORDER {
            reorder_triggered = true;
            if is_public_or_venue {
                let _ =
                    self.maybe_enqueue_replenishment(venue_pt, role, SupplySkuFamily::ToiletPaper);
            }
        }
        if rem_soap <= RESTROOM_SOAP_REORDER {
            reorder_triggered = true;
            if is_public_or_venue {
                let _ = self.maybe_enqueue_replenishment(venue_pt, role, SupplySkuFamily::Soap);
            }
        }

        ToiletryConsumptionResult {
            toilet_paper_used: tp_used,
            soap_used,
            remaining_toilet_paper: rem_tp,
            remaining_soap: rem_soap,
            stocked,
            reorder_triggered,
            cleanliness_01,
            dirty_penalty_applied,
        }
    }

    /// Consume restroom supplies for a specific agent (`0` = Player) and apply hygiene, comfort,
    /// and stress penalties directly onto `AgentStore` when the restroom is dirty (`< 0.45`) or unstocked.
    pub fn consume_toiletry_supply_for_agent(
        &mut self,
        venue_pt: Point,
        agent_id: u64,
        is_shower: bool,
    ) -> ToiletryConsumptionResult {
        let res = self.consume_toiletry_supply(venue_pt, is_shower);
        if let Some(slot) = self.resolve_agent_slot(agent_id) {
            let tick = self.inhabitant_tick();
            let pos = self.agent_position(slot);
            let wash_item = if is_shower {
                ItemKind::Shampoo
            } else {
                ItemKind::Soap
            };
            self.push_interaction_fx(SkuInteractionEvent::for_item(
                tick,
                slot,
                None,
                pos,
                InteractionVerb::Wash,
                wash_item,
                0,
            ));
            if res.dirty_penalty_applied {
                let mut n = self.agents.needs_of(slot);
                n.hygiene = n.hygiene.saturating_sub(8);
                n.stress = n.stress.saturating_add(8).min(100);
                n.morale = n.morale.saturating_sub(4);
                self.agents.set_needs(slot, n);

                let mut d = self.agents.drives_of(slot);
                d.comfort = d.comfort.saturating_sub(10);
                self.agents.set_drives(slot, d);
            }
        }
        res
    }

    /// Physical sanitation cleaning action: restores `cleanliness_01 = 1.0`, refills `ToiletPaper`
    /// and `Soap` from municipal/depot stock, empties adjacent `LitterBin`s, updates labor market
    /// metrics, and settles zero-sum sanitation compensation (`Municipality -> Agent`).
    pub fn clean_and_restock_restroom(
        &mut self,
        venue_pt: Point,
        cleaner_agent_id: u64,
    ) -> ToiletryStock {
        let now = self.inhabitant_tick();
        let day = self.current_economy_day();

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
        supply_sources.sort_by_key(|p| {
            p.x.abs_diff(venue_pt.x)
                .saturating_add(p.y.abs_diff(venue_pt.y))
        });

        let (cur_tp, cur_soap) = self.venue_toiletry_units(venue_pt);
        let mut added_tp = 0u16;
        let mut added_soap = 0u16;

        let target_tp = 12u16;
        let target_soap = 18u16;

        if cur_tp < target_tp {
            let packs_needed = (target_tp - cur_tp).div_ceil(ROLLS_PER_TISSUE_PACK);
            let mut rem_packs = packs_needed;
            for &src in &supply_sources {
                if rem_packs == 0 {
                    break;
                }
                let got =
                    self.economy
                        .spoilage
                        .consume_from_site(src, ItemKind::BlankPaper, rem_packs);
                if got > 0 {
                    if let Some(src_role) = self.economy.production.role_of(src)
                        && !src_role.is_municipal_employer()
                    {
                        let cost = SupplySkuFamily::ToiletPaper
                            .wholesale_unit_cents()
                            .saturating_mul(i64::from(got));
                        let _ = self.economy.accounts.transfer_with_reserve_credit(
                            AccountId::Municipality,
                            AccountId::Business(src),
                            cost,
                        );
                    }
                    added_tp = added_tp.saturating_add(got.saturating_mul(ROLLS_PER_TISSUE_PACK));
                    rem_packs = rem_packs.saturating_sub(got);
                }
            }
            // Pull municipal wholesale reserve if local depot stock was depleted.
            if cur_tp.saturating_add(added_tp) < 8 {
                let drawn = self.economy.supply_engine.draw_regional_wholesale_stock(
                    SupplySkuFamily::ToiletPaper.hs_family_id(),
                    2.0,
                );
                let packs = (drawn.floor() as u16).max(2);
                let cost = SupplySkuFamily::ToiletPaper
                    .wholesale_unit_cents()
                    .saturating_mul(i64::from(packs));
                let _ = self.economy.accounts.transfer_with_reserve_credit(
                    AccountId::Municipality,
                    AccountId::BankReserve,
                    cost,
                );
                added_tp = added_tp.saturating_add(packs.saturating_mul(ROLLS_PER_TISSUE_PACK));
            }
        }

        if cur_soap < target_soap {
            let bars_needed = (target_soap - cur_soap).div_ceil(USES_PER_SOAP_BAR);
            let mut rem_bars = bars_needed;
            for &src in &supply_sources {
                if rem_bars == 0 {
                    break;
                }
                let got = self
                    .economy
                    .spoilage
                    .consume_from_site(src, ItemKind::Soap, rem_bars);
                if got > 0 {
                    if let Some(src_role) = self.economy.production.role_of(src)
                        && !src_role.is_municipal_employer()
                    {
                        let cost = SupplySkuFamily::Soap
                            .wholesale_unit_cents()
                            .saturating_mul(i64::from(got));
                        let _ = self.economy.accounts.transfer_with_reserve_credit(
                            AccountId::Municipality,
                            AccountId::Business(src),
                            cost,
                        );
                    }
                    added_soap = added_soap.saturating_add(got.saturating_mul(USES_PER_SOAP_BAR));
                    rem_bars = rem_bars.saturating_sub(got);
                }
            }
            if cur_soap.saturating_add(added_soap) < 12 {
                let drawn = self
                    .economy
                    .supply_engine
                    .draw_regional_wholesale_stock(SupplySkuFamily::Soap.hs_family_id(), 2.0);
                let bars = (drawn.floor() as u16).max(2);
                let cost = SupplySkuFamily::Soap
                    .wholesale_unit_cents()
                    .saturating_mul(i64::from(bars));
                let _ = self.economy.accounts.transfer_with_reserve_credit(
                    AccountId::Municipality,
                    AccountId::BankReserve,
                    cost,
                );
                added_soap = added_soap.saturating_add(bars.saturating_mul(USES_PER_SOAP_BAR));
            }
        }

        let updated = {
            let entry = self.economy.toiletry_stocks.entry(venue_pt).or_default();
            entry.toilet_paper_rolls = entry.toilet_paper_rolls.saturating_add(added_tp).min(24);
            entry.soap_uses = entry.soap_uses.saturating_add(added_soap).min(36);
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

        let role = self
            .economy
            .production
            .role_of(venue_pt)
            .unwrap_or(FacilityRole::PublicRestroom);
        let cleaner_is_adult = cleaner_agent_id == 0
            || self
                .resolve_agent_slot(cleaner_agent_id)
                .and_then(|s| self.households.member_of_agent(s))
                .is_none_or(|m| m.bracket == AgeBracket::Adult);
        if cleaner_is_adult {
            let fee = (self
                .economy
                .labor_market
                .offered_wage_cents(venue_pt, FacilityRole::PublicRestroom)
                / 2)
            .max(250);
            let paid = if self
                .economy
                .accounts
                .transfer_with_reserve_credit(
                    AccountId::Municipality,
                    AccountId::for_agent(cleaner_agent_id),
                    fee,
                )
                .is_ok()
            {
                self.economy.production.total_wages_paid_cents = self
                    .economy
                    .production
                    .total_wages_paid_cents
                    .saturating_add(fee);
                fee
            } else {
                0
            };
            self.economy
                .venue_demand
                .record_staff_shift(venue_pt, role, day, paid);
        }

        updated
    }

    /// Grounded clinic / pharmacy treatment for `patient_agent_id` (`0` = Player):
    /// - Full medical cure (`FEVER`/`CUT`/`SPRAIN` + `+45` health) requires a staffed `Clinic`
    ///   worker + `Bandage`/`Antiseptic` stock + zero-sum copay (`Agent/Household -> Business`).
    /// - When no clinician is on staff, a staffed pharmacy/grocery clerk with `Bandage` stock
    ///   can dispense OTC first aid (`CUT` cleared + `+20` health).
    /// - Completely unstaffed clinics refuse magic healing and spike `HealthcarePharmacy` demand.
    pub fn treat_clinic_patient_for_agent(
        &mut self,
        clinic_pt: Point,
        patient_agent_id: u64,
    ) -> Result<ClinicTreatmentResult, EconomyError> {
        let day = self.current_economy_day();
        let role = self
            .economy
            .production
            .role_of(clinic_pt)
            .unwrap_or(FacilityRole::Clinic);

        let staff_count = LaborMarketState::count_facility_staff(
            clinic_pt,
            &self.households,
            &self.economy.production,
            &self.agents,
        );
        let clocked_today = self
            .economy
            .venue_demand
            .venues
            .get(&clinic_pt)
            .is_some_and(|v| v.last_staffed_day == day && v.staffed_workers_today > 0);
        let is_staffed_now = staff_count > 0 || clocked_today;

        let staffed_by_clinician = role == FacilityRole::Clinic && is_staffed_now;
        let staffed_otc_clerk = role != FacilityRole::Clinic && is_staffed_now;

        if !staffed_by_clinician && !staffed_otc_clerk {
            self.economy
                .venue_demand
                .record_stockout(clinic_pt, role, day);
            return Err(EconomyError::InvalidAmount);
        }

        // Deduct real medical supply from clinic / pharmacy inventory:
        // - Treat CUT injuries with Bandage first (preserving OTC first-aid behavior).
        // - Treat FEVER with ColdMedicine when stocked (allowing OTC fever relief at staffed shops).
        let patient_slot = self.resolve_agent_slot(patient_agent_id);
        let (has_cut, has_fever) = patient_slot.map_or((false, false), |slot| {
            let c = self.agents.conditions_of(slot);
            (c.has(ConditionFlags::CUT), c.has(ConditionFlags::FEVER))
        });
        let stock_item = if has_cut
            && self.economy.spoilage.site_qty(clinic_pt, ItemKind::Bandage) > 0
        {
            ItemKind::Bandage
        } else if has_fever
            && self
                .economy
                .spoilage
                .site_qty(clinic_pt, ItemKind::ColdMedicine)
                > 0
        {
            ItemKind::ColdMedicine
        } else if self.economy.spoilage.site_qty(clinic_pt, ItemKind::Bandage) > 0 {
            ItemKind::Bandage
        } else if self
            .economy
            .spoilage
            .site_qty(clinic_pt, ItemKind::ColdMedicine)
            > 0
        {
            ItemKind::ColdMedicine
        } else if staffed_by_clinician
            && self
                .economy
                .spoilage
                .site_qty(clinic_pt, ItemKind::Antiseptic)
                > 0
        {
            ItemKind::Antiseptic
        } else {
            self.economy
                .venue_demand
                .record_stockout(clinic_pt, role, day);
            let _ = self.maybe_enqueue_replenishment(clinic_pt, role, SupplySkuFamily::Medicine);
            return Err(EconomyError::InvalidAmount);
        };

        let copay = self.economy.prices.price_cents(clinic_pt, stock_item);
        let payer = self
            .resolve_payer_account(patient_agent_id, copay)
            .ok_or(EconomyError::InsufficientFunds)?;
        self.economy
            .accounts
            .transfer(payer, AccountId::Business(clinic_pt), copay)?;

        let consumed = self
            .economy
            .spoilage
            .consume_from_site(clinic_pt, stock_item, 1);
        debug_assert_eq!(consumed, 1);
        let _ = self.sync_economy_trade_to_sku_custody(clinic_pt, stock_item, 1, false);

        let mut conditions_cleared = 0u8;
        let mut health_after = 100u8;
        if let Some(slot) = patient_slot {
            let mut conds = self.agents.conditions_of(slot);
            if staffed_by_clinician {
                for flag in [
                    ConditionFlags::FEVER,
                    ConditionFlags::CUT,
                    ConditionFlags::SPRAIN,
                ] {
                    if conds.has(flag) {
                        conds.set(flag, false);
                        conditions_cleared = conditions_cleared.saturating_add(1);
                    }
                }
            } else {
                if stock_item == ItemKind::ColdMedicine && conds.has(ConditionFlags::FEVER) {
                    conds.set(ConditionFlags::FEVER, false);
                    conditions_cleared = conditions_cleared.saturating_add(1);
                }
                if stock_item != ItemKind::ColdMedicine && conds.has(ConditionFlags::CUT) {
                    conds.set(ConditionFlags::CUT, false);
                    conditions_cleared = conditions_cleared.saturating_add(1);
                }
            }
            self.agents.set_conditions(slot, conds);

            let mut needs = self.agents.needs_of(slot);
            let heal_delta = if staffed_by_clinician { 45 } else { 20 };
            let stress_drop = if staffed_by_clinician { 20 } else { 8 };
            needs.health = needs.health.saturating_add(heal_delta).min(100);
            needs.stress = needs.stress.saturating_sub(stress_drop);
            needs.morale = needs
                .morale
                .saturating_add(if staffed_by_clinician { 10 } else { 4 })
                .min(100);
            health_after = needs.health;
            self.agents.set_needs(slot, needs);

            if staffed_by_clinician {
                let mut drv = self.agents.drives_of(slot);
                drv.comfort = drv.comfort.saturating_add(12).min(100);
                self.agents.set_drives(slot, drv);
            }

            let tick = self.inhabitant_tick();
            let pos = self.agent_position(slot);
            let clinician = self.nearest_on_duty_staff_at(clinic_pt, slot);
            self.push_interaction_fx(SkuInteractionEvent::for_item(
                tick,
                slot,
                clinician,
                pos,
                InteractionVerb::Treat,
                stock_item,
                -SkuInteractionEvent::clamp_cents(copay),
            ));
        }

        self.economy
            .venue_demand
            .record_visit(clinic_pt, role, day, copay);
        self.economy.labor_market.clinic_patients_treated_total = self
            .economy
            .labor_market
            .clinic_patients_treated_total
            .saturating_add(1);

        if self.economy.spoilage.site_qty(clinic_pt, ItemKind::Bandage)
            < role.reorder_threshold(SupplySkuFamily::Medicine)
        {
            let _ = self.maybe_enqueue_replenishment(clinic_pt, role, SupplySkuFamily::Medicine);
        }

        Ok(ClinicTreatmentResult {
            healed: true,
            conditions_cleared,
            health_after,
            copay_cents: copay,
            stock_consumed: Some(stock_item),
            staffed_by_clinician,
        })
    }

    /// Grounded retail apparel purchase (`ClothingShop` / general store): consumes stocked
    /// `WinterCoat` / `RainBoots` / `Umbrella` when available (falling back to `ItemKind::Cloth`),
    /// settles retail price zero-sum (`Agent/Household -> Business`), triggers replenishment if
    /// low, and outfits the agent with winter coat / rain gear / fresh clothes!
    pub fn purchase_apparel_for_agent(
        &mut self,
        shop_pt: Point,
        agent_id: u64,
        is_winter: bool,
        is_rain: bool,
    ) -> Result<ApparelPurchaseResult, EconomyError> {
        let day = self.current_economy_day();
        let role = self
            .economy
            .production
            .role_of(shop_pt)
            .unwrap_or(FacilityRole::ClothingShop);
        let cloth_units: u16 = if is_winter || is_rain { 2 } else { 1 };

        // Prefer dedicated seasonal apparel SKUs when stocked and affordable; fall back to Cloth.
        let preferred_sku = if is_winter
            && self
                .economy
                .spoilage
                .site_qty(shop_pt, ItemKind::WinterCoat)
                >= 1
        {
            Some(ItemKind::WinterCoat)
        } else if is_rain && self.economy.spoilage.site_qty(shop_pt, ItemKind::Umbrella) >= 1 {
            Some(ItemKind::Umbrella)
        } else if is_rain && self.economy.spoilage.site_qty(shop_pt, ItemKind::RainBoots) >= 1 {
            Some(ItemKind::RainBoots)
        } else {
            None
        };

        let (purchased_item, units_needed) = if let Some(sku_item) = preferred_sku {
            let sku_price = self.economy.prices.price_cents(shop_pt, sku_item);
            if self.resolve_payer_account(agent_id, sku_price).is_some() {
                (sku_item, 1u16)
            } else if self.economy.spoilage.site_qty(shop_pt, ItemKind::Cloth) >= cloth_units {
                (ItemKind::Cloth, cloth_units)
            } else {
                (sku_item, 1u16)
            }
        } else {
            (ItemKind::Cloth, cloth_units)
        };

        let reorder_family = if purchased_item == ItemKind::Cloth {
            SupplySkuFamily::GeneralGoods
        } else {
            SupplySkuFamily::ApparelFootwear
        };

        let avail = self.economy.spoilage.site_qty(shop_pt, purchased_item);
        if avail < units_needed {
            self.economy
                .venue_demand
                .record_stockout(shop_pt, role, day);
            let _ = self.maybe_enqueue_replenishment(shop_pt, role, reorder_family);
            return Err(EconomyError::InvalidAmount);
        }

        let unit_price = self.economy.prices.price_cents(shop_pt, purchased_item);
        let total_cost = unit_price
            .checked_mul(i64::from(units_needed))
            .ok_or(EconomyError::InvalidAmount)?;
        let payer = self
            .resolve_payer_account(agent_id, total_cost)
            .ok_or(EconomyError::InsufficientFunds)?;
        self.economy
            .accounts
            .transfer(payer, AccountId::Business(shop_pt), total_cost)?;

        let taken = self
            .economy
            .spoilage
            .consume_from_site(shop_pt, purchased_item, units_needed);
        debug_assert_eq!(taken, units_needed);

        let delta = i16::try_from(units_needed)
            .unwrap_or(i16::MAX)
            .saturating_neg();
        let _ = self.adjust_active_retail_shelf(shop_pt, purchased_item, delta);
        let _ =
            self.sync_economy_trade_to_sku_custody(shop_pt, purchased_item, units_needed, false);

        if let Some(slot) = self.resolve_agent_slot(agent_id) {
            if matches!(
                purchased_item,
                ItemKind::Umbrella | ItemKind::WinterCoat | ItemKind::RainBoots
            ) {
                let _ = self.add_agent_bag_item(slot, purchased_item, 1);
            }
            let mut n = self.agents.needs_of(slot);
            n.morale = n.morale.saturating_add(6).min(100);
            n.stress = n.stress.saturating_sub(5);
            if is_winter {
                n.warmth = n.warmth.saturating_add(12).min(65);
            }
            self.agents.set_needs(slot, n);

            let mut d = self.agents.drives_of(slot);
            d.comfort = d.comfort.saturating_add(10).min(100);
            self.agents.set_drives(slot, d);

            let mut c = self.agents.conditions_of(slot);
            if is_rain {
                c.set(ConditionFlags::WET, false);
            }
            if is_winter && n.warmth >= 30 {
                c.set(ConditionFlags::COLD, false);
            }
            self.agents.set_conditions(slot, c);

            let tick = self.inhabitant_tick();
            let pos = self.agent_position(slot);
            let clerk = self.nearest_on_duty_staff_at(shop_pt, slot);
            self.push_interaction_fx(SkuInteractionEvent::for_item(
                tick,
                slot,
                clerk,
                pos,
                InteractionVerb::Purchase,
                purchased_item,
                -SkuInteractionEvent::clamp_cents(total_cost),
            ));
        }

        self.economy
            .venue_demand
            .record_visit(shop_pt, role, day, total_cost);
        self.economy.labor_market.apparel_purchases_total = self
            .economy
            .labor_market
            .apparel_purchases_total
            .saturating_add(1);

        if self.economy.spoilage.site_qty(shop_pt, purchased_item)
            < role.reorder_threshold(reorder_family)
        {
            let _ = self.maybe_enqueue_replenishment(shop_pt, role, reorder_family);
        }

        Ok(ApparelPurchaseResult {
            cost_cents: total_cost,
            winter_coat_acquired: is_winter,
            rain_gear_acquired: is_rain,
            cloth_units_consumed: units_needed,
        })
    }

    /// Record a utility technician repair at `district_pt`, restoring district power & water if
    /// currently offline, incrementing `utility_repairs_total`, and paying zero-sum repair wages.
    pub fn record_utility_repair_for_agent(
        &mut self,
        district_pt: Point,
        tech_agent_id: u64,
    ) -> bool {
        let day = self.current_economy_day();
        if !self.routines.utilities.power_on {
            self.routines.utilities.power_on = true;
        }
        if !self.routines.utilities.water_on {
            self.routines.utilities.water_on = true;
        }
        self.set_district_power(Some(district_pt), true);
        self.set_district_water(Some(district_pt), true);

        self.economy.labor_market.utility_repairs_total = self
            .economy
            .labor_market
            .utility_repairs_total
            .saturating_add(1);

        let tech_is_adult = tech_agent_id == 0
            || self
                .resolve_agent_slot(tech_agent_id)
                .and_then(|s| self.households.member_of_agent(s))
                .is_none_or(|m| m.bracket == AgeBracket::Adult);
        if tech_is_adult {
            let fee = self
                .economy
                .labor_market
                .offered_wage_cents(district_pt, FacilityRole::UtilityPlant);
            let paid = if self
                .economy
                .accounts
                .transfer_with_reserve_credit(
                    AccountId::Municipality,
                    AccountId::for_agent(tech_agent_id),
                    fee,
                )
                .is_ok()
            {
                self.economy.production.total_wages_paid_cents = self
                    .economy
                    .production
                    .total_wages_paid_cents
                    .saturating_add(fee);
                fee
            } else {
                0
            };
            self.economy.venue_demand.record_staff_shift(
                district_pt,
                FacilityRole::UtilityPlant,
                day,
                paid,
            );
        }
        true
    }

    /// Pay zero-sum municipal retirement pensions (`AccountId::Municipality -> AccountId::Agent`)
    /// to every `AgeBracket::Retiree` (`age >= 65`). Returns total integer cents paid.
    pub fn settle_retiree_pensions(&mut self, daily_pension_cents: i64) -> i64 {
        if daily_pension_cents <= 0 {
            return 0;
        }
        let retiree_ids: Vec<u64> = self
            .households
            .households
            .iter()
            .flat_map(|h| h.members.iter())
            .filter(|m| m.bracket == AgeBracket::Retiree && m.stable_id != 0)
            .map(|m| m.stable_id)
            .collect();

        let mut paid_total = 0i64;
        for stable_id in retiree_ids {
            if self
                .economy
                .accounts
                .transfer_with_reserve_credit(
                    AccountId::Municipality,
                    AccountId::Agent(stable_id),
                    daily_pension_cents,
                )
                .is_ok()
            {
                paid_total = paid_total.saturating_add(daily_pension_cents);
            }
        }
        self.economy.labor_market.total_pensions_paid_cents = self
            .economy
            .labor_market
            .total_pensions_paid_cents
            .saturating_add(paid_total);
        paid_total
    }

    /// Live dynamic wage offer (`[80%, 220%]` of base) at `site` for `role`.
    pub fn offered_wage_cents_at(&self, site: Point, role: FacilityRole) -> i64 {
        self.economy.labor_market.offered_wage_cents(site, role)
    }

    /// Ratio of live assigned adult staff to target shifts at `site` (`0.0..=2.0`).
    pub fn facility_staffing_ratio(&self, site: Point) -> f32 {
        let role = self
            .economy
            .production
            .role_of(site)
            .unwrap_or(FacilityRole::Factory);
        let target = self
            .economy
            .venue_demand
            .venues
            .get(&site)
            .map_or(role.default_target_staff_shifts_per_day(), |v| {
                v.target_staff_shifts_per_day
            })
            .max(1);
        let staff = LaborMarketState::count_facility_staff(
            site,
            &self.households,
            &self.economy.production,
            &self.agents,
        );
        (staff as f32 / f32::from(target)).clamp(0.0, 2.0)
    }

    /// Evaluate periodic household relocation toward work or out of high-rent districts using
    /// `score_dwelling_bid_rent` + `DistrictHousingPressure` without teleporting live agents.
    pub fn evaluate_household_relocations(
        &mut self,
        candidate_dwellings: &[crate::urban_demographics::DwellingOffer],
    ) -> usize {
        let now = self.inhabitant_tick();
        self.economy.labor_market.evaluate_household_relocations(
            now,
            candidate_dwellings,
            &mut self.households,
            &self.economy.venue_demand,
            &mut self.economy.spoilage,
            &mut self.economy.toiletry_stocks,
        )
    }

    /// Run one self-adjusting labor market pulse:
    /// 1. Aggregate live unmet needs -> dynamic wage offers (`[80%, 220%]`) + priority `Blackboard` tickets.
    /// 2. Enforce strict demographic labor guard (`0` child/retiree shifts) + O(unemployed + sampled adults)
    ///    hiring & shortage job transfers.
    /// 3. Settle daily retiree pensions once per day (idempotent across `step_economy_ticks`).
    /// 4. Evaluate household relocations toward work against registered vacant dwellings.
    pub fn step_labor_market_adjustment(&mut self) -> LaborMarketAdjustmentSummary {
        let now = self.inhabitant_tick();
        let day = self.current_economy_day();

        self.economy
            .labor_market
            .enforce_demographics_and_sync_roles(
                &mut self.households,
                &mut self.economy.production,
            );

        self.economy.labor_market.recompute_openings_and_wages(
            now,
            day,
            &self.households,
            &self.agents,
            &mut self.economy.production,
            &mut self.economy.venue_demand,
            &self.economy.spoilage,
            &self.economy.toiletry_stocks,
            &self.economy.waste,
            &self.utilities_sim,
            self.routines.utilities.power_on,
            self.routines.utilities.water_on,
            &mut self.ai_state.blackboard,
        );

        let (hires, transfers) = self.economy.labor_market.evaluate_hiring_and_transfers(
            &mut self.households,
            &self.agents,
            &mut self.economy.production,
        );

        let pensions_paid_cents = if day > self.economy.labor_market.last_pension_settlement_day {
            self.economy.labor_market.last_pension_settlement_day = day;
            self.settle_retiree_pensions(DEFAULT_DAILY_RETIREE_PENSION_CENTS)
        } else {
            0
        };

        let relocations = self.economy.labor_market.evaluate_household_relocations(
            now,
            &[],
            &mut self.households,
            &self.economy.venue_demand,
            &mut self.economy.spoilage,
            &mut self.economy.toiletry_stocks,
        );

        LaborMarketAdjustmentSummary {
            openings_count: self.economy.labor_market.openings.len(),
            hires,
            transfers,
            relocations,
            pensions_paid_cents,
            mean_wage_index_bps: self.economy.labor_market.last_mean_wage_index_bps,
        }
    }

    /// Build the live `LaborMarketSnapshot` summarizing sector employment, vacancies, dynamic
    /// wage index, sanitation/medical/utility telemetry, hires, transfers, and relocations.
    pub fn labor_market_snapshot(&self) -> LaborMarketSnapshot {
        self.economy.labor_market.build_snapshot(
            &self.households,
            &self.agents,
            &self.economy.production,
            &self.economy.venue_demand,
            &self.economy.toiletry_stocks,
            &self.utilities_sim,
            self.routines.utilities.power_on,
            self.routines.utilities.water_on,
        )
    }

    /// Route a paid dining visit (`Diner`, `Cafe`, `Tavern`) through real kitchen food deduction,
    /// `DiningServiceLedger` conserved accounting, `AccountLedger` settlement, waste generation,
    /// `VenueDemandLedger` tracking, and kitchen freight replenishment!
    pub fn record_dining_visit(
        &mut self,
        venue_pt: Point,
        agent_id: u64,
        course_count: u8,
    ) -> Result<i64, EconomyError> {
        let courses = course_count.clamp(1, 4);
        let day = self.current_economy_day();
        let role = self
            .economy
            .production
            .role_of(venue_pt)
            .unwrap_or(FacilityRole::Diner);

        let kitchen_items = [
            ItemKind::PreparedBreakfast,
            ItemKind::Bread,
            ItemKind::Meat,
            ItemKind::Beans,
            ItemKind::SaladGreens,
            ItemKind::Apple,
            ItemKind::Milk,
            ItemKind::Tea,
        ];
        let total_kitchen_food: u32 = kitchen_items
            .iter()
            .map(|&it| u32::from(self.economy.spoilage.site_qty(venue_pt, it)))
            .sum();
        if total_kitchen_food == 0 {
            self.economy
                .venue_demand
                .record_stockout(venue_pt, role, day);
            let _ = self.maybe_enqueue_replenishment(venue_pt, role, SupplySkuFamily::CookedMeal);
            let _ = self.maybe_enqueue_replenishment(venue_pt, role, SupplySkuFamily::Bread);
            return Err(EconomyError::InvalidAmount);
        }

        let base_bill: i64 = DiningCourseStage::ALL
            .iter()
            .take(usize::from(courses))
            .map(|c| c.price_cents_per_portion())
            .sum();
        let price_bps = self
            .economy
            .prices
            .multiplier_bps(venue_pt, ItemKind::PreparedBreakfast);
        let bill = ((base_bill * i64::from(price_bps)) / 10_000).max(100);

        let payer = self
            .resolve_payer_account(agent_id, bill)
            .ok_or(EconomyError::InsufficientFunds)?;
        self.economy
            .accounts
            .transfer(payer, AccountId::Business(venue_pt), bill)?;

        // Consume real kitchen stock (1 unit per course, up to available stock).
        let mut remaining_to_consume = u16::from(courses);
        let mut consumed_total = 0u16;
        for item in kitchen_items {
            if remaining_to_consume == 0 {
                break;
            }
            let got = self
                .economy
                .spoilage
                .consume_from_site(venue_pt, item, remaining_to_consume);
            remaining_to_consume = remaining_to_consume.saturating_sub(got);
            consumed_total = consumed_total.saturating_add(got);
        }

        let bites: u32 = DiningCourseStage::ALL
            .iter()
            .take(usize::from(courses))
            .map(|c| u32::from(c.bites_per_portion()))
            .sum();
        let (sat_gain, mor_gain): (u8, u8) = DiningCourseStage::ALL
            .iter()
            .take(usize::from(courses))
            .fold((0u8, 0u8), |(s, m), c| {
                let (ds, dm) = c.satiety_morale_gain();
                (s.saturating_add(ds), m.saturating_add(dm))
            });

        let mut sat_after = 75u8;
        let mut mor_after = 70u8;
        if let Some(slot) = self.resolve_agent_slot(agent_id) {
            let mut n = self.agents.needs_of(slot);
            n.hunger = n.hunger.saturating_sub(sat_gain);
            n.morale = n.morale.saturating_add(mor_gain).min(100);
            sat_after = 100u8.saturating_sub(n.hunger);
            mor_after = n.morale;
            self.agents.set_needs(slot, n);
        }

        self.dining_ledger.record_live_diner_service(
            bites,
            u32::from(consumed_total.max(1)),
            bill,
            sat_after,
            mor_after,
        );
        self.economy.waste.deposit_waste(
            StoreyPosition {
                point: venue_pt,
                level: 0,
            },
            venue_pt,
            1,
        );
        self.economy
            .venue_demand
            .record_visit(venue_pt, role, day, bill);

        // Trigger kitchen freight restock if kitchen stock dipped below reorder threshold.
        for sku in [
            SupplySkuFamily::CookedMeal,
            SupplySkuFamily::Bread,
            SupplySkuFamily::FreshProduce,
        ] {
            if self.economy.spoilage.site_qty(venue_pt, sku.to_item_kind())
                < role.reorder_threshold(sku)
            {
                let _ = self.maybe_enqueue_replenishment(venue_pt, role, sku);
            }
        }

        Ok(bill)
    }

    /// Route a paid entertainment visit (`Cinema`, `Gym`, `Karaoke`, `Bar`, `Cafe`, `Hotel`, `Arcade`)
    /// through supply deduction (concessions/tickets when stocked), zero-sum fee settlement,
    /// `VenueDemandLedger` tracking, and freight replenishment!
    pub fn record_entertainment_visit(
        &mut self,
        venue_pt: Point,
        agent_id: u64,
        fee_cents: i64,
    ) -> Result<i64, EconomyError> {
        let day = self.current_economy_day();
        let role = self
            .economy
            .production
            .role_of(venue_pt)
            .unwrap_or(FacilityRole::Entertainment);

        let base_fee = if fee_cents > 0 {
            fee_cents
        } else {
            base_price_cents(ItemKind::AdmissionTicket)
        };
        let price_bps = self
            .economy
            .prices
            .multiplier_bps(venue_pt, ItemKind::AdmissionTicket);
        let settled_fee = ((base_fee * i64::from(price_bps)) / 10_000).max(50);

        let payer = self
            .resolve_payer_account(agent_id, settled_fee)
            .ok_or(EconomyError::InsufficientFunds)?;
        self.economy
            .accounts
            .transfer(payer, AccountId::Business(venue_pt), settled_fee)?;

        // Deduct 1 concession/ticket unit if stocked at the venue.
        for item in [
            ItemKind::AdmissionTicket,
            ItemKind::Popcorn,
            ItemKind::Tea,
            ItemKind::BrewedCoffee,
        ] {
            if self.economy.spoilage.consume_from_site(venue_pt, item, 1) > 0 {
                break;
            }
        }

        self.economy
            .venue_demand
            .record_visit(venue_pt, role, day, settled_fee);

        if self
            .economy
            .spoilage
            .site_qty(venue_pt, SupplySkuFamily::Beverage.to_item_kind())
            < role.reorder_threshold(SupplySkuFamily::Beverage)
        {
            let _ = self.maybe_enqueue_replenishment(venue_pt, role, SupplySkuFamily::Beverage);
        }

        Ok(settled_fee)
    }

    /// Check whether `pt` is currently open (operating hours + grid power) and staffed!
    pub fn is_venue_open_and_staffed(&self, pt: Point, minute: u16) -> bool {
        let day = self.current_economy_day();
        let powered = self.building_has_power(pt);
        self.economy
            .venue_demand
            .is_venue_open_and_staffed(pt, minute, day, powered)
    }

    /// Build a lightweight O(1)-consumable regional supply chain, active freight delivery,
    /// venue demand, and housing pressure snapshot for client overlays & `[M]` Atlas.
    pub fn economy_world_supply_snapshot(&self) -> WorldSupplySnapshot {
        let clock = self.world_clock();
        let tick = self.inhabitant_tick();
        let day = (tick / TICKS_PER_DAY) as u32;
        let employed = self
            .households
            .households
            .iter()
            .flat_map(|h| h.members.iter())
            .filter(|m| m.workplace.is_some())
            .count() as u32;
        let generator = &self.generator;
        let districts = &self.utilities_sim.districts;
        let global_power = self.routines.utilities.power_on;
        let has_power = |pt: Point| -> bool {
            let anchor = crate::utilities_sim::district_anchor_for(generator, pt);
            global_power && districts.get(&anchor).is_none_or(|d| d.power_on)
        };
        let mut snap = self.economy.venue_demand.build_world_supply_snapshot(
            tick,
            clock.minute_of_day,
            day,
            &self.economy.production.freight_orders,
            &self.economy.spoilage,
            &self.economy.prices,
            &self.economy.toiletry_stocks,
            employed,
            self.economy.production.total_wages_paid_cents,
            has_power,
        );
        snap.labor = self.labor_market_snapshot();
        snap
    }

    /// Enqueue a real `FreightReplenishmentOrder` for `(dest, sku)` from the nearest stocked
    /// local upstream producer/warehouse, or (if local inventory is absent) from the conserved
    /// `RegionalSupplyEngine` trade gateway. Never manufactures unbacked stock!
    pub(crate) fn maybe_enqueue_replenishment(
        &mut self,
        dest: Point,
        dest_role: FacilityRole,
        sku: SupplySkuFamily,
    ) -> Option<FreightReplenishmentOrder> {
        if self.economy.production.has_active_order(dest, sku) {
            return None;
        }
        let item = sku.to_item_kind();
        let batch_qty = self
            .economy
            .venue_demand
            .restock_batch_for(dest, dest_role, sku);
        let now = self.inhabitant_tick();
        let tariff_bps = self.economy.cached_regional_tariff_bps;
        let landed_unit_cents = ((sku.wholesale_unit_cents()
            * i64::from(10_000 + tariff_bps.clamp(-3_000, 6_000)))
            / 10_000)
            .max(15);

        // 1. Prefer nearest stocked local Warehouse or upstream producer with real physical units.
        let mut best_local: Option<(u32, Point, u16)> = None;
        let mut candidate_origins: Vec<Point> = self
            .economy
            .production
            .facility_roles
            .iter()
            .filter_map(|(&pt, &r)| {
                (pt != dest && (r == FacilityRole::Warehouse || r.is_upstream_producer()))
                    .then_some(pt)
            })
            .collect();
        for &pt in self.economy.production.factories.keys() {
            if pt != dest && !candidate_origins.contains(&pt) {
                candidate_origins.push(pt);
            }
        }
        for origin in candidate_origins {
            let avail = self.economy.spoilage.site_qty(origin, item);
            if avail >= 4 {
                let dist = origin
                    .x
                    .abs_diff(dest.x)
                    .saturating_add(origin.y.abs_diff(dest.y));
                let ship_qty = avail.min(batch_qty);
                if best_local.is_none_or(|(best_d, _, _)| dist < best_d) {
                    best_local = Some((dist, origin, ship_qty));
                }
            }
        }

        if let Some((_, origin, ship_qty)) = best_local {
            let wholesale = landed_unit_cents.saturating_mul(i64::from(ship_qty));
            return self
                .economy
                .production
                .enqueue_freight_order(origin, dest, sku, ship_qty, now, wholesale, false);
        }

        // 2. Fallback: pull conserved wholesale stock from the RegionalSupplyEngine trade port!
        let drawn = self
            .economy
            .supply_engine
            .draw_regional_wholesale_stock(sku.hs_family_id(), f32::from(batch_qty));
        let import_qty = (drawn.floor() as u16).min(batch_qty);
        if import_qty == 0 {
            return None;
        }
        let gateway_origin = Point::new(dest.x.saturating_sub(96), dest.y.saturating_sub(96));
        let wholesale = landed_unit_cents.saturating_mul(i64::from(import_qty));
        self.economy.production.enqueue_freight_order(
            gateway_origin,
            dest,
            sku,
            import_qty,
            now,
            wholesale,
            true,
        )
    }

    pub fn step_offsite_factories(&mut self, elapsed_ticks: u64) -> u64 {
        let now = self.inhabitant_tick();
        let generator = &self.generator;
        let districts = &self.utilities_sim.districts;
        let global_power = self.routines.utilities.power_on;
        let has_power = |pt: Point| -> bool {
            let anchor = crate::utilities_sim::district_anchor_for(generator, pt);
            global_power && districts.get(&anchor).is_none_or(|d| d.power_on)
        };
        self.economy.production.step_factories(
            elapsed_ticks,
            now,
            &self.agents,
            &mut self.economy.spoilage,
            &mut self.economy.accounts,
            has_power,
        )
    }

    pub fn step_clinic_admissions(&mut self, now_tick: u64) -> usize {
        let day = (now_tick / TICKS_PER_DAY) as u32;
        let households = &self.households;
        let venue_demand = &self.economy.venue_demand;
        let facility_roles = self.economy.production.facility_roles.clone();
        let factory_workers: rustc_hash::FxHashMap<Point, usize> = self
            .economy
            .production
            .factories
            .iter()
            .map(|(&pt, f)| (pt, f.assigned_workers.len()))
            .collect();
        let is_staffed = |hospital: Point| -> bool {
            if facility_roles.get(&hospital) != Some(&FacilityRole::Clinic) {
                return true;
            }
            let roster_staff = households
                .workplace_rosters
                .get(&hospital)
                .map_or(0, Vec::len);
            let fac_staff = factory_workers.get(&hospital).copied().unwrap_or(0);
            let clocked = venue_demand
                .venues
                .get(&hospital)
                .is_some_and(|v| v.last_staffed_day == day && v.staffed_workers_today > 0);
            roster_staff > 0 || fac_staff > 0 || clocked
        };
        self.economy.production.step_clinic_with_staffing(
            now_tick,
            &mut self.agents,
            &mut self.economy.spoilage,
            is_staffed,
        )
    }

    /// Run one closed-loop economy step across `elapsed_ticks`:
    /// 1. Daily bridge of `InterTownTradeTreaty` + `RivalGuildEmbargoState` -> `RegionalSupplyEngine`
    ///    and `FourTierSkuCustodyLedger` (when seeded).
    /// 2. Typed facility production scaled by completed `WorkShift` worker-hours + BoM inputs.
    /// 3. Real `FreightReplenishmentOrder` dispatch, transit (pausing blocked destinations!),
    ///    zero-sum wholesale cent settlement, and 1:1 `StockContainer` / `FourTierSkuCustodyLedger`
    ///    / `ToiletryStock` replenishment (ZERO magic free grocery spawning or remote shopping!).
    /// 4. Daily balanced household rent/utility/allowance settlement (`AccountId::Agent` <-> `Household`).
    /// 5. Rolling 7-day `VenueDemandLedger` -> bounded `[50%, 200%]` `DynamicPriceTable`, restock
    ///    batch adaptation, hiring demand, and district housing vacancy/rent pressure.
    /// 6. Perishable spoilage (`4x` slower in powered fridge) -> `LitterBin` waste -> municipal
    ///    collection -> clinic admission/treatment/discharge loop.
    pub fn step_economy_ticks(&mut self, elapsed_ticks: u64) {
        if elapsed_ticks == 0 {
            return;
        }
        let now = self.inhabitant_tick();
        let prev_tick = self.economy.last_economy_tick;
        self.economy.last_economy_tick = now;
        let day = (now / TICKS_PER_DAY) as u32;
        let crossed_interval = |period: u64| -> bool {
            now > 0
                && (now.is_multiple_of(period)
                    || (now > prev_tick && now / period > prev_tick / period))
        };

        // 1. Daily regional supply engine + inter-town diplomacy + 4-tier custody cycle bridge.
        if day > self.economy.last_regional_day {
            let days_to_step = (day - self.economy.last_regional_day).min(7);
            self.economy.last_regional_day = day;
            let live_agents = self
                .agents
                .kinematics()
                .iter()
                .filter(|k| (k.flags & FLAG_ALIVE) != 0)
                .count();
            let demand_scale = (0.85 + (live_agents as f32 / 600.0)).clamp(0.60, 1.60);
            self.economy
                .supply_engine
                .set_external_demand_scale(demand_scale);
            for _ in 0..days_to_step {
                let supply_day = self.economy.supply_engine.current_day().saturating_add(1);
                let (net_bps, shock) = self.intertown_net_tariff_pressure_bps(supply_day);
                self.economy.cached_regional_tariff_bps = net_bps;
                let _snap = self.economy.supply_engine.step_day(shock.as_ref());
            }
        }
        if self.sku_custody.is_some() && day > self.economy.last_custody_day {
            self.economy.last_custody_day = day;
            let _ = self.step_sku_custody_daily_cycle();
        }

        // 2. Typed facility production scaled by completed WorkShift worker-hours + BoM + power.
        let generator = &self.generator;
        let districts = &self.utilities_sim.districts;
        let global_power = self.routines.utilities.power_on;
        let has_power = |pt: Point| -> bool {
            let anchor = crate::utilities_sim::district_anchor_for(generator, pt);
            global_power && districts.get(&anchor).is_none_or(|d| d.power_on)
        };
        for blocked_shop in &self.economy.blocked_grocery_trucks {
            for f in self.economy.production.factories.values_mut() {
                if f.supply_destination == Some(*blocked_shop) {
                    f.delivery_blocked_until_tick = now.saturating_add(elapsed_ticks + 1);
                }
            }
        }
        let _produced = self.economy.production.step_factories(
            elapsed_ticks,
            now,
            &self.agents,
            &mut self.economy.spoilage,
            &mut self.economy.accounts,
            has_power,
        );

        // 3. Real FreightReplenishmentOrder dispatch & delivery (zero magic grocery spawning!).
        if (crossed_interval(60) || elapsed_ticks >= 60)
            && (!self.economy.venue_demand.venues.is_empty()
                || !self.economy.grocery_sites.is_empty())
        {
            let mut reorder_targets: Vec<(Point, FacilityRole)> = self
                .economy
                .venue_demand
                .venues
                .iter()
                .map(|(&pt, v)| (pt, v.role))
                .collect();
            for &shop in &self.economy.grocery_sites {
                if !reorder_targets.iter().any(|&(p, _)| p == shop) {
                    reorder_targets.push((shop, FacilityRole::Grocery));
                }
            }
            for (dest, role) in reorder_targets {
                if self.economy.is_grocery_truck_blocked(dest) {
                    continue;
                }
                for &sku in role.stocked_families() {
                    let threshold = role.reorder_threshold(sku);
                    if threshold == 0 {
                        continue;
                    }
                    let cur_qty = if role == FacilityRole::PublicRestroom {
                        self.economy
                            .toiletry_stocks
                            .get(&dest)
                            .map_or(0, |t| match sku {
                                SupplySkuFamily::ToiletPaper => t.toilet_paper_rolls,
                                SupplySkuFamily::Soap => t.soap_uses,
                                _ => 0,
                            })
                    } else {
                        self.economy.spoilage.site_qty(dest, sku.to_item_kind())
                    };
                    if cur_qty < threshold {
                        let _ = self.maybe_enqueue_replenishment(dest, role, sku);
                    }
                }
            }
        }

        let blocked = self.economy.blocked_grocery_trucks.clone();
        let freight_ratio = self.economy.labor_market.compute_freight_staffing_ratio(
            &self.households,
            &self.economy.production,
            &self.economy.venue_demand,
            &self.agents,
        );
        self.economy.labor_market.last_freight_staffing_ratio_01 = freight_ratio;
        let freight_speed = LaborMarketState::freight_speed_multiplier(freight_ratio);
        let delivered = self
            .economy
            .production
            .advance_freight_orders_with_staffing(elapsed_ticks, &blocked, freight_speed);
        for (order, meta) in delivered {
            let item = order.sku_family.to_item_kind();
            let dest_role = self
                .economy
                .production
                .role_of(order.dest)
                .unwrap_or(FacilityRole::Grocery);
            let payer = if dest_role.is_municipal_employer() {
                AccountId::Municipality
            } else {
                AccountId::Business(order.dest)
            };
            let payee = if meta.from_regional_gateway {
                AccountId::BankReserve
            } else {
                AccountId::Business(order.origin)
            };

            // Scale retail shelf restocking by clocked-in clerks once active shifts exist.
            let dest_clerk_staffed = self
                .economy
                .venue_demand
                .venues
                .get(&order.dest)
                .is_none_or(|v| v.is_staffed(day, self.economy.venue_demand.any_shifts_recorded));
            let unload_qty = if !dest_clerk_staffed
                && matches!(
                    dest_role,
                    FacilityRole::Grocery
                        | FacilityRole::ClothingShop
                        | FacilityRole::Diner
                        | FacilityRole::Cafe
                )
                && order.qty > 1
            {
                (order.qty / 2).max(1)
            } else {
                order.qty
            };
            let wholesale_to_pay = if unload_qty == order.qty {
                meta.wholesale_cents
            } else {
                (meta.wholesale_cents * i64::from(unload_qty)) / i64::from(order.qty.max(1))
            };
            let settled_ok = if wholesale_to_pay > 0 {
                self.economy
                    .accounts
                    .transfer_with_reserve_credit(payer, payee, wholesale_to_pay)
                    .is_ok()
            } else {
                true
            };
            if !settled_ok {
                continue;
            }
            let dest_powered = self.building_has_power(order.dest);
            let refrig = order.sku_family.is_refrigerated() && dest_powered;
            let delivered_qty = if meta.from_regional_gateway {
                self.economy
                    .spoilage
                    .record_produced(order.dest, item, unload_qty, refrig);
                unload_qty
            } else {
                self.economy.spoilage.transfer_site_item(
                    order.origin,
                    order.dest,
                    item,
                    unload_qty,
                    refrig,
                )
            };
            if delivered_qty == 0 {
                continue;
            }
            self.economy
                .venue_demand
                .record_wholesale_expense(order.dest, day, wholesale_to_pay);

            // Unpack toiletry deliveries directly into public restroom dispensers when destined there.
            if dest_role == FacilityRole::PublicRestroom {
                match order.sku_family {
                    SupplySkuFamily::ToiletPaper => {
                        let used = self.economy.spoilage.consume_from_site(
                            order.dest,
                            item,
                            delivered_qty,
                        );
                        self.seed_venue_toiletry_stock(
                            order.dest,
                            used.saturating_mul(ROLLS_PER_TISSUE_PACK),
                            0,
                        );
                    }
                    SupplySkuFamily::Soap => {
                        let used = self.economy.spoilage.consume_from_site(
                            order.dest,
                            item,
                            delivered_qty,
                        );
                        self.seed_venue_toiletry_stock(
                            order.dest,
                            0,
                            used.saturating_mul(USES_PER_SOAP_BAR),
                        );
                    }
                    _ => {}
                }
            } else {
                // Sync delivered units to active retail `StockContainer` and 4-tier SKU custody 1:1.
                let delta = i16::try_from(delivered_qty).unwrap_or(i16::MAX);
                let _ = self.adjust_active_retail_shelf(order.dest, item, delta);
                let _ =
                    self.sync_economy_trade_to_sku_custody(order.dest, item, delivered_qty, true);
            }
        }

        // 4. Daily zero-sum household rent/utility/allowance settlement, retiree pensions,
        //    and housing pressure refresh.
        if day > self.economy.last_rent_settlement_day && !self.households.households.is_empty() {
            self.economy.last_rent_settlement_day = day;
            self.economy
                .venue_demand
                .recompute_housing_pressure(&self.households);
            let hids: Vec<u64> = self.households.households.iter().map(|h| h.id).collect();
            for hid in hids {
                let _ = self.settle_household_rent_and_allowance(hid, 450, 350);
            }
            if day > self.economy.labor_market.last_pension_settlement_day {
                self.economy.labor_market.last_pension_settlement_day = day;
                let _ = self.settle_retiree_pensions(DEFAULT_DAILY_RETIREE_PENSION_CENTS);
            }
        }

        // 5. Dynamic shortage/demand pricing (`[50%, 200%]`) across venues & grocery sites
        //    plus periodic self-adjusting labor market pulse.
        let regional_bps = self.economy.supply_engine.price_index_bps();
        let regional_with_tariff =
            (i32::from(regional_bps) + self.economy.cached_regional_tariff_bps / 2).clamp(
                i32::from(DynamicPriceTable::MIN_BPS),
                i32::from(DynamicPriceTable::MAX_BPS),
            ) as u16;
        if crossed_interval(120) || elapsed_ticks >= 120 {
            self.economy.venue_demand.rebalance_prices_and_restock(
                day,
                &self.economy.spoilage,
                &mut self.economy.prices,
                &self.economy.toiletry_stocks,
                regional_with_tariff,
            );
            if now.saturating_sub(self.economy.labor_market.last_pulse_tick) >= 60 {
                let _ = self.step_labor_market_adjustment();
            }
        }
        let grocery_sites = self.economy.grocery_sites.clone();
        for shop in &grocery_sites {
            let (visits_7d, stockouts_7d) =
                self.economy
                    .venue_demand
                    .venues
                    .get(shop)
                    .map_or((0, 0), |v| {
                        let (vis, so, _, _, _) = v.rolling_7d_totals(day);
                        (vis, so)
                    });
            for item in [
                ItemKind::Bread,
                ItemKind::Milk,
                ItemKind::Apple,
                ItemKind::SaladGreens,
                ItemKind::Soap,
                ItemKind::BlankPaper,
                ItemKind::Bandage,
                ItemKind::FishFillet,
                ItemKind::PastaPack,
                ItemKind::CraftSoda,
                ItemKind::PastryBox,
                ItemKind::OliveOil,
                ItemKind::ColdMedicine,
                ItemKind::Shampoo,
                ItemKind::Detergent,
                ItemKind::CutFlowers,
            ] {
                let qty = self.economy.spoilage.site_qty(*shop, item);
                self.economy.prices.update_from_demand_and_stock(
                    *shop,
                    item,
                    qty,
                    15,
                    stockouts_7d,
                    visits_7d,
                    regional_with_tariff,
                );
            }
        }

        // 6. Perishable spoilage (4x slower in powered fridge) -> deposits spoiled waste into LitterBin.
        let generator = &self.generator;
        let districts = &self.utilities_sim.districts;
        let global_power = self.routines.utilities.power_on;
        let has_power_spoil = |pt: Point| -> bool {
            let anchor = crate::utilities_sim::district_anchor_for(generator, pt);
            global_power && districts.get(&anchor).is_none_or(|d| d.power_on)
        };
        let spoiled = self
            .economy
            .spoilage
            .advance_spoilage(elapsed_ticks, has_power_spoil);
        for (site, _item, qty) in spoiled {
            self.economy.waste.deposit_waste(
                StoreyPosition {
                    point: site,
                    level: 0,
                },
                site,
                qty,
            );
        }

        // 7. Waste collection tied to active sanitation labor (keeping legacy 720-tick fallback
        //    sweep ONLY when zero sanitation workers exist in the world).
        let active_sanitation = self.economy.labor_market.active_sanitation_workers(
            &self.households,
            &self.economy.production,
            &self.agents,
        );
        if active_sanitation > 0 {
            if crossed_interval(180) {
                let staffed_sanitation_sites: Vec<Point> = self
                    .economy
                    .production
                    .facility_roles
                    .iter()
                    .filter_map(|(&pt, &role)| {
                        (matches!(
                            role,
                            FacilityRole::PublicRestroom | FacilityRole::SanitationDepot
                        ) && LaborMarketState::count_facility_staff(
                            pt,
                            &self.households,
                            &self.economy.production,
                            &self.agents,
                        ) > 0)
                            .then_some(pt)
                    })
                    .collect();
                for site in staffed_sanitation_sites {
                    let _ = self.economy.waste.collect_by_sanitation_worker(site, now);
                }
            }
        } else if crossed_interval(720) {
            self.economy.waste.collect_municipal_waste(now);
        }

        // 8. Staff-gated clinic treatment & discharge loop.
        let _ = self.step_clinic_admissions(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::{AgentKinematic, AgentWarm};

    #[test]
    fn closed_loop_shift_payroll_production_freight_purchase_toiletry_and_pricing() {
        let mut world = Sandbox::new(731);
        world.ensure_player_agent();
        world.seed_economy_baseline(25_000);

        let farm_pt = Point::new(10, 10);
        let bakery_pt = Point::new(20, 10);
        let soapworks_pt = Point::new(30, 10);
        let shop_pt = Point::new(40, 10);
        let diner_pt = Point::new(50, 10);
        let cinema_pt = Point::new(60, 10);
        let restroom_pt = Point::new(70, 10);

        world.register_economy_facility(farm_pt, FacilityRole::Farm, Some(bakery_pt));
        world.register_economy_facility(bakery_pt, FacilityRole::Bakery, Some(shop_pt));
        world.register_economy_facility(soapworks_pt, FacilityRole::SoapPaperWorks, Some(shop_pt));
        world.register_economy_facility(shop_pt, FacilityRole::Grocery, None);
        world.register_economy_facility(diner_pt, FacilityRole::Diner, None);
        world.register_economy_facility(cinema_pt, FacilityRole::Entertainment, None);
        world.register_economy_facility(restroom_pt, FacilityRole::PublicRestroom, None);

        // Spawn two real NPCs with personal wallets.
        let baker_stable = 900_001u64;
        let shopper_stable = 900_002u64;
        let baker = world
            .agents
            .spawn(
                AgentKinematic {
                    pos_x: bakery_pt.x,
                    pos_y: bakery_pt.y,
                    ..AgentKinematic::default()
                },
                AgentWarm {
                    stable_id: baker_stable,
                    ..AgentWarm::default()
                },
            )
            .expect("spawn baker");
        let shopper = world
            .agents
            .spawn(
                AgentKinematic {
                    pos_x: shop_pt.x,
                    pos_y: shop_pt.y,
                    ..AgentKinematic::default()
                },
                AgentWarm {
                    stable_id: shopper_stable,
                    ..AgentWarm::default()
                },
            )
            .expect("spawn shopper");

        world.ensure_agent_wallet(baker_stable, 1_000);
        world.ensure_agent_wallet(shopper_stable, 8_000);
        world
            .economy_mut()
            .production
            .assign_worker(bakery_pt, baker, None);
        world
            .economy_mut()
            .production
            .assign_worker(soapworks_pt, baker, None);

        let issued_before = world.economy().accounts.total_cents_issued;
        assert_eq!(world.economy().accounts.sum_all_balances(), issued_before);

        // 1. WorkShift completion pays exact zero-sum wage into AccountId::Agent and drives BoM production!
        let wage = world
            .pay_work_shift_wage(bakery_pt, baker_stable, 8.0, FacilityRole::Bakery)
            .expect("bakery shift wage");
        assert_eq!(wage, FacilityRole::Bakery.hourly_wage_cents() * 8);
        assert_eq!(world.agent_wallet_cents(baker_stable), 1_000 + wage);
        let _ = world
            .pay_work_shift_wage(
                soapworks_pt,
                baker_stable,
                8.0,
                FacilityRole::SoapPaperWorks,
            )
            .expect("soapworks shift wage");
        let produced = world.step_offsite_factories(60);
        assert!(produced > 0, "completed WorkShift hours must produce goods");
        assert!(
            world
                .economy()
                .spoilage
                .site_qty(bakery_pt, ItemKind::Bread)
                > 0,
            "bakery must bake bread from flour BoM"
        );
        assert!(
            world
                .economy()
                .spoilage
                .site_qty(soapworks_pt, ItemKind::Soap)
                > 0
                && world
                    .economy()
                    .spoilage
                    .site_qty(soapworks_pt, ItemKind::BlankPaper)
                    > 0,
            "soapworks must produce both Soap and ToiletPaper (BlankPaper)"
        );

        // 2. Drain shop Bread below reorder threshold -> NPC purchase triggers FreightReplenishmentOrder!
        let initial_shop_bread = world.economy().spoilage.site_qty(shop_pt, ItemKind::Bread);
        if initial_shop_bread > 5 {
            world.economy_mut().spoilage.consume_from_site(
                shop_pt,
                ItemKind::Bread,
                initial_shop_bread - 5,
            );
        }
        let cost = world
            .purchase_retail_item_for_agent(shop_pt, shopper_stable, ItemKind::Bread, 2)
            .expect("NPC bread purchase");
        assert!(cost > 0);
        assert_eq!(world.agent_wallet_cents(shopper_stable), 8_000 - cost);
        assert_eq!(
            world
                .agents
                .get_warm(shopper)
                .and_then(|w| w.carrying_item()),
            Some(ItemKind::Bread)
        );
        assert!(
            world
                .economy()
                .production
                .has_active_order(shop_pt, SupplySkuFamily::Bread),
            "low retail shelf must enqueue a real FreightReplenishmentOrder"
        );

        // Advance economy ticks until freight arrives -> shop Bread refills & wholesale cents settle!
        let bread_before_freight = world.economy().spoilage.site_qty(shop_pt, ItemKind::Bread);
        world.step_economy_ticks(120);
        let bread_after_freight = world.economy().spoilage.site_qty(shop_pt, ItemKind::Bread);
        assert!(
            bread_after_freight > bread_before_freight,
            "freight delivery must replenish shop shelf"
        );

        // 3. Paid dining & paid entertainment deduct real kitchen/concession stock & settle cents.
        let dining_bill = world
            .record_dining_visit(diner_pt, baker_stable, 2)
            .expect("paid dining visit");
        assert!(dining_bill > 0);
        assert!(world.dining_ledger().portions_served >= 1);
        assert!(world.dining_ledger().item_conservation_holds());
        assert!(world.dining_ledger().cent_conservation_holds());

        let ent_fee = world
            .record_entertainment_visit(cinema_pt, baker_stable, 450)
            .expect("paid entertainment visit");
        assert!(ent_fee > 0);

        // 4. Toiletry consumption drains ToiletPaper + Soap and triggers municipal restock order!
        world
            .economy_mut()
            .toiletry_stocks
            .insert(restroom_pt, ToiletryStock::new(3, 4));
        let res_toilet = world.consume_toiletry_supply(restroom_pt, false);
        assert!(res_toilet.stocked);
        assert_eq!(res_toilet.toilet_paper_used, 1);
        assert_eq!(res_toilet.soap_used, 1);
        assert_eq!(res_toilet.remaining_toilet_paper, 2);
        assert!(res_toilet.reorder_triggered);
        assert!(
            world
                .economy()
                .production
                .has_active_order(restroom_pt, SupplySkuFamily::ToiletPaper),
            "low public restroom toilet paper must enqueue municipal restock order"
        );

        let res_shower = world.consume_toiletry_supply(restroom_pt, true);
        assert!(res_shower.stocked);
        assert_eq!(res_shower.toilet_paper_used, 0);
        assert_eq!(res_shower.soap_used, 2);

        // 5. WorldSupplySnapshot reflects live venues, wages, and open/staffed state.
        let snap = world.economy_world_supply_snapshot();
        assert!(snap.total_wages_paid_cents >= wage);
        assert!(snap.venues.len() >= 7);
        assert!(world.is_venue_open_and_staffed(shop_pt, 10 * 60));
        assert!(!world.is_venue_open_and_staffed(shop_pt, 3 * 60));

        // 6. Strict zero-sum integer-cent and item conservation across ALL operations!
        assert_eq!(world.economy().accounts.total_cents_issued, issued_before);
        assert_eq!(world.economy().accounts.sum_all_balances(), issued_before);
        assert!(world.economy().spoilage.check_item_conservation().is_ok());
    }

    #[test]
    fn blocked_freight_stalls_delivery_and_spikes_price_until_reopened() {
        let mut world = Sandbox::new(731);
        world.ensure_player_agent();
        world.seed_economy_baseline(15_000);

        let warehouse = Point::new(5, 5);
        let shop = Point::new(25, 5);
        world.register_economy_facility(warehouse, FacilityRole::Warehouse, Some(shop));
        world.register_economy_facility(shop, FacilityRole::Grocery, None);
        let base_price = world.economy().prices.price_cents(shop, ItemKind::Bread);

        // Drain bread to critical low & block deliveries to shop.
        let cur = world.economy().spoilage.site_qty(shop, ItemKind::Bread);
        if cur > 2 {
            world
                .economy_mut()
                .spoilage
                .consume_from_site(shop, ItemKind::Bread, cur - 2);
        }
        // Enqueue order first, then block the delivery truck.
        let order =
            world.maybe_enqueue_replenishment(shop, FacilityRole::Grocery, SupplySkuFamily::Bread);
        assert!(order.is_some());
        world.economy_mut().block_grocery_truck(shop, true);

        let issued_before = world.economy().accounts.total_cents_issued;
        world.step_economy_ticks(120);
        // Blocked delivery must NOT arrive and shortage price must spike!
        assert_eq!(world.economy().spoilage.site_qty(shop, ItemKind::Bread), 2);
        assert!(
            world
                .economy()
                .production
                .has_active_order(shop, SupplySkuFamily::Bread)
        );
        assert!(world.economy().prices.price_cents(shop, ItemKind::Bread) > base_price);

        // Unblock truck -> freight resumes, delivers real warehouse bread, settles wholesale zero-sum!
        world.economy_mut().block_grocery_truck(shop, false);
        world.step_economy_ticks(120);
        assert!(world.economy().spoilage.site_qty(shop, ItemKind::Bread) > 2);
        assert_eq!(world.economy().accounts.total_cents_issued, issued_before);
        assert_eq!(world.economy().accounts.sum_all_balances(), issued_before);
        assert!(world.economy().spoilage.check_item_conservation().is_ok());
    }

    #[test]
    fn intertown_treaty_and_embargo_feed_regional_tariff_pressure_and_household_settlement() {
        let mut world = Sandbox::new(731);
        world.ensure_player_agent();
        world.seed_economy_baseline(20_000);

        let treaty = world
            .sign_intertown_trade_treaty(
                crate::intertown_v53::InterTownTradeTreatyKind::MutualGrainCorridor,
                0,
                1,
            )
            .expect("sign treaty");
        assert!(treaty.active);
        let (bps_treaty, shock_treaty) = world.intertown_net_tariff_pressure_bps(1);
        assert!(bps_treaty < 0, "active treaty should provide tariff relief");
        assert!(shock_treaty.is_none());

        let emb = world
            .declare_rival_guild_embargo(
                crate::gameplay_loop::CoOpGuildKind::MerchantsMutualExchange,
                2,
                0,
                crate::intertown_v53::EmbargoCause::TariffRetaliation,
                2_400,
            )
            .expect("declare embargo");
        assert_eq!(emb.tariff_spread_bps, 2_400);
        let (bps_embargo, shock_embargo) = world.intertown_net_tariff_pressure_bps(2);
        assert!(
            bps_embargo > bps_treaty,
            "embargo must raise net regional tariff pressure"
        );
        assert!(shock_embargo.is_some());

        // Exact zero-sum conservation after treaty & embargo escrows.
        assert_eq!(
            world.economy().accounts.sum_all_balances(),
            world.economy().accounts.total_cents_issued
        );

        // Zero-sum household rent/utility/allowance settlement with AccountId::Agent wallets.
        let home_pt = Point::new(14, 14);
        let a1 = world
            .agents
            .spawn(
                AgentKinematic {
                    pos_x: home_pt.x,
                    pos_y: home_pt.y,
                    ..AgentKinematic::default()
                },
                AgentWarm {
                    stable_id: 700_001,
                    ..AgentWarm::default()
                },
            )
            .expect("spawn adult");
        let a2 = world
            .agents
            .spawn(
                AgentKinematic {
                    pos_x: home_pt.x,
                    pos_y: home_pt.y,
                    ..AgentKinematic::default()
                },
                AgentWarm {
                    stable_id: 700_002,
                    ..AgentWarm::default()
                },
            )
            .expect("spawn youth");
        world
            .households
            .households
            .push(crate::households::Household {
                id: 42,
                building: home_pt,
                home: StoreyPosition {
                    point: home_pt,
                    level: 0,
                },
                district: Point::new(0, 0),
                kind: crate::households::HouseholdKind::Family,
                bedroom_count: 2,
                members: vec![
                    crate::households::HouseholdMember {
                        agent: a1,
                        stable_id: 700_001,
                        age_years: 34,
                        bracket: AgeBracket::Adult,
                        is_head: true,
                        workplace: None,
                        occupation_role: None,
                        work_sector: None,
                        wage_cents_per_hour: 0,
                    },
                    crate::households::HouseholdMember {
                        agent: a2,
                        stable_id: 700_002,
                        age_years: 12,
                        bracket: AgeBracket::Youth,
                        is_head: false,
                        workplace: None,
                        occupation_role: None,
                        work_sector: None,
                        wage_cents_per_hour: 0,
                    },
                ],
                dinner_minute: 19 * 60,
                last_shared_dinner_day: None,
                member_slots: vec![
                    StoreyPosition {
                        point: home_pt,
                        level: 0,
                    },
                    StoreyPosition {
                        point: Point::new(home_pt.x + 1, home_pt.y),
                        level: 0,
                    },
                ],
            });
        world
            .economy_mut()
            .accounts
            .seed_account(AccountId::Household(42), 20_000);
        world.ensure_agent_wallet(700_001, 10_000);
        world.ensure_agent_wallet(700_002, 100);
        let issued_hh = world.economy().accounts.total_cents_issued;
        let settled = world.settle_household_rent_and_allowance(42, 600, 400);
        assert!(settled > 0);
        assert!(
            world.agent_wallet_cents(700_002) > 100,
            "youth receives allowance"
        );
        assert!(
            world.agent_wallet_cents(700_001) < 10_000,
            "adult contributes surplus share"
        );
        assert_eq!(world.economy().accounts.total_cents_issued, issued_hh);
        assert_eq!(world.economy().accounts.sum_all_balances(), issued_hh);
    }

    #[test]
    fn wave6_retiree_pensions_and_child_retiree_labor_guard_are_zero_sum() {
        let mut world = Sandbox::new(731);
        world.ensure_player_agent();
        world.seed_economy_baseline(10_000);

        let factory_pt = Point::new(40, 20);
        let school_pt = Point::new(50, 20);
        world.register_economy_facility(factory_pt, FacilityRole::Factory, None);
        world.register_economy_facility(school_pt, FacilityRole::School, None);

        let home_pt = Point::new(12, 12);
        let youth = world
            .agents
            .spawn(
                AgentKinematic {
                    pos_x: home_pt.x,
                    pos_y: home_pt.y,
                    ..AgentKinematic::default()
                },
                AgentWarm {
                    stable_id: 810_001,
                    age_years: 11,
                    ..AgentWarm::default()
                },
            )
            .expect("spawn youth");
        let retiree = world
            .agents
            .spawn(
                AgentKinematic {
                    pos_x: home_pt.x,
                    pos_y: home_pt.y,
                    ..AgentKinematic::default()
                },
                AgentWarm {
                    stable_id: 810_002,
                    age_years: 74,
                    ..AgentWarm::default()
                },
            )
            .expect("spawn retiree");

        world
            .households
            .households
            .push(crate::households::Household {
                id: 901,
                building: home_pt,
                home: StoreyPosition {
                    point: home_pt,
                    level: 0,
                },
                district: Point::new(0, 0),
                kind: crate::households::HouseholdKind::Family,
                bedroom_count: 2,
                members: vec![
                    crate::households::HouseholdMember {
                        agent: youth,
                        stable_id: 810_001,
                        age_years: 11,
                        bracket: AgeBracket::Youth,
                        is_head: false,
                        // Pre-seed an erroneous legacy factory assignment to prove the guard strips it.
                        workplace: Some(factory_pt),
                        occupation_role: Some(FacilityRole::Factory),
                        work_sector: Some(LaborSector::ManufacturingApparel),
                        wage_cents_per_hour: 1_800,
                    },
                    crate::households::HouseholdMember {
                        agent: retiree,
                        stable_id: 810_002,
                        age_years: 74,
                        bracket: AgeBracket::Retiree,
                        is_head: true,
                        workplace: Some(factory_pt),
                        occupation_role: Some(FacilityRole::Factory),
                        work_sector: Some(LaborSector::ManufacturingApparel),
                        wage_cents_per_hour: 1_800,
                    },
                ],
                dinner_minute: 18 * 60,
                last_shared_dinner_day: None,
                member_slots: vec![
                    StoreyPosition {
                        point: home_pt,
                        level: 0,
                    },
                    StoreyPosition {
                        point: Point::new(home_pt.x + 1, home_pt.y),
                        level: 0,
                    },
                ],
            });
        world.households.agent_to_household.insert(youth, 0);
        world.households.agent_to_household.insert(retiree, 0);
        world
            .households
            .workplace_rosters
            .entry(factory_pt)
            .or_default()
            .extend([youth, retiree]);

        world.ensure_agent_wallet(810_001, 500);
        world.ensure_agent_wallet(810_002, 2_000);
        let issued = world.economy().accounts.total_cents_issued;

        // Paid shift wages are strictly refused for Youth and Retiree.
        assert!(
            world
                .pay_work_shift_wage(factory_pt, 810_001, 4.0, FacilityRole::Factory)
                .is_err()
        );
        assert!(
            world
                .pay_work_shift_wage(factory_pt, 810_002, 4.0, FacilityRole::Factory)
                .is_err()
        );

        // Labor market pulse strips any child/retiree factory assignment and never re-hires them.
        let summary = world.step_labor_market_adjustment();
        assert_eq!(summary.hires, 0);
        for m in &world.households.households[0].members {
            assert!(
                m.workplace.is_none(),
                "youth/retiree must never hold paid workplace"
            );
            assert!(m.occupation_role.is_none());
            assert_eq!(m.wage_cents_per_hour, 0);
        }
        assert_eq!(
            world.households.households[0].members[0].occupation_label(),
            "Student"
        );
        assert_eq!(
            world.households.households[0].members[1].occupation_label(),
            "Retiree"
        );
        assert_eq!(
            world.households.households[0].members[0].work_role_code(),
            10
        );
        assert_eq!(
            world.households.households[0].members[1].work_role_code(),
            11
        );

        // Zero-sum retiree pension payout (`Municipality -> Agent(retiree)`).
        let muni_before = world.economy().accounts.balance(AccountId::Municipality);
        let paid = world.settle_retiree_pensions(DEFAULT_DAILY_RETIREE_PENSION_CENTS);
        assert_eq!(paid, DEFAULT_DAILY_RETIREE_PENSION_CENTS);
        assert_eq!(
            world.agent_wallet_cents(810_002),
            2_000 + DEFAULT_DAILY_RETIREE_PENSION_CENTS
        );
        assert_eq!(
            world.economy().accounts.balance(AccountId::Municipality),
            muni_before - DEFAULT_DAILY_RETIREE_PENSION_CENTS
        );
        assert_eq!(world.economy().accounts.total_cents_issued, issued);
        assert_eq!(world.economy().accounts.sum_all_balances(), issued);
    }

    #[test]
    fn wave6_unmet_needs_spike_wages_hire_unemployed_and_ground_services() {
        let mut world = Sandbox::new(731);
        world.ensure_player_agent();
        world.seed_economy_baseline(25_000);

        let restroom_pt = Point::new(10, 10);
        let clinic_pt = Point::new(20, 10);
        let warehouse_pt = Point::new(30, 10);
        let clothing_pt = Point::new(40, 10);
        let shop_pt = Point::new(50, 10);
        let util_pt = Point::new(60, 10);

        world.register_economy_facility(restroom_pt, FacilityRole::PublicRestroom, None);
        world.register_economy_facility(clinic_pt, FacilityRole::Clinic, None);
        world.register_economy_facility(warehouse_pt, FacilityRole::Warehouse, Some(shop_pt));
        world.register_economy_facility(clothing_pt, FacilityRole::ClothingShop, None);
        world.register_economy_facility(shop_pt, FacilityRole::Grocery, None);
        world.register_economy_facility(util_pt, FacilityRole::UtilityPlant, None);

        // Spawn 4 unemployed adults + 1 sick patient in households.
        let mut members = Vec::new();
        for i in 0..5u64 {
            let sid = 820_000 + i;
            let pos = Point::new(12 + i as i32 * 4, 14);
            let aid = world
                .agents
                .spawn(
                    AgentKinematic {
                        pos_x: pos.x,
                        pos_y: pos.y,
                        ..AgentKinematic::default()
                    },
                    AgentWarm {
                        stable_id: sid,
                        age_years: 28 + i as u8,
                        ..AgentWarm::default()
                    },
                )
                .expect("spawn adult");
            world.ensure_agent_wallet(sid, 6_000);
            members.push(crate::households::HouseholdMember {
                agent: aid,
                stable_id: sid,
                age_years: 28 + i as u8,
                bracket: AgeBracket::Adult,
                is_head: i == 0,
                workplace: None,
                occupation_role: None,
                work_sector: None,
                wage_cents_per_hour: 0,
            });
        }
        let patient_agent = members[4].agent;
        let patient_sid = members[4].stable_id;
        world
            .households
            .households
            .push(crate::households::Household {
                id: 902,
                building: Point::new(14, 14),
                home: StoreyPosition {
                    point: Point::new(14, 14),
                    level: 0,
                },
                district: Point::new(0, 0),
                kind: crate::households::HouseholdKind::Roommates,
                bedroom_count: 4,
                members: members.clone(),
                dinner_minute: 19 * 60,
                last_shared_dinner_day: None,
                member_slots: vec![
                    StoreyPosition {
                        point: Point::new(14, 14),
                        level: 0,
                    };
                    5
                ],
            });
        for m in &members {
            world.households.agent_to_household.insert(m.agent, 0);
        }

        // 1. Soil the public restroom below 0.45 cleanliness -> verify hygiene/comfort/stress penalty.
        world
            .economy_mut()
            .toiletry_stocks
            .insert(restroom_pt, ToiletryStock::new(4, 4));
        let mut last_res = ToiletryConsumptionResult::default();
        for _ in 0..6 {
            last_res = world.consume_toiletry_supply_for_agent(restroom_pt, patient_sid, false);
        }
        assert!(last_res.cleanliness_01 < DIRTY_CLEANLINESS_THRESHOLD);
        assert!(last_res.dirty_penalty_applied);
        assert!(world.dirty_restrooms().contains(&restroom_pt));
        assert!(world.agents.needs_of(patient_agent).hygiene < 90);
        assert!(world.agents.needs_of(patient_agent).stress > 10);
        world.economy_mut().waste.deposit_waste(
            StoreyPosition {
                point: restroom_pt,
                level: 0,
            },
            restroom_pt,
            14,
        );

        // 2. Make patient sick with FEVER + CUT; unstaffed clinic must refuse magic healing!
        let mut sick_needs = world.agents.needs_of(patient_agent);
        sick_needs.health = 45;
        world.agents.set_needs(patient_agent, sick_needs);
        let mut sick_cond = ConditionFlags::NONE;
        sick_cond.set(ConditionFlags::FEVER, true);
        sick_cond.set(ConditionFlags::CUT, true);
        world.agents.set_conditions(patient_agent, sick_cond);
        assert!(
            world
                .treat_clinic_patient_for_agent(clinic_pt, patient_sid)
                .is_err(),
            "unstaffed clinic must not magically heal patients"
        );

        // 3. Enqueue freight backlog at unstaffed warehouse -> slow transit speed.
        let order = world
            .economy_mut()
            .production
            .enqueue_freight_order(
                warehouse_pt,
                shop_pt,
                SupplySkuFamily::Bread,
                8,
                10,
                800,
                false,
            )
            .expect("enqueue freight");
        let slow_ratio = world.economy().labor_market.compute_freight_staffing_ratio(
            &world.households,
            &world.economy().production,
            &world.economy().venue_demand,
            &world.agents,
        );
        assert_eq!(slow_ratio, 0.0);
        let slow_speed = LaborMarketState::freight_speed_multiplier(slow_ratio);
        assert!(slow_speed <= 0.30);
        assert!(order.in_transit);

        // 4. Trigger utility outage at util_pt district.
        world.set_district_power(Some(util_pt), false);

        let issued = world.economy().accounts.total_cents_issued;

        // 5. Run self-adjusting labor market pulse -> wages spike & unemployed adults get hired!
        let pulse = world.step_labor_market_adjustment();
        assert!(
            pulse.hires >= 4,
            "unemployed adults must be hired into shortages"
        );
        assert!(
            world.offered_wage_cents_at(restroom_pt, FacilityRole::PublicRestroom)
                > FacilityRole::PublicRestroom.hourly_wage_cents(),
            "dirty restroom must spike sanitation wage"
        );
        assert!(
            world.offered_wage_cents_at(clinic_pt, FacilityRole::Clinic)
                > FacilityRole::Clinic.hourly_wage_cents(),
            "sick patient must spike clinic wage"
        );
        assert!(
            world.offered_wage_cents_at(warehouse_pt, FacilityRole::Warehouse)
                > FacilityRole::Warehouse.hourly_wage_cents(),
            "freight backlog must spike logistics wage"
        );
        assert!(
            world.offered_wage_cents_at(util_pt, FacilityRole::UtilityPlant)
                > FacilityRole::UtilityPlant.hourly_wage_cents(),
            "utility outage must spike utility tech wage"
        );
        assert!(world.ai_state.blackboard.open_count() >= 3);

        // Ensure clinic & warehouse each have a hired worker for deterministic service verification.
        let clinic_worker = members[0].agent;
        let _ = world.households.assign_member_job(
            clinic_worker,
            Some(clinic_pt),
            Some(FacilityRole::Clinic),
            world.offered_wage_cents_at(clinic_pt, FacilityRole::Clinic),
        );
        let warehouse_worker = members[1].agent;
        let _ = world.households.assign_member_job(
            warehouse_worker,
            Some(warehouse_pt),
            Some(FacilityRole::Warehouse),
            world.offered_wage_cents_at(warehouse_pt, FacilityRole::Warehouse),
        );
        let sanitation_sid = members[2].stable_id;
        let tech_sid = members[3].stable_id;

        // 6. Sanitation worker cleans restroom -> cleanliness = 1.0, TP/Soap refilled, bin emptied.
        let cleaned = world.clean_and_restock_restroom(restroom_pt, sanitation_sid);
        assert!((cleaned.cleanliness_01 - 1.0).abs() < 1e-5);
        assert!(cleaned.toilet_paper_rolls >= 8);
        assert!(cleaned.soap_uses >= 12);
        assert!(!world.dirty_restrooms().contains(&restroom_pt));
        assert_eq!(world.economy().waste.full_bins_count(), 0);

        // 7. Staffed clinic heals patient -> consumes Bandage, settles copay zero-sum, clears FEVER+CUT.
        let bandages_before = world
            .economy()
            .spoilage
            .site_qty(clinic_pt, ItemKind::Bandage);
        let treatment = world
            .treat_clinic_patient_for_agent(clinic_pt, patient_sid)
            .expect("staffed clinic treats patient");
        assert!(treatment.healed && treatment.staffed_by_clinician);
        assert_eq!(treatment.conditions_cleared, 2);
        assert!(treatment.health_after >= 90);
        assert!(!world.agents.conditions_of(patient_agent).any_medical());
        assert_eq!(
            world
                .economy()
                .spoilage
                .site_qty(clinic_pt, ItemKind::Bandage),
            bandages_before - 1
        );

        // 8. Apparel purchase deducts WinterCoat (when stocked, else Cloth), settles zero-sum,
        //    and grants winter coat & rain gear.
        let coats_before = world
            .economy()
            .spoilage
            .site_qty(clothing_pt, ItemKind::WinterCoat);
        let apparel = world
            .purchase_apparel_for_agent(clothing_pt, patient_sid, true, true)
            .expect("purchase winter rain apparel");
        assert!(apparel.winter_coat_acquired && apparel.rain_gear_acquired);
        assert!(apparel.cloth_units_consumed >= 1);
        assert_eq!(
            world
                .economy()
                .spoilage
                .site_qty(clothing_pt, ItemKind::WinterCoat),
            coats_before - 1
        );

        // 9. Utility technician repairs outage.
        assert!(world.record_utility_repair_for_agent(util_pt, tech_sid));
        assert!(world.building_has_power(util_pt));

        // 10. Staffed warehouse accelerates freight speed above unstaffed baseline.
        let fast_ratio = world.economy().labor_market.compute_freight_staffing_ratio(
            &world.households,
            &world.economy().production,
            &world.economy().venue_demand,
            &world.agents,
        );
        assert!(fast_ratio > slow_ratio);
        assert!(LaborMarketState::freight_speed_multiplier(fast_ratio) > slow_speed);

        // 11. WorldSupplySnapshot::labor reports full live telemetry + strict zero-sum conservation.
        let snap = world.economy_world_supply_snapshot();
        assert_eq!(snap.labor.sectors.len(), 8);
        assert!(snap.labor.total_hires >= 4);
        assert_eq!(snap.labor.restrooms_cleaned_total, 1);
        assert_eq!(snap.labor.clinic_patients_treated_total, 1);
        assert_eq!(snap.labor.apparel_purchases_total, 1);
        assert_eq!(snap.labor.utility_repairs_total, 1);
        assert_eq!(snap.labor.utility_outages_count, 0);
        assert_eq!(world.economy().accounts.total_cents_issued, issued);
        assert_eq!(world.economy().accounts.sum_all_balances(), issued);
        assert!(world.economy().spoilage.check_item_conservation().is_ok());
    }

    #[test]
    fn wave6_household_relocation_moves_toward_closer_workplace_conserving_pantry() {
        let mut world = Sandbox::new(731);
        world.ensure_player_agent();
        world.seed_economy_baseline(10_000);

        let far_home = Point::new(0, 0);
        let workplace = Point::new(620, 0);
        let close_dwelling = Point::new(600, 10);
        world.register_economy_facility(workplace, FacilityRole::Factory, None);

        let worker = world
            .agents
            .spawn(
                AgentKinematic {
                    pos_x: far_home.x,
                    pos_y: far_home.y,
                    ..AgentKinematic::default()
                },
                AgentWarm {
                    stable_id: 830_001,
                    age_years: 32,
                    ..AgentWarm::default()
                },
            )
            .expect("spawn worker");
        world
            .households
            .households
            .push(crate::households::Household {
                id: 903,
                building: far_home,
                home: StoreyPosition {
                    point: far_home,
                    level: 0,
                },
                district: Point::new(0, 0),
                kind: crate::households::HouseholdKind::Solo,
                bedroom_count: 1,
                members: vec![crate::households::HouseholdMember {
                    agent: worker,
                    stable_id: 830_001,
                    age_years: 32,
                    bracket: AgeBracket::Adult,
                    is_head: true,
                    workplace: Some(workplace),
                    occupation_role: Some(FacilityRole::Factory),
                    work_sector: Some(LaborSector::ManufacturingApparel),
                    wage_cents_per_hour: 1_800,
                }],
                dinner_minute: 19 * 60,
                last_shared_dinner_day: None,
                member_slots: vec![StoreyPosition {
                    point: far_home,
                    level: 0,
                }],
            });
        world.households.agent_to_household.insert(worker, 0);
        world.households.home_to_household.insert(
            StoreyPosition {
                point: far_home,
                level: 0,
            },
            0,
        );
        world
            .economy_mut()
            .spoilage
            .seed_site_item(far_home, ItemKind::Bread, 6, false);
        world
            .economy_mut()
            .toiletry_stocks
            .insert(far_home, ToiletryStock::new(8, 12));

        let offers = vec![crate::urban_demographics::DwellingOffer {
            building: close_dwelling,
            bedrooms: 1,
            monthly_rent_usd: 950.0,
            transect: worldgen::regional::TransectZone::T4GeneralUrban,
            dist_transit_m: 120.0,
            dist_school_m: 300.0,
            dist_park_m: 180.0,
            culture_tag: 0,
        }];
        let moved = world.evaluate_household_relocations(&offers);
        assert_eq!(
            moved, 1,
            "long-commute household must relocate closer to work"
        );
        assert_eq!(world.households.households[0].building, close_dwelling);
        assert_eq!(
            world.economy().spoilage.site_qty(far_home, ItemKind::Bread),
            0
        );
        assert_eq!(
            world
                .economy()
                .spoilage
                .site_qty(close_dwelling, ItemKind::Bread),
            6
        );
        assert_eq!(world.venue_toiletry_units(close_dwelling), (8, 12));
        // Living agent was NOT teleported (routines walk continuously to the new home).
        let km = world
            .agents
            .get_kinematic(worker)
            .expect("worker kinematic");
        assert_eq!((km.pos_x, km.pos_y), (far_home.x, far_home.y));
        assert!(world.economy().spoilage.check_item_conservation().is_ok());
        assert_eq!(
            world
                .economy_world_supply_snapshot()
                .labor
                .total_household_relocations,
            1
        );
    }

    #[test]
    fn wave6_employed_adult_transfers_to_shortage_sector_and_sanitation_empties_bins() {
        let mut world = Sandbox::new(731);
        world.ensure_player_agent();
        world.seed_economy_baseline(20_000);

        // Two workers at a distant low-wage Cafe, plus an urgent nearby dirty SanitationDepot.
        let home_pt = Point::new(10, 10);
        let far_cafe = Point::new(450, 10);
        let near_sanitation = Point::new(18, 10);
        let near_grocery = Point::new(26, 10);
        let remote_town_warehouse = Point::new(-93_881, 165_870);

        world.register_economy_facility(far_cafe, FacilityRole::Cafe, None);
        world.register_economy_facility(near_sanitation, FacilityRole::SanitationDepot, None);
        world.register_economy_facility(near_grocery, FacilityRole::Grocery, None);
        world.register_economy_facility(
            remote_town_warehouse,
            FacilityRole::Warehouse,
            Some(near_grocery),
        );

        let mut members = Vec::new();
        for i in 0..2u64 {
            let sid = 840_000 + i;
            let aid = world
                .agents
                .spawn(
                    AgentKinematic {
                        pos_x: home_pt.x,
                        pos_y: home_pt.y,
                        ..AgentKinematic::default()
                    },
                    AgentWarm {
                        stable_id: sid,
                        age_years: 30 + i as u8,
                        ..AgentWarm::default()
                    },
                )
                .expect("spawn cafe worker");
            world.ensure_agent_wallet(sid, 4_000);
            members.push(crate::households::HouseholdMember {
                agent: aid,
                stable_id: sid,
                age_years: 30 + i as u8,
                bracket: AgeBracket::Adult,
                is_head: i == 0,
                workplace: Some(far_cafe),
                occupation_role: Some(FacilityRole::Cafe),
                work_sector: Some(LaborSector::RetailHospitality),
                wage_cents_per_hour: FacilityRole::Cafe.hourly_wage_cents(),
            });
        }
        let w0 = members[0].agent;
        let w1 = members[1].agent;
        world
            .households
            .households
            .push(crate::households::Household {
                id: 904,
                building: home_pt,
                home: StoreyPosition {
                    point: home_pt,
                    level: 0,
                },
                district: Point::new(0, 0),
                kind: crate::households::HouseholdKind::Couple,
                bedroom_count: 2,
                members,
                dinner_minute: 19 * 60,
                last_shared_dinner_day: None,
                member_slots: vec![
                    StoreyPosition {
                        point: home_pt,
                        level: 0,
                    },
                    StoreyPosition {
                        point: Point::new(home_pt.x + 1, home_pt.y),
                        level: 0,
                    },
                ],
            });
        world.households.agent_to_household.insert(w0, 0);
        world.households.agent_to_household.insert(w1, 0);
        world
            .households
            .workplace_rosters
            .entry(far_cafe)
            .or_default()
            .extend([w0, w1]);

        // Create urgent sanitation shortage: dirty restroom + overflowing litter bin near depot.
        world.economy_mut().toiletry_stocks.insert(
            near_sanitation,
            ToiletryStock {
                toilet_paper_rolls: 0,
                soap_uses: 0,
                cleanliness_01: 0.20,
                last_cleaned_tick: 0,
            },
        );
        world.economy_mut().waste.deposit_waste(
            StoreyPosition {
                point: near_sanitation,
                level: 0,
            },
            near_sanitation,
            18,
        );

        let pulse = world.step_labor_market_adjustment();
        assert!(
            pulse.transfers >= 1,
            "long-commute low-wage worker must transfer into urgent nearby shortage sector"
        );
        assert!(
            world.households.households[0]
                .members
                .iter()
                .all(|m| m.workplace != Some(remote_town_warehouse)),
            "workers must never transfer to facilities beyond MAX_HIRING_COMMUTE_TILES"
        );
        let transferred_to_sanitation = world.households.households[0]
            .members
            .iter()
            .find(|m| m.workplace == Some(near_sanitation))
            .copied();
        let san_worker = transferred_to_sanitation.expect("transferred sanitation worker");
        assert_eq!(
            san_worker.occupation_role,
            Some(FacilityRole::SanitationDepot)
        );
        assert_eq!(
            san_worker.work_sector,
            Some(LaborSector::SanitationUtilities)
        );
        assert!(san_worker.wage_cents_per_hour > FacilityRole::Cafe.hourly_wage_cents());

        // Completing a sanitation shift physically empties the litter bin!
        let _ = world
            .pay_work_shift_wage(
                near_sanitation,
                san_worker.stable_id,
                4.0,
                FacilityRole::SanitationDepot,
            )
            .expect("sanitation shift wage");
        assert_eq!(world.economy().waste.full_bins_count(), 0);
        assert!(world.economy().waste.sanitation_collections_total >= 1);

        // Staffed grocery clerk can dispense OTC Bandage first aid (clears CUT, leaves FEVER).
        let _ = world.households.assign_member_job(
            w1,
            Some(near_grocery),
            Some(FacilityRole::Grocery),
            FacilityRole::Grocery.hourly_wage_cents(),
        );
        let mut cond = ConditionFlags::NONE;
        cond.set(ConditionFlags::CUT, true);
        cond.set(ConditionFlags::FEVER, true);
        world.agents.set_conditions(w0, cond);
        let otc = world
            .treat_clinic_patient_for_agent(near_grocery, 840_000)
            .expect("OTC bandage treatment at staffed grocery");
        assert!(otc.healed && !otc.staffed_by_clinician);
        assert_eq!(otc.conditions_cleared, 1);
        assert!(!world.agents.conditions_of(w0).has(ConditionFlags::CUT));
        assert!(world.agents.conditions_of(w0).has(ConditionFlags::FEVER));

        // Second OTC visit for FEVER-only patient consumes ColdMedicine and clears FEVER!
        let otc_cold = world
            .treat_clinic_patient_for_agent(near_grocery, 840_000)
            .expect("OTC ColdMedicine treatment clears FEVER");
        assert!(otc_cold.healed && !otc_cold.staffed_by_clinician);
        assert_eq!(otc_cold.stock_consumed, Some(ItemKind::ColdMedicine));
        assert!(!world.agents.conditions_of(w0).has(ConditionFlags::FEVER));
    }

    #[test]
    fn wave7_sku_families_everyday_use_and_unified_bag_parity() {
        // 1. All 20 SupplySkuFamily variants map to valid HS families (<58) and positive prices.
        assert_eq!(SupplySkuFamily::ALL.len(), 20);
        for fam in SupplySkuFamily::ALL {
            assert!(fam.hs_family_id() < 58);
            assert!(base_price_cents(fam.to_item_kind()) > 0);
            assert!(fam.wholesale_unit_cents() >= 25);
            assert!(!fam.label().is_empty());
        }

        // 2. Retail purchase delivers into unified bag visible to BOTH inventory() & agent_bag_item_count
        //    (eliminating the ShopShelf -> Stove custody split) and supports ColdMedicine/Shampoo/Umbrella use!
        let mut world = Sandbox::new(731);
        let p0 = world.ensure_player_agent();
        world.seed_economy_baseline(25_000);
        let grocery = Point::new(40, 20);
        let clothing = Point::new(48, 20);
        world.register_economy_facility(grocery, FacilityRole::Grocery, None);
        world.register_economy_facility(clothing, FacilityRole::ClothingShop, None);

        let _ = world
            .purchase_retail_item_for_agent(grocery, 0, ItemKind::ColdMedicine, 1)
            .expect("buy ColdMedicine");
        let _ = world
            .purchase_retail_item_for_agent(grocery, 0, ItemKind::Shampoo, 1)
            .expect("buy Shampoo");
        assert_eq!(world.protagonist_item_count(ItemKind::ColdMedicine), 1);
        assert_eq!(world.agent_bag_item_count(p0, ItemKind::ColdMedicine), 1);
        assert!(
            world
                .inventory()
                .iter()
                .any(|s| s.item == ItemKind::ColdMedicine && s.quantity == 1)
        );

        let mut cond = world.agents.conditions_of(p0);
        cond.set(ConditionFlags::FEVER, true);
        cond.set(ConditionFlags::WET, true);
        world.agents.set_conditions(p0, cond);
        let mut needs = world.agents.needs_of(p0);
        needs.hygiene = 50;
        needs.health = 70;
        world.agents.set_needs(p0, needs);

        assert!(
            world
                .player_use_everyday_item(ItemKind::ColdMedicine)
                .is_ok()
        );
        assert!(!world.agents.conditions_of(p0).has(ConditionFlags::FEVER));
        assert_eq!(world.protagonist_item_count(ItemKind::ColdMedicine), 0);

        assert!(world.player_use_everyday_item(ItemKind::Shampoo).is_ok());
        assert!(world.agents.needs_of(p0).hygiene > 50);
        assert_eq!(world.protagonist_item_count(ItemKind::Shampoo), 0);

        // Buying rain gear from ClothingShop delivers Umbrella (reusable!) and clears WET.
        let rain = world
            .purchase_apparel_for_agent(clothing, 0, false, true)
            .expect("buy rain umbrella");
        assert!(rain.rain_gear_acquired);
        assert_eq!(world.protagonist_item_count(ItemKind::Umbrella), 1);
        assert!(world.player_use_everyday_item(ItemKind::Umbrella).is_ok());
        // Reusable tool stays in bag after use.
        assert_eq!(world.protagonist_item_count(ItemKind::Umbrella), 1);
    }

    #[test]
    fn retail_purchase_resolves_nearest_on_duty_clerk_target_actor_for_handoff() {
        let mut world = Sandbox::new(731);
        let p0 = world.ensure_player_agent();
        world.seed_economy_baseline(25_000);
        let shop = Point::new(20, 20);
        world.register_economy_facility(shop, FacilityRole::Grocery, None);

        // Station an adult clerk employed at `shop` right beside the counter.
        let clerk = world
            .agents
            .spawn(
                crate::agents::AgentKinematic {
                    pos_x: shop.x + 1,
                    pos_y: shop.y,
                    goal_x: shop.x + 1,
                    goal_y: shop.y,
                    level: 0,
                    tier: 0,
                    flags: crate::agents::FLAG_ALIVE | crate::agents::FLAG_HOUSEHOLD,
                    ..Default::default()
                },
                crate::agents::AgentWarm {
                    stable_id: 99_001,
                    age_years: 32,
                    ..Default::default()
                },
            )
            .expect("spawn shop clerk");
        world
            .households
            .households
            .push(crate::households::Household {
                id: 9901,
                building: Point::new(4, 4),
                home: StoreyPosition {
                    point: Point::new(4, 4),
                    level: 0,
                },
                district: Point::new(0, 0),
                kind: crate::households::HouseholdKind::Solo,
                bedroom_count: 1,
                members: vec![crate::households::HouseholdMember {
                    agent: clerk,
                    stable_id: 99_001,
                    age_years: 32,
                    bracket: AgeBracket::Adult,
                    is_head: true,
                    workplace: Some(shop),
                    occupation_role: Some(FacilityRole::Grocery),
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
            .insert(clerk, world.households.households.len() - 1);

        assert_eq!(world.nearest_on_duty_staff_at(shop, p0), Some(clerk));
        let _ = world.drain_interaction_fx().count();
        let _ = world
            .purchase_retail_item_for_agent(shop, 0, ItemKind::Bread, 1)
            .expect("retail purchase with clerk");
        let events: Vec<_> = world.drain_interaction_fx().collect();
        assert!(
            events.iter().any(|ev| {
                ev.verb == InteractionVerb::Purchase
                    && ev.item == Some(ItemKind::Bread)
                    && ev.target_actor == Some(clerk)
            }),
            "retail purchase must populate target_actor with on-duty clerk for live handoff FX"
        );
    }
}
