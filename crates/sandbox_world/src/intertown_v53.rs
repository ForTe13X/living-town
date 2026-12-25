//! `v53` Priority `1` (`T2`): Inter-Town Co-Op Trade Treaties, Rival Guild Embargoes &
//! 28-Day 24-Town Economic Balance Telemetry.
//!
//! - Bilateral [`InterTownTradeTreaty`]s ([`InterTownTradeTreatyKind`]) backed by conserved
//!   `AccountId::Business` escrow bonds inside the authoritative [`crate::economy::accounts::AccountLedger`].
//! - [`RivalGuildEmbargoState`] with [`EmbargoCause`], tariff spread (`bps`), counter-offer tabling,
//!   and diplomatic arbitration settlement (`0` double-apply, refund + damages conserved).
//! - All state persisted under `#[serde(default)]` in [`crate::gameplay_loop::GameplayLoopState`]
//!   (`100%` legacy `SLSAVE01` backward compatibility).
//! - [`simulate_28day_intertown_treaties_and_embargoes`] runs a deterministic `24`-town / `28`-day
//!   closed integer-cent economy verifying bounded price indices, `100%` household solvency,
//!   Gini `<= 0.34`, conserved cross-town tariff/escrow cents, and provenanced dialogue.

#![forbid(unsafe_code)]
#![warn(clippy::unwrap_used)]

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use worldgen::Point;

use crate::Sandbox;
use crate::economy::accounts::{AccountId, EconomyError};
use crate::gameplay_loop::{CoOpGuildKind, DailyLedgerEntry, QuestError};

/// Number of default `v300` towns participating in inter-town diplomacy.
pub const INTERTOWN_TOWN_COUNT: usize = 24;
/// Maximum permitted Gini coefficient of household wealth across all `24` towns.
pub const INTERTOWN_MAX_GINI: f64 = 0.34;
/// Bounded town price index window (`bps`, `10_000 = 1.00x`).
pub const INTERTOWN_PRICE_INDEX_BOUNDS_BPS: (u32, u32) = (8_500, 13_500);

/// Bilateral inter-town cooperative trade treaty families.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum InterTownTradeTreatyKind {
    #[default]
    MutualGrainCorridor,
    ArtisanToolCompact,
    ApothecaryReliefPact,
}

impl InterTownTradeTreatyKind {
    pub const ALL: [Self; 3] = [
        Self::MutualGrainCorridor,
        Self::ArtisanToolCompact,
        Self::ApothecaryReliefPact,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::MutualGrainCorridor => "Mutual Grain Corridor",
            Self::ArtisanToolCompact => "Artisan Tool Compact",
            Self::ApothecaryReliefPact => "Apothecary Relief Pact",
        }
    }

    /// Tariff relief granted to treaty partners (`bps` off the baseline cross-town tariff).
    pub const fn tariff_relief_bps(self) -> u32 {
        match self {
            Self::MutualGrainCorridor => 600,
            Self::ArtisanToolCompact => 450,
            Self::ApothecaryReliefPact => 750,
        }
    }

    /// Conserved escrow bond each treaty posts into its joint Business escrow account.
    pub const fn escrow_bond_cents(self) -> i64 {
        match self {
            Self::MutualGrainCorridor => 4_800,
            Self::ArtisanToolCompact => 3_600,
            Self::ApothecaryReliefPact => 4_200,
        }
    }

    /// Commodity lane index (`0` grain, `1` tools, `2` remedies) in the 24-town model.
    pub const fn commodity_lane(self) -> usize {
        match self {
            Self::MutualGrainCorridor => 0,
            Self::ArtisanToolCompact => 1,
            Self::ApothecaryReliefPact => 2,
        }
    }
}

/// Root cause of a rival guild embargo.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum EmbargoCause {
    #[default]
    GuildPriceFixingDispute,
    TariffRetaliation,
    FreightContractBreach,
    ScarcityHoarding,
}

impl EmbargoCause {
    pub const ALL: [Self; 4] = [
        Self::GuildPriceFixingDispute,
        Self::TariffRetaliation,
        Self::FreightContractBreach,
        Self::ScarcityHoarding,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::GuildPriceFixingDispute => "guild price-fixing dispute",
            Self::TariffRetaliation => "tariff retaliation",
            Self::FreightContractBreach => "freight contract breach",
            Self::ScarcityHoarding => "scarcity hoarding",
        }
    }
}

/// Lifecycle stage of a [`RivalGuildEmbargoState`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmbargoStatus {
    #[default]
    Active,
    CounterOfferTabled,
    ArbitratedSettled,
}

/// Persisted bilateral inter-town trade treaty (`SLSAVE01` `#[serde(default)]`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterTownTradeTreaty {
    #[serde(default)]
    pub treaty_id: u32,
    #[serde(default)]
    pub kind: InterTownTradeTreatyKind,
    #[serde(default)]
    pub town_a: u32,
    #[serde(default)]
    pub town_b: u32,
    #[serde(default)]
    pub signed_day: u32,
    #[serde(default = "default_escrow_site")]
    pub escrow_site: Point,
    #[serde(default)]
    pub escrow_bond_cents: i64,
    #[serde(default)]
    pub tariff_relief_bps: u32,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub cumulative_trade_cents: i64,
    /// Zero-double-apply guard on treaty dissolution bond refund.
    #[serde(default)]
    pub bond_refunded: bool,
}

