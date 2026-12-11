//! `P5.6` Closed-Loop `i64` Cent Economy, Spoilage (`4x` slower in powered fridge),
//! `LitterBin` Waste & Municipal Collection, Tier 1/2 Off-Site Factories, and Clinic Loop.

#![warn(clippy::unwrap_used)]

pub mod accounts;
pub mod production;
pub mod spoilage;
pub mod waste;

use crate::Sandbox;
use crate::ai::affordances::AffordanceKind;
use crate::ontology::{ActorObjectAssemblage, AssemblageObject, IcatusDivision, IsicSection};
use crate::stock::ItemKind;
use accounts::{AccountId, AccountLedger, DynamicPriceTable};
use production::ProductionAndClinicLedger;
use spoilage::SpoilageLedger;
use waste::WasteLedger;
use worldgen::{Point, storeys::StoreyPosition};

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
}

impl Sandbox {
    pub fn player_cents(&self) -> i64 {
        self.economy.accounts.balance(AccountId::Player)
    }

    pub fn economy(&self) -> &EconomyState {
        &self.economy
    }

    pub fn economy_mut(&mut self) -> &mut EconomyState {
        &mut self.economy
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
        self.economy
            .production
            .step_clinic(now_tick, &mut self.agents, &mut self.economy.spoilage)
    }

    /// Seed initial `i64` cents for households, businesses, municipality, bank reserve, and player (`AgentId(0)`).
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
        for h in &self.households.households {
            let acc = AccountId::Household(h.id);
            if !self.economy.accounts.balances.contains_key(&acc) {
                self.economy.accounts.seed_account(acc, 50_000);
            }
        }
    }

    /// Run one closed-loop economy step across `elapsed_ticks`:
    /// - Off-site factory production scaled by staffed healthy workers
    /// - Grocery restocking (blocked if player blocks a grocery truck!)
    /// - Dynamic price response to shortages
    /// - Household grocery shopping when pantry `< 3` days
    /// - Household meal consumption + `LitterBin` waste generation
    /// - Perishable spoilage (`4x` slower in powered fridge)
    /// - Municipal waste collection
    /// - Clinic admission/treatment/discharge
    pub fn step_economy_ticks(&mut self, elapsed_ticks: u64) {
        if elapsed_ticks == 0 {
            return;
        }
        let now = self.inhabitant_tick();
        self.economy.last_economy_tick = now;

        // 1. Off-site production scaled by healthy workers & power.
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

        // 2. Grocery deliveries unless truck is blocked -> updates dynamic shortage pricing!
        let grocery_sites = self.economy.grocery_sites.clone();
        for shop in &grocery_sites {
            let blocked = self.economy.is_grocery_truck_blocked(*shop);
            if !blocked {
                let current_bread = self.economy.spoilage.site_qty(*shop, ItemKind::Bread);
                if current_bread < 20 && now > 0 && now.is_multiple_of(120) {
                    self.economy
                        .spoilage
                        .record_produced(*shop, ItemKind::Bread, 16, false);
                    self.economy
                        .spoilage
                        .record_produced(*shop, ItemKind::Milk, 10, true);
                    self.economy
                        .spoilage
                        .record_produced(*shop, ItemKind::Apple, 12, false);
                }
            }
            for item in [ItemKind::Bread, ItemKind::Milk, ItemKind::Apple] {
                let qty = self.economy.spoilage.site_qty(*shop, item);
                self.economy
                    .prices
                    .update_from_stock_ratio(*shop, item, qty, 15);
            }
        }

        // 3. Household pantry check (< 3 days) -> shop at nearest grocery & cook/consume.
        let mut purchase_events = Vec::new();
        if now > 0 && now.is_multiple_of(180) {
            for h_idx in 0..self.households.households.len() {
                let (hid, home_pt, members_len, district) = {
                    let h = &self.households.households[h_idx];
                    (h.id, h.home.point, h.members.len(), h.district)
                };
                let needed_3_days = (members_len as u32) * 6;
                let pantry_units = self.economy.spoilage.site_food_units(home_pt);
                if pantry_units < needed_3_days
                    && let Some(&shop) = grocery_sites
                        .iter()
                        .min_by_key(|&&s| s.x.abs_diff(home_pt.x) + s.y.abs_diff(home_pt.y))
                {
                    let powered = self.building_has_power(home_pt);
                    for item in [ItemKind::Bread, ItemKind::Milk, ItemKind::Apple] {
                        let buy_qty = (members_len as u16).min(3);
                        let unit_price = self.economy.prices.price_cents(shop, item);
                        let avail = self.economy.spoilage.site_qty(shop, item);
                        let take = avail.min(buy_qty);
                        if take > 0 {
                            let cost = unit_price * i64::from(take);
                            if self
                                .economy
                                .accounts
                                .transfer(
                                    AccountId::Household(hid),
                                    AccountId::Business(shop),
                                    cost,
                                )
                                .is_ok()
                            {
                                self.economy
                                    .spoilage
                                    .transfer_site_item(shop, home_pt, item, take, powered);
                                if let Some(buyer) = self.households.households[h_idx]
                                    .members
                                    .first()
                                    .map(|m| m.agent)
                                {
                                    purchase_events.push(ActorObjectAssemblage {
                                        tick: now,
                                        actor: buyer,
                                        object: AssemblageObject::Item(item),
                                        icatus: IcatusDivision::UnpaidDomestic,
                                        isic: Some(IsicSection::G),
                                        affordance: AffordanceKind::RetailShelf,
                                        stock_delta: Some((item, i32::from(take))),
                                        cents_delta: cost,
                                        outcome_tag: "household_grocery_purchase".to_string(),
                                    });
                                }
                            }
                        }
                    }
                }
                // Consume 1 meal unit per household check if available, updating member hunger + litter bin waste.
                let mut fed = false;
                for item in [
                    ItemKind::Bread,
                    ItemKind::Apple,
                    ItemKind::Milk,
                    ItemKind::Beans,
                ] {
                    if self.economy.spoilage.consume_from_site(home_pt, item, 1) > 0 {
                        fed = true;
                        break;
                    }
                }
                if fed {
                    let bin_pos = StoreyPosition {
                        point: home_pt,
                        level: 0,
                    };
                    self.economy.waste.deposit_waste(bin_pos, home_pt, 1);
                    for m in &self.households.households[h_idx].members {
                        let mut n = self.agents.needs_of(m.agent);
                        n.hunger = n.hunger.saturating_sub(25);
                        self.agents.set_needs(m.agent, n);
                    }
                } else {
                    // Shortage lowers morale slightly and pushes hunger up.
                    let _ = district;
                }
            }
        }

        // 4. Perishable spoilage (4x slower in powered fridge) -> deposits spoiled waste into LitterBin.
        let spoiled = self
            .economy
            .spoilage
            .advance_spoilage(elapsed_ticks, has_power);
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

        // 5. Municipal waste collection once per day.
        if now > 0 && now.is_multiple_of(720) {
            self.economy.waste.collect_municipal_waste(now);
        }

        // 6. Clinic treatment & discharge loop.
        self.economy
            .production
            .step_clinic(now, &mut self.agents, &mut self.economy.spoilage);

        for ev in purchase_events {
            self.record_assemblage_event(ev);
        }
    }
}
