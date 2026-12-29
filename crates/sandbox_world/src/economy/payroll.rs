//! A one-hour post promises a rate at clock-in. Ring-fence those cents so
//! freight, another hire or a change of controller cannot spend them.
//! An interrupted order returns each leg to its source, including any
//! operating credit. The worker's wallet only changes on completion.
use super::{AccountId, AccountLedger, EconomyError, FacilityRole, Sandbox};
use serde::{Deserialize, Serialize};
use worldgen::Point;

impl FacilityRole {
    pub(crate) const fn payroll_account(self, site: Point) -> AccountId {
        if self.is_municipal_employer() {
            AccountId::Municipality
        } else {
            AccountId::Business(site)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct WageHold {
    worker: u64,
    pub cents: i64,
    credit: i64,
}

impl Sandbox {
    pub(crate) fn quote_hour(
        &self,
        site: Point,
        role: FacilityRole,
        worker: u64,
    ) -> Option<WageHold> {
        let cents = self.hourly_rate_cents(site, role);
        let payer = role.payroll_account(site);
        let ledger = &self.economy.accounts;
        let credit = cents.saturating_sub(ledger.balance(payer)).max(0);
        let quote = WageHold {
            worker,
            cents,
            credit,
        };
        quote.can_fund(ledger, payer).then_some(quote)
    }
}

impl WageHold {
    fn account(self) -> AccountId {
        AccountId::Payroll(self.worker)
    }

    fn can_fund(self, ledger: &AccountLedger, payer: AccountId) -> bool {
        self.cents > 0
            && (0..=self.cents).contains(&self.credit)
            && ledger.balance(self.account()) == 0
            && ledger.balance(payer) >= self.cents - self.credit
            && ledger.balance(AccountId::BankReserve) >= self.credit
            && ledger
                .balance(AccountId::for_agent(self.worker))
                .checked_add(self.cents)
                .is_some()
    }

    pub(crate) fn reserve(self, ledger: &mut AccountLedger, payer: AccountId) -> bool {
        if !self.can_fund(ledger, payer) {
            return false;
        }
        // The two source accounts are distinct and both balances were
        // checked before either debit. The destination starts empty.
        if self.credit < self.cents {
            ledger
                .transfer(payer, self.account(), self.cents - self.credit)
                .expect("covered payroll");
        }
        if self.credit > 0 {
            ledger
                .transfer(AccountId::BankReserve, self.account(), self.credit)
                .expect("covered credit");
        }
        true
    }

    pub(crate) fn held_for(self, ledger: &AccountLedger, worker: u64) -> bool {
        worker == self.worker
            && self.cents > 0
            && (0..=self.cents).contains(&self.credit)
            && ledger.balance(self.account()) == self.cents
    }

    pub(crate) fn cancel(self, ledger: &mut AccountLedger, payer: AccountId) {
        if !self.held_for(ledger, self.worker) {
            return;
        }
        if self.credit > 0 {
            ledger
                .transfer(self.account(), AccountId::BankReserve, self.credit)
                .expect("return credit");
        }
        if self.credit < self.cents {
            ledger
                .transfer(self.account(), payer, self.cents - self.credit)
                .expect("return payroll");
        }
        ledger.balances.remove(&self.account());
    }

    pub(super) fn pay(self, ledger: &mut AccountLedger, worker: u64) -> Result<(), EconomyError> {
        if !self.held_for(ledger, worker) {
            return Err(EconomyError::InvalidAmount);
        }
        ledger.transfer(self.account(), AccountId::for_agent(worker), self.cents)?;
        ledger.balances.remove(&self.account());
        Ok(())
    }
}
