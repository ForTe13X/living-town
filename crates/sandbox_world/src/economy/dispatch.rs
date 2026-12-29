//! Wholesale and household orders reserve the same physical stock.
//! Reconstruct reservations from the trip manifest at each dispatch round.
//! Saves, cancellations and delayed trucks need no second inventory ledger.

use super::*;
use rustc_hash::FxHashMap;

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct Outbound(FxHashMap<(Point, ItemKind), u16>);

impl Outbound {
    pub(super) fn from_manifest(ledger: &ProductionAndClinicLedger) -> Self {
        let mut booked = Self::default();
        for o in &ledger.freight_orders {
            if o.in_transit
                && !ledger
                    .freight_meta
                    .get(&o.id)
                    .is_some_and(|m| m.from_regional_gateway)
            {
                let item = ledger
                    .freight_meta
                    .get(&o.id)
                    .and_then(|m| m.home)
                    .map_or_else(|| o.sku_family.to_item_kind(), |h| h.cargo(o.sku_family));
                booked.reserve(o, item);
            }
        }
        booked
    }

    pub(super) fn reserve(&mut self, order: &FreightReplenishmentOrder, item: ItemKind) {
        let n = self.0.entry((order.origin, item)).or_default();
        *n = n.saturating_add(order.qty);
    }

    pub(super) fn available(&self, stock: &SpoilageLedger, site: Point, item: ItemKind) -> u16 {
        let committed = self.0.get(&(site, item)).copied().unwrap_or_default();
        stock.site_qty(site, item).saturating_sub(committed)
    }
}

#[derive(Clone, Copy)]
struct Load {
    origin: Point,
    qty: u16,
    regional: bool,
}

impl Load {
    // Each shop can have one order for this family in flight. Estimate
    // the portions missed before this truck, then before the next one.
    // Prefer local producers when both routes cover the same demand.
    fn priority(
        self,
        dest: Point,
        stock: u16,
        target: Option<u16>,
        speed: f32,
    ) -> (u64, bool, u64, Point) {
        let missed = target.map_or(0, |two_days| {
            let travel = FreightReplenishmentOrder::travel_ticks(self.origin, dest);
            let ticks = (travel as f32 / speed).ceil() as u64;
            let demand = (u64::from(two_days) * ticks).div_ceil(2 * TICKS_PER_DAY);
            let stock = u64::from(stock);
            let remaining = stock.saturating_sub(demand) + u64::from(self.qty);
            demand.saturating_sub(stock) + demand.saturating_sub(remaining)
        });
        let distance =
            u64::from(self.origin.x.abs_diff(dest.x)) + u64::from(self.origin.y.abs_diff(dest.y));
        (missed, self.regional, distance, self.origin)
    }
}

struct Dispatch {
    outbound: Outbound,
    origins: FxHashMap<SupplySkuFamily, Vec<Point>>,
}

impl Dispatch {
    fn survey(e: &EconomyState) -> Self {
        let mut origins = FxHashMap::<_, Vec<_>>::default();
        let ledger = &e.production;
        for (&site, factory) in &ledger.factories {
            if e.venue_demand
                .venues
                .get(&site)
                .is_some_and(|v| v.manual_closed)
            {
                continue;
            }
            // A processor cannot export the material waiting at its own
            // machine. Only real products, including co-products, qualify.
            let mut advertise = |item| {
                let sku = SupplySkuFamily::from_item_kind(item);
                if sku.to_item_kind() == item {
                    origins.entry(sku).or_default().push(site);
                }
            };
            match ledger.role_of(site) {
                Some(FacilityRole::Warehouse) => {
                    for sku in SupplySkuFamily::ALL {
                        advertise(sku.to_item_kind());
                    }
                }
                Some(role) => {
                    if let Some(line) = role.production_line() {
                        for (item, _) in line.outputs() {
                            advertise(item);
                        }
                    }
                }
                None => advertise(factory.output_item),
            }
        }
        Self {
            outbound: Outbound::from_manifest(ledger),
            origins,
        }
    }

