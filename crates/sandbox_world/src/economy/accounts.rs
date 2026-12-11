//! Closed-loop `i64` integer-cent accounts wired to `BankBranch`, payroll,
//! retail shopping, contracts, and bounded `[50%, 200%]` dynamic pricing.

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
        *self.balances.entry(from).or_default() -= cents;
        *self.balances.entry(to).or_default() += cents;
        self.total_transfers = self.total_transfers.saturating_add(1);
        Ok(())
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
}
