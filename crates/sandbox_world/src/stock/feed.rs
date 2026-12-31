//! Finite corn and soybean meal shipments and reserved feed batches.
use super::*;
use crate::WorldSource;
use worldgen::regional::{FeedMill, GrainElevator, OilseedPress};

const CORN: u16 = 2;
const MEAL: u16 = 1;
const FEED: u16 = CORN + MEAL;
const BATCH_TICKS: u64 = 8;
use super::freight::{TRUCK_METRES_PER_TICK as METRES_PER_TICK, TruckRun, route_index};
const EXTERNAL_MEAL_TICKS: u64 = 32;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedMaterial {
    Corn,
    SoybeanMeal,
}

impl FeedMaterial {
    fn lot_limit(self) -> u16 {
        match self {
            Self::Corn => CORN * 2,
            Self::SoybeanMeal => MEAL * 2,
        }
    }

    fn dock(self, site: &FeedMill) -> Point {
        match self {
            Self::Corn => site.corn_truck,
            Self::SoybeanMeal => site.meal_truck,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeedDelivery {
    pub material: FeedMaterial,
    pub quantity: u16,
    pub departed: u64,
    pub onsite: u64,
    pub due: u64,
}

struct MillRuns<'a> {
    corn: TruckRun<'a>,
    meal: TruckRun<'a>,
}

impl<'a> MillRuns<'a> {
    fn new(site: &'a FeedMill, source: &'a GrainElevator, press: Option<&'a OilseedPress>) -> Self {
        let corn = TruckRun::local(
            &source.truck_route,
            source.loadout.point,
            &site.delivery_route,
            &site.truck_route,
            site.corn_truck,
        );
        let meal = if let Some(press) = press {
            TruckRun::local(
                &press.truck_route,
                press.dispatch_truck,
                &press.delivery_route,
                &site.truck_route,
                site.meal_truck,
            )
        } else {
            TruckRun::timed(EXTERNAL_MEAL_TICKS, &site.truck_route, site.meal_truck)
        };
        Self { corn, meal }
    }

    fn for_material(&self, material: FeedMaterial) -> &TruckRun<'a> {
        match material {
            FeedMaterial::Corn => &self.corn,
            FeedMaterial::SoybeanMeal => &self.meal,
        }
    }
}

impl FeedDelivery {
    fn new(runs: &MillRuns<'_>, material: FeedMaterial, quantity: u16, departed: u64) -> Self {
        let (onsite, due) = runs.for_material(material).delivery(departed);
        Self {
            material,
            quantity,
            departed,
            onsite,
            due,
        }
    }

    fn press_tail(press: &OilseedPress) -> &[Point] {
        &press.truck_route[route_index(&press.truck_route, press.dispatch_truck)..]
    }

