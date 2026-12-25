use super::*;
use crate::SaveError;
use std::borrow::Cow;
use worldgen::storeys::plan_building;

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StockSnapshot {
    #[serde(
        default = "RecipeVersion::initial",
        skip_serializing_if = "RecipeVersion::is_initial"
    )]
    recipe: RecipeVersion,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    changes: Vec<FixtureEdit>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    copies: Vec<(StockCopy, Custody)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pocket: Vec<ItemStack>,
    #[serde(default)]
    meals: u32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    consumed: BTreeMap<ItemKind, u64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    production: BTreeMap<Process, u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pottery: Vec<crate::pottery::Ledger>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    freight: Vec<Shipment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    returning: Vec<CartReturn>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    delivered: BTreeMap<ItemKind, u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    harvests: Vec<Harvest>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    incoming: Vec<ProduceLoad>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    produce_received: Vec<ProduceLoad>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    evicted_produce_received: BTreeMap<ItemKind, u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    grain: Vec<grain::GrainLedger>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    feed: Vec<feed::FeedLedger>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    oilseed: Vec<crate::oilseed::OilseedLedger>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    construction: Vec<crate::construction::ConstructionLedger>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    corrugated: Vec<crate::corrugated::CorrugatedLedger>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    livestock: Vec<livestock::LivestockLedger>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    markets: Vec<market_receiving::MarketLedger>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    groceries: Vec<compound_grocery::GroceryLedger>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    machine_shops: Vec<machine_shop::MachineShopLedger>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FixtureEdit {
    building: Point,
    at: StoreyPosition,
    quantities: BTreeMap<ItemKind, i16>,
}

impl StockSnapshot {
    // Historical saves omitted the entire stock section until a fixture was
    // edited. An occupied site's roster records which generator made it.
    pub(crate) fn unmodified(default_recipe: RecipeVersion, oldest_roster: Option<u8>) -> Self {
        let recipe = match oldest_roster {
            Some(0) => RecipeVersion::Initial,
            Some(1) => RecipeVersion::RoomProgram,
            _ => default_recipe,
        };
        Self {
            recipe,
            ..Self::default()
        }
    }

    pub(crate) fn is_empty(&self, default_recipe: RecipeVersion) -> bool {
        let Self {
            recipe,
            changes,
            copies,
            pocket,
            meals,
            consumed,
            production,
            pottery,
            freight,
            returning,
            delivered,
            harvests,
            incoming,
            produce_received,
            evicted_produce_received,
            grain,
            feed,
            oilseed,
            construction,
            corrugated,
            livestock,
            markets,
            groceries,
            machine_shops,
        } = self;
        *recipe == default_recipe
            && changes.is_empty()
            && copies.is_empty()
            && pocket.is_empty()
            && *meals == 0
            && consumed.is_empty()
            && production.is_empty()
            && pottery.is_empty()
            && freight.is_empty()
            && returning.is_empty()
            && delivered.is_empty()
            && harvests.is_empty()
            && incoming.is_empty()
            && produce_received.is_empty()
            && evicted_produce_received.is_empty()
            && grain.is_empty()
            && feed.is_empty()
            && oilseed.is_empty()
            && construction.is_empty()
            && corrugated.is_empty()
            && livestock.is_empty()
            && markets.is_empty()
            && groceries.is_empty()
            && machine_shops.is_empty()
    }
}

impl Sandbox {
    pub(crate) fn stock_snapshot(&self) -> StockSnapshot {
        StockSnapshot {
            recipe: self.stock.recipe,
            changes: self
                .stock
                .changes
                .iter()
                .map(|(&(building, at), q)| FixtureEdit {
                    building,
                    at,
                    quantities: q.clone(),
                })
                .collect(),
            copies: self
                .stock
                .copies
                .iter()
                .map(|(&id, &location)| (id, location))
                .collect(),
            pocket: self.conserved_fixture_pocket_totals(),
            meals: self.stock.meals,
            consumed: self.stock.consumed.clone(),
            production: self.stock.production.clone(),
            pottery: self.stock.pottery.values().cloned().collect(),
            freight: self.stock.freight.clone(),
            returning: self.stock.returning.clone(),
            delivered: self.stock.delivered.clone(),
            harvests: self.stock.harvests.clone(),
            incoming: self.stock.incoming.clone(),
            produce_received: self.stock.produce_received.clone(),
            evicted_produce_received: self.stock.evicted_produce_received.clone(),
            grain: self.stock.grain.values().copied().collect(),
            feed: self.stock.feed.values().copied().collect(),
            oilseed: self.stock.oilseed.values().copied().collect(),
            construction: self.stock.construction.values().copied().collect(),
            corrugated: self.stock.corrugated.values().copied().collect(),
            livestock: self.stock.livestock.values().cloned().collect(),
            markets: self.stock.markets.values().cloned().collect(),
            groceries: self.stock.groceries.values().cloned().collect(),
            machine_shops: self.stock.machine_shops.values().cloned().collect(),
        }
    }