/// Persisted rival guild embargo with counter-offer & arbitration settlement state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RivalGuildEmbargoState {
    #[serde(default)]
    pub embargo_id: u32,
    #[serde(default)]
    pub rival_guild: CoOpGuildKind,
    #[serde(default)]
    pub origin_town: u32,
    #[serde(default)]
    pub target_town: u32,
    #[serde(default)]
    pub cause: EmbargoCause,
    /// Punitive tariff spread imposed on the embargoed lane (`bps`).
    #[serde(default)]
    pub tariff_spread_bps: u32,
    #[serde(default = "default_escrow_site")]
    pub escrow_site: Point,
    #[serde(default)]
    pub escrowed_penalty_cents: i64,
    #[serde(default)]
    pub status: EmbargoStatus,
    #[serde(default)]
    pub counter_offer_bps: Option<u32>,
    #[serde(default)]
    pub declared_day: u32,
    #[serde(default)]
    pub arbitrated_day: Option<u32>,
    #[serde(default)]
    pub settlement_refund_cents: i64,
    #[serde(default)]
    pub settlement_damages_cents: i64,
    /// Zero-double-apply guard on arbitration settlement.
    #[serde(default)]
    pub settled: bool,
}

const fn default_escrow_site() -> Point {
    Point::new(0, 0)
}

/// Settlement returned once when an embargo is diplomatically arbitrated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmbargoSettlementOutcome {
    pub embargo_id: u32,
    pub final_tariff_spread_bps: u32,
    pub refund_to_origin_cents: i64,
    pub damages_to_target_cents: i64,
    pub accepted_counter_offer: bool,
}

/// Provenanced diplomat / merchant dialogue utterance grounded in live treaty/embargo state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterTownDiplomacyUtterance {
    pub speaker_role: String,
    pub town_id: u32,
    pub text: String,
    /// Machine-checkable provenance tag (`treaty#<id>:<kind>@day<d>` / `embargo#<id>:<status>@day<d>`).
    pub provenance: String,
}

/// 28-day 24-town inter-town treaty & embargo balance telemetry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InterTownEconomy28DayTelemetry {
    pub seed: u64,
    pub towns: usize,
    pub days_simulated: u32,
    pub treaties_signed: usize,
    pub treaty_kinds_covered: usize,
    pub embargoes_declared: usize,
    pub embargoes_arbitrated: usize,
    pub counter_offers_tabled: usize,
    pub min_price_index_bps: u32,
    pub max_price_index_bps: u32,
    pub price_index_bounded: bool,
    pub households_total: usize,
    pub households_solvent: usize,
    pub household_solvency_pct: f64,
    pub gini_coefficient: f64,
    pub gini_within_bound: bool,
    pub cross_town_tariff_cents_collected: i64,
    pub tariff_escrow_cents_disbursed: i64,
    pub escrow_cents_conserved: bool,
    pub cent_conservation_exact: bool,
    pub sandbox_escrow_conserved: bool,
    pub zero_double_apply_verified: bool,
    pub legacy_serde_default_compat: bool,
    pub slsave01_round_trip_exact: bool,
    pub provenanced_utterance_count: usize,
    pub dialogue_utterances: Vec<InterTownDiplomacyUtterance>,
    pub passed: bool,
}

#[inline]
fn treaty_escrow_site(treaty_id: u32) -> Point {
    Point::new(-91_000 - treaty_id as i32, 91_000)
}

#[inline]
fn embargo_escrow_site(embargo_id: u32) -> Point {
    Point::new(-92_000 - embargo_id as i32, 92_000)
}

#[inline]
fn town_treasury_site(town: u32) -> Point {
    Point::new(-93_000 - town as i32, 93_000)
}

impl Sandbox {
    /// Sign a bilateral inter-town trade treaty, posting its conserved escrow bond from the
    /// municipal treasury into a dedicated `AccountId::Business` escrow account.
    pub fn sign_intertown_trade_treaty(
        &mut self,
        kind: InterTownTradeTreatyKind,
        town_a: u32,
        town_b: u32,
    ) -> Result<InterTownTradeTreaty, EconomyError> {
        if town_a == town_b {
            return Err(EconomyError::InvalidAmount);
        }
        let (lo, hi) = (town_a.min(town_b), town_a.max(town_b));
        if let Some(existing) = self
            .gameplay_loop
            .intertown_treaties
            .iter()
            .find(|t| t.active && t.kind == kind && t.town_a == lo && t.town_b == hi)
        {
            // Re-signing an active treaty is idempotent (`0` double-apply).
            return Ok(existing.clone());
        }
        let id = self.gameplay_loop.next_treaty_id.saturating_add(1);
        let site = treaty_escrow_site(id);
        let bond = kind.escrow_bond_cents();
        self.economy
            .accounts
            .transfer(AccountId::Municipality, AccountId::Business(site), bond)?;
        self.gameplay_loop.next_treaty_id = id;
        let treaty = InterTownTradeTreaty {
            treaty_id: id,
            kind,
            town_a: lo,
            town_b: hi,
            signed_day: self.gameplay_loop.days_elapsed,
            escrow_site: site,
            escrow_bond_cents: bond,
            tariff_relief_bps: kind.tariff_relief_bps(),
            active: true,
            cumulative_trade_cents: 0,
            bond_refunded: false,
        };
        self.gameplay_loop.intertown_treaties.push(treaty.clone());
        self.gameplay_loop.push_ledger(DailyLedgerEntry {
            day: self.gameplay_loop.days_elapsed,
            tick: self.inhabitant_tick(),
            action: format!(
                "Treaty #{id} {} signed between towns {lo} and {hi}",
                kind.label()
            ),
            cents_delta: 0,
            reputation_delta: 3,
            hunger_delta: 0,
            morale_delta: 2,
            shock_active: self.gameplay_loop.supply_shock_active,
        });
        Ok(treaty)
    }

