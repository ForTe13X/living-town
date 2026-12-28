//! Shared JSON / binary continuation for businesses. Stock, accounts, workers
//! and factory output already live in the original living-world snapshot.
//! Keep the order queue and its clock with the stock it has already reserved.

use crate::economy::{
    EconomyState, FacilityRole, FreightOrderMeta, FreightReplenishmentOrder, LaborMarketState,
    VenueDemandLedger,
};
use crate::supply_network::RegionalSupplyEngine;
use crate::{Sandbox, SaveError};
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use worldgen::Point;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct BusinessSnapshot {
    #[serde(with = "super::pairs::hashed")]
    roles: FxHashMap<Point, FacilityRole>,
    #[serde(with = "super::pairs::hashed")]
    work_hours: FxHashMap<Point, f32>,
    total_shift_hours_logged: f64,
    total_wages_paid_cents: i64,
    orders: Vec<FreightReplenishmentOrder>,
    #[serde(with = "super::pairs::hashed")]
    freight_meta: FxHashMap<u64, FreightOrderMeta>,
    next_order_id: u64,
    deliveries: u64,
    demand: VenueDemandLedger,
    labor: LaborMarketState,
    markets: RegionalSupplyEngine,
    last_regional_day: u32,
    last_custody_day: u32,
    last_rent_settlement_day: u32,
    tariff_bps: i32,
}

impl BusinessSnapshot {
    pub(crate) fn capture(e: &EconomyState) -> Option<Box<Self>> {
        let p = &e.production;
        let saved = Self {
            roles: p.facility_roles.clone(),
            work_hours: p.facility_work_hours.clone(),
            total_shift_hours_logged: p.total_shift_hours_logged,
            total_wages_paid_cents: p.total_wages_paid_cents,
            orders: p.freight_orders.clone(),
            freight_meta: p.freight_meta.clone(),
            next_order_id: p.next_freight_order_id,
            deliveries: p.total_freight_deliveries_completed,
            demand: e.venue_demand.clone(),
            labor: e.labor_market.clone(),
            markets: e.supply_engine.clone(),
            last_regional_day: e.last_regional_day,
            last_custody_day: e.last_custody_day,
            last_rent_settlement_day: e.last_rent_settlement_day,
            tariff_bps: e.cached_regional_tariff_bps,
        };
        (saved != Self::default()).then(|| Box::new(saved))
    }

    fn validate(&self) -> Result<(), SaveError> {
        if !self.markets.valid_snapshot() {
            return Err(SaveError::InvalidLife(
                "inconsistent regional market basket".into(),
            ));
        }
        if self.demand.venues.iter().any(|(at, v)| *at != v.site)
            || self
                .demand
                .district_housing
                .iter()
                .any(|(at, v)| *at != v.district)
        {
            return Err(SaveError::InvalidLife(
                "inconsistent business address".into(),
            ));
        }
        let mut ids = BTreeSet::new();
        let mut destinations = BTreeSet::new();
        if self.orders.len() != self.freight_meta.len()
            || self.orders.iter().any(|order| {
                order.id == 0
                    || order.id > self.next_order_id
                    || !ids.insert(order.id)
                    || order.qty == 0
                    || !order.in_transit
                    || !(0.0..1.0).contains(&order.progress_01)
                    || self.freight_meta.get(&order.id).is_none_or(|m| {
                        m.duration_ticks == 0
                            || m.wholesale_cents < 0
                            || m.home.is_some_and(|h| {
                                !h.agrees_with(order, m)
                                    || !destinations.insert(h.household)
                                    || self.roles.get(&order.origin) != Some(&FacilityRole::Grocery)
                            })
                    })
            })
        {
            return Err(SaveError::InvalidLife(
                "inconsistent outstanding freight".into(),
            ));
        }
        Ok(())
    }

    pub(crate) fn restore(saved: Option<Box<Self>>, world: &mut Sandbox) -> Result<(), SaveError> {
        let e = &mut world.economy;
        let p = &mut e.production;
        let Some(saved) = saved else {
            // Older saves stored worker assignments but no production index.
            // Rebuild service identities without issuing money or restocking.
            for (&site, &role) in &world.routines.facility_roles {
                p.facility_roles.insert(site, role);
                e.venue_demand.register_venue(site, role);
            }
            return Ok(());
        };
        saved.validate()?;
        p.facility_roles = saved.roles;
        p.facility_work_hours = saved.work_hours;
        p.total_shift_hours_logged = saved.total_shift_hours_logged;
        p.total_wages_paid_cents = saved.total_wages_paid_cents;
        p.freight_orders = saved.orders;
        p.freight_meta = saved.freight_meta;
        p.next_freight_order_id = saved.next_order_id;
        p.total_freight_deliveries_completed = saved.deliveries;
        e.venue_demand = saved.demand;
        e.labor_market = saved.labor;
        e.supply_engine = saved.markets;
        e.last_regional_day = saved.last_regional_day;
        e.last_custody_day = saved.last_custody_day;
        e.last_rent_settlement_day = saved.last_rent_settlement_day;
        e.cached_regional_tariff_bps = saved.tariff_bps;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
