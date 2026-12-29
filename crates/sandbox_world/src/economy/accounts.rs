//! Closed-loop `i64` integer-cent accounts wired to `BankBranch`, WorkShift payroll,
//! per-agent wallets, retail shopping, contracts, and bounded `[50%, 200%]` dynamic pricing.

#![warn(clippy::unwrap_used)]

use crate::stock::ItemKind;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use worldgen::Point;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum AccountId {
    Player,
    Household(u64),
    Business(Point),
    Municipality,
    BankReserve,
    /// Personal wallet keyed by `AgentWarm::stable_id` (appended after `BankReserve`
    /// to preserve existing `SLSAVE01` binary discriminants).
    Agent(u64),
    /// Pay already covered for a single worker, before completion.
    Payroll(u64),
}

impl AccountId {
    /// Resolve an agent's stable ID to its wallet account (`0` is always `Player`).
    pub const fn for_agent(stable_id: u64) -> Self {
        if stable_id == 0 {
            Self::Player
        } else {
            Self::Agent(stable_id)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EconomyError {
    InvalidAmount,
    InsufficientFunds,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AccountLedger {
    pub balances: BTreeMap<AccountId, i64>,
    pub total_cents_issued: i64,
    pub total_transfers: u64,
    pub bank_deposits: BTreeMap<(Point, AccountId), i64>,
}

impl AccountLedger {
    pub fn balance(&self, id: AccountId) -> i64 {
        self.balances.get(&id).copied().unwrap_or(0)
    }

    pub fn sum_all_balances(&self) -> i64 {
        self.balances.values().copied().sum()
    }

    pub fn seed_account(&mut self, id: AccountId, cents: i64) {
        if cents <= 0 {
            return;
        }
        *self.balances.entry(id).or_default() += cents;
        self.total_cents_issued += cents;
    }

    /// Seed `id` with `default_cents` only if it does not already exist in the ledger.
    pub fn ensure_account(&mut self, id: AccountId, default_cents: i64) {
        if !self.balances.contains_key(&id) && default_cents > 0 {
            self.seed_account(id, default_cents);
        }
    }

    pub fn transfer(
        &mut self,
        from: AccountId,
        to: AccountId,
        cents: i64,
    ) -> Result<(), EconomyError> {
        if cents <= 0 {
            return Err(EconomyError::InvalidAmount);
        }
        if from == to {
            return Ok(());
        }
        let bal = self.balance(from);
        if bal < cents {
            return Err(EconomyError::InsufficientFunds);
        }
        let to_bal = self.balance(to);
        if to_bal.checked_add(cents).is_none() {
            return Err(EconomyError::InvalidAmount);
        }
        *self.balances.entry(from).or_default() -= cents;
        *self.balances.entry(to).or_default() += cents;
        self.total_transfers = self.total_transfers.saturating_add(1);
        Ok(())
    }

    /// Zero-sum transfer that draws an operating liquidity advance from `AccountId::BankReserve`
    /// when a `Business` or `Municipality` is temporarily short on cash (never mints new cents).
    pub fn transfer_with_reserve_credit(
        &mut self,
        from: AccountId,
        to: AccountId,
        cents: i64,
    ) -> Result<(), EconomyError> {
        if cents <= 0 {
            return Err(EconomyError::InvalidAmount);
        }
        if from == to {
            return Ok(());
        }
        let bal = self.balance(from);
        if bal >= cents {
            return self.transfer(from, to, cents);
        }
        if matches!(from, AccountId::Business(_) | AccountId::Municipality) {
            let deficit = cents - bal;
            if self.balance(AccountId::BankReserve) >= deficit {
                self.transfer(AccountId::BankReserve, from, deficit)?;
                return self.transfer(from, to, cents);
            }
        }
        Err(EconomyError::InsufficientFunds)
    }

    pub fn bank_deposit(
        &mut self,
        branch: Point,
        owner: AccountId,
        cents: i64,
    ) -> Result<(), EconomyError> {
        self.transfer(owner, AccountId::BankReserve, cents)?;
        *self.bank_deposits.entry((branch, owner)).or_default() += cents;
        Ok(())
    }

    pub fn bank_withdraw(
        &mut self,
        branch: Point,
        owner: AccountId,
        cents: i64,
    ) -> Result<(), EconomyError> {
        let deposited = self
            .bank_deposits
            .get(&(branch, owner))
            .copied()
            .unwrap_or(0);
        if cents <= 0 || deposited < cents {
            return Err(EconomyError::InsufficientFunds);
        }
        self.transfer(AccountId::BankReserve, owner, cents)?;
        if let Some(d) = self.bank_deposits.get_mut(&(branch, owner)) {
            *d -= cents;
        }
        Ok(())
    }

    pub fn pay_payroll(&mut self, employer: AccountId, wages: &[(AccountId, i64)]) -> usize {
        let mut paid = 0usize;
        for &(worker, amount) in wages {
            if amount > 0 && self.transfer(employer, worker, amount).is_ok() {
                paid += 1;
            }
        }
        paid
    }
}

pub const fn base_price_cents(item: ItemKind) -> i64 {
    use ItemKind::*;
    match item {
        DepositSlip | BlankPaper => 15,
        Pencil | ReadingGuide => 60,
        AdmissionTicket | Popcorn => 450,
        Bread | Apple | Egg | Orange | SaladGreens | Mushrooms => 180,
        Beans | Tea | Soap | Toothbrush => 240,
        Ham | Bacon | OrangeJuice | BrewedCoffee | ConvenienceSandwich => 380,
        PreparedBreakfast | Milk => 420,
        Meat => 850,
        Preserves | CoffeeGrounds => 520,
        Bandage | Antiseptic => 450,
        Cloth | Notebook | Spool | Nails | Clay | WaterMeasure | UnfiredMug | Igniter => 320,
        CoinRoll => 500,
        StonewareMug | GlazedBowl | EarthenwareJug | CeramicPlate => 650,
        LocalNewspaper | DailyNewspaper | Magazine | Paperback | PictureBook => 350,
        PhotoBook | ReferenceBook | VideoCassette | SnowGlobe | MusicDisc => 950,
        PortableCdPlayer | GamingHandheld => 4_500,
        MokaPot => 2_200,
        Wrench | Basketball => 1_400,
        Timber | RoughBoard | Board | Fiber | FruitMash | FilmCan => 750,
        CornGrain | SoybeanMeal | PelletedFeed | CrudeSoyOil | Manure => 480,
        SteelStock | SteelBlank | TurnedSleeve | BearingSleeve => 1_250,
        FishFillet => 720,
        PastaPack => 290,
        CraftSoda => 260,
        PastryBox => 480,
        OliveOil => 890,
        ColdMedicine => 650,
        Shampoo => 540,
        Detergent => 620,
        WinterCoat => 4_800,
        RainBoots => 2_600,
        Umbrella => 1_450,
        BedLinens => 2_900,
        LightBulb => 340,
        BatteryPack => 580,
        CastIronPan => 2_800,
        CutFlowers => 950,
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DynamicPriceTable {
    /// Market price multiplier in basis points (`10_000` = 100%, clamped `[5_000, 20_000]`).
    pub multipliers_bps: FxHashMap<(Point, ItemKind), u16>,
}

impl DynamicPriceTable {
    pub const MIN_BPS: u16 = 5_000;
    pub const BASE_BPS: u16 = 10_000;
    pub const MAX_BPS: u16 = 20_000;

    pub fn price_cents(&self, site: Point, item: ItemKind) -> i64 {
        let base = base_price_cents(item);
        let bps = self
            .multipliers_bps
            .get(&(site, item))
            .copied()
            .unwrap_or(Self::BASE_BPS);
        let clamped = bps.clamp(Self::MIN_BPS, Self::MAX_BPS);
        (base * i64::from(clamped) / 10_000).max(1)
    }

    pub fn multiplier_bps(&self, site: Point, item: ItemKind) -> u16 {
        self.multipliers_bps
            .get(&(site, item))
            .copied()
            .unwrap_or(Self::BASE_BPS)
            .clamp(Self::MIN_BPS, Self::MAX_BPS)
    }

    /// Mean active price multiplier (`bps`) across all items tracked at `site`.
    pub fn average_multiplier_bps_at(&self, site: Point) -> u16 {
        let mut sum = 0u64;
        let mut count = 0u64;
        for (&(pt, _), &bps) in &self.multipliers_bps {
            if pt == site {
                sum += u64::from(bps.clamp(Self::MIN_BPS, Self::MAX_BPS));
                count += 1;
            }
        }
        sum.checked_div(count).map_or(Self::BASE_BPS, |avg| {
            avg.clamp(u64::from(Self::MIN_BPS), u64::from(Self::MAX_BPS)) as u16
        })
    }

    pub fn update_from_stock_ratio(
        &mut self,
        site: Point,
        item: ItemKind,
        current_qty: u16,
        target_qty: u16,
    ) {
        let target = target_qty.max(1);
        let bps = if current_qty == 0 {
            Self::MAX_BPS
        } else if current_qty < target {
            let deficit_pct = ((u32::from(target - current_qty)) * 10_000) / u32::from(target);
            (10_000 + deficit_pct).min(u32::from(Self::MAX_BPS)) as u16
        } else if current_qty > target * 2 {
            7_500
        } else {
            Self::BASE_BPS
        };
        self.multipliers_bps.insert((site, item), bps);
    }

    /// Update dynamic price multiplier combining shelf stock ratio, rolling 7-day stockouts,
    /// patron visit velocity, and macro regional price pressure (`regional_bps`, `10_000 = 1.0x`),
    /// strictly bounded within `[50%, 200%]` (`[5_000, 20_000]`).
    #[allow(clippy::too_many_arguments)]
    pub fn update_from_demand_and_stock(
        &mut self,
        site: Point,
        item: ItemKind,
        current_qty: u16,
        target_qty: u16,
        stockouts_7d: u32,
        visits_7d: u32,
        regional_bps: u16,
    ) {
        let target = target_qty.max(1);
        let base_stock_bps: i32 = if current_qty == 0 {
            i32::from(Self::MAX_BPS)
        } else if current_qty < target {
            let deficit_pct = ((u32::from(target - current_qty)) * 10_000) / u32::from(target);
            (10_000 + deficit_pct).min(u32::from(Self::MAX_BPS)) as i32
        } else if current_qty > target.saturating_mul(2) {
            7_500
        } else {
            i32::from(Self::BASE_BPS)
        };
        let stockout_surge = (stockouts_7d.saturating_mul(400)).min(3_500) as i32;
        let visit_pressure = if visits_7d > 28 {
            ((visits_7d - 28).saturating_mul(50)).min(1_500) as i32
        } else if current_qty > target.saturating_mul(2) && stockouts_7d == 0 && visits_7d < 8 {
            -1_500
        } else {
            0
        };
        let macro_delta = i32::from(regional_bps.clamp(Self::MIN_BPS, Self::MAX_BPS)) - 10_000;
        let combined = (base_stock_bps + stockout_surge + visit_pressure + macro_delta / 2)
            .clamp(i32::from(Self::MIN_BPS), i32::from(Self::MAX_BPS))
            as u16;
        self.multipliers_bps.insert((site, item), combined);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_wallet_accounts_preserve_zero_sum_and_player_mapping() {
        assert_eq!(AccountId::for_agent(0), AccountId::Player);
        assert_eq!(AccountId::for_agent(42), AccountId::Agent(42));

        let mut ledger = AccountLedger::default();
        let biz = AccountId::Business(Point::new(10, 20));
        let worker = AccountId::Agent(101);
        let hh = AccountId::Household(7);
        ledger.seed_account(AccountId::BankReserve, 500_000);
        ledger.seed_account(biz, 20_000);
        ledger.seed_account(hh, 10_000);
        ledger.ensure_account(worker, 1_500);
        ledger.ensure_account(worker, 9_999); // idempotent
        assert_eq!(ledger.balance(worker), 1_500);

        let issued = ledger.total_cents_issued;
        assert_eq!(ledger.sum_all_balances(), issued);

        assert!(ledger.transfer(biz, worker, 9_600).is_ok());
        assert_eq!(ledger.balance(worker), 11_100);
        assert!(ledger.transfer(worker, hh, 3_000).is_ok());
        // Reserve-backed operating credit stays strictly zero-sum.
        assert!(
            ledger
                .transfer_with_reserve_credit(biz, worker, 25_000)
                .is_ok()
        );
        assert_eq!(ledger.sum_all_balances(), issued);
        assert_eq!(ledger.total_cents_issued, issued);
        assert!(ledger.balance(AccountId::BankReserve) < 500_000);
    }

    #[test]
    fn dynamic_price_table_demand_and_stock_stays_within_50_to_200_pct() {
        let mut prices = DynamicPriceTable::default();
        let shop = Point::new(5, 5);
        prices.update_from_demand_and_stock(shop, ItemKind::Bread, 0, 20, 12, 80, 14_000);
        assert_eq!(
            prices.multiplier_bps(shop, ItemKind::Bread),
            DynamicPriceTable::MAX_BPS
        );
        assert_eq!(
            prices.price_cents(shop, ItemKind::Bread),
            base_price_cents(ItemKind::Bread) * 2
        );

        prices.update_from_demand_and_stock(shop, ItemKind::Bread, 100, 10, 0, 0, 5_000);
        assert!(prices.multiplier_bps(shop, ItemKind::Bread) >= DynamicPriceTable::MIN_BPS);
        assert!(prices.multiplier_bps(shop, ItemKind::Bread) <= 7_500);
    }
}