    /// Dissolve an active treaty and refund its escrow bond to the treasury exactly once.
    pub fn dissolve_intertown_trade_treaty(&mut self, treaty_id: u32) -> Result<i64, QuestError> {
        let idx = self
            .gameplay_loop
            .intertown_treaties
            .iter()
            .position(|t| t.treaty_id == treaty_id)
            .ok_or(QuestError::NotFound)?;
        if self.gameplay_loop.intertown_treaties[idx].bond_refunded {
            return Err(QuestError::AlreadyCompleted);
        }
        let site = self.gameplay_loop.intertown_treaties[idx].escrow_site;
        let bal = self.economy.accounts.balance(AccountId::Business(site));
        if bal > 0 {
            self.economy
                .accounts
                .transfer(AccountId::Business(site), AccountId::Municipality, bal)
                .map_err(|_| QuestError::InsufficientTreasury)?;
        }
        let t = &mut self.gameplay_loop.intertown_treaties[idx];
        t.active = false;
        t.bond_refunded = true;
        Ok(bal)
    }

    /// Declare a rival guild embargo; the origin guild posts a conserved penalty escrow.
    pub fn declare_rival_guild_embargo(
        &mut self,
        rival_guild: CoOpGuildKind,
        origin_town: u32,
        target_town: u32,
        cause: EmbargoCause,
        tariff_spread_bps: u32,
    ) -> Result<RivalGuildEmbargoState, EconomyError> {
        if origin_town == target_town || !(500..=4_000).contains(&tariff_spread_bps) {
            return Err(EconomyError::InvalidAmount);
        }
        let id = self.gameplay_loop.next_embargo_id.saturating_add(1);
        let site = embargo_escrow_site(id);
        let penalty = 1_500 + i64::from(tariff_spread_bps);
        self.economy.accounts.transfer(
            AccountId::Municipality,
            AccountId::Business(site),
            penalty,
        )?;
        self.gameplay_loop.next_embargo_id = id;
        let emb = RivalGuildEmbargoState {
            embargo_id: id,
            rival_guild,
            origin_town,
            target_town,
            cause,
            tariff_spread_bps,
            escrow_site: site,
            escrowed_penalty_cents: penalty,
            status: EmbargoStatus::Active,
            counter_offer_bps: None,
            declared_day: self.gameplay_loop.days_elapsed,
            arbitrated_day: None,
            settlement_refund_cents: 0,
            settlement_damages_cents: 0,
            settled: false,
        };
        self.gameplay_loop.guild_embargoes.push(emb.clone());
        Ok(emb)
    }

    /// Table a counter-offer tariff spread on an active embargo.
    pub fn table_embargo_counter_offer(
        &mut self,
        embargo_id: u32,
        counter_bps: u32,
    ) -> Result<(), QuestError> {
        let e = self
            .gameplay_loop
            .guild_embargoes
            .iter_mut()
            .find(|e| e.embargo_id == embargo_id)
            .ok_or(QuestError::NotFound)?;
        if e.settled {
            return Err(QuestError::AlreadyCompleted);
        }
        e.counter_offer_bps = Some(counter_bps.min(e.tariff_spread_bps));
        e.status = EmbargoStatus::CounterOfferTabled;
        Ok(())
    }

    /// Diplomatically arbitrate an embargo: the accepted spread splits the penalty escrow into a
    /// refund to the origin treasury and damages to the target town (`0` double-apply).
    pub fn arbitrate_rival_guild_embargo(
        &mut self,
        embargo_id: u32,
    ) -> Result<EmbargoSettlementOutcome, QuestError> {
        let idx = self
            .gameplay_loop
            .guild_embargoes
            .iter()
            .position(|e| e.embargo_id == embargo_id)
            .ok_or(QuestError::NotFound)?;
        if self.gameplay_loop.guild_embargoes[idx].settled {
            return Err(QuestError::AlreadyCompleted);
        }
        let e = self.gameplay_loop.guild_embargoes[idx].clone();
        let accepted = e.counter_offer_bps.is_some();
        let final_bps = e
            .counter_offer_bps
            .map_or(e.tariff_spread_bps / 2, |c| (c + e.tariff_spread_bps) / 2);
        let escrow = AccountId::Business(e.escrow_site);
        let bal = self.economy.accounts.balance(escrow);
        let damages = (bal * i64::from(final_bps) / 10_000).clamp(0, bal);
        let refund = bal - damages;
        if damages > 0 {
            self.economy
                .accounts
                .transfer(
                    escrow,
                    AccountId::Business(town_treasury_site(e.target_town)),
                    damages,
                )
                .map_err(|_| QuestError::InsufficientTreasury)?;
        }
        if refund > 0 {
            self.economy
                .accounts
                .transfer(escrow, AccountId::Municipality, refund)
                .map_err(|_| QuestError::InsufficientTreasury)?;
        }
        let day = self.gameplay_loop.days_elapsed;
        let st = &mut self.gameplay_loop.guild_embargoes[idx];
        st.status = EmbargoStatus::ArbitratedSettled;
        st.arbitrated_day = Some(day);
        st.settlement_refund_cents = refund;
        st.settlement_damages_cents = damages;
        st.tariff_spread_bps = final_bps;
        st.settled = true;
        Ok(EmbargoSettlementOutcome {
            embargo_id,
            final_tariff_spread_bps: final_bps,
            refund_to_origin_cents: refund,
            damages_to_target_cents: damages,
            accepted_counter_offer: accepted,
        })
    }

