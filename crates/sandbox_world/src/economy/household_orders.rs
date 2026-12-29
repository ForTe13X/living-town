//! A shop can fill an order for a distant home even when no family member
//! can walk there. The same queue drives duration, road closures, staffing
//! and save continuation for household and wholesale deliveries.
//!
//! Stock stays at the supplier until handover. A dispatch is a request,
//! with a locked unit price. Other sales, spoilage, a move or a change in
//! funds can reduce or cancel the delivery. No phantom business is opened
//! at the home and retail orders never draw on the bank reserve.
mod planning;

use super::*;
use dispatch::Outbound;
use production::HomeDelivery;
use rustc_hash::{FxHashMap, FxHashSet};

fn distance(from: Point, to: Point) -> u32 {
    from.x.abs_diff(to.x).saturating_add(from.y.abs_diff(to.y))
}

impl HomeDelivery {
    pub(super) fn cargo(self, family: SupplySkuFamily) -> ItemKind {
        self.item.unwrap_or_else(|| family.to_item_kind())
    }

    pub(crate) fn agrees_with(
        self,
        order: &FreightReplenishmentOrder,
        meta: &FreightOrderMeta,
    ) -> bool {
        let item = self.cargo(order.sku_family);
        self.address.point == order.dest
            && order.origin != order.dest
            && order.origin.in_bounds()
            && order.dest.in_bounds()
            && !meta.from_regional_gateway
            && meta.wholesale_cents == 0
            && self.unit_cents > 0
            && self.unit_cents.checked_mul(i64::from(order.qty)).is_some()
            // Older saves could put bottled oil on a household truck.
            // Finish the manifest without counting it as a portion.
            && (item.supplies_meal() || item == ItemKind::OliveOil)
            && SupplySkuFamily::from_item_kind(item) == order.sku_family
    }
}

fn closed_portions(minute: u16) -> u32 {
    // Orders leave on the hour. If the next departure misses closing,
    // reserve the family's meals through the next opening. The regional
    // crop budget likewise counts two portions per person per day.
    let role = FacilityRole::Grocery;
    let (open, close) = role.open_hours();
    if role.is_open_at_minute(minute) && !role.is_open_at_minute((minute / 60 + 1) * 60) {
        (2 * u32::from(1440 + open - close)).div_ceil(1440)
    } else {
        0
    }
}

impl Sandbox {
    pub(super) fn schedule_home_orders(&mut self, now: u64) {
        if self.households.households.is_empty() || self.economy.grocery_sites.is_empty() {
            return;
        }
        let minute = self.world_clock().minute_of_day;
        let mut pending = FxHashSet::default();
        let mut promised = Outbound::from_manifest(&self.economy.production);
        for o in &self.economy.production.freight_orders {
            let Some(meta) = self.economy.production.freight_meta.get(&o.id) else {
                continue;
            };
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

        let plan = planning::Forecast::new(self, minute, shops);
        for h in &self.households.households {
            if pending.contains(&h.id)
                || h.members.is_empty()
                || h.members.iter().any(|m| {
                    self.routines
                        .agents
                        .get(&m.agent)
                        .and_then(|r| r.carried_purchase)
                        .is_some_and(|(item, qty)| item.ready_to_eat() && qty > 0)
                })
            {
                continue;
            }
            let Some(planning::Basket {
                origin,
                item,
                unit_cents,
                qty,
            }) = plan.select(self, h, &promised)
            else {
                continue;
            };
            let address = h.home;
            let dest = address.point;
            let sku = SupplySkuFamily::from_item_kind(item);
            let ledger = &mut self.economy.production;
            if let Some(order) = ledger.enqueue_freight_order(origin, dest, sku, qty, now, 0, false)
                && let Some(meta) = ledger.freight_meta.get_mut(&order.id)
            {
                meta.home = Some(HomeDelivery {
                    household: h.id,
                    address,
                    unit_cents,
                    item: (sku.to_item_kind() != item).then_some(item),
                });
                promised.reserve(&order, item);
                pending.insert(h.id);
            }
        }
    }

    fn home_order_units(&self, order: &FreightReplenishmentOrder, home: HomeDelivery) -> u16 {
        let same_lease = self
            .households
            .home_to_household
            .get(&home.address)
            .and_then(|&i| self.households.households.get(i))
            .is_some_and(|h| h.id == home.household && h.home == home.address);
        if !same_lease
            || self.economy.production.role_of(order.origin) != Some(FacilityRole::Grocery)
        {
            return 0;
        }
        let item = home.cargo(order.sku_family);
        let payer = AccountId::Household(home.household);
        let available = self.economy.accounts.balance(payer).max(0) / home.unit_cents;
        self.fulfillable_units(order, item, false)
            .min(available.min(i64::from(u16::MAX)) as u16)
    }

    /// An ETA can change a trip decision, never a stock balance. A blocked
    /// route, lost lease, empty shelf or missing payment voids the estimate.
    pub(crate) fn expected_pantry_orders(&self) -> FxHashMap<u64, (u32, u16)> {
        let e = &self.economy;
        let speed = LaborMarketState::freight_speed_multiplier(
            e.labor_market.last_freight_staffing_ratio_01,
        );
        let mut orders = FxHashMap::default();
        for order in &e.production.freight_orders {
            let Some(meta) = e.production.freight_meta.get(&order.id) else {
                continue;
            };
            let Some(home) = meta.home else { continue };
            if !home.cargo(order.sku_family).ready_to_eat()
                || !order.in_transit
                || e.is_grocery_truck_blocked(order.dest)
            {
                continue;
            }
            let qty = self.home_order_units(order, home);
            if qty != 0 {
                let eta =
                    ((1.0 - order.progress_01) * meta.duration_ticks as f32 / speed).ceil() as u32;
                orders.insert(home.household, (eta, qty));
            }
        }
        orders
    }

    pub(super) fn receive_home_order(
        &mut self,
        order: FreightReplenishmentOrder,
        home: HomeDelivery,
        day: u32,
    ) {
        let qty = self.home_order_units(&order, home);
        let item = home.cargo(order.sku_family);
        let payer = AccountId::Household(home.household);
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
        let refrigerated = order.sku_family.is_refrigerated()
            && self
                .households
                .pantry_at(order.dest)
                .and_then(|h| h.members.first())
                .is_some_and(|m| self.has_home_fridge(m.agent));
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
        if item == order.sku_family.to_item_kind()
            && self.economy.spoilage.site_qty(order.origin, item)
                < FacilityRole::Grocery.reorder_threshold(order.sku_family)
        {
            let _ = self.maybe_enqueue_replenishment(
                order.origin,
                FacilityRole::Grocery,
                order.sku_family,
            );
        }
    }
}

#[cfg(test)]
mod tests;
