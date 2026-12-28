//! A shop can fill an order for a distant home even when no family member
//! can walk there. The same queue drives duration, road closures, staffing
//! and save continuation for household and wholesale deliveries.
//!
//! Stock stays at the supplier until handover. A dispatch is a request,
//! with a locked unit price. Other sales, spoilage, a move or a change in
//! funds can reduce or cancel the delivery. No phantom business is opened
//! at the home and retail orders never draw on the bank reserve.
use super::*;
use production::HomeDelivery;
use rustc_hash::{FxHashMap, FxHashSet};

const STAPLES: [SupplySkuFamily; 5] = [
    SupplySkuFamily::Bread,
    SupplySkuFamily::DryPantry,
    SupplySkuFamily::FreshProduce,
    SupplySkuFamily::Milk,
    SupplySkuFamily::CookedMeal,
];

type Committed = FxHashMap<(Point, SupplySkuFamily), u32>;

fn distance(from: Point, to: Point) -> u32 {
    from.x.abs_diff(to.x).saturating_add(from.y.abs_diff(to.y))
}

impl HomeDelivery {
    pub(crate) fn agrees_with(
        self,
        order: &FreightReplenishmentOrder,
        meta: &FreightOrderMeta,
    ) -> bool {
        self.address.point == order.dest
            && order.origin != order.dest
            && order.origin.in_bounds()
            && order.dest.in_bounds()
            && !meta.from_regional_gateway
            && meta.wholesale_cents == 0
            && self.unit_cents > 0
            && self.unit_cents.checked_mul(i64::from(order.qty)).is_some()
            && STAPLES.contains(&order.sku_family)
    }
}

impl Sandbox {
    pub(super) fn schedule_home_orders(&mut self, now: u64) {
        if self.households.households.is_empty() || self.economy.grocery_sites.is_empty() {
            return;
        }
        let minute = self.world_clock().minute_of_day;
        let mut pending = FxHashSet::default();
        let mut promised = Committed::default();
        for o in &self.economy.production.freight_orders {
            let Some(meta) = self.economy.production.freight_meta.get(&o.id) else {
                continue;
            };
            if !meta.from_regional_gateway {
                *promised.entry((o.origin, o.sku_family)).or_default() += u32::from(o.qty);
            }
            if let Some(drop) = meta.home {
                pending.insert(drop.household);
            }
        }
        let shops: Vec<_> = self
            .economy
            .grocery_sites
            .iter()
            .copied()
            .filter(|&site| {
                self.economy.production.role_of(site) == Some(FacilityRole::Grocery)
                    && self.is_venue_open_and_staffed(site, minute)
                    && !self.economy.is_grocery_truck_blocked(site)
            })
            .collect();
        if shops.is_empty() {
            return;
        }

        for h in &self.households.households {
            if pending.contains(&h.id)
                || h.members.is_empty()
                || h.members.iter().any(|m| {
                    self.routines
                        .agents
                        .get(&m.agent)
                        .and_then(|r| r.carried_purchase)
                        .is_some_and(|(item, qty)| item.is_food() && qty > 0)
                })
            {
                continue;
            }
            let address = h.home;
            let dest = address.point;
            let mouths = h.members.len() as u32;
            let have = self.economy.spoilage.site_food_units(dest);
            // Allow a round trip before the last shared meal runs out.
            if have > 2 * mouths || self.economy.is_grocery_truck_blocked(dest) {
                continue;
            }
            let cash = self.economy.accounts.balance(AccountId::Household(h.id));
            if cash <= 0 {
                continue;
            }
            let need = (4 * mouths).saturating_sub(have).min(24);
            let Some((metres, origin, sku, unit_cents, qty)) = shops
                .iter()
                .filter_map(|&site| {
                    if site == dest {
                        return None;
                    }
                    STAPLES.into_iter().find_map(|sku| {
                        let item = sku.to_item_kind();
                        let stock = self.economy.spoilage.site_qty(site, item);
                        let unassigned = u32::from(stock)
                            .saturating_sub(promised.get(&(site, sku)).copied().unwrap_or(0));
                        let price = self.economy.prices.price_cents(site, item);
                        if unassigned == 0 || price <= 0 || price > cash {
                            return None;
                        }
                        let units = unassigned
                            .min(need)
                            .min((cash / price).min(i64::from(u16::MAX)) as u32)
                            as u16;
                        Some((distance(site, dest), site, sku, price, units))
                    })
                })
                .min_by_key(|&(d, site, ..)| (d, site))
            else {
                continue;
            };

            // Give a local shopping errand the first opportunity. Order a
            // small delivery at the last shared portion if it did not arrive.
            if metres <= crate::routines::GROCERY_WALK_RANGE && have > mouths {
                continue;
            }
            let ledger = &mut self.economy.production;
            if let Some(order) = ledger.enqueue_freight_order(origin, dest, sku, qty, now, 0, false)
                && let Some(meta) = ledger.freight_meta.get_mut(&order.id)
            {
                meta.home = Some(HomeDelivery {
                    household: h.id,
                    address,
                    unit_cents,
                });
                *promised.entry((origin, sku)).or_default() += u32::from(qty);
                pending.insert(h.id);
            }
        }
    }

    pub(super) fn receive_home_order(
        &mut self,
        order: FreightReplenishmentOrder,
        home: HomeDelivery,
        day: u32,
    ) {
        let same_lease = self
            .households
            .home_to_household
            .get(&home.address)
            .and_then(|&i| self.households.households.get(i))
            .is_some_and(|h| h.id == home.household && h.home == home.address);
        if !same_lease
            || self.economy.production.role_of(order.origin) != Some(FacilityRole::Grocery)
        {
            return;
        }
        let payer = AccountId::Household(home.household);
        let available = self.economy.accounts.balance(payer).max(0) / home.unit_cents;
        let qty = self
            .fulfillable_units(&order, false)
            .min(available.min(i64::from(u16::MAX)) as u16);
        let bill = home.unit_cents * i64::from(qty);
        if qty == 0
            || self
                .economy
                .accounts
                .transfer(payer, AccountId::Business(order.origin), bill)
                .is_err()
        {
            return;
        }
        let item = order.sku_family.to_item_kind();
        let refrigerated =
            order.sku_family.is_refrigerated() && self.building_has_power(order.dest);
        let moved = self.economy.spoilage.transfer_site_item(
            order.origin,
            order.dest,
            item,
            qty,
            refrigerated,
        );
        debug_assert_eq!(moved, qty);
        self.economy
            .venue_demand
            .record_visit(order.origin, FacilityRole::Grocery, day, bill);
        if self.economy.spoilage.site_qty(order.origin, item)
            < FacilityRole::Grocery.reorder_threshold(order.sku_family)
        {
            let _ = self.maybe_enqueue_replenishment(
                order.origin,
                FacilityRole::Grocery,
                order.sku_family,
            );
        }
    }

    /// Quantities can change during transit. Check both ends before a
    /// transfer of funds. Stock and batch ownership then move together.
    pub(super) fn fulfillable_units(
        &self,
        order: &FreightReplenishmentOrder,
        imported: bool,
    ) -> u16 {
        let item = order.sku_family.to_item_kind();
        let shelf = &self.economy.spoilage;
        let space = u16::MAX - shelf.site_qty(order.dest, item);
        if imported {
            order.qty.min(space)
        } else if order.origin == order.dest {
            0
        } else {
            order.qty.min(space).min(shelf.site_qty(order.origin, item))
        }
    }
}

#[cfg(test)]
mod tests;