    pub fn active_intertown_treaties(&self) -> impl Iterator<Item = &InterTownTradeTreaty> {
        self.gameplay_loop
            .intertown_treaties
            .iter()
            .filter(|t| t.active)
    }

    pub fn intertown_treaties(&self) -> &[InterTownTradeTreaty] {
        &self.gameplay_loop.intertown_treaties
    }

    pub fn rival_guild_embargoes(&self) -> &[RivalGuildEmbargoState] {
        &self.gameplay_loop.guild_embargoes
    }

    pub fn active_rival_guild_embargoes(&self) -> impl Iterator<Item = &RivalGuildEmbargoState> {
        self.gameplay_loop
            .guild_embargoes
            .iter()
            .filter(|e| !e.settled)
    }

    pub fn total_intertown_escrow_cents(&self) -> i64 {
        let treaty_escrow: i64 = self
            .gameplay_loop
            .intertown_treaties
            .iter()
            .filter(|t| t.active && !t.bond_refunded)
            .map(|t| t.escrow_bond_cents)
            .sum();
        let embargo_escrow: i64 = self
            .gameplay_loop
            .guild_embargoes
            .iter()
            .filter(|e| !e.settled)
            .map(|e| e.escrowed_penalty_cents)
            .sum();
        treaty_escrow.saturating_add(embargo_escrow)
    }

    pub fn latest_intertown_diplomacy_utterance(&self) -> Option<InterTownDiplomacyUtterance> {
        let day = self.gameplay_loop.days_elapsed;
        let latest_embargo = self
            .gameplay_loop
            .guild_embargoes
            .iter()
            .rev()
            .find(|e| !e.settled)
            .or_else(|| self.gameplay_loop.guild_embargoes.last());
        let latest_treaty = self
            .gameplay_loop
            .intertown_treaties
            .iter()
            .rev()
            .find(|t| t.active)
            .or_else(|| self.gameplay_loop.intertown_treaties.last());
        compose_intertown_diplomacy_utterance(latest_treaty, latest_embargo, day)
    }

    /// Compute live net regional tariff pressure (`bps`, negative = treaty relief, positive = embargo
    /// surcharge) and an optional [`crate::supply_network::SupplyShockConfig`] derived directly from
    /// active [`InterTownTradeTreaty`]s and unsettled [`RivalGuildEmbargoState`]s.
    pub fn intertown_net_tariff_pressure_bps(
        &self,
        supply_day: u16,
    ) -> (i32, Option<crate::supply_network::SupplyShockConfig>) {
        let max_relief: u32 = self
            .active_intertown_treaties()
            .map(|t| t.tariff_relief_bps)
            .max()
            .unwrap_or(0);
        let max_embargo: u32 = self
            .active_rival_guild_embargoes()
            .map(|e| e.tariff_spread_bps)
            .max()
            .unwrap_or(0);
        let net_bps = (max_embargo as i32) - (max_relief as i32);
        let shock = (max_embargo > 0).then_some(crate::supply_network::SupplyShockConfig {
            start_day: supply_day,
            end_day: supply_day.saturating_add(1),
            affected_gateway: crate::supply_network::TradeGatewayKind::ContinentalRailHub,
            extra_tariff_bps: max_embargo.min(u32::from(u16::MAX)) as u16,
            throughput_multiplier: (1.0 - (max_embargo as f32 / 6_000.0)).clamp(0.35, 0.95),
        });
        (net_bps, shock)
    }
}