    fn truck(self, site: &FeedMill, press: Option<&OilseedPress>, clock: u64) -> Option<Point> {
        if self.material == FeedMaterial::SoybeanMeal
            && clock < self.onsite
            && let Some(press) = press
        {
            let travel = clock
                .checked_sub(self.departed)?
                .saturating_sub(2)
                .saturating_mul(METRES_PER_TICK);
            let index = usize::try_from(travel).unwrap_or(usize::MAX);
            let tail = Self::press_tail(press);
            return tail.get(index).copied().or_else(|| {
                let county = index.saturating_sub(tail.len().saturating_sub(1));
                press
                    .delivery_route
                    .get(county.min(press.delivery_route.len().saturating_sub(1)))
                    .copied()
            });
        }
        let steps = clock
            .checked_sub(self.onsite)?
            .saturating_mul(METRES_PER_TICK);
        let dock = route_index(&site.truck_route, self.material.dock(site));
        let index = usize::try_from(steps).unwrap_or(usize::MAX).min(dock);
        site.truck_route.get(index).copied()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FeedReturn {
    material: FeedMaterial,
    unloaded: u64,
}

impl FeedReturn {
    fn due(self, runs: &MillRuns<'_>) -> u64 {
        runs.for_material(self.material).exit(self.unloaded)
    }

    fn truck(self, site: &FeedMill, clock: u64) -> Option<Point> {
        let dock = route_index(&site.truck_route, self.material.dock(site));
        let last = site.truck_route.len().checked_sub(1)?;
        let travel = clock
            .checked_sub(self.unloaded)?
            .saturating_mul(METRES_PER_TICK);
        let index = dock.saturating_add(usize::try_from(travel).unwrap_or(usize::MAX));
        site.truck_route.get(index.min(last)).copied()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeedBatch {
    pub prepared: u64,
    pub due: u64,
}

impl FeedBatch {
    fn new(prepared: u64) -> Self {
        Self {
            prepared,
            due: prepared.saturating_add(BATCH_TICKS),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct FeedMillStock {
    pub site: Point,
    pub corn: u16,
    pub meal: u16,
    pub finished: u16,
    pub external_meal_remaining: u16,
    pub delivery: Option<FeedDelivery>,
    pub batch: Option<FeedBatch>,
    pub truck: Option<Point>,
    pub returning: bool,
    pub corn_drawn: u32,
    pub finished_total: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FeedLedger {
    pub site: Point,
    external_meal_remaining: u16,
    delivery: Option<FeedDelivery>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    returning: Option<FeedReturn>,
    corn: u16,
    meal: u16,
    batch: Option<FeedBatch>,
    /// Cumulative batch output. Pocket, transfers and the live pallet use the
    /// shared fixture-delta accounting against this seeded baseline.
    pub staged: u16,
}

impl FeedLedger {
    fn new(site: &FeedMill, local_meal: bool) -> Self {
        Self {
            site: site.id,
            external_meal_remaining: if local_meal {
                0
            } else {
                site.external_meal_capacity
            },
            delivery: None,
            returning: None,
            corn: 0,
            meal: 0,
            batch: None,
            staged: 0,
        }
    }

    pub(super) fn reserved(self) -> u16 {
        if self.batch.is_some() { FEED } else { 0 }
    }

    fn incoming(self, material: FeedMaterial) -> u16 {
        self.delivery
            .filter(|load| load.material == material)
            .map_or(0, |load| load.quantity)
    }

    pub(super) fn corn_drawn(self) -> u32 {
        u32::from(self.corn)
            + u32::from(self.incoming(FeedMaterial::Corn))
            + u32::from((self.staged / FEED + u16::from(self.batch.is_some())) * CORN)
    }

    pub(super) fn valid(
        self,
        site: &FeedMill,
        source: &GrainElevator,
        press: Option<&OilseedPress>,
        stock: &Stock,
        clock: u64,
    ) -> bool {
        let runs = MillRuns::new(site, source, press);
        let meal_total = u32::from(self.external_meal_remaining)
            + u32::from(self.meal)
            + u32::from(self.incoming(FeedMaterial::SoybeanMeal))
            + u32::from((self.staged / FEED + u16::from(self.batch.is_some())) * MEAL);
        let meal_valid = if let Some(press) = press {
            self.external_meal_remaining == 0
                && meal_total
                    == u32::from(
                        stock
                            .oilseed
                            .get(&press.id)
                            .map_or(0, |state| state.meal_dispatched),
                    )
        } else {
            meal_total == u32::from(site.external_meal_capacity)
        };
        clock > 0
            && self != Self::new(site, press.is_some())
            && self.staged.is_multiple_of(FEED)
            && meal_valid
            && u32::from(self.corn) + u32::from(self.incoming(FeedMaterial::Corn))
                <= u32::from(site.corn.capacity)
            && u32::from(self.meal) + u32::from(self.incoming(FeedMaterial::SoybeanMeal))
                <= u32::from(site.meal.capacity)
            && self.delivery.is_none_or(|load| {
                load.quantity > 0
                    && load.quantity <= load.material.lot_limit()
                    && load.departed > 0
                    && load.departed <= clock
                    && clock < load.due
                    && load == FeedDelivery::new(&runs, load.material, load.quantity, load.departed)
            })
            && self.returning.is_none_or(|trip| {
                self.delivery.is_none()
                    && trip.unloaded > 0
                    && trip.unloaded <= clock
                    && clock < trip.due(&runs)
            })
            && self.batch.is_none_or(|b| {
                b.prepared > 0
                    && b.prepared <= clock
                    && clock < b.due
                    && b == FeedBatch::new(b.prepared)
            })
    }

    fn advance(
        &mut self,
        site: &FeedMill,
        source: &GrainElevator,
        press: Option<&OilseedPress>,
        runs: &MillRuns<'_>,
        stock: &mut Stock,
        tick: u64,
    ) {
        if self.batch.is_some_and(|batch| batch.due == tick) {
            self.batch = None;
            self.staged += FEED;
        }
        if self.returning.is_some_and(|trip| trip.due(runs) == tick) {
            self.returning = None;
        }
        if let Some(load) = self.delivery.filter(|load| load.due == tick) {
            self.delivery = None;
            self.returning = Some(FeedReturn {
                material: load.material,
                unloaded: tick,
            });
            match load.material {
                FeedMaterial::Corn => self.corn += load.quantity,
                FeedMaterial::SoybeanMeal => self.meal += load.quantity,
            }
        }
        let output = self
            .staged
            .checked_add_signed(stock.feed_delta(site))
            .expect("validated feed stock");
        if self.batch.is_none()
            && self.corn >= CORN
            && self.meal >= MEAL
            && site.finished.capacity - output >= FEED
        {
            self.corn -= CORN;
            self.meal -= MEAL;
            self.batch = Some(FeedBatch::new(tick));
        }
        if self.delivery.is_some() || self.returning.is_some() {
            return;
        }

        // The available elevator sacks already include every player and
        // factory stock edit. Reserve both inbound space and actual sacks.
        let corn = stock
            .grain_loadout(source)
            .min(site.corn.capacity - self.corn)
            .min(FeedMaterial::Corn.lot_limit());
        let meal = press
            .map_or(self.external_meal_remaining, |press| {
                stock.oilseed.get(&press.id).map_or(0, |state| state.meal())
            })
            .min(site.meal.capacity - self.meal)
            .min(FeedMaterial::SoybeanMeal.lot_limit());
        let (material, quantity) =
            if corn > 0 && (meal == 0 || self.corn / CORN <= self.meal / MEAL) {
                let at = StoreyPosition {
                    point: source.loadout.point,
                    level: 0,
                };
                stock.change((source.id, at), ItemKind::CornGrain, -(corn as i16));
                (FeedMaterial::Corn, corn)
            } else if meal > 0 {
                if let Some(press) = press {
                    stock
                        .oilseed
                        .get_mut(&press.id)
                        .expect("available meal has an owner")
                        .meal_dispatched += meal;
                    stock.revision = stock.revision.wrapping_add(1);
                } else {
                    self.external_meal_remaining -= meal;
                }
                (FeedMaterial::SoybeanMeal, meal)
            } else {
                return;
            };
        self.delivery = Some(FeedDelivery::new(runs, material, quantity, tick));
    }
}

impl Sandbox {
    pub(super) fn feed_mill_site(&self, id: Point) -> Option<&FeedMill> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        region.feed_mill(id)
    }

    pub fn feed_mill_stock(&self, id: Point) -> Option<FeedMillStock> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        let site = region.feed_mill(id)?;
        let press = region.oilseed_for_mill(id);
        let state = self
            .stock
            .feed
            .get(&id)
            .copied()
            .unwrap_or_else(|| FeedLedger::new(site, press.is_some()));
        Some(FeedMillStock {
            site: id,
            corn: state.corn,
            meal: state.meal,
            finished: self.stock.feed_packout(site),
            external_meal_remaining: state.external_meal_remaining,
            delivery: state.delivery,
            batch: state.batch,
            truck: state
                .delivery
                .and_then(|load| load.truck(site, press, self.inhabitant_tick()))
                .or_else(|| state.returning?.truck(site, self.inhabitant_tick())),
            returning: state.returning.is_some(),
            corn_drawn: state.corn_drawn(),
            finished_total: state.staged,
        })
    }

    pub(super) fn valid_feed_stock(&self, stock: &Stock, clock: u64) -> bool {
        if !stock.recipe.has_farm_supply() {
            return stock.feed.is_empty();
        }
        let WorldSource::Region(region) = self.worldgen() else {
            return stock.feed.is_empty();
        };
        region.feed_mills().iter().all(|site| {
            let state = stock.feed.get(&site.id);
            let waiting_for_press = region.oilseed_for_mill(site.id).is_some_and(|press| {
                stock
                    .oilseed
                    .get(&press.id)
                    .is_none_or(|state| state.meal_dispatched == 0)
            });
            (clock == 0 || state.is_some() || waiting_for_press)
                && state
                    .map_or(0, |s| s.staged)
                    .checked_add_signed(stock.feed_delta(site))
                    .is_some_and(|units| {
                        u32::from(units) + u32::from(state.map_or(0, |s| s.reserved()))
                            <= u32::from(site.finished.capacity)
                    })
        })
    }

    pub(crate) fn advance_agriculture_since(&mut self, first: u64, clock: u64) {
        if !self.stock.recipe.has_farm_supply() {
            return;
        }
        let source = self.generator.clone();
        let WorldSource::Region(region) = source.as_ref() else {
            return;
        };
        self.advance_markets_since(region, first, clock);
        self.advance_construction_since(region, first, clock);
        self.advance_corrugated_since(region, first, clock);
        if region.feed_mills().is_empty() {
            self.advance_grain_since(first, clock);
            return;
        }

        // Precompute site relationships once before entering the event loop.
        struct ElevCache<'a> {
            site: &'a worldgen::regional::GrainElevator,
            run: TruckRun<'a>,
            orig: super::grain::GrainLedger,
            state: super::grain::GrainLedger,
            delta: i16,
            next: u64,
            wake: bool,
        }
        let mut elev_entries: smallvec::SmallVec<[ElevCache<'_>; 16]> = region
            .grain_elevators()
            .iter()
            .map(|site| {
                let orig = self
                    .stock
                    .grain
                    .get(&site.id)
                    .copied()
                    .unwrap_or_else(|| super::grain::GrainLedger::new(site));
                let delta = self.stock.grain_delta(site);
                ElevCache {
                    site,
                    run: super::grain::intake_run(site),
                    orig,
                    state: orig,
                    delta,
                    next: first,
                    wake: true,
                }
            })
            .collect();

        struct MillCache<'a> {
            site: &'a worldgen::regional::FeedMill,
            elevator: &'a worldgen::regional::GrainElevator,
            press: Option<&'a worldgen::regional::OilseedPress>,
            runs: MillRuns<'a>,
            elev_idx: usize,
        }
        let mut mill_entries: smallvec::SmallVec<[MillCache<'_>; 16]> = smallvec::SmallVec::new();
        let mut mill_states: smallvec::SmallVec<[FeedLedger; 16]> = smallvec::SmallVec::new();
        let mut mill_origs: smallvec::SmallVec<[FeedLedger; 16]> = smallvec::SmallVec::new();
        for site in region.feed_mills() {
            if let Some(e_idx) = elev_entries.iter().position(|e| e.site.id == site.source) {
                let press = region.oilseed_for_mill(site.id);
                let orig = self
                    .stock
                    .feed
                    .get(&site.id)
                    .copied()
                    .unwrap_or_else(|| FeedLedger::new(site, press.is_some()));
                mill_entries.push(MillCache {
                    site,
                    elevator: elev_entries[e_idx].site,
                    press,
                    runs: MillRuns::new(site, elev_entries[e_idx].site, press),
                    elev_idx: e_idx,
                });
                mill_states.push(orig);
                mill_origs.push(orig);
            }
        }
        struct FarmCache<'a> {
            site: &'a worldgen::regional::LivestockFarm,
            mill: usize,
            run: TruckRun<'a>,
        }
        let mut farm_entries: smallvec::SmallVec<[FarmCache<'_>; 32]> = smallvec::SmallVec::new();
        for site in region.livestock_farms() {
            if let Some(mill_idx) = mill_entries.iter().position(|m| m.site.id == site.source) {
                farm_entries.push(FarmCache {
                    site,
                    mill: mill_idx,
                    run: super::livestock::feed_run(site, mill_entries[mill_idx].site),
                });
            }
        }
        let mut mill_next: smallvec::SmallVec<[u64; 16]> =
            smallvec::smallvec![first; mill_entries.len()];
        let mut farm_next: smallvec::SmallVec<[u64; 32]> =
            smallvec::smallvec![first; farm_entries.len()];
        let mut mill_wake: smallvec::SmallVec<[bool; 16]> =
            smallvec::smallvec![true; mill_entries.len()];
        let mut farm_wake: smallvec::SmallVec<[bool; 32]> =
            smallvec::smallvec![true; farm_entries.len()];
        let has_oilseed = !self.stock.oilseed.is_empty();

        // Facilities share this chronological event loop. A large elapsed
        // interval can neither borrow future stock nor skip a delivery.
        let mut tick = first;
        while tick <= clock {
            if has_oilseed {
                let mut oilseed_completed = false;
                for state in self.stock.oilseed.values_mut() {
                    if state.complete_at(tick) {
                        self.stock.revision = self.stock.revision.wrapping_add(1);
                        oilseed_completed = true;
                    }
                }
                if oilseed_completed {
                    mill_wake.fill(true);
                }
            }
            let mut grain_event: Option<u64> = None;
            for (e_idx, e) in elev_entries.iter_mut().enumerate() {
                if !e.wake && e.next > tick {
                    if e.next != u64::MAX {
                        grain_event = Some(grain_event.map_or(e.next, |v| v.min(e.next)));
                    }
                    continue;
                }
                e.wake = false;
                let prev_staged = e.state.staged;
                let e_next = e.state.step_one(e.site, &e.run, e.delta, tick);
                e.next = e_next.unwrap_or(u64::MAX);
                if let Some(n) = e_next {
                    grain_event = Some(grain_event.map_or(n, |v| v.min(n)));
                }
                if e.state.staged != prev_staged {
                    for (m_idx, mc) in mill_entries.iter().enumerate() {
                        if mc.elev_idx == e_idx {
                            mill_wake[m_idx] = true;
                        }
                    }
                }
            }
            let mut feed_event: Option<u64> = None;
            for (m_idx, mc) in mill_entries.iter().enumerate() {
                let (site, elevator, press, e_idx) = (mc.site, mc.elevator, mc.press, mc.elev_idx);
                if !mill_wake[m_idx] && mill_next[m_idx] > tick {
                    if mill_next[m_idx] != u64::MAX {
                        feed_event =
                            Some(feed_event.map_or(mill_next[m_idx], |v| v.min(mill_next[m_idx])));
                    }
                    continue;
                }
                mill_wake[m_idx] = false;
                let before = mill_states[m_idx];
                let mut state = before;
                // Keep stock.grain synchronized only if elevator changed staged so grain_loadout sees exact total.
                let e = &mut elev_entries[e_idx];
                if e.state.staged != e.orig.staged {
                    self.stock.grain.insert(e.site.id, e.state);
                }
                let prev_delta = e.delta;
                state.advance(site, elevator, press, &mc.runs, &mut self.stock, tick);
                let new_delta = self.stock.grain_delta(elevator);
                if new_delta != prev_delta {
                    e.delta = new_delta;
                    let loadout = e
                        .state
                        .staged
                        .checked_add_signed(new_delta)
                        .expect("validated grain stock");
                    let updated_next = e.state.event_after(e.site, &e.run, loadout, tick);
                    e.next = updated_next.unwrap_or(u64::MAX);
                    if let Some(n) = updated_next {
                        grain_event = Some(grain_event.map_or(n, |v| v.min(n)));
                    }
                }
                if state != before {
                    if state.staged != before.staged || state.reserved() != before.reserved() {
                        self.stock.revision = self.stock.revision.wrapping_add(1);
                    }
                    if state.staged > before.staged {
                        for (f_idx, farm) in farm_entries.iter().enumerate() {
                            if farm.mill == m_idx {
                                farm_wake[f_idx] = true;
                            }
                        }
                    }
                    mill_states[m_idx] = state;
                }
                let m_next = [
                    state.batch.map(|batch| batch.due),
                    state.delivery.map(|load| load.due),
                    state.returning.map(|trip| trip.due(&mc.runs)),
                ]
                .into_iter()
                .flatten()
                .min();
                mill_next[m_idx] = m_next.unwrap_or(u64::MAX);
                if let Some(n) = m_next {
                    feed_event = Some(feed_event.map_or(n, |v| v.min(n)));
                }
            }
            let mut herd_event: Option<u64> = None;
            for (f_idx, farm) in farm_entries.iter().enumerate() {
                let (site, m_idx) = (farm.site, farm.mill);
                if !farm_wake[f_idx] && farm_next[f_idx] > tick {
                    if farm_next[f_idx] != u64::MAX {
                        herd_event =
                            Some(herd_event.map_or(farm_next[f_idx], |v| v.min(farm_next[f_idx])));
                    }
                    continue;
                }
                farm_wake[f_idx] = false;
                let mill = mill_entries[m_idx].site;
                // Ensure stock.feed reflects latest mill_states for feed_packout.
                if mill_states[m_idx] != mill_origs[m_idx] {
                    self.stock.feed.insert(mill.id, mill_states[m_idx]);
                }
                let f_next = self.stock.advance_livestock(site, mill, &farm.run, tick);
                if f_next == tick.checked_add(1) {
                    mill_wake[m_idx] = true;
                }
                farm_next[f_idx] = f_next.unwrap_or(u64::MAX);
                if let Some(n) = f_next {
                    herd_event = Some(herd_event.map_or(n, |v| v.min(n)));
                }
            }
            let oilseed_event = if has_oilseed {
                self.stock
                    .oilseed
                    .values()
                    .filter_map(|state| state.batch.map(|batch| batch.due))
                    .min()
            } else {
                None
            };
            let Some(next) = feed_event
                .into_iter()
                .chain(grain_event)
                .chain(herd_event)
                .chain(oilseed_event)
                .min()
                .filter(|next| *next > tick)
            else {
                break;
            };
            if next > clock {
                break;
            }
            tick = next;
        }
        for e in elev_entries {
            if e.state != e.orig {
                if e.state.staged != e.orig.staged {
                    self.stock.revision = self.stock.revision.wrapping_add(1);
                }
                self.stock.grain.insert(e.site.id, e.state);
            }
        }
        for (m_idx, mc) in mill_entries.iter().enumerate() {
            if mill_states[m_idx] != mill_origs[m_idx] {
                self.stock.feed.insert(mc.site.id, mill_states[m_idx]);
            }
        }
    }
}

impl Stock {
    pub(super) fn feed_packout(&self, site: &FeedMill) -> u16 {
        self.feed
            .get(&site.id)
            .map_or(0, |state| state.staged)
            .checked_add_signed(self.feed_delta(site))
            .expect("validated feed stock")
    }

    fn feed_delta(&self, site: &FeedMill) -> i16 {
        let at = StoreyPosition {
            point: site.finished.point,
            level: 0,
        };
        self.changes
            .get(&(site.id, at))
            .and_then(|changes| changes.get(&ItemKind::PelletedFeed))
            .copied()
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SaveError, WORLD_TICK};

    #[test]
    fn paired_mill_waits_for_both_inputs_and_preserves_prepared_batches() {
        let region = worldgen::regional::RegionalWorld::with_version(
            83557,
            worldgen::regional::FEED_MILL_REGION_GENERATOR_VERSION,
        )
        .unwrap();
        let start = region.feed_mills()[0].staff_route[0];
        let mut world = Sandbox::from_region_at(region, start).expect("signed feed mill route");
        assert!(world.active_building_plan().is_none());
        let WorldSource::Region(region) = world.worldgen() else {
            panic!("region")
        };
        let site = region.feed_mills()[0].clone();
        let source = region.grain_elevator(site.source).unwrap().clone();
        let view = |w: &Sandbox| w.feed_mill_stock(site.id).unwrap();
        let conservation = |w: &Sandbox| {
            let grain = w.grain_elevator_stock(source.id).unwrap();
            let WorldSource::Region(region) = w.worldgen() else {
                panic!("region")
            };
            let drawn: u32 = region
                .feed_mills()
                .iter()
                .filter(|mill| mill.source == source.id)
                .map(|mill| w.feed_mill_stock(mill.id).unwrap().corn_drawn)
                .sum();
            assert_eq!(
                drawn
                    + [
                        grain.field_remaining,
                        grain.intake,
                        grain.loadout,
                        grain.shipment.map_or(0, |shipment| shipment.quantity)
                    ]
                    .into_iter()
                    .map(u32::from)
                    .sum::<u32>(),
                u32::from(source.field_capacity)
            );
            let feed = view(w);
            let meal_truck = feed
                .delivery
                .filter(|delivery| delivery.material == FeedMaterial::SoybeanMeal)
                .map_or(0, |delivery| delivery.quantity);
            assert_eq!(
                feed.external_meal_remaining
                    + feed.meal
                    + meal_truck
                    + (feed.finished_total / FEED + u16::from(feed.batch.is_some())) * MEAL,
                site.external_meal_capacity
            );
        };
        assert_eq!(view(&world).corn_drawn, 0);
        assert_eq!(view(&world).finished, 0);
        let initial = world.to_json().unwrap();
        assert!(!initial.contains("\"feed\""));

        world.advance_time(WORLD_TICK);
        let initial_delivery = view(&world).delivery.unwrap();
        assert_eq!(initial_delivery.material, FeedMaterial::SoybeanMeal);
        world.advance_time(WORLD_TICK * u32::try_from(initial_delivery.due - 1).unwrap());
        assert_eq!(view(&world).meal, initial_delivery.quantity);
        assert_eq!(view(&world).corn, 0);
        assert_eq!(view(&world).batch, None);
        assert_eq!(view(&world).finished, 0);
        assert!(view(&world).returning);
        assert_eq!(view(&world).delivery, None);
        assert_eq!(view(&world).truck, Some(site.meal_truck));
        conservation(&world);

        let before_first_batch = world.to_json().unwrap();
        let mut fast = world.restore_json(&before_first_batch).unwrap();
        assert_eq!(fast.to_json().unwrap(), before_first_batch);
        let arrival = FeedReturn {
            material: initial_delivery.material,
            unloaded: initial_delivery.due,
        };
        let exit = arrival.due(&MillRuns::new(&site, &source, None));
        let mut steps = u32::try_from(exit - initial_delivery.due - 1).unwrap();
        world.advance_time(WORLD_TICK * steps);
        assert!(view(&world).returning);
        assert_eq!(view(&world).delivery, None);
        assert_eq!(view(&world).truck, site.truck_route.last().copied());
        while view(&world).batch.is_none() && steps < 4000 {
            world.advance_time(WORLD_TICK);
            steps += 1;
        }
        let batch = view(&world)
            .batch
            .expect("actual paired loadout supplied a batch");
        assert_eq!(batch.prepared, world.inhabitant_tick());
        assert_eq!(view(&world).finished, 0);
        fast.advance_time(WORLD_TICK * steps);
        assert_eq!(world.to_json().unwrap(), fast.to_json().unwrap());
        conservation(&fast);

        let prepared = world.to_json().unwrap();
        let mut restored = world.restore_json(&prepared).unwrap();
        assert_eq!(restored.to_json().unwrap(), prepared);
        let mut invalid: serde_json::Value = serde_json::from_str(&prepared).unwrap();
        let edit = invalid["stock"]["feed"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|state| {
                serde_json::from_value::<Point>(state["site"].clone()).unwrap() == site.id
            })
            .unwrap();
        edit["batch"]["due"] = serde_json::json!(batch.due + 1);
        assert!(matches!(
            world.restore_json(&invalid.to_string()),
            Err(SaveError::InvalidStock)
        ));
        let duration = u32::try_from(batch.due - batch.prepared).unwrap();
        world.advance_time(WORLD_TICK * duration);
        for _ in 0..duration {
            restored.advance_time(WORLD_TICK);
        }
        assert_eq!(view(&world).finished, FEED);
        assert_eq!(world.to_json().unwrap(), restored.to_json().unwrap());
        conservation(&world);

        world.advance_time(WORLD_TICK * 20000);
        let full = view(&world);
        assert_eq!(full.finished, site.finished.capacity);
        assert!(full.corn >= CORN);
        assert!(full.meal >= MEAL);
        assert_eq!(full.batch, None);
        world.advance_time(WORLD_TICK * 20000);
        assert_eq!(view(&world), full);
        conservation(&world);

        let finished = StoreyPosition {
            point: site.finished.point,
            level: 0,
        };
        for &next in site.staff_route.iter().chain(&site.operating_route) {
            let from = world.player();
            if next == from {
                continue;
            }
            if !world.can_step_between(from, next) {
                assert_eq!(
                    world.interact(next),
                    crate::ActionResult::DoorOpened,
                    "{from:?} to {next:?}"
                );
            }
            assert!(
                world.step(next.x - from.x, next.y - from.y),
                "{from:?} to {next:?}"
            );
            if next == site.finished.stand {
                break;
            }
        }
        assert_eq!(world.player(), site.finished.stand);
        assert_eq!(world.active_building_plan().map(|b| b.id), Some(site.id));
        assert!(!world.can_step_between(site.finished.stand, site.finished.point));
        assert_eq!(world.nearby_stock().unwrap().at, finished);
        assert!(world.take_item(finished, ItemKind::PelletedFeed));
        assert!(world.put_item(finished, ItemKind::PelletedFeed));
        assert_eq!(view(&world), full);
        for _ in 0..FEED {
            assert!(world.take_item(finished, ItemKind::PelletedFeed));
        }
        world.advance_time(WORLD_TICK);
        let batch = view(&world).batch.expect("prepare when a pallet is freed");
        assert!(!world.put_item(finished, ItemKind::PelletedFeed));
        let reserved = world.to_json().unwrap();
        let mut warm = world.restore_json(&reserved).unwrap();
        assert_eq!(warm.to_json().unwrap(), reserved);
        warm.advance_time(WORLD_TICK * u32::try_from(batch.due - batch.prepared).unwrap());
        assert_eq!(view(&warm).finished, full.finished);
        assert_eq!(view(&warm).finished_total, full.finished_total + FEED);
        assert_eq!(
            warm.inventory()
                .into_iter()
                .find(|item| item.item == ItemKind::PelletedFeed)
                .unwrap()
                .quantity,
            FEED
        );
        conservation(&warm);
    }
}
