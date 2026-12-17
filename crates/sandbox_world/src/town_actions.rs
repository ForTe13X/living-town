//! Playable market actions use the current storey, physical inventory and actual residents.
//! Keep the synthetic economy probe and its restocking rules out of ordinary inputs.
use crate::{
    Sandbox,
    economy::accounts::AccountId,
    gameplay_loop::DailyLedgerEntry,
    inhabitants::{MealReply, Resident},
    stock::{ItemKind, StockContainer},
};
use worldgen::{Point, RoomKind, storeys::StoreyPosition};

impl Sandbox {
    /// The shelf, wallet and ledger change together, once per accepted input.
    pub fn buy_nearby_bread(&mut self) -> Result<i64, &'static str> {
        self.buy_displayed_bread(None).map(|(_, price)| price)
    }

    /// The controls and purchase share the same test for reachable stock.
    pub fn displayed_bread(&self, fixture: Option<StoreyPosition>) -> Option<StockContainer> {
        self.stock_within_reach().into_iter().find(|bin| {
            fixture.is_none_or(|at| at == bin.at)
                && bin.at.level == self.player_level()
                && bin.room == RoomKind::Retail
                && bin
                    .stacks
                    .iter()
                    .any(|s| s.item == ItemKind::Bread && s.quantity > 0)
        })
    }

    /// The inventory specifies a particular fixture. Never redirect an empty
    /// or inaccessible selection to another shelf in the same aisle.
    pub fn buy_displayed_bread(
        &mut self,
        fixture: Option<StoreyPosition>,
    ) -> Result<(StockContainer, i64), &'static str> {
        let shop = self
            .active_building_plan()
            .ok_or("Enter a shop to buy bread.")?
            .id;
        let bread = ItemKind::Bread;
        let bin = self
            .displayed_bread(fixture)
            .ok_or("Stand beside a stocked bread display.")?;
        let price = self.economy.prices.price_cents(shop, bread);
        let merchant = AccountId::Business(shop);
        let cash = self.player_cents();
        let accounts = &mut self.economy.accounts;
        let old_store = accounts.balances.get(&merchant).copied();
        let transfers = accounts.total_transfers;
        old_store
            .unwrap_or_default()
            .checked_add(price)
            .ok_or("Merchant account is full.")?;
        accounts
            .transfer(AccountId::Player, merchant, price)
            .map_err(|_| "Insufficient funds.")?;
        if !self.take_item(bin.at, bread) {
            // take_item can still reject a busy player, a full pocket or a reserved unit.
            let accounts = &mut self.economy.accounts;
            accounts.balances.insert(AccountId::Player, cash);
            if let Some(balance) = old_store {
                accounts.balances.insert(merchant, balance);
            } else {
                accounts.balances.remove(&merchant);
            }
            accounts.total_transfers = transfers;
            return Err("Unable to take this loaf. Check your hands and inventory.");
        }
        self.sync_player_to_agent();
        self.gameplay_loop.trades_executed = self.gameplay_loop.trades_executed.saturating_add(1);
        self.record_counter_action(
            format!("Bought bread for ${:.2}", price as f64 / 100.0),
            -price,
        );
        Ok((bin, price))
    }

    /// Deterministic first choice for a new conversation. Once addressed, a
    /// resident remains the addressee even when someone hungrier walks up.
    pub fn bread_neighbors(&self) -> Vec<Resident> {
        let here = self.player();
        let mut people = self.inhabitants();
        people.retain(|r| {
            r.at.level == self.player_level()
                && r.at
                    .point
                    .x
                    .abs_diff(here.x)
                    .saturating_add(r.at.point.y.abs_diff(here.y))
                    == 1
        });
        people.sort_unstable_by_key(|r| (std::cmp::Reverse(r.hunger), r.id));
        people
    }

    /// The snapshot identifies the actual speaker, including on refusal.
    /// No probing the other neighbors after an address, failure or reply.
    pub fn offer_carried_bread(
        &mut self,
        addressee: Option<u64>,
    ) -> Result<(Resident, MealReply), &'static str> {
        if !self
            .inventory()
            .iter()
            .any(|s| s.item == ItemKind::Bread && s.quantity > 0)
        {
            return Err("Carry a loaf before offering bread.");
        }
        let resident = self
            .bread_neighbors()
            .into_iter()
            .find(|r| addressee.is_none_or(|id| r.id == id))
            .ok_or(if addressee.is_some() {
                "They moved away. Choose another neighbor."
            } else {
                "Stand beside a resident to offer bread."
            })?;
        let reply = self
            .try_offer_meal(resident.id, ItemKind::Bread)
            .ok_or("Unable to pass the loaf. Check your reach and free your hands.")?;
        if reply == MealReply::Accepted {
            self.gameplay_loop.meals_shared = self.gameplay_loop.meals_shared.saturating_add(1);
            self.record_counter_action(format!("Shared bread with {}", resident.name), 0);
        }
        Ok((resident, reply))
    }

    /// Compatibility for callers that only need confirmation of a transfer.
    pub fn share_carried_bread(&mut self) -> Result<String, &'static str> {
        match self.offer_carried_bread(None)? {
            (recipient, MealReply::Accepted) => Ok(recipient.name),
            (_, MealReply::Full) => Err("They are full. You kept the bread."),
            (_, MealReply::AlreadyServed) => Err("They already have food. You kept the bread."),
        }
    }

    /// Relief is only available at a reachable counter with a blocked delivery.
    pub fn nearby_blocked_grocer(&self) -> Option<Point> {
        let shop = self.active_building_plan()?.id;
        (self.activity().is_free()
            && self.economy.grocery_sites.contains(&shop)
            && self.economy.is_grocery_truck_blocked(shop)
            && self
                .stock_within_reach()
                .iter()
                .any(|bin| bin.room == RoomKind::Retail))
        .then_some(shop)
    }

    /// Clearing a real roadblock lets the scheduled economy resume. It does
    /// not manufacture a delivery, a subsidy or inventory for the shop.
    pub fn reopen_nearby_delivery(&mut self) -> Result<(), &'static str> {
        let shop = self
            .nearby_blocked_grocer()
            .ok_or("Visit a grocery counter with a blocked delivery.")?;
        self.economy.block_grocery_truck(shop, false);
        self.gameplay_loop.supply_shock_active = !self.economy.blocked_grocery_trucks.is_empty();
        self.record_counter_action("Reopened grocery route. Awaiting delivery.".into(), 0);
        Ok(())
    }

    fn record_counter_action(&mut self, action: String, cents_delta: i64) {
        self.gameplay_loop.push_ledger(DailyLedgerEntry {
            day: u32::from(self.world_clock().day_of_year),
            tick: self.inhabitant_tick(),
            action,
            cents_delta,
            reputation_delta: 0,
            hunger_delta: 0,
            morale_delta: 0,
            shock_active: self.gameplay_loop.supply_shock_active,
        });
    }
}