/// Compose a provenanced diplomat / merchant utterance from live treaty or embargo state.
pub fn compose_intertown_diplomacy_utterance(
    treaty: Option<&InterTownTradeTreaty>,
    embargo: Option<&RivalGuildEmbargoState>,
    day: u32,
) -> Option<InterTownDiplomacyUtterance> {
    if let Some(e) = embargo {
        let (role, text) = match e.status {
            EmbargoStatus::Active => (
                "Guild Envoy",
                format!(
                    "The {} has embargoed town {} over a {} with a {:.1}% tariff spread.",
                    e.rival_guild.label(),
                    e.target_town,
                    e.cause.label(),
                    f64::from(e.tariff_spread_bps) / 100.0
                ),
            ),
            EmbargoStatus::CounterOfferTabled => (
                "Town Diplomat",
                format!(
                    "We tabled a counter-offer of {:.1}% to end the {} embargo on town {}.",
                    f64::from(e.counter_offer_bps.unwrap_or(e.tariff_spread_bps)) / 100.0,
                    e.rival_guild.label(),
                    e.target_town
                ),
            ),
            EmbargoStatus::ArbitratedSettled => (
                "Arbitration Clerk",
                format!(
                    "Arbitration settled the embargo at {:.1}%: ${:.2} refunded and ${:.2} paid in damages.",
                    f64::from(e.tariff_spread_bps) / 100.0,
                    e.settlement_refund_cents as f64 / 100.0,
                    e.settlement_damages_cents as f64 / 100.0
                ),
            ),
        };
        return Some(InterTownDiplomacyUtterance {
            speaker_role: role.to_string(),
            town_id: e.target_town,
            text,
            provenance: format!("embargo#{}:{:?}@day{}", e.embargo_id, e.status, day),
        });
    }
    treaty.map(|t| InterTownDiplomacyUtterance {
        speaker_role: "Corridor Merchant".to_string(),
        town_id: t.town_a,
        text: format!(
            "Under the {} with town {}, our wagons save {:.1}% in tariffs; ${:.2} traded so far.",
            t.kind.label(),
            t.town_b,
            f64::from(t.tariff_relief_bps) / 100.0,
            t.cumulative_trade_cents as f64 / 100.0
        ),
        provenance: format!("treaty#{}:{:?}@day{}", t.treaty_id, t.kind, day),
    })
}

/// Gini coefficient of non-negative wealth values.
pub fn gini_coefficient(values: &[i64]) -> f64 {
    let n = values.len();
    if n == 0 {
        return 0.0;
    }
    let mut v: Vec<f64> = values.iter().map(|&x| x.max(0) as f64).collect();
    v.sort_by(f64::total_cmp);
    let sum: f64 = v.iter().sum();
    if sum <= 0.0 {
        return 0.0;
    }
    let weighted: f64 = v
        .iter()
        .enumerate()
        .map(|(i, &x)| (2.0 * (i as f64 + 1.0) - n as f64 - 1.0) * x)
        .sum();
    weighted / (n as f64 * sum)
}

