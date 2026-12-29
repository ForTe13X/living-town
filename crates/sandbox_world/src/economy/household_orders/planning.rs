//! Choose a meal the household can use when the truck arrives. The projection
//! is disposable. Custody, batch age, dispatch progress and the bill stay
//! with the existing ledgers.
use super::*;
use crate::households::Household;
use smallvec::SmallVec;

#[derive(Clone, Copy)]
struct Lot {
    item: ItemKind,
    qty: u16,
    remaining: u64,
    rate: u64,
}

pub(super) struct Forecast {
    minute: u16,
    speed: f32,
    shops: Vec<Point>,
    lots: FxHashMap<Point, SmallVec<[Lot; 4]>>,
}

pub(super) struct Basket {
    pub origin: Point,
    pub item: ItemKind,
    pub unit_cents: i64,
    pub qty: u16,
}

#[derive(Clone, Copy)]
struct Trip {
    travel: u64,
    hold: u64,
}

impl Forecast {
    pub(super) fn new(w: &Sandbox, minute: u16, shops: Vec<Point>) -> Self {
        let speed = LaborMarketState::freight_speed_multiplier(
            w.economy.labor_market.last_freight_staffing_ratio_01,
        );
        let mut forecast = Self {
            minute,
            speed,
            shops,
            lots: FxHashMap::default(),
        };
        for b in &w.economy.spoilage.batches {
            if b.qty == 0 || !b.item.supplies_meal() {
                continue;
            }
            let rate = b.decay_rate(|p| {
                w.building_has_power(w.households.pantry_at(p).map_or(p, |h| h.building))
            });
            forecast.lots.entry(b.site).or_default().push(Lot {
                item: b.item,
                qty: b.qty,
                remaining: b.limit_units.saturating_sub(b.decay_units),
                rate,
            });
        }
        forecast
    }

    fn trip(&self, origin: Point, dest: Point) -> Trip {
        let travel = (FreightReplenishmentOrder::travel_ticks(origin, dest) as f32 / self.speed)
            .ceil() as u64;
        let arrival = u64::from(self.minute) + travel;
        // A home can order again on the first dispatch hour after receipt.
        // Allow for a closed shop and for the return load to travel as well.
        let mut next = arrival.next_multiple_of(60);
        while !FacilityRole::Grocery.is_open_at_minute((next % TICKS_PER_DAY) as u16) {
            next += 60;
        }
        Trip {
            travel,
            hold: (next - arrival + travel).max(TICKS_PER_DAY / 2),
        }
    }

    fn expiring(&self, site: Point, travel: u64) -> u32 {
        self.lots
            .get(&site)
            .into_iter()
            .flatten()
            .filter(|b| b.item.ready_to_eat() && b.remaining <= travel * b.rate)
            .map(|b| u32::from(b.qty))
            .sum()
    }

    /// Follow the same lot order as transfer_site_item. Discard batches that
    /// expire before the handover, then allow earlier freight commitments
    /// first choice. Prefer cargo that keeps until the next shared meal.
    fn shipment(&self, basket: &Basket, mut booked: u16, trip: Trip, cold: bool) -> (u16, u16) {
        let Some(lots) = self.lots.get(&basket.origin) else {
            return (basket.qty, basket.qty);
        };
        let mut arriving = 0;
        let mut keeping = 0;
        let mut tracked = false;
        let rate = PerishableBatch::rate(cold);
        for b in lots.iter().filter(|b| b.item == basket.item) {
            tracked = true;
            let life = b.remaining.saturating_sub(trip.travel * b.rate);
            if life == 0 {
                continue;
            }
            let held = booked.min(b.qty);
            booked -= held;
            let qty = (b.qty - held).min(basket.qty - arriving);
            arriving += qty;
            if life > trip.hold * rate {
                keeping += qty;
            }
            if arriving == basket.qty {
                break;
            }
        }
        if tracked {
            (arriving, keeping)
        } else {
            (basket.qty, basket.qty)
        }
    }

    pub(super) fn select(&self, w: &Sandbox, h: &Household, promised: &Outbound) -> Option<Basket> {
        let dest = h.home.point;
        let e = &w.economy;
        let cash = e.accounts.balance(AccountId::Household(h.id));
        if cash <= 0 || e.is_grocery_truck_blocked(dest) {
            return None;
        }
        let actor = h.members.first()?.agent;
        let mouths = h.members.len() as u32;
        let overnight = closed_portions(self.minute);
        let ready = e.spoilage.ready_servings(dest);
        let reorder = (2 + overnight) * mouths;
        if ready > reorder
            && ready.saturating_sub(self.expiring(dest, Self::longest_trip(self.speed))) > reorder
        {
            return None;
        }
        let mut sources: SmallVec<[(u32, Point); 8]> = self
            .shops
            .iter()
            .copied()
            .filter(|&p| p != dest)
            .map(|site| (distance(site, dest), site))
            .collect();
        sources.sort_unstable();
        let nearest = self.trip(sources.first()?.1, dest);
        let have = ready.saturating_sub(self.expiring(dest, nearest.travel));
        if have > reorder {
            return None;
        }
        // Stock in the house may have to wait for the utilities to come
        // back. Reserve ready meals independently of raw ingredients.
        let need = (4 * mouths).saturating_sub(have).min(24) as u16;
        let raw_space = (4 * mouths)
            .saturating_sub(e.spoilage.meal_units(dest))
            .min(u32::from(need)) as u16;
        let fridge = std::cell::OnceCell::new();
        let mut best = None;
        for (metres, origin) in sources {
            let trip = self.trip(origin, dest);
            for (rank, item) in ItemKind::meal_items().enumerate() {
                let free = promised.available(&e.spoilage, origin, item);
                if free == 0 {
                    continue;
                }
                let raw = !item.ready_to_eat();
                let room = if raw { raw_space } else { need };
                let price = e.prices.price_cents(origin, item);
                if room == 0 || price <= 0 || price > cash {
                    continue;
                }
                let qty = free
                    .min(room)
                    .min((cash / price).min(i64::from(u16::MAX)) as u16);
                let mut offer = Basket {
                    origin,
                    item,
                    unit_cents: price,
                    qty,
                };
                let cold = SupplySkuFamily::from_item_kind(item).is_refrigerated()
                    && *fridge.get_or_init(|| {
                        w.building_has_power(h.building) && w.has_home_fridge(actor)
                    });
                let booked = e.spoilage.site_qty(origin, item) - free;
                let (arriving, keeping) = self.shipment(&offer, booked, trip, cold);
                if arriving == 0 || (raw && !w.can_prepare_delivery(actor, item)) {
                    continue;
                }
                // Give a possible local shopping errand first refusal.
                if metres <= crate::routines::GROCERY_WALK_RANGE && have > (1 + overnight) * mouths
                {
                    return None;
                }
                offer.qty = arriving;
                let priority = (need - keeping, raw, need - arriving, metres, origin, rank);
                if keeping == need && !raw {
                    return Some(offer);
                }
                if best.as_ref().is_none_or(|(old, _)| priority < *old) {
                    best = Some((priority, offer));
                }
            }
        }
        best.map(|(_, offer)| offer)
    }

    fn longest_trip(speed: f32) -> u64 {
        (FreightReplenishmentOrder::MAX_TRAVEL_TICKS as f32 / speed).ceil() as u64
    }
}