    fn send(
        &mut self,
        e: &mut EconomyState,
        now: u64,
        dest: Point,
        role: FacilityRole,
        sku: SupplySkuFamily,
        store_target: Option<u16>,
    ) -> Option<FreightReplenishmentOrder> {
        // A closed front counter may receive stock. Only an actual
        // delivery blockade stops the truck at the destination.
        if e.production.has_active_order(dest, sku) {
            return None;
        }
        let batch = if let Some(target) =
            store_target.or_else(|| e.production.input_target(dest, role, sku))
        {
            let deficit = target.saturating_sub(e.spoilage.site_qty(dest, sku.to_item_kind()));
            if deficit == 0 {
                return None;
            }
            deficit.min(48)
        } else {
            e.venue_demand.restock_batch_for(dest, role, sku)
        };
        let multiplier = 10_000 + e.cached_regional_tariff_bps.clamp(-3_000, 6_000);
        let unit = (sku.wholesale_unit_cents() * i64::from(multiplier) / 10_000).max(15);
        let local = self
            .origins
            .get(&sku)
            .into_iter()
            .flatten()
            .filter_map(|&site| {
                // Depots source from producers and the regional market.
                // Two low depots should never swap the same consignment.
                if site == dest
                    || (role == FacilityRole::Warehouse
                        && e.production.role_of(site) == Some(FacilityRole::Warehouse))
                {
                    return None;
                }
                let qty = batch.min(
                    self.outbound
                        .available(&e.spoilage, site, sku.to_item_kind()),
                );
                (qty > 0).then_some(Load {
                    origin: site,
                    qty,
                    regional: false,
                })
            });
        let import = Load {
            origin: Point::new(dest.x.saturating_sub(96), dest.y.saturating_sub(96)),
            qty: e
                .supply_engine
                .available_packages(sku.hs_family_id(), batch),
            regional: true,
        };
        let speed = LaborMarketState::freight_speed_multiplier(
            e.labor_market.last_freight_staffing_ratio_01,
        );
        let stock = self
            .outbound
            .available(&e.spoilage, dest, sku.to_item_kind());
        let load = local
            .chain((import.qty > 0).then_some(import))
            .min_by_key(|load| load.priority(dest, stock, store_target, speed))?;
        let order = e.production.enqueue_freight_order(
            load.origin,
            dest,
            sku,
            load.qty,
            now,
            unit.saturating_mul(i64::from(load.qty)),
            load.regional,
        )?;
        if load.regional {
            let reserved = e.supply_engine.take_packages(sku.hs_family_id(), load.qty);
            debug_assert_eq!(reserved, load.qty);
        } else {
            self.outbound.reserve(&order, sku.to_item_kind());
        }
        Some(order)
    }
}

impl Sandbox {
    pub(crate) fn maybe_enqueue_replenishment(
        &mut self,
        dest: Point,
        role: FacilityRole,
        sku: SupplySkuFamily,
    ) -> Option<FreightReplenishmentOrder> {
        if self.economy.production.has_active_order(dest, sku) {
            return None;
        }
        let now = self.inhabitant_tick();
        let target = if role == FacilityRole::Grocery && sku.to_item_kind().supplies_meal() {
            provision::GroceryDemand::survey(self).target(dest, sku)
        } else {
            None
        };
        Dispatch::survey(&self.economy).send(&mut self.economy, now, dest, role, sku, target)
    }