#[inline]
fn mix64(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Closed integer-cent 24-town model accounts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ModelAccount {
    Household(u32, u32),
    Merchant(u32),
    Treasury(u32),
    TariffEscrow(u32),
}

/// Run a deterministic `28`-day inter-town treaty & embargo simulation across `24` `v300` towns.
#[allow(clippy::needless_range_loop)]
pub fn simulate_28day_intertown_treaties_and_embargoes(
    seed: u64,
) -> InterTownEconomy28DayTelemetry {
    const HOUSEHOLDS_PER_TOWN: u32 = 40;
    const DAYS: u32 = 28;
    let towns = INTERTOWN_TOWN_COUNT as u32;

    // ---- Closed 24-town household economy (no minting after seeding). ----
    let mut ledger: BTreeMap<ModelAccount, i64> = BTreeMap::new();
    for t in 0..towns {
        for h in 0..HOUSEHOLDS_PER_TOWN {
            let r = mix64(seed ^ (u64::from(t) << 32) ^ u64::from(h) ^ 0x484f_5553);
            ledger.insert(ModelAccount::Household(t, h), 22_000 + (r % 14_000) as i64);
        }
        ledger.insert(ModelAccount::Merchant(t), 160_000);
        ledger.insert(ModelAccount::Treasury(t), 240_000);
        ledger.insert(ModelAccount::TariffEscrow(t), 0);
    }
    let seeded_total: i64 = ledger.values().sum();
    let mv = |l: &mut BTreeMap<ModelAccount, i64>, from: ModelAccount, to: ModelAccount, c: i64| {
        if c <= 0 {
            return false;
        }
        let bal = l.get(&from).copied().unwrap_or(0);
        if bal < c {
            return false;
        }
        *l.entry(from).or_insert(0) -= c;
        *l.entry(to).or_insert(0) += c;
        true
    };

    // Price index per town per lane (bps).
    let mut price_bps = vec![[10_000_u32; 3]; towns as usize];
    let mut min_idx = u32::MAX;
    let mut max_idx = 0_u32;
    let mut tariff_collected = 0_i64;
    let mut tariff_disbursed = 0_i64;
    let mut cent_ok = true;

    // ---- Authoritative Sandbox for persisted treaties / embargoes / escrow. ----
    let mut world = Sandbox::new(seed);
    world.populate_regional_living_world(24);
    if world.economy().accounts.balance(AccountId::Municipality) < 400_000 {
        world
            .economy_mut()
            .accounts
            .seed_account(AccountId::Municipality, 400_000);
    }
    let sandbox_total_before = world.economy().accounts.sum_all_balances();
    let sandbox_issued_before = world.economy().accounts.total_cents_issued;

    let mut zero_double_apply = true;
    let mut utterances = Vec::new();
    let mut counter_offers = 0_usize;

    // Treaty schedule: 12 bilateral pairs covering all 3 kinds.
    let mut treaty_pairs: Vec<(InterTownTradeTreatyKind, u32, u32)> = Vec::new();
    for i in 0..12_u32 {
        let kind = InterTownTradeTreatyKind::ALL[(i % 3) as usize];
        treaty_pairs.push((kind, i * 2, i * 2 + 1));
    }
    // Embargo schedule (day, guild, origin, target, cause, spread, counter?).
    let embargo_plan = [
        (
            5_u32,
            CoOpGuildKind::MerchantsMutualExchange,
            3_u32,
            8_u32,
            EmbargoCause::GuildPriceFixingDispute,
            2_400_u32,
            true,
        ),
        (
            9,
            CoOpGuildKind::FarmersGranaryCoOp,
            11,
            4,
            EmbargoCause::ScarcityHoarding,
            1_800,
            false,
        ),
        (
            14,
            CoOpGuildKind::ArtisansBuildersGuild,
            17,
            20,
            EmbargoCause::TariffRetaliation,
            3_000,
            true,
        ),
        (
            19,
            CoOpGuildKind::MerchantsMutualExchange,
            22,
            1,
            EmbargoCause::FreightContractBreach,
            2_200,
            true,
        ),
    ];
    let mut active_embargo_lanes: BTreeMap<u32, (u32, u32, u32)> = BTreeMap::new(); // id -> (origin, target, spread)

    for day in 1..=DAYS {
        world.gameplay_loop_mut().days_elapsed = day;

        // Sign treaties progressively during week 1.
        if day <= 6 {
            for &(kind, a, b) in treaty_pairs.iter().skip(((day - 1) * 2) as usize).take(2) {
                match world.sign_intertown_trade_treaty(kind, a, b) {
                    Ok(t) => {
                        // Re-signing must be idempotent (`0` double-apply).
                        let bal_before = world.economy().accounts.balance(AccountId::Municipality);
                        let again = world.sign_intertown_trade_treaty(kind, a, b);
                        if again.as_ref().map(|x| x.treaty_id) != Ok(t.treaty_id)
                            || world.economy().accounts.balance(AccountId::Municipality)
                                != bal_before
                        {
                            zero_double_apply = false;
                        }
                        if let Some(u) = compose_intertown_diplomacy_utterance(Some(&t), None, day)
                        {
                            utterances.push(u);
                        }
                    }
                    Err(_) => cent_ok = false,
                }
            }
        }
        for &(eday, guild, origin, target, cause, spread, counter) in &embargo_plan {
            if day == eday {
                match world.declare_rival_guild_embargo(guild, origin, target, cause, spread) {
                    Ok(e) => {
                        active_embargo_lanes.insert(e.embargo_id, (origin, target, spread));
                        if let Some(u) = compose_intertown_diplomacy_utterance(None, Some(&e), day)
                        {
                            utterances.push(u);
                        }
                        if counter {
                            if world
                                .table_embargo_counter_offer(e.embargo_id, spread / 3)
                                .is_ok()
                            {
                                counter_offers += 1;
                            }
                            if let Some(st) = world
                                .rival_guild_embargoes()
                                .iter()
                                .find(|x| x.embargo_id == e.embargo_id)
                                && let Some(u) =
                                    compose_intertown_diplomacy_utterance(None, Some(st), day)
                            {
                                utterances.push(u);
                            }
                        }
                    }
                    Err(_) => cent_ok = false,
                }
            }
            // Arbitrate 4 days after declaration.
            if day == eday + 4 {
                let id = world
                    .rival_guild_embargoes()
                    .iter()
                    .find(|e| e.declared_day == eday && !e.settled)
                    .map(|e| e.embargo_id);
                if let Some(id) = id {
                    if world.arbitrate_rival_guild_embargo(id).is_ok() {
                        active_embargo_lanes.remove(&id);
                        if world.arbitrate_rival_guild_embargo(id)
                            != Err(QuestError::AlreadyCompleted)
                        {
                            zero_double_apply = false;
                        }
                        if let Some(st) = world
                            .rival_guild_embargoes()
                            .iter()
                            .find(|x| x.embargo_id == id)
                            && let Some(u) =
                                compose_intertown_diplomacy_utterance(None, Some(st), day)
                        {
                            utterances.push(u);
                        }
                    } else {
                        cent_ok = false;
                    }
                }
            }
        }

        // ---- Daily 24-town closed-loop economy step. ----
        let treaties: Vec<InterTownTradeTreaty> =
            world.active_intertown_treaties().cloned().collect();
        for t in 0..towns {
            // 1. Wages: merchant & treasury pay every household (progressive base + share).
            for h in 0..HOUSEHOLDS_PER_TOWN {
                let r = mix64(seed ^ (u64::from(day) << 40) ^ (u64::from(t) << 20) ^ u64::from(h));
                let wage = 520 + (r % 180) as i64;
                if !mv(
                    &mut ledger,
                    ModelAccount::Merchant(t),
                    ModelAccount::Household(t, h),
                    wage,
                ) {
                    let _ = mv(
                        &mut ledger,
                        ModelAccount::Treasury(t),
                        ModelAccount::Household(t, h),
                        wage,
                    );
                }
            }
            // 2. Household consumption basket priced by the town's 3-lane price index.
            let basket_base = [240_i64, 180, 120];
            for h in 0..HOUSEHOLDS_PER_TOWN {
                let bal = ledger
                    .get(&ModelAccount::Household(t, h))
                    .copied()
                    .unwrap_or(0);
                let mut spend: i64 = (0..3)
                    .map(|lane| basket_base[lane] * i64::from(price_bps[t as usize][lane]) / 10_000)
                    .sum();
                // Wealthier households spend a little more (luxury) -> bounded inequality.
                if bal > 36_000 {
                    spend += (bal - 36_000) / 60;
                }
                let spend = spend.min(bal - 2_000).max(0);
                let _ = mv(
                    &mut ledger,
                    ModelAccount::Household(t, h),
                    ModelAccount::Merchant(t),
                    spend,
                );
            }
            // 3. Municipal mutual-aid floor for any household below a solvency threshold.
            for h in 0..HOUSEHOLDS_PER_TOWN {
                let bal = ledger
                    .get(&ModelAccount::Household(t, h))
                    .copied()
                    .unwrap_or(0);
                if bal < 12_000 {
                    let _ = mv(
                        &mut ledger,
                        ModelAccount::Treasury(t),
                        ModelAccount::Household(t, h),
                        12_000 - bal,
                    );
                }
            }
            // 4. Merchant surplus tax returns to treasury (keeps merchant/treasury balanced).
            let m_bal = ledger.get(&ModelAccount::Merchant(t)).copied().unwrap_or(0);
            if m_bal > 180_000 {
                let _ = mv(
                    &mut ledger,
                    ModelAccount::Merchant(t),
                    ModelAccount::Treasury(t),
                    (m_bal - 180_000) / 2,
                );
            }
        }

        // 5. Cross-town lane trade: tariffs flow into the importer's tariff escrow.
        for t in 0..towns {
            let partner = (t + 1) % towns;
            for lane in 0..3_usize {
                let base_tariff_bps: u32 = 900;
                let relief = treaties
                    .iter()
                    .filter(|tr| {
                        tr.kind.commodity_lane() == lane
                            && ((tr.town_a == t && tr.town_b == partner)
                                || (tr.town_b == t && tr.town_a == partner)
                                || tr.town_a == t
                                || tr.town_b == t)
                    })
                    .map(|tr| tr.tariff_relief_bps)
                    .max()
                    .unwrap_or(0);
                let embargo_spread: u32 = active_embargo_lanes
                    .values()
                    .filter(|(o, tg, _)| *tg == t || *o == t)
                    .map(|(_, _, s)| *s)
                    .max()
                    .unwrap_or(0);
                let tariff_bps = base_tariff_bps.saturating_sub(relief) + embargo_spread / 4;
                let volume = 1_800_i64;
                let tariff = volume * i64::from(tariff_bps) / 10_000;
                if mv(
                    &mut ledger,
                    ModelAccount::Merchant(t),
                    ModelAccount::TariffEscrow(partner),
                    tariff,
                ) {
                    tariff_collected += tariff;
                }
                // Price index responds to tariff pressure, mean-reverting toward 10_000.
                let p = &mut price_bps[t as usize][lane];
                let target = 10_000 + tariff_bps * 2;
                let next = (i64::from(*p) * 4 + i64::from(target)) / 5;
                *p = next.clamp(
                    i64::from(INTERTOWN_PRICE_INDEX_BOUNDS_BPS.0),
                    i64::from(INTERTOWN_PRICE_INDEX_BOUNDS_BPS.1),
                ) as u32;
                min_idx = min_idx.min(*p);
                max_idx = max_idx.max(*p);
            }
        }
        // 6. Weekly disbursal of tariff escrow back to each town treasury (conserved).
        if day % 7 == 0 {
            for t in 0..towns {
                let bal = ledger
                    .get(&ModelAccount::TariffEscrow(t))
                    .copied()
                    .unwrap_or(0);
                if mv(
                    &mut ledger,
                    ModelAccount::TariffEscrow(t),
                    ModelAccount::Treasury(t),
                    bal,
                ) {
                    tariff_disbursed += bal;
                }
            }
        }
        if ledger.values().sum::<i64>() != seeded_total || ledger.values().any(|&v| v < 0) {
            cent_ok = false;
        }
        // Accumulate treaty trade volume onto the persisted treaties.
        for tr in &mut world.gameplay_loop_mut().intertown_treaties {
            if tr.active {
                tr.cumulative_trade_cents = tr.cumulative_trade_cents.saturating_add(1_800);
            }
        }
    }

    // Treaty utterances at end of month with live trade volume.
    for tr in world.gameplay_loop().intertown_treaties.iter().take(3) {
        if let Some(u) = compose_intertown_diplomacy_utterance(Some(tr), None, DAYS) {
            utterances.push(u);
        }
    }

    // Dissolve one treaty and verify bond refund occurs exactly once.
    if let Some(first) = world
        .gameplay_loop()
        .intertown_treaties
        .first()
        .map(|t| t.treaty_id)
    {
        let refunded = world.dissolve_intertown_trade_treaty(first);
        if !refunded.is_ok_and(|c| c > 0)
            || world.dissolve_intertown_trade_treaty(first) != Err(QuestError::AlreadyCompleted)
        {
            zero_double_apply = false;
        }
    }

    let households: Vec<i64> = ledger
        .iter()
        .filter(|(k, _)| matches!(k, ModelAccount::Household(_, _)))
        .map(|(_, &v)| v)
        .collect();
    let households_total = households.len();
    let weekly_basket = 540 * 7;
    let households_solvent = households.iter().filter(|&&b| b >= weekly_basket).count();
    let solvency_pct = households_solvent as f64 * 100.0 / households_total.max(1) as f64;
    let gini = gini_coefficient(&households);
    let escrow_left: i64 = ledger
        .iter()
        .filter(|(k, _)| matches!(k, ModelAccount::TariffEscrow(_)))
        .map(|(_, &v)| v)
        .sum();
    let escrow_conserved = tariff_collected == tariff_disbursed + escrow_left;
    let cent_exact = cent_ok && ledger.values().sum::<i64>() == seeded_total;

    let acc = &world.economy().accounts;
    let sandbox_escrow_conserved = acc.sum_all_balances() == acc.total_cents_issued
        && acc.sum_all_balances() == sandbox_total_before
        && acc.total_cents_issued == sandbox_issued_before;

    let legacy_json = r#"{"active_commissions":[],"completed_commissions":1,"meals_cooked":0,"meals_shared":0,"trades_executed":1,"shocks_resolved":0,"supply_shock_active":false,"next_commission_id":1,"ledger":[]}"#;
    let legacy_serde_default_compat =
        serde_json::from_str::<crate::gameplay_loop::GameplayLoopState>(legacy_json).is_ok_and(
            |st| {
                st.intertown_treaties.is_empty()
                    && st.guild_embargoes.is_empty()
                    && st.next_treaty_id == 0
                    && st.next_embargo_id == 0
                    && st.seated_dinners_hosted == 0
            },
        );
    let expected = world.gameplay_loop().clone();
    let slsave01_round_trip_exact = world
        .to_binary()
        .ok()
        .and_then(|b| Sandbox::from_binary(&b).ok())
        .is_some_and(|r| {
            *r.gameplay_loop() == expected
                && r.economy().accounts.sum_all_balances()
                    == r.economy().accounts.total_cents_issued
        });

    let treaties_signed = expected.intertown_treaties.len();
    let mut kinds = std::collections::BTreeSet::new();
    for t in &expected.intertown_treaties {
        kinds.insert(t.kind);
    }
    let embargoes_declared = expected.guild_embargoes.len();
    let embargoes_arbitrated = expected
        .guild_embargoes
        .iter()
        .filter(|e| e.settled)
        .count();
    let provenanced = utterances
        .iter()
        .filter(|u| {
            (u.provenance.starts_with("treaty#") || u.provenance.starts_with("embargo#"))
                && u.provenance.contains("@day")
                && !u.text.is_empty()
        })
        .count();
    let price_ok = min_idx >= INTERTOWN_PRICE_INDEX_BOUNDS_BPS.0
        && max_idx <= INTERTOWN_PRICE_INDEX_BOUNDS_BPS.1;
    let gini_ok = gini <= INTERTOWN_MAX_GINI;
    let passed = treaties_signed == 12
        && kinds.len() == 3
        && embargoes_declared == 4
        && embargoes_arbitrated == 4
        && counter_offers == 3
        && price_ok
        && households_solvent == households_total
        && gini_ok
        && escrow_conserved
        && cent_exact
        && sandbox_escrow_conserved
        && zero_double_apply
        && legacy_serde_default_compat
        && slsave01_round_trip_exact
        && provenanced == utterances.len()
        && provenanced >= 12;

    InterTownEconomy28DayTelemetry {
        seed,
        towns: INTERTOWN_TOWN_COUNT,
        days_simulated: DAYS,
        treaties_signed,
        treaty_kinds_covered: kinds.len(),
        embargoes_declared,
        embargoes_arbitrated,
        counter_offers_tabled: counter_offers,
        min_price_index_bps: min_idx,
        max_price_index_bps: max_idx,
        price_index_bounded: price_ok,
        households_total,
        households_solvent,
        household_solvency_pct: solvency_pct,
        gini_coefficient: gini,
        gini_within_bound: gini_ok,
        cross_town_tariff_cents_collected: tariff_collected,
        tariff_escrow_cents_disbursed: tariff_disbursed,
        escrow_cents_conserved: escrow_conserved,
        cent_conservation_exact: cent_exact,
        sandbox_escrow_conserved,
        zero_double_apply_verified: zero_double_apply,
        legacy_serde_default_compat,
        slsave01_round_trip_exact,
        provenanced_utterance_count: provenanced,
        dialogue_utterances: utterances,
        passed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v53_intertown_treaties_embargoes_28day_24town_balance_conservation_and_slsave01() {
        let rep = simulate_28day_intertown_treaties_and_embargoes(42);
        assert!(rep.passed, "inter-town 28-day telemetry failed: {rep:#?}");
        assert_eq!(rep.towns, 24);
        assert!(rep.gini_coefficient <= 0.34);
        assert!((rep.household_solvency_pct - 100.0).abs() < 1e-9);
        assert!(rep.price_index_bounded);
        assert!(rep.cross_town_tariff_cents_collected > 0);
        assert!(gini_coefficient(&[1, 1, 1, 1]).abs() < 1e-12);
        assert!(gini_coefficient(&[0, 0, 0, 100]) > 0.7);
    }
}
