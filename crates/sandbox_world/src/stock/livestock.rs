//! Finite feed custody, pen service, and indoor livestock poses.
use super::{
    freight::{TRUCK_METRES_PER_TICK as METRES_PER_TICK, TruckRun, route_index},
    *,
};
use crate::WorldSource;
use worldgen::regional::{FeedMill, LivestockFarm, LivestockPen};

const TRAILER_LOT: u16 = 6;
const RETAIL_RESERVE: u16 = 3;
// These are fictional play intervals. One unit services one pen.
const RATION_TICKS: u64 = 24;
const FEED_POSE_TICKS: u64 = 5;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LivestockDelivery {
    pub quantity: u16,
    pub departed: u64,
    pub onsite: u64,
    pub due: u64,
}

pub(super) fn feed_run<'a>(site: &'a LivestockFarm, mill: &'a FeedMill) -> TruckRun<'a> {
    TruckRun::local(
        &mill.truck_route,
        mill.finished_truck,
        &site.delivery_route,
        &site.truck_route,
        site.feed_truck,
    )
}

impl LivestockDelivery {
    fn new(run: &TruckRun<'_>, quantity: u16, departed: u64) -> Self {
        let (onsite, due) = run.delivery(departed);
        Self {
            quantity,
            departed,
            onsite,
            due,
        }
    }

    fn truck(self, site: &LivestockFarm, clock: u64) -> Option<Point> {
        let distance = clock
            .checked_sub(self.onsite)?
            .saturating_mul(METRES_PER_TICK);
        let index = usize::try_from(distance)
            .unwrap_or(usize::MAX)
            .min(dock(site));
        site.truck_route.get(index).copied()
    }
}

fn dock(site: &LivestockFarm) -> usize {
    route_index(&site.truck_route, site.feed_truck)
}

