//! A district's grocery forecast. Demand shapes crop and processor
//! targets and the stores' reorder points. Only a booked truck can
//! withdraw goods, and only an actual handover can fill a pantry.
use super::*;
use SupplySkuFamily as S;
use rustc_hash::FxHashMap;

// Daily portions per eight residents. Two ordinary meals per person
// absorb a waking day's hunger. A personal bag and prepared meals are
// alternatives, so these are planning quantities, never entitlements.
const BASKET: [(S, u32); 6] = [
    (S::Bread, 5),
    (S::DryPantry, 2),
    (S::Milk, 3),
    (S::FreshProduce, 3),
    (S::ButcherSeafood, 2),
    (S::BakeryPastry, 1),
];

#[derive(Default)]
pub(super) struct GroceryDemand {
    // Quarter shares allow a small store to cover overflow from its
    // neighbour without counting those customers twice in the region.
    shares: FxHashMap<Point, u32>,
    residents: u32,
}

impl GroceryDemand {
    pub(super) fn survey(w: &Sandbox) -> Self {
        let mut load = Self::default();
        if w.households.households.is_empty() {
            return load;
        }
        let sites: Vec<_> = w
            .economy
            .grocery_sites
            .iter()
            .copied()
            .filter(|&site| {
                w.economy.production.role_of(site) == Some(FacilityRole::Grocery)
                    && !w
                        .economy
                        .venue_demand
                        .venues
                        .get(&site)
                        .is_some_and(|v| v.manual_closed)
            })
            .collect();
        if sites.is_empty() {
            return load;
        }
        for h in &w.households.households {
            let n = h.members.len() as u32;
            let mut first = None;
            let mut next = None;
            for &shop in &sites {
                let home = h.home.point;
                let bid = (
                    home.x
                        .abs_diff(shop.x)
                        .saturating_add(home.y.abs_diff(shop.y)),
                    shop,
                );
                if first.is_none_or(|best| bid < best) {
                    next = first;
                    first = Some(bid);
                } else if first != Some(bid) && next.is_none_or(|other| bid < other) {
                    next = Some(bid);
                }
            }
            if let Some((_, site)) = first {
                *load.shares.entry(site).or_default() += 3 * n;
                let backup = next.map_or(site, |(_, p)| p);
                *load.shares.entry(backup).or_default() += n;
                load.residents += n;
            }
        }
        load
    }

    pub(super) fn regional(&self) -> [(u8, f32); BASKET.len()] {
        BASKET.map(|(sku, portions)| (sku.hs_family_id(), (self.residents * portions) as f32 / 8.0))
    }

    pub(super) fn target(&self, site: Point, sku: S) -> Option<u16> {
        let shares = *self.shares.get(&site)?;
        let (_, portions) = BASKET.iter().find(|(family, _)| *family == sku)?;
        // Order when one day remains. Restore two days of cover so a
        // closed counter or a delayed delivery can use the reserve.
        let day = (shares * portions).div_ceil(4 * 8);
        let minimum = FacilityRole::Grocery.target_stock(sku);
        Some((day * 2).min(u32::from(u16::MAX)) as u16).filter(|&target| target > minimum)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_household_is_counted_once_and_a_closed_shop_cannot_absorb_its_neighbours() {
        let mut w = Sandbox::new_region(42).expect("regional grocery district");
        w.populate_regional_living_world(768);
        let n = w
            .households()
            .iter()
            .map(|h| h.members.len() as u32)
            .sum::<u32>();
        let a = GroceryDemand::survey(&w);
        let portions = |d: &GroceryDemand| d.regional().iter().map(|x| x.1).sum::<f32>();
        assert!(a.shares.len() > 1);
        assert_eq!(a.shares.values().sum::<u32>(), 4 * n);
        assert_eq!(portions(&a), 2.0 * n as f32);
        w.economy.grocery_sites.reverse();
        assert_eq!(a.shares, GroceryDemand::survey(&w).shares);
        let site = *a
            .shares
            .iter()
            .max_by_key(|&(p, n)| (*n, *p))
            .expect("busy store")
            .0;
        let sku = S::Bread;
        let target = a.target(site, sku).expect("busy bakery aisle");
        assert!(target > 2 * FacilityRole::Grocery.target_stock(sku));

        // One day's cover at this location is larger than the historical
        // fixed threshold. A truck is requested before the shelf is empty.
        let stock = &mut w.economy.spoilage;
        stock.consume_from_site(site, ItemKind::Bread, u16::MAX);
        let left = target / 2 - 1;
        stock.seed_site_item(site, ItemKind::Bread, left, false);
        let saved = stock.current_site_totals();
        let cents = w.economy.accounts.sum_all_balances();
        w.restock_venues(60);
        w.restock_venues(120);
        let trucks: Vec<_> = w
            .economy
            .production
            .freight_orders
            .iter()
            .filter(|o| o.dest == site && o.sku_family == sku)
            .collect();
        assert_eq!(trucks.len(), 1);
        assert!((1..=48).contains(&trucks[0].qty));
        assert_eq!(w.economy.accounts.sum_all_balances(), cents);
        assert_eq!(w.economy.spoilage.current_site_totals(), saved);
        w.economy
            .venue_demand
            .venues
            .get_mut(&site)
            .expect("retailer")
            .manual_closed = true;
        let b = GroceryDemand::survey(&w);
        assert!(!b.shares.contains_key(&site));
        assert_eq!(portions(&a), portions(&b));
        assert_eq!(b.shares.values().sum::<u32>(), 4 * n);
        assert!(w.economy.spoilage.check_item_conservation().is_ok());
    }
}