    pub(super) fn restock_venues(&mut self, now: u64) {
        let demand = provision::GroceryDemand::survey(self);
        let e = &mut self.economy;
        let mut sites: Vec<_> = e
            .venue_demand
            .venues
            .iter()
            .map(|(&site, venue)| (site, venue.role))
            .collect();
        sites.extend(
            e.grocery_sites
                .iter()
                .copied()
                .filter(|site| !e.venue_demand.venues.contains_key(site))
                .map(|site| (site, FacilityRole::Grocery)),
        );
        sites.sort_unstable();
        let mut dispatch = None;
        for (dest, role) in sites {
            if e.is_grocery_truck_blocked(dest) {
                continue;
            }
            for &sku in role.stocked_families() {
                let qty = if role == FacilityRole::PublicRestroom {
                    e.toiletry_stocks.get(&dest).map_or(0, |stock| match sku {
                        SupplySkuFamily::ToiletPaper => stock.toilet_paper_rolls,
                        SupplySkuFamily::Soap => stock.soap_uses,
                        _ => 0,
                    })
                } else {
                    e.spoilage.site_qty(dest, sku.to_item_kind())
                };
                let store_target = if role == FacilityRole::Grocery {
                    demand.target(dest, sku)
                } else {
                    None
                };
                let threshold = store_target
                    .or_else(|| e.production.input_target(dest, role, sku))
                    .map_or_else(|| role.reorder_threshold(sku), |target| target.div_ceil(2));
                if qty < threshold && !e.production.has_active_order(dest, sku) {
                    dispatch.get_or_insert_with(|| Dispatch::survey(e)).send(
                        e,
                        now,
                        dest,
                        role,
                        sku,
                        store_target,
                    );
                }
            }
        }
    }

    pub(super) fn receive_business_order(
        &mut self,
        order: FreightReplenishmentOrder,
        meta: FreightOrderMeta,
        day: u32,
    ) {
        if let Some(home) = meta.home {
            self.receive_home_order(order, home, day);
            return;
        }
        let delivered = self.unload(order, meta, day);
        if meta.from_regional_gateway && delivered < order.qty {
            // Gateway stock is drawn on departure. A full shelf, short
            // crew or failed payment sends the remainder back to market.
            self.economy
                .supply_engine
                .return_packages(order.sku_family.hs_family_id(), order.qty - delivered);
        }
    }

    fn unload(
        &mut self,
        order: FreightReplenishmentOrder,
        meta: FreightOrderMeta,
        day: u32,
    ) -> u16 {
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
                    | FacilityRole::Bookshop
                    | FacilityRole::HardwareStore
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
        let unload_qty =
            unload_qty.min(self.fulfillable_units(&order, item, meta.from_regional_gateway));
        if unload_qty == 0 {
            return 0;
        }
        let wholesale_to_pay = if unload_qty == order.qty {
            meta.wholesale_cents
        } else {
            ((i128::from(meta.wholesale_cents) * i128::from(unload_qty)) / i128::from(order.qty))
                as i64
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
            return 0;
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
            return 0;
        }
        self.economy
            .venue_demand
            .record_wholesale_expense(order.dest, day, wholesale_to_pay);

        // Unpack toiletry deliveries directly into public restroom dispensers when destined there.
        if dest_role == FacilityRole::PublicRestroom {
            match order.sku_family {
                SupplySkuFamily::ToiletPaper => {
                    let used =
                        self.economy
                            .spoilage
                            .consume_from_site(order.dest, item, delivered_qty);
                    self.seed_venue_toiletry_stock(
                        order.dest,
                        used.saturating_mul(ROLLS_PER_TISSUE_PACK),
                        0,
                    );
                }
                SupplySkuFamily::Soap => {
                    let used =
                        self.economy
                            .spoilage
                            .consume_from_site(order.dest, item, delivered_qty);
                    self.seed_venue_toiletry_stock(
                        order.dest,
                        0,
                        used.saturating_mul(USES_PER_SOAP_BAR),
                    );
                }
                _ => {}
            }
        }
        delivered_qty
    }

    /// Quantities can change during transit. Check both ends before a
    /// transfer of funds. Stock and batch ownership then move together.
    pub(super) fn fulfillable_units(
        &self,
        order: &FreightReplenishmentOrder,
        item: ItemKind,
        imported: bool,
    ) -> u16 {
        let shelf = &self.economy.spoilage;
        let limit = self
            .economy
            .production
            .role_of(order.dest)
            .and_then(|role| {
                self.economy
                    .production
                    .input_target(order.dest, role, order.sku_family)
            })
            .unwrap_or(u16::MAX);
        let space = limit.saturating_sub(shelf.site_qty(order.dest, item));
        if imported {
            order.qty.min(space)
        } else if order.origin == order.dest {
            0
        } else {
            order.qty.min(space).min(shelf.site_qty(order.origin, item))
        }
    }
}