fn returning_truck(site: &LivestockFarm, unloaded: u64, clock: u64) -> Option<Point> {
    let last = site.truck_route.len().checked_sub(1)?;
    let steps = clock.checked_sub(unloaded)?.saturating_mul(METRES_PER_TICK);
    let index = dock(site)
        .saturating_add(usize::try_from(steps).unwrap_or(usize::MAX))
        .min(last);
    site.truck_route.get(index).copied()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct LivestockFarmStock {
    pub site: Point,
    pub storage: u16,
    pub received: u16,
    pub consumed: u32,
    pub delivery: Option<LivestockDelivery>,
    pub truck: Option<Point>,
    pub returning: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LivestockActivity {
    Walking,
    Resting,
    Feeding,
    Drinking,
    Waiting,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct LivestockPose {
    pub id: u64,
    pub pen: Point,
    pub at: Point,
    pub next: Point,
    pub facing: u8,
    pub activity: LivestockActivity,
    pub appetite: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PenRations {
    pen: Point,
    last_fed: u64,
    portions: u16,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LivestockLedger {
    pub site: Point,
    pub staged: u16,
    delivery: Option<LivestockDelivery>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unloaded: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    rations: Vec<PenRations>,
}

impl LivestockLedger {
    fn new(site: &LivestockFarm) -> Self {
        Self {
            site: site.id,
            staged: 0,
            delivery: None,
            unloaded: None,
            rations: Vec::new(),
        }
    }

    pub(super) fn reserved(&self) -> u16 {
        self.delivery.map_or(0, |load| load.quantity)
    }

    pub(super) fn unaccounted_feed(&self) -> u32 {
        u32::from(self.staged) + u32::from(self.reserved()) + self.consumed()
    }

    fn consumed(&self) -> u32 {
        self.rations.iter().map(|pen| u32::from(pen.portions)).sum()
    }

    fn last_fed(&self, pen: Point) -> u64 {
        self.rations
            .iter()
            .find(|ration| ration.pen == pen)
            .map_or(0, |ration| ration.last_fed)
    }

    pub(super) fn valid(&self, site: &LivestockFarm, mill: &FeedMill, clock: u64) -> bool {
        clock > 0
            && self != &Self::new(site)
            && self.delivery.is_none_or(|load| {
                load.quantity > 0
                    && load.quantity <= TRAILER_LOT
                    && load.departed > 0
                    && load.departed <= clock
                    && clock < load.due
                    && load
                        == LivestockDelivery::new(
                            &feed_run(site, mill),
                            load.quantity,
                            load.departed,
                        )
            })
            && self.unloaded.is_none_or(|unloaded| {
                self.delivery.is_none()
                    && unloaded > 0
                    && unloaded <= clock
                    && clock < feed_run(site, mill).exit(unloaded)
            })
            && self
                .rations
                .windows(2)
                .all(|pair| pair[0].pen < pair[1].pen)
            && self.rations.iter().all(|ration| {
                site.pens.iter().any(|pen| pen.id == ration.pen)
                    && ration.portions > 0
                    && u64::from(ration.portions) * RATION_TICKS <= ration.last_fed
                    && ration.last_fed <= clock
            })
    }

    fn use_feed(&mut self, site: &LivestockFarm, stock: &mut Stock, tick: u64) {
        let mut available = stock.livestock_bin_units(site, self.staged);
        if available == 0 {
            return;
        }
        let mut hungry: smallvec::SmallVec<[(u64, Point); 16]> = site
            .pens
            .iter()
            .map(|pen| (self.last_fed(pen.id), pen.id))
            .filter(|&(last, _)| tick.saturating_sub(last) >= RATION_TICKS)
            .collect();
        hungry.sort_unstable();
        for (_, pen) in hungry {
            let previous = self.rations.binary_search_by_key(&pen, |r| r.pen);
            let portions = previous.ok().map_or(0, |idx| self.rations[idx].portions);
            let Some(portions) = portions.checked_add(1) else {
                continue;
            };
            stock.change((site.id, at(site.feed.point)), ItemKind::PelletedFeed, -1);
            let service = PenRations {
                pen,
                last_fed: tick,
                portions,
            };
            match previous {
                Ok(idx) => self.rations[idx] = service,
                Err(idx) => self.rations.insert(idx, service),
            }
            available -= 1;
            if available == 0 {
                break;
            }
        }
    }

    fn advance(
        &mut self,
        site: &LivestockFarm,
        mill: &FeedMill,
        run: &TruckRun<'_>,
        stock: &mut Stock,
        tick: u64,
    ) -> bool {
        if self
            .unloaded
            .is_some_and(|unloaded| run.exit(unloaded) == tick)
        {
            self.unloaded = None;
        }
        // Post receiving custody before the next pen-service tick.
        self.use_feed(site, stock, tick);
        if let Some(load) = self.delivery.filter(|load| load.due == tick) {
            self.staged += load.quantity;
            self.delivery = None;
            self.unloaded = Some(tick);
        }
        if self.delivery.is_some() || self.unloaded.is_some() {
            return false;
        }
        let room = site.feed.capacity - stock.livestock_bin_units(site, self.staged);
        let amount = stock
            .feed_packout(mill)
            .saturating_sub(RETAIL_RESERVE)
            .min(room)
            .min(TRAILER_LOT)
            .min(u16::MAX - self.staged);
        if amount == 0 {
            return false;
        }
        stock.change(
            (mill.id, at(mill.finished.point)),
            ItemKind::PelletedFeed,
            -(amount as i16),
        );
        self.delivery = Some(LivestockDelivery::new(run, amount, tick));
        true
    }

    fn event_after(
        &self,
        site: &LivestockFarm,
        run: &TruckRun<'_>,
        stock: &Stock,
        tick: u64,
    ) -> Option<u64> {
        let ration = (stock.livestock_bin_units(site, self.staged) > 0)
            .then(|| {
                site.pens
                    .iter()
                    .filter_map(|pen| {
                        self.last_fed(pen.id)
                            .checked_add(RATION_TICKS)
                            .zip(tick.checked_add(1))
                            .map(|(ready, next)| ready.max(next))
                    })
                    .min()
            })
            .flatten();
        self.delivery
            .map(|load| load.due)
            .into_iter()
            .chain(self.unloaded.map(|time| run.exit(time)))
            .chain(ration)
            .min()
    }
}

fn at(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

fn pose_for(
    pen: &LivestockPen,
    index: usize,
    id: u64,
    track: &[Point],
    clock: u64,
    last_fed: u64,
) -> Option<LivestockPose> {
    let [first, last] = track else {
        return None;
    };
    let target = if index == 0 {
        pen.feeder.stand
    } else {
        pen.drinker.stand
    };
    let (home, away) = if *first == target {
        (*last, *first)
    } else {
        (*first, *last)
    };
    let age_at = |tick: u64| tick.saturating_sub(last_fed);
    let point_at = |tick: u64| {
        let age = age_at(tick);
        if index == 0 && last_fed > 0 && age < FEED_POSE_TICKS {
            return if age == 0 { home } else { away };
        }
        if index == 0 && (age >= RATION_TICKS || (last_fed > 0 && age == FEED_POSE_TICKS)) {
            return home;
        }
        let phase = (tick % 18 + id % 18) % 18;
        if (6..12).contains(&phase) { away } else { home }
    };
    let at = point_at(clock);
    let next = point_at(clock.saturating_add(1));
    let age = age_at(clock);
    let activity = if at != next {
        LivestockActivity::Walking
    } else if index == 0
        && at == pen.feeder.stand
        && last_fed > 0
        && (1..FEED_POSE_TICKS).contains(&age)
    {
        LivestockActivity::Feeding
    } else if index == 1 && at == pen.drinker.stand {
        LivestockActivity::Drinking
    } else if age >= RATION_TICKS {
        LivestockActivity::Waiting
    } else {
        LivestockActivity::Resting
    };
    let face = match activity {
        LivestockActivity::Feeding => pen.feeder.point,
        LivestockActivity::Drinking => pen.drinker.point,
        LivestockActivity::Walking => next,
        _ if at == home => away,
        _ => home,
    };
    let step = (face.x - at.x, face.y - at.y);
    let facing = [(0, -1), (1, 0), (0, 1), (-1, 0)]
        .iter()
        .position(|&direction| direction == step)
        .unwrap_or(0) as u8;
    Some(LivestockPose {
        id,
        pen: pen.id,
        at,
        next,
        facing,
        activity,
        appetite: (age.min(RATION_TICKS) * 100 / RATION_TICKS) as u8,
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PastureSpecies {
    Cattle,
    Chicken,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct PastureAnimalPose {
    pub id: u64,
    pub site: Point,
    pub pen: Point,
    pub species: PastureSpecies,
    pub at: Point,
    pub facing: u8,
    pub activity: LivestockActivity,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct PastureYieldTotals {
    pub milk: u32,
    pub eggs: u32,
    pub meat: u32,
    pub manure: u32,
}

impl Sandbox {
    pub(super) fn livestock_farm_site(&self, id: Point) -> Option<&LivestockFarm> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        region.livestock_farm(id)
    }

    pub fn livestock_farm_stock(&self, id: Point) -> Option<LivestockFarmStock> {
        let site = self.livestock_farm_site(id)?;
        let state = self.stock.livestock.get(&id);
        let received = state.map_or(0, |s| s.staged);
        let delivery = state.and_then(|s| s.delivery);
        let returning = state.and_then(|s| s.unloaded);
        let clock = self.inhabitant_tick();
        Some(LivestockFarmStock {
            site: id,
            storage: self.stock.livestock_bin_units(site, received),
            received,
            consumed: state.map_or(0, LivestockLedger::consumed),
            delivery,
            truck: delivery
                .and_then(|load| load.truck(site, clock))
                .or_else(|| returning_truck(site, returning?, clock)),
            returning: returning.is_some(),
        })
    }

    pub fn livestock_poses(&self, id: Point) -> Vec<LivestockPose> {
        let Some(site) = self.livestock_farm_site(id) else {
            return vec![];
        };
        let state = self.stock.livestock.get(&id);
        let clock = self.inhabitant_tick();
        site.pens
            .iter()
            .flat_map(|pen| {
                let last_fed = state.map_or(0, |state| state.last_fed(pen.id));
                pen.animal_tracks
                    .iter()
                    .enumerate()
                    .filter_map(move |(index, track)| {
                        let id = draw(
                            self.seed(),
                            &[site.id.x, site.id.y, pen.id.x, pen.id.y, index as i32],
                        );
                        pose_for(pen, index, id, track, clock, last_fed)
                    })
            })
            .collect()
    }

    pub fn pasture_animal_poses(&self, id: Point) -> Vec<PastureAnimalPose> {
        let Some(site) = self.livestock_farm_site(id) else {
            return vec![];
        };
        self.livestock_poses(id)
            .into_iter()
            .enumerate()
            .map(|(i, pose)| {
                let species = if (pose.id + i as u64).is_multiple_of(2) {
                    PastureSpecies::Cattle
                } else {
                    PastureSpecies::Chicken
                };
                PastureAnimalPose {
                    id: pose.id,
                    site: site.id,
                    pen: pose.pen,
                    species,
                    at: pose.at,
                    facing: pose.facing,
                    activity: pose.activity,
                }
            })
            .collect()
    }

    pub fn pasture_yield_totals(&self, site: Point) -> (u32, u32, u32, u32) {
        let y = self.pasture_yields.get(&site).copied().unwrap_or_default();
        (y.milk, y.eggs, y.meat, y.manure)
    }

    /// Produce conserved pasture `Milk`, `Egg`, `Meat`, and `Manure` from outdoor cattle & chickens
    /// and record every produced unit in `economy.spoilage` (`sum(items) == const`).
    pub fn step_pasture_yields(&mut self, site_id: Point, cycles: u32) {
        if cycles == 0 {
            return;
        }
        let Some(site) = self.livestock_farm_site(site_id).cloned() else {
            return;
        };
        let pen_count = site.pens.len().max(1) as u32;
        let milk_qty = cycles * pen_count;
        let egg_qty = cycles * pen_count * 2;
        let meat_qty = cycles;
        let manure_qty = cycles * pen_count;

        let entry = self.pasture_yields.entry(site_id).or_default();
        entry.milk = entry.milk.saturating_add(milk_qty);
        entry.eggs = entry.eggs.saturating_add(egg_qty);
        entry.meat = entry.meat.saturating_add(meat_qty);
        entry.manure = entry.manure.saturating_add(manure_qty);

        self.economy.spoilage.record_produced(
            site_id,
            ItemKind::Milk,
            milk_qty.min(u32::from(u16::MAX)) as u16,
            true,
        );
        self.economy.spoilage.record_produced(
            site_id,
            ItemKind::Egg,
            egg_qty.min(u32::from(u16::MAX)) as u16,
            true,
        );
        self.economy.spoilage.record_produced(
            site_id,
            ItemKind::Meat,
            meat_qty.min(u32::from(u16::MAX)) as u16,
            true,
        );
        self.economy.spoilage.record_produced(
            site_id,
            ItemKind::Manure,
            manure_qty.min(u32::from(u16::MAX)) as u16,
            false,
        );
    }

    pub(super) fn valid_livestock_stock(&self, stock: &Stock) -> bool {
        let WorldSource::Region(region) = self.worldgen() else {
            return stock.livestock.is_empty();
        };
        region.livestock_farms().iter().all(|site| {
            let state = stock.livestock.get(&site.id);
            state
                .map_or(0, |s| s.staged)
                .checked_add_signed(stock.livestock_delta(site))
                .is_some_and(|units| {
                    u32::from(units) + u32::from(state.map_or(0, LivestockLedger::reserved))
                        <= u32::from(site.feed.capacity)
                })
        })
    }
}

impl Stock {
    fn livestock_delta(&self, site: &LivestockFarm) -> i16 {
        self.changes
            .get(&(site.id, at(site.feed.point)))
            .and_then(|changes| changes.get(&ItemKind::PelletedFeed))
            .copied()
            .unwrap_or(0)
    }

    fn livestock_bin_units(&self, site: &LivestockFarm, staged: u16) -> u16 {
        staged
            .checked_add_signed(self.livestock_delta(site))
            .expect("validated livestock feed stock")
    }

    pub(super) fn advance_livestock(
        &mut self,
        site: &LivestockFarm,
        mill: &FeedMill,
        run: &TruckRun<'_>,
        tick: u64,
    ) -> Option<u64> {
        let mut state = self
            .livestock
            .remove(&site.id)
            .unwrap_or_else(|| LivestockLedger::new(site));
        let staged_before = state.staged;
        let reserved_before = state.reserved();
        let drew = state.advance(site, mill, run, self, tick);
        let next = state
            .event_after(site, run, self, tick)
            .into_iter()
            .chain(drew.then(|| tick.checked_add(1)).flatten())
            .min();
        if state.staged != staged_before || state.reserved() != reserved_before {
            self.revision = self.revision.wrapping_add(1);
        }
        if state.staged != 0
            || state.delivery.is_some()
            || state.unloaded.is_some()
            || !state.rations.is_empty()
        {
            self.livestock.insert(site.id, state);
        }
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ActionResult, SaveError, WORLD_TICK};

    fn assert_conserved(world: &Sandbox) {
        let WorldSource::Region(region) = world.worldgen() else {
            panic!("region required")
        };
        let mut issued = 0;
        let mut on_sites = 0;
        for mill in region.feed_mills() {
            let stock = world.feed_mill_stock(mill.id).unwrap();
            issued += u32::from(stock.finished_total);
            on_sites += u32::from(stock.finished);
        }
        for farm in region.livestock_farms() {
            let stock = world.livestock_farm_stock(farm.id).unwrap();
            on_sites += u32::from(stock.storage)
                + u32::from(stock.delivery.map_or(0, |load| load.quantity))
                + stock.consumed;
        }
        let held = world
            .inventory()
            .iter()
            .filter(|stack| stack.item == ItemKind::PelletedFeed)
            .map(|stack| u32::from(stack.quantity))
            .sum::<u32>();
        assert_eq!(issued, on_sites + held);
    }

    fn follow(world: &mut Sandbox, route: impl IntoIterator<Item = Point>) {
        for next in route {
            let from = world.player();
            if next != from {
                if !world.can_step_between(from, next) {
                    assert_eq!(
                        world.interact(next),
                        ActionResult::DoorOpened,
                        "{from:?} to {next:?}"
                    );
                }
                assert!(
                    world.step(next.x - from.x, next.y - from.y),
                    "{from:?} to {next:?}"
                );
            }
        }
    }

    fn assert_pen_poses(world: &Sandbox, site: &LivestockFarm) {
        let mut occupied = BTreeMap::new();
        let mut destinations = BTreeMap::new();
        let poses = world.livestock_poses(site.id);
        assert_eq!(
            poses.len(),
            site.pens
                .iter()
                .map(|pen| usize::from(pen.herd_size))
                .sum::<usize>()
        );
        for pose in poses {
            let pen = site.pens.iter().find(|pen| pen.id == pose.pen).unwrap();
            assert!(pen.animal_cells.contains(&pose.at) && pen.animal_cells.contains(&pose.next));
            assert!(pose.at.x.abs_diff(pose.next.x) + pose.at.y.abs_diff(pose.next.y) <= 1);
            assert!(occupied.insert(pose.at, pose.id).is_none());
            assert!(destinations.insert(pose.next, pose.id).is_none());
            match pose.activity {
                LivestockActivity::Feeding => assert_eq!(pose.at, pen.feeder.stand),
                LivestockActivity::Drinking => assert_eq!(pose.at, pen.drinker.stand),
                _ => {}
            }
        }
    }

    #[test]
    fn saved_trailer_and_pen_rations_conserve_mill_feed() {
        let mut world = Sandbox::new_region_at(83557, |region| {
            region
                .livestock_farms()
                .first()?
                .staff_route
                .first()
                .copied()
        })
        .expect("signed compact or county livestock farm");
        assert!(world.active_building_plan().is_none());
        let WorldSource::Region(region) = world.worldgen() else {
            panic!("region required")
        };
        let site = region.livestock_farms()[0].clone();
        let mill = region
            .feed_mill(site.source)
            .expect("supplying mill")
            .clone();
        let view = |w: &Sandbox| w.livestock_farm_stock(site.id).unwrap();

        world.advance_time(WORLD_TICK * RATION_TICKS as u32);
        assert_eq!(view(&world).consumed, 0);
        assert_eq!(view(&world).storage, 0);
        assert!(view(&world).delivery.is_none());
        assert_pen_poses(&world, &site);
        assert!(
            world
                .livestock_poses(site.id)
                .iter()
                .all(|pose| pose.appetite == 100 && pose.activity != LivestockActivity::Feeding)
        );

        let without_feed = world.to_json().unwrap();
        assert!(!without_feed.contains("\"livestock\""));
        let mut batched = world.restore_json(&without_feed).unwrap();
        let press = match world.worldgen() {
            WorldSource::Region(region) => region.oilseed_for_mill(site.source).cloned(),
            WorldSource::Expedition(_) => None,
        };
        if let Some(press) = press.as_ref() {
            let return_to = site.staff_route[0];
            for target in [&mut world, &mut batched] {
                assert!(target.restore_position(at(press.press.stand)));
                assert_eq!(
                    target.operate_oilseed(press.id, crate::oilseed::OilseedStation::Press),
                    crate::oilseed::OilseedAction::Started
                );
                assert!(target.restore_position(at(return_to)));
            }
        }
        let mut steps = 0;
        while view(&world).delivery.is_none() && steps < 6_000 {
            world.advance_time(WORLD_TICK);
            steps += 1;
        }
        let delivery = view(&world)
            .delivery
            .expect("actual feed delivered from mill packout");
        batched.advance_time(WORLD_TICK * steps);
        assert_eq!(batched.to_json().unwrap(), world.to_json().unwrap());
        assert_conserved(&world);
        assert!(world.feed_mill_stock(site.source).unwrap().finished >= RETAIL_RESERVE);
        assert_eq!(
            world.outdoor_stock(site.feed.point).unwrap().capacity(),
            site.feed.capacity - delivery.quantity,
        );
        let saved_loaded = world.to_json().unwrap();
        assert_eq!(
            world
                .restore_json(&saved_loaded)
                .unwrap()
                .to_json()
                .unwrap(),
            saved_loaded
        );
        world
            .advance_time(WORLD_TICK * u32::try_from(delivery.onsite - delivery.departed).unwrap());
        assert_eq!(view(&world).truck, site.truck_route.first().copied());
        world.advance_time(WORLD_TICK * u32::try_from(delivery.due - delivery.onsite).unwrap());
        let arrived = view(&world);
        assert_eq!(arrived.storage, delivery.quantity);
        assert_eq!(arrived.consumed, 0);
        assert!(arrived.delivery.is_none() && arrived.returning);
        assert_eq!(arrived.truck, Some(site.feed_truck));
        assert_conserved(&world);

        let parked = world.to_json().unwrap();
        let mut inside = world.restore_json(&parked).unwrap();
        assert_eq!(inside.to_json().unwrap(), parked);
        follow(&mut inside, site.staff_route.iter().copied());
        let entry = site
            .aisle
            .iter()
            .position(|&point| point == inside.player())
            .unwrap();
        let aisle = site.feed_route.last().copied().unwrap();
        let join = site.aisle.iter().position(|&point| point == aisle).unwrap();
        if entry <= join {
            follow(&mut inside, site.aisle[entry..=join].iter().copied());
        } else {
            follow(&mut inside, site.aisle[join..=entry].iter().rev().copied());
        }
        let approach = site
            .feed_route
            .iter()
            .rev()
            .copied()
            .take_while(|point| *point != site.feed.stand);
        follow(&mut inside, approach.chain([site.feed.stand]));
        assert_eq!(
            inside.active_building_plan().map(|plan| plan.id),
            Some(site.id)
        );
        assert!(!inside.can_step_between(site.feed.stand, site.feed.point));
        assert!(inside.take_item(at(site.feed.point), ItemKind::PelletedFeed));
        assert_conserved(&inside);
        assert!(inside.put_item(at(site.feed.point), ItemKind::PelletedFeed));
        assert_eq!(view(&inside), arrived);

        world.advance_time(WORLD_TICK * 2);
        assert_pen_poses(&world, &site);
        assert!(
            world
                .livestock_poses(site.id)
                .iter()
                .any(|pose| pose.activity == LivestockActivity::Feeding && pose.appetite < 10)
        );
        assert!(view(&world).consumed > 0);
        let fed = world.to_json().unwrap();
        let mut slow = world.restore_json(&fed).unwrap();
        assert_eq!(slow.to_json().unwrap(), fed);
        let step_count =
            u32::try_from(feed_run(&site, &mill).exit(delivery.due) - world.inhabitant_tick() - 1)
                .unwrap();
        world.advance_time(WORLD_TICK * step_count);
        for _ in 0..step_count {
            slow.advance_time(WORLD_TICK);
            assert_pen_poses(&slow, &site);
        }
        assert_eq!(view(&world).truck, site.truck_route.last().copied());
        assert_eq!(world.to_json().unwrap(), slow.to_json().unwrap());
        assert_conserved(&world);

        let mut corrupted: serde_json::Value = serde_json::from_str(&fed).unwrap();
        let state = corrupted["stock"]["livestock"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|entry| {
                serde_json::from_value::<Point>(entry["site"].clone()).unwrap() == site.id
            })
            .unwrap();
        state["rations"][0]["last_fed"] = serde_json::json!(0);
        assert!(matches!(
            world.restore_json(&corrupted.to_string()),
            Err(SaveError::InvalidStock)
        ));

        world.advance_time(WORLD_TICK * 20_000);
        let depleted = view(&world);
        assert_eq!(depleted.storage, 0);
        assert_eq!(depleted.consumed, u32::from(depleted.received));
        assert!(depleted.delivery.is_none() && !depleted.returning);
        assert!(
            world
                .livestock_poses(site.id)
                .iter()
                .all(|pose| pose.appetite == 100 && pose.activity != LivestockActivity::Feeding)
        );
        world.advance_time(WORLD_TICK * 20_000);
        assert_eq!(view(&world), depleted);
        assert_conserved(&world);
    }
}
