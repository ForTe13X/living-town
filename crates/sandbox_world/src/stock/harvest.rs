//! Finite field harvests, retained waybills and delivery to a physical input rack.
use super::*;
use crate::WorldSource;
use worldgen::regional::{FactorySector, PrimaryCrop, PrimaryPlot};

const LOAD: u16 = 8;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Harvest {
    pub plot: PrimaryPlot,
    pub handpicked: u16,
    pub shipped: u16,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProduceLoad {
    pub plot: PrimaryPlot,
    pub shed: Point,
    pub factory: Point,
    pub rack: StoreyPosition,
    pub quantity: u16,
    pub departed: u64,
    pub due: u64,
}
fn crop_for(sector: FactorySector) -> Option<PrimaryCrop> {
    match sector {
        FactorySector::TextileMill => Some(PrimaryCrop::FiberField),
        FactorySector::WoodProducts => Some(PrimaryCrop::Woodlot),
        FactorySector::FoodProcessing => Some(PrimaryCrop::Orchard),
        FactorySector::Metalworking => None,
    }
}
pub fn raw_item(crop: PrimaryCrop) -> ItemKind {
    match crop {
        PrimaryCrop::FiberField => ItemKind::Fiber,
        PrimaryCrop::Woodlot => ItemKind::Timber,
        PrimaryCrop::Orchard => ItemKind::Apple,
    }
}
fn distance(a: Point, b: Point) -> u64 {
    u64::from(a.x.abs_diff(b.x)) + u64::from(a.y.abs_diff(b.y))
}
impl ProduceLoad {
    fn duration(self, door: Point) -> u64 {
        // Gather at the farm shed, then haul to the plant loading door.
        8 + distance(self.plot.anchor, self.shed).div_ceil(3) + freight::transit(self.shed, door)
    }
}
impl Stock {
    fn orchard_loads(&self) -> impl Iterator<Item = (PrimaryPlot, u16, bool)> {
        self.market_loads()
            .map(|(load, received)| (load.plot, load.quantity, received))
            .chain(
                self.grocery_loads()
                    .map(|(load, received)| (load.plot, load.quantity, received)),
            )
    }

    fn picked(&self, plot: PrimaryPlot) -> u64 {
        self.harvests
            .iter()
            .filter(|h| h.plot == plot)
            .map(|h| u64::from(h.handpicked) + u64::from(h.shipped))
            .sum::<u64>()
    }
    pub(super) fn push_produce_received(&mut self, load: ProduceLoad) {
        if self.produce_received.len() >= MAX_RECENT_RECEIPTS {
            let evicted = self.produce_received.remove(0);
            *self
                .evicted_produce_received
                .entry(raw_item(evicted.plot.crop))
                .or_default() += u64::from(evicted.quantity);
        }
        self.produce_received.push(load);
    }

    pub(super) fn total_produce_received(&self) -> u64 {
        self.evicted_produce_received.values().sum::<u64>()
            + self
                .produce_received
                .iter()
                .map(|load| u64::from(load.quantity))
                .sum::<u64>()
    }

    pub(super) fn harvest_plot(&mut self, plot: PrimaryPlot, handpicked: u16, shipped: u16) {
        if let Some(h) = self.harvests.iter_mut().find(|h| h.plot == plot) {
            h.handpicked += handpicked;
            h.shipped += shipped;
        } else {
            self.harvests.push(Harvest {
                plot,
                handpicked,
                shipped,
            });
        }
        if plot.crop == PrimaryCrop::Orchard {
            self.market_wake = market_receiving::MarketWake::Unscheduled;
        }
    }
}
impl Sandbox {
    pub fn fresh_primary_visit(&self, crop: PrimaryCrop) -> Option<Self> {
        let WorldSource::Region(r) = self.worldgen() else {
            return None;
        };
        let plot = r.nearest_primary_plot(self.player(), crop)?;
        let mut visitor = Self::from_shared_source(self.generator.clone());
        let at = StoreyPosition {
            point: plot.anchor,
            level: 0,
        };
        visitor.restore_position(at).then_some(visitor)
    }
    pub(crate) fn harvest_backed(&self) -> bool {
        self.stock.recipe.has_farm_supply()
    }
    pub fn produce_in_transit(&self) -> &[ProduceLoad] {
        &self.stock.incoming
    }
    pub fn produce_received(&self) -> &[ProduceLoad] {
        &self.stock.produce_received
    }
    pub fn total_produce_received(&self) -> u64 {
        self.stock.total_produce_received()
    }
    pub fn plot_remaining(&self, plot: PrimaryPlot) -> u16 {
        u64::from(plot.capacity).saturating_sub(self.stock.picked(plot)) as u16
    }
    pub fn nearby_plots(&self, near: Point, radius: u16) -> Vec<PrimaryPlot> {
        let WorldSource::Region(r) = self.worldgen() else {
            return vec![];
        };
        if !self.stock.recipe.has_farm_supply() {
            return vec![];
        }
        r.farmsteads()
            .iter()
            .filter(|f| {
                f.shed.x.abs_diff(near.x).max(f.shed.y.abs_diff(near.y)) <= 1028 + u32::from(radius)
            })
            .flat_map(|f| {
                [
                    PrimaryCrop::Orchard,
                    PrimaryCrop::FiberField,
                    PrimaryCrop::Woodlot,
                ]
                .into_iter()
                .filter_map(|c| r.primary_plot(*f, c))
            })
            .filter(|p| {
                p.cells()
                    .any(|c| c.x.abs_diff(near.x).max(c.y.abs_diff(near.y)) <= u32::from(radius))
            })
            .collect()
    }
    pub fn harvest_nearby(&mut self) -> Option<ItemKind> {
        if !self.activity.is_free()
            || self.player_level() != 0
            || self.active_building_plan().is_some()
        {
            return None;
        }
        let here = self.player();
        let plot = self
            .nearby_plots(here, 1)
            .into_iter()
            .find(|p| p.cells().any(|c| distance(c, here) <= 1) && self.plot_remaining(*p) > 0)?;
        let item = raw_item(plot.crop);
        let q = self.stock.pocket.entry(item).or_default();
        *q = q.checked_add(1)?;
        self.stock.harvest_plot(plot, 1, 0);
        self.stock.revision = self.stock.revision.wrapping_add(1);
        Some(item)
    }
    pub(crate) fn order_produce(&mut self, id: Point, clock: u64) {
        if !self.stock.recipe.has_farm_supply()
            || self.stock.incoming.iter().any(|s| s.factory == id)
        {
            return;
        }
        let Some((site, sector)) = self
            .industrial_site_at(id)
            .filter(|s| s.id == id)
            .and_then(|s| Some((s, s.factory?)))
        else {
            return;
        };
        let Some(crop) = crop_for(sector) else { return };
        let raw = raw_item(crop);
        let bins = self.stock_on_floor(0);
        let inputs: Vec<_> = bins
            .iter()
            .filter(|b| b.role == PropRole::Shelf && b.room != RoomKind::Storage)
            .collect();
        if inputs
            .iter()
            .flat_map(|b| b.stacks.iter())
            .filter(|s| s.item == raw)
            .map(|s| u32::from(s.quantity))
            .sum::<u32>()
            > 2
        {
            return;
        }
        let Some(rack) = inputs
            .into_iter()
            .filter(|b| b.stacks.iter().map(|s| s.quantity).sum::<u16>() <= CAPACITY - LOAD)
            .min_by_key(|b| (distance(b.at.point, site.loading_door), b.at))
            .map(|b| b.at)
        else {
            return;
        };
        let WorldSource::Region(r) = self.worldgen() else {
            return;
        };
        let mut farms = r.farmsteads().to_vec();
        farms.sort_unstable_by_key(|f| (distance(f.shed, site.loading_door), f.id));
        let Some((plot, shed, quantity)) = farms.into_iter().find_map(|f| {
            let plot = r.primary_plot(f, crop)?;
            let quantity = self.plot_remaining(plot).min(LOAD);
            (quantity > 0).then_some((plot, f.shed, quantity))
        }) else {
            return;
        };
        let mut load = ProduceLoad {
            plot,
            shed,
            factory: id,
            rack,
            quantity,
            departed: clock,
            due: clock,
        };
        load.due = clock.saturating_add(load.duration(site.loading_door));
        self.stock.harvest_plot(plot, 0, quantity);
        self.stock.incoming.push(load);
        self.stock.revision = self.stock.revision.wrapping_add(1);
    }
    pub(super) fn receive_produce(&mut self, clock: u64) {
        if !self.stock.incoming.iter().any(|s| s.due <= clock) {
            return;
        }
        for s in std::mem::take(&mut self.stock.incoming) {
            if s.due > clock
                || !self.regional_bin(s.factory, s.rack).is_some_and(|b| {
                    b.stacks.iter().map(|g| g.quantity).sum::<u16>() + s.quantity <= CAPACITY
                })
            {
                self.stock.incoming.push(s);
                continue;
            }
            self.stock.change(
                (s.factory, s.rack),
                raw_item(s.plot.crop),
                s.quantity as i16,
            );
            self.stock.push_produce_received(s);
        }
    }
    pub(super) fn valid_harvests(
        &self,
        stock: &Stock,
        clock: u64,
        balance: &mut BTreeMap<ItemKind, i64>,
    ) -> bool {
        if stock.harvests.is_empty()
            && stock.incoming.is_empty()
            && stock.produce_received.is_empty()
            && stock.evicted_produce_received.is_empty()
            && stock.grocery_evicted_apples() == 0
            && stock.market_evicted_apples() == 0
            && stock.orchard_loads().next().is_none()
        {
            return true;
        }
        let WorldSource::Region(r) = self.worldgen() else {
            return false;
        };
        if !stock.recipe.has_farm_supply() {
            return false;
        }
        let mut plots = BTreeMap::new();
        for p in stock
            .harvests
            .iter()
            .map(|h| h.plot)
            .chain(
                stock
                    .incoming
                    .iter()
                    .chain(&stock.produce_received)
                    .map(|s| s.plot),
            )
            .chain(stock.orchard_loads().map(|(plot, _, _)| plot))
        {
            let key = (p.farm, p.crop);
            if let std::collections::btree_map::Entry::Vacant(e) = plots.entry(key) {
                let Some(f) = r.farmsteads().iter().find(|f| f.id == p.farm) else {
                    return false;
                };
                if r.primary_plot(*f, p.crop) != Some(p) || stock.picked(p) > u64::from(p.capacity)
                {
                    return false;
                }
                e.insert((p, f.shed));
            }
            if plots[&key].0 != p {
                return false;
            }
        }
        let mut expected_evicted = stock.evicted_produce_received.clone();
        let apple_evicted = stock
            .grocery_evicted_apples()
            .saturating_add(stock.market_evicted_apples());
        if apple_evicted > 0 {
            *expected_evicted.entry(ItemKind::Apple).or_default() += apple_evicted;
        }
        expected_evicted.retain(|_, &mut v| v > 0);
        let mut missing_by_item = BTreeMap::<ItemKind, u64>::new();
        let mut manual = std::collections::BTreeSet::new();
        for h in &stock.harvests {
            let manifested = stock
                .incoming
                .iter()
                .chain(&stock.produce_received)
                .filter(|s| s.plot == h.plot)
                .map(|s| u64::from(s.quantity))
                .chain(
                    stock
                        .orchard_loads()
                        .filter(|(plot, _, _)| *plot == h.plot)
                        .map(|(_, quantity, _)| u64::from(quantity)),
                )
                .sum::<u64>();
            if (h.handpicked == 0 && h.shipped == 0)
                || u64::from(h.shipped) < manifested
                || (expected_evicted.is_empty() && u64::from(h.shipped) != manifested)
                || !manual.insert((h.plot.farm, h.plot.crop))
            {
                return false;
            }
            let diff = u64::from(h.shipped) - manifested;
            if diff > 0 {
                *missing_by_item.entry(raw_item(h.plot.crop)).or_default() += diff;
            }
            *balance.entry(raw_item(h.plot.crop)).or_default() += i64::from(h.handpicked);
        }
        if missing_by_item != expected_evicted {
            return false;
        }
        for (item, qty) in expected_evicted {
            *balance.entry(item).or_default() += i64::try_from(qty).unwrap_or(i64::MAX);
        }
        let mut orders = std::collections::BTreeSet::new();
        for (s, received) in stock
            .incoming
            .iter()
            .map(|s| (s, false))
            .chain(stock.produce_received.iter().map(|s| (s, true)))
        {
            let Some(site) = self
                .industrial_site_at(s.factory)
                .filter(|f| f.id == s.factory)
            else {
                return false;
            };
            if !manual.contains(&(s.plot.farm, s.plot.crop))
                || s.quantity == 0
                || s.quantity > LOAD
                || s.shed != plots[&(s.plot.farm, s.plot.crop)].1
                || site.factory.and_then(crop_for) != Some(s.plot.crop)
                || s.departed > clock
                || (received && s.due > clock)
                || s.due != s.departed.saturating_add(s.duration(site.loading_door))
                || !orders.insert((s.factory, s.departed))
                || s.rack.level != 0
                || !self
                    .regional_bin(s.factory, s.rack)
                    .is_some_and(|c| c.role == PropRole::Shelf && c.room != RoomKind::Storage)
            {
                return false;
            }
            // In-flight produce has left the plot but has yet to enter usable stock.
            if received {
                *balance.entry(raw_item(s.plot.crop)).or_default() += i64::from(s.quantity);
            }
        }
        for (plot, quantity, received) in stock.orchard_loads() {
            if !manual.contains(&(plot.farm, plot.crop)) {
                return false;
            }
            if received {
                *balance.entry(ItemKind::Apple).or_default() += i64::from(quantity);
            }
        }
        true
    }
}