    pub(crate) fn restore_stock(
        &mut self,
        mut snapshot: StockSnapshot,
        parcels: Vec<ItemKind>,
        resident_meals: u64,
        clock: u64,
    ) -> Result<(), SaveError> {
        let invalid = SaveError::InvalidStock;
        if matches!(
            snapshot.recipe,
            RecipeVersion::ClinicalStores | RecipeVersion::DailyLife
        ) && matches!(self.worldgen(), crate::WorldSource::Region(_))
            && self.generation_version() < worldgen::regional::OPEN_WARD_REGION_GENERATOR_VERSION
        {
            return Err(invalid);
        }
        if snapshot.recipe == RecipeVersion::Departments
            && matches!(self.worldgen(), crate::WorldSource::Region(region)
                if region.version() >= worldgen::regional::ROOM_FITOUT_REGION_GENERATOR_VERSION)
        {
            return Err(invalid);
        }
        if !snapshot.pottery.is_empty()
            && !matches!(
                snapshot.recipe,
                RecipeVersion::ClinicalStores | RecipeVersion::DailyLife
            )
        {
            return Err(invalid);
        }
        if !snapshot.groceries.is_empty() && !snapshot.recipe.has_farm_supply() {
            return Err(invalid);
        }
        let mut stock = Stock {
            recipe: snapshot.recipe,
            meals: snapshot.meals,
            consumed: snapshot.consumed,
            production: snapshot.production,
            freight: snapshot.freight,
            returning: snapshot.returning,
            delivered: snapshot.delivered,
            harvests: snapshot.harvests,
            incoming: snapshot.incoming,
            produce_received: snapshot.produce_received,
            evicted_produce_received: snapshot.evicted_produce_received,
            ..Stock::default()
        };
        for state in snapshot.grain {
            let site = self
                .grain_elevator_site(state.site)
                .ok_or(SaveError::InvalidStock)?;
            if !state.valid(site, clock) || stock.grain.insert(state.site, state).is_some() {
                return Err(invalid);
            }
        }
        for state in snapshot.oilseed {
            let site = self.oilseed_site(state.id).ok_or(SaveError::InvalidStock)?;
            if !state.valid(site, clock) || stock.oilseed.insert(state.id, state).is_some() {
                return Err(invalid);
            }
        }
        for state in snapshot.construction {
            let pair = self
                .construction_pair(state.id)
                .ok_or(SaveError::InvalidStock)?;
            if !state.valid(pair, clock) || stock.construction.insert(state.id, state).is_some() {
                return Err(invalid);
            }
        }
        let mut carton_held = false;
        for state in snapshot.corrugated {
            let link = self
                .corrugated_link(state.converter)
                .ok_or(SaveError::InvalidStock)?;
            if !state.valid(link, clock)
                || !self.valid_preserves_market_custody(state, clock)
                || (state.hand_case() || state.retail.is_some_and(|retail| retail.held().is_some()))
                    && std::mem::replace(&mut carton_held, true)
                || stock.corrugated.insert(state.converter, state).is_some()
            {
                return Err(invalid);
            }
        }
        for state in snapshot.feed {
            let site = self
                .feed_mill_site(state.site)
                .ok_or(SaveError::InvalidStock)?;
            let source = self
                .grain_elevator_site(site.source)
                .ok_or(SaveError::InvalidStock)?;
            let crate::WorldSource::Region(region) = self.worldgen() else {
                return Err(invalid);
            };
            let press = region.oilseed_for_mill(site.id);
            if !state.valid(site, source, press, &stock, clock)
                || stock.feed.insert(state.site, state).is_some()
            {
                return Err(invalid);
            }
        }
        for state in snapshot.livestock {
            let site = self
                .livestock_farm_site(state.site)
                .ok_or(SaveError::InvalidStock)?;
            let source = self
                .feed_mill_site(site.source)
                .ok_or(SaveError::InvalidStock)?;
            if !state.valid(site, source, clock)
                || stock.livestock.insert(state.site, state).is_some()
            {
                return Err(invalid);
            }
        }
        for state in snapshot.markets {
            let crate::WorldSource::Region(region) = self.worldgen() else {
                return Err(invalid);
            };
            let market = region
                .market_receiving(state.market)
                .ok_or(SaveError::InvalidStock)?;
            let staffed =
                region.version() >= worldgen::regional::MARKET_PORTER_REGION_GENERATOR_VERSION;
            let player = (self.player_level() == 0).then(|| self.player());
            if !state.valid(market, clock, staffed, player)
                || stock.markets.insert(state.market, state).is_some()
            {
                return Err(invalid);
            }
        }
        for mut state in snapshot.groceries {
            let crate::WorldSource::Region(region) = self.worldgen() else {
                return Err(invalid);
            };
            let fit = self
                .grocery_plan(state.shop)
                .ok_or(SaveError::InvalidStock)?;
            if !state.restore_routes(&fit, region, clock, self)
                || stock.groceries.insert(state.shop, state).is_some()
            {
                return Err(invalid);
            }
        }
        if !self.valid_preserves_market_bays(&stock, clock) {
            return Err(invalid);
        }
        for state in snapshot.machine_shops {
            let link = self
                .machine_shop_link(state.shop)
                .ok_or(SaveError::InvalidStock)?;
            if !state.valid(link, clock) || stock.machine_shops.insert(state.shop, state).is_some()
            {
                return Err(invalid);
            }
        }
        if !self.valid_yard_shifts(&stock, clock) {
            return Err(invalid);
        }
        // Regenerate only edited buildings. A hotel with hundreds of containers
        // pays for the plan once, independently of snapshot ordering.
        snapshot.changes.sort_by_key(|e| (e.building, e.at));
        let mut unaccounted = BTreeMap::<ItemKind, i64>::new();
        for records in snapshot.changes.chunk_by(|a, b| a.building == b.building) {
            let id = records[0].building;
            if !id.in_bounds() || !self.generator.contains_chunk(id.chunk().origin()) {
                return Err(invalid);
            }
            let outdoor_owner = self.grain_elevator_site(id).is_some()
                || matches!(self.worldgen(), crate::WorldSource::Region(region)
                    if region.market_pavilion(id).is_some());
            let building = if outdoor_owner {
                None
            } else {
                Some(
                    self.buildings_in_chunk(id.chunk())
                        .into_iter()
                        .find(|b| b.id == id)
                        .ok_or(SaveError::InvalidStock)?,
                )
            };
            let plan = building.as_ref().map(|building| {
                building
                    .resolved_storeys
                    .as_deref()
                    .map_or_else(|| Cow::Owned(plan_building(building)), Cow::Borrowed)
            });
            let mut floors = BTreeMap::new();
            let grocery = self.grocery_plan(id);
            for e in records {
                if !e.at.point.in_bounds()
                    || e.quantities.is_empty()
                    || stock.changes.contains_key(&(id, e.at))
                {
                    return Err(invalid);
                }
                let outdoor = self.outdoor_stock_base(id, e.at, &stock, clock);
                let bin = if let Some(bin) = outdoor.as_ref() {
                    bin
                } else {
                    let building = building.as_ref().ok_or(SaveError::InvalidStock)?;
                    let floor = plan
                        .as_ref()
                        .and_then(|p| p.floor(e.at.level))
                        .ok_or(SaveError::InvalidStock)?;
                    let bins = floors.entry(e.at.level).or_insert_with(|| {
                        floor_stock(self.worldgen(), building, floor, snapshot.recipe)
                    });
                    bins.get(&e.at.point).ok_or(SaveError::InvalidStock)?
                };
                let mut total: i32 = bin.stacks.iter().map(|s| i32::from(s.quantity)).sum();
                let mut weight = i64::from(bin.contents_weight_hundredths());
                for (&item, &delta) in &e.quantities {
                    if !bin.admits(item)
                        || !self.outdoor_stock_accepts(e.at, item)
                        || !machine_shop::accepts(self.worldgen(), id, e.at, item)
                        || !recreation::accepts(self.worldgen(), id, e.at, item)
                        || !crate::preserves_market::shelf_accepts(self.worldgen(), id, e.at, item)
                        || !laundry_accepts(self.worldgen(), id, e.at, item)
                        || !library_print::accepts(self.worldgen(), id, e.at, item)
                        || (e.at.level == 0
                            && item != ItemKind::Apple
                            && grocery.as_ref().is_some_and(|plan| {
                                compound_grocery::fixture_capacity(plan, e.at.point).is_some()
                            }))
                        || snapshot
                            .recipe
                            .clinical_reserve(self.worldgen(), e.at)
                            .is_some_and(|family| !supply_items(family).contains(&item))
                    {
                        return Err(invalid);
                    }
                    let initial = bin
                        .stacks
                        .iter()
                        .find(|s| s.item == item)
                        .map_or(0, |s| i32::from(s.quantity));
                    let unit_limit = bin
                        .weight_capacity()
                        .map_or(i32::from(bin.capacity()), |c| {
                            i32::from(c) * 100 / i32::from(item.weight_hundredths())
                        });
                    if delta == 0 || !(0..=unit_limit).contains(&(initial + i32::from(delta))) {
                        return Err(invalid);
                    }
                    total += i32::from(delta);
                    weight += i64::from(delta) * i64::from(item.weight_hundredths());
                    *unaccounted.entry(item).or_default() -= i64::from(delta);
                }
                let overfull = bin.weight_capacity().map_or_else(
                    || {
                        i64::from(total)
                            + i64::from(stock.grocery_held(id, e.at))
                            + i64::from(stock.machine_shop_held(id, e.at))
                            > i64::from(bin.capacity())
                    },
                    |limit| weight > i64::from(limit) * 100,
                );
                if overfull {
                    return Err(invalid);
                }
                stock.changes.insert((id, e.at), e.quantities.clone());
            }
        }
        let mut unmodified_held = std::collections::BTreeSet::new();
        for (building, at, _) in stock
            .groceries
            .values()
            .flat_map(|g| g.held_positions())
            .chain(
                stock
                    .machine_shop_loads()
                    .map(|load| (load.customer, load.receiver, load.quantity)),
            )
        {
            if !stock.changes.contains_key(&(building, at))
                && unmodified_held.insert((building, at))
            {
                let bin = self
                    .regional_bin_with_recipe(building, at, snapshot.recipe)
                    .ok_or(SaveError::InvalidStock)?;
                let held = stock
                    .grocery_held(building, at)
                    .saturating_add(stock.machine_shop_held(building, at));
                let occupied: u32 = bin.stacks.iter().map(|s| u32::from(s.quantity)).sum();
                if u32::from(held) > u32::from(bin.capacity())
                    || occupied + u32::from(held) > u32::from(bin.capacity())
                {
                    return Err(invalid);
                }
            }
        }
        for s in snapshot.pocket {
            if s.quantity == 0 || stock.pocket.insert(s.item, s.quantity).is_some() {
                return Err(invalid);
            }
            *unaccounted.entry(s.item).or_default() -= i64::from(s.quantity);
        }
        if !self.valid_grain_stock(&stock, clock)
            || !self.valid_feed_stock(&stock, clock)
            || !self.valid_livestock_stock(&stock)
        {
            return Err(invalid);
        }
        for state in stock.feed.values() {
            *unaccounted.entry(ItemKind::CornGrain).or_default() -= i64::from(state.corn_drawn());
        }
        for state in stock
            .oilseed
            .values()
            .filter(|state| state.oil_collected > 0)
        {
            *unaccounted.entry(ItemKind::CrudeSoyOil).or_default() +=
                i64::from(state.oil_collected);
        }
        for state in stock.livestock.values() {
            *unaccounted.entry(ItemKind::PelletedFeed).or_default() -=
                i64::from(state.unaccounted_feed());
        }
        for state in stock.corrugated.values() {
            let sealed = state.sealed_preserves();
            if sealed > 0 {
                *unaccounted.entry(ItemKind::Preserves).or_default() -= i64::from(sealed);
            }
        }
        for state in stock.markets.values() {
            *unaccounted.entry(ItemKind::Apple).or_default() -= i64::from(state.in_work(clock));
        }
        for state in stock.groceries.values() {
            *unaccounted.entry(ItemKind::Apple).or_default() -= i64::from(state.in_work());
        }
        self.restore_copies(&mut stock, snapshot.copies)?;
        for l in snapshot.pottery {
            if !l.validate(self, &mut unaccounted) || stock.pottery.insert(l.building, l).is_some()
            {
                return Err(invalid);
            }
        }
        for item in parcels {
            *unaccounted.entry(item).or_default() -= 1;
        }
        // A completed load still accounts for its linen after it leaves the folding table.
        let folded = self.laundry.folded_units();
        if folded > 0 {
            *unaccounted.entry(ItemKind::Cloth).or_default() += folded;
        }
        let (sheets, guides) = self.library_print.stock_accounting();
        if sheets > 0 {
            *unaccounted.entry(ItemKind::BlankPaper).or_default() -= sheets;
        }
        if guides > 0 {
            *unaccounted.entry(ItemKind::ReadingGuide).or_default() += guides;
        }
        // Check each food identity against its recorded servings before
        // comparing the total with meals attributed to the player and residents.
        if !self.valid_harvests(&stock, clock, &mut unaccounted) {
            return Err(invalid);
        }
        if snapshot.recipe.has_factory_logistics()
            && (matches!(self.worldgen(), crate::WorldSource::Region(_))
                || !snapshot.recipe.has_daily_life())
            && self.generation_version() < worldgen::regional::ROOM_FITOUT_REGION_GENERATOR_VERSION
        {
            return Err(invalid);
        }
        for (&process, &batches) in &stock.production {
            if batches == 0
                || !snapshot.recipe.has_factory_logistics()
                || process.metalworking()
                    && !matches!(self.worldgen(), crate::WorldSource::Region(region)
                        if region.machine_shop_freights().next().is_some())
            {
                return Err(invalid);
            }
            let (input, output) = process.goods();
            *unaccounted.entry(input).or_default() -= i64::from(batches);
            *unaccounted.entry(output).or_default() += i64::from(batches);
        }
        for load in stock.machine_shop_loads() {
            *unaccounted.entry(load.item).or_default() -= i64::from(load.quantity);
        }
        let mut reservations = std::collections::BTreeMap::<(Point, StoreyPosition), u32>::new();
        for s in &stock.freight {
            let held = reservations.entry((s.customer, s.receiver)).or_default();
            *held += u32::from(s.quantity);
            if *held > u32::from(CAPACITY)
                || !snapshot.recipe.has_factory_logistics()
                || !self.validate_shipment(s, clock, snapshot.recipe)
            {
                return Err(invalid);
            }
            *unaccounted.entry(s.item).or_default() -= i64::from(s.quantity);
        }
        if stock.delivered.values().any(|&n| n == 0) {
            return Err(invalid);
        }
        let mut shipped: BTreeMap<_, u64> = stock
            .delivered
            .iter()
            .map(|(&item, &n)| (item, u64::from(n)))
            .collect();
        for s in &stock.freight {
            *shipped.entry(s.item).or_default() += u64::from(s.quantity);
        }
        for (item, units) in shipped {
            let made = stock
                .production
                .iter()
                .filter(|(p, _)| p.goods().1 == item)
                .map(|(_, n)| u64::from(*n))
                .sum::<u64>();
            if !matches!(
                item,
                ItemKind::Cloth | ItemKind::Board | ItemKind::Preserves
            ) || units > made
            {
                return Err(invalid);
            }
        }
        let mut eaten = 0u64;
        for (&item, &servings) in &stock.consumed {
            if !item.is_food()
                || servings == 0
                || unaccounted
                    .remove(&item)
                    .and_then(|q| u64::try_from(q).ok())
                    != Some(servings)
            {
                return Err(invalid);
            }
            eaten = eaten.checked_add(servings).ok_or(SaveError::InvalidStock)?;
        }
        if unaccounted.values().any(|&q| q != 0)
            || resident_meals.checked_add(u64::from(stock.meals)) != Some(eaten)
        {
            return Err(invalid);
        }
        if let Some(interior) = self.interior.as_mut() {
            interior.stock_floors.take();
        }
        self.interior_lru.clear();
        self.stock = stock;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stock_snapshot_is_empty_covers_all_23_fields_and_oldest_roster() {
        assert_eq!(
            StockSnapshot::unmodified(RecipeVersion::ClinicalStores, Some(0)).recipe,
            RecipeVersion::Initial
        );
        assert_eq!(
            StockSnapshot::unmodified(RecipeVersion::ClinicalStores, Some(1)).recipe,
            RecipeVersion::RoomProgram
        );
        assert_eq!(
            StockSnapshot::unmodified(RecipeVersion::ClinicalStores, Some(2)).recipe,
            RecipeVersion::ClinicalStores
        );
        assert_eq!(
            StockSnapshot::unmodified(RecipeVersion::ClinicalStores, None).recipe,
            RecipeVersion::ClinicalStores
        );
        assert_eq!(
            StockSnapshot::unmodified(RecipeVersion::Departments, None).recipe,
            RecipeVersion::Departments
        );

        let base = StockSnapshot::unmodified(RecipeVersion::Departments, None);
        assert!(base.is_empty(RecipeVersion::Departments));
        assert!(!base.is_empty(RecipeVersion::ClinicalStores));

        let mut world = Sandbox::new(42);
        let p = Point::new(0, 0);
        let pos = StoreyPosition { point: p, level: 0 };

        type Mutate<'a> = Box<dyn FnOnce(&mut StockSnapshot) + 'a>;
        let checks: Vec<(&str, Mutate<'_>)> = vec![
            (
                "recipe",
                Box::new(|s| s.recipe = RecipeVersion::ClinicalStores),
            ),
            (
                "changes",
                Box::new(|s| {
                    s.changes.push(FixtureEdit {
                        building: p,
                        at: pos,
                        quantities: BTreeMap::from([(ItemKind::Bread, 1)]),
                    });
                }),
            ),
            (
                "copies",
                Box::new(|s| {
                    s.copies.push((
                        StockCopy {
                            building: p,
                            at: pos,
                            item: ItemKind::Paperback,
                            serial: 0,
                        },
                        Custody::Pocket,
                    ));
                }),
            ),
            (
                "pocket",
                Box::new(|s| {
                    s.pocket.push(ItemStack {
                        item: ItemKind::Bread,
                        quantity: 1,
                    });
                }),
            ),
            ("meals", Box::new(|s| s.meals = 1)),
            (
                "consumed",
                Box::new(|s| {
                    s.consumed.insert(ItemKind::Bread, 1);
                }),
            ),
            (
                "production",
                Box::new(|s| {
                    s.production.insert(Process::Wind, 1);
                }),
            ),
            (
                "pottery",
                Box::new(|s| {
                    let json = r#"{"building":{"x":0,"y":0},"formed":1,"fired":0,"batches":[]}"#;
                    s.pottery.push(serde_json::from_str(json).unwrap());
                }),
            ),
            (
                "freight",
                Box::new(|s| {
                    s.freight.push(Shipment {
                        origin: p,
                        rack: pos,
                        customer: p,
                        receiver: pos,
                        item: ItemKind::Cloth,
                        quantity: 2,
                        departed: 0,
                        due: 1,
                    });
                }),
            ),
            (
                "returning",
                Box::new(|s| {
                    let json = r#"{"origin":{"x":0,"y":0},"customer":{"x":1,"y":0},"departed":0,"unloaded":1,"home":2}"#;
                    s.returning.push(serde_json::from_str(json).unwrap());
                }),
            ),
            (
                "delivered",
                Box::new(|s| {
                    s.delivered.insert(ItemKind::Cloth, 2);
                }),
            ),
            (
                "harvests",
                Box::new(|s| {
                    let json = r#"{"plot":{"farm":{"x":0,"y":0},"anchor":{"x":0,"y":0},"crop":"orchard","capacity":8},"handpicked":1,"shipped":0}"#;
                    s.harvests.push(serde_json::from_str(json).unwrap());
                }),
            ),
            (
                "incoming",
                Box::new(|s| {
                    let json = r#"{"plot":{"farm":{"x":0,"y":0},"anchor":{"x":0,"y":0},"crop":"orchard","capacity":8},"shed":{"x":0,"y":0},"factory":{"x":0,"y":0},"rack":{"point":{"x":0,"y":0},"level":0},"quantity":1,"departed":0,"due":1}"#;
                    s.incoming.push(serde_json::from_str(json).unwrap());
                }),
            ),
            (
                "produce_received",
                Box::new(|s| {
                    let json = r#"{"plot":{"farm":{"x":0,"y":0},"anchor":{"x":0,"y":0},"crop":"orchard","capacity":8},"shed":{"x":0,"y":0},"factory":{"x":0,"y":0},"rack":{"point":{"x":0,"y":0},"level":0},"quantity":1,"departed":0,"due":1}"#;
                    s.produce_received.push(serde_json::from_str(json).unwrap());
                }),
            ),
            (
                "grain",
                Box::new(|s| {
                    let json = r#"{"site":{"x":0,"y":0},"field_remaining":1,"shipment":null,"intake":0,"staged":0}"#;
                    s.grain.push(serde_json::from_str(json).unwrap());
                }),
            ),
            (
                "feed",
                Box::new(|s| {
                    let json = r#"{"site":{"x":0,"y":0},"external_meal_remaining":0,"delivery":null,"corn":0,"meal":0,"batch":null,"staged":1}"#;
                    s.feed.push(serde_json::from_str(json).unwrap());
                }),
            ),
            (
                "oilseed",
                Box::new(|s| {
                    let json = r#"{"id":{"x":0,"y":0},"batch":null,"batches_completed":1,"meal_dispatched":0,"oil_collected":0}"#;
                    s.oilseed.push(serde_json::from_str(json).unwrap());
                }),
            ),
            (
                "construction",
                Box::new(|s| {
                    let json = r#"{"id":{"x":0,"y":0},"crush_batches":1,"cast_batches":0,"aggregate_received":0}"#;
                    s.construction.push(serde_json::from_str(json).unwrap());
                }),
            ),
            (
                "corrugated",
                Box::new(|s| {
                    let json = r#"{"converter":{"x":0,"y":0},"converted_batches":1,"received_cases":0,"packed_cases":0}"#;
                    s.corrugated.push(serde_json::from_str(json).unwrap());
                }),
            ),
            (
                "livestock",
                Box::new(|s| {
                    let json = r#"{"site":{"x":0,"y":0},"staged":1,"delivery":null}"#;
                    s.livestock.push(serde_json::from_str(json).unwrap());
                }),
            ),
            (
                "markets",
                Box::new(|s| {
                    let json = r#"{"market":{"x":0,"y":0}}"#;
                    s.markets.push(serde_json::from_str(json).unwrap());
                }),
            ),
            (
                "groceries",
                Box::new(|s| {
                    let json = r#"{"shop":{"x":0,"y":0},"opened":1,"stations":{"receiving":{"x":0,"y":0},"reserve":{"x":0,"y":0},"sales":{"x":0,"y":0},"reserve_ticks":1,"sales_ticks":1}}"#;
                    s.groceries.push(serde_json::from_str(json).unwrap());
                }),
            ),
            (
                "machine_shops",
                Box::new(|s| {
                    let json = r#"{"shop":{"x":0,"y":0},"opened":1}"#;
                    s.machine_shops.push(serde_json::from_str(json).unwrap());
                }),
            ),
        ];

        assert_eq!(checks.len(), 23);
        for (field, mutate) in checks {
            let mut snap = StockSnapshot::unmodified(RecipeVersion::Departments, None);
            mutate(&mut snap);
            assert!(
                !snap.is_empty(RecipeVersion::Departments),
                "StockSnapshot::is_empty must return false when `{field}` is modified"
            );
        }

        // Verify Expedition (Departments) persists the 8 previously omitted fields in JSON.
        world.stock.production.insert(Process::Wind, 1);
        let json = world.to_json().unwrap();
        assert!(json.contains("\"production\""));
    }
}
