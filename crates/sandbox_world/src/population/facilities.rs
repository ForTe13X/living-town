//! Open each facility once. Subsequent surveys may connect a new supplier
//! or refresh a destination index. Only transactions can change its stock.
use super::{District, FxHashSet};
use crate::town_business::Establishment;
use crate::{
    Sandbox, WorldSource,
    economy::{FacilityRole as F, accounts::AccountId},
    stock::ItemKind,
};
use worldgen::Point;

impl District {
    pub(super) fn open_facilities(&self, world: &mut Sandbox) -> FxHashSet<Point> {
        let mut indexed = FxHashSet::default();
        for fx in &self.interiors {
            if indexed.insert(fx.door) {
                world.index_town_fixtures(fx);
            }
        }
        for &bid in &self.grid {
            if indexed.insert(bid) {
                world.index_building_affordances(bid);
            }
        }
        let retail = self.groceries.first().copied();
        let warehouse = self.warehouses.first().copied().or(retail);
        for &plan in &self.employers {
            let role = plan.role;
            let destination = if role.is_upstream_producer() {
                warehouse
            } else if role == F::Warehouse {
                retail
            } else {
                None
            };
            world.open_establishment(plan, destination);
        }
        for &site in &self.food_counters {
            if world.economy.production.role_of(site) == Some(F::Grocery) {
                if indexed.insert(site) {
                    world.index_building_affordances(site);
                }
                world.routines.venues.publish(site, F::Diner);
            }
        }
        for &site in &self.bathrooms {
            world.publish_washroom(site);
        }
        indexed
    }
}

impl Sandbox {
    fn publish_washroom(&mut self, site: Point) {
        if !self.routines.venues.public_restrooms.contains(&site)
            && self.is_indoor_or_building_tile(site)
            && self.is_non_grid_door_street_connected(site)
        {
            self.routines.venues.public_restrooms.push(site);
            self.economy
                .toiletry_stocks
                .entry(site)
                .or_insert_with(|| crate::economy::ToiletryStock::new(12, 24));
        }
    }

    pub(crate) fn open_establishment(&mut self, plan: Establishment, destination: Option<Point>) {
        let Establishment {
            site,
            role: planned,
            public,
            stock_scale: scale,
        } = plan;
        let mut existing = self.economy.production.role_of(site);
        // Older town hotels were filed under their public washroom.
        // Correct the licence but retain the ledger and historical demand.
        if existing == Some(F::PublicRestroom) && planned == F::Hotel {
            existing = Some(F::Hotel);
            self.economy
                .production
                .facility_roles
                .insert(site, F::Hotel);
            if let Some(demand) = self.economy.venue_demand.venues.get_mut(&site) {
                demand.role = F::Hotel;
            }
        }
        let role = existing.unwrap_or(planned);
        self.routines.facility_roles.insert(site, role);
        self.routines.venues.publish(site, role);
        let tavern = role == F::Entertainment
            && matches!(self.worldgen(),WorldSource::Region(r) if r.third_place_at_building(site)
                .is_some_and(|p|p.kind==worldgen::regional::ThirdPlaceKind::TavernPub));
        if tavern {
            self.routines.venues.publish(site, F::Diner);
        }
        if public {
            self.publish_washroom(site);
        }
        if existing.is_some() {
            if let Some(factory) = self.economy.production.factories.get_mut(&site)
                && factory.supply_destination.is_none()
                && role == planned
            {
                factory.supply_destination = destination;
            }
            return;
        }

        let capital = match role {
            F::Grocery => ((500_000.0 * f64::from(scale)).round() as i64).clamp(400_000, 650_000),
            F::ClothingShop => 500_000,
            F::Warehouse => 1_000_000,
            role if role.is_upstream_producer() => 1_000_000,
            _ => 250_000,
        };
        self.economy
            .accounts
            .ensure_account(AccountId::Business(site), capital);
        // The regional opening shipment precedes the common small-shop
        // catalogue. Shared SKUs only receive the larger opening lot.
        use ItemKind::*;
        let shipment: &[(ItemKind, u16, bool)] = match role {
            F::Grocery => &[
                (Bread, 400, false),
                (Milk, 300, true),
                (Apple, 300, false),
                (Egg, 160, true),
                (SaladGreens, 160, true),
                (Soap, 100, false),
                (BlankPaper, 120, false),
                (Bandage, 40, false),
                (Tea, 40, false),
            ],
            F::ClothingShop => &[(Cloth, 60, false), (Soap, 20, false)],
            F::TextileApparelWorks => &[(Cloth, 40, false)],
            F::Laundromat => &[(Soap, 40, false)],
            F::SanitationDepot => &[(Soap, 40, false), (BlankPaper, 60, false)],
            F::Diner | F::Cafe => KITCHEN,
            F::Entertainment if tavern => KITCHEN,
            F::Clinic => &[
                (Bandage, 60, false),
                (Antiseptic, 40, false),
                (Soap, 40, false),
            ],
            _ => &[],
        };
        for &(item, quantity, chilled) in shipment {
            if self.economy.spoilage.site_qty(site, item) > 0 {
                continue;
            }
            let qty = if role == F::Grocery {
                ((f32::from(quantity) * scale).round() as u16).max(1)
            } else {
                quantity
            };
            self.economy
                .spoilage
                .seed_site_item(site, item, qty, chilled);
        }
        self.register_economy_facility(site, role, destination);
    }
}
const KITCHEN: &[(ItemKind, u16, bool)] = &[
    (ItemKind::Bread, 60, false),
    (ItemKind::Egg, 60, true),
    (ItemKind::Ham, 40, true),
    (ItemKind::SaladGreens, 50, true),
    (ItemKind::Milk, 50, true),
    (ItemKind::Meat, 40, true),
];
