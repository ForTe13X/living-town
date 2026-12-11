//! Finite orchard deliveries through one compound shop's working fixtures.
use super::*;
use crate::{WorldSource, inhabitants::grocery_handler_identity};
use worldgen::regional::{
    COMPOUND_GROCERY_REGION_GENERATOR_VERSION, CompoundGrocery, CompoundGroceryDelivery,
    GROCERY_DELIVERY_REGION_GENERATOR_VERSION, GROCERY_HANDLING_REGION_GENERATOR_VERSION,
    PrimaryCrop, PrimaryPlot, RegionalWorld,
};

mod delivery;
mod handling;
pub use delivery::{CompoundGroceryVanPose, GroceryDeliveryPhase, GroceryUnloaderPose};
use delivery::{GroceryVanTrip, departure_edges, unload_end};
pub use handling::{CompoundGroceryHandlerPose, GroceryHandlingPhase};
use handling::{GroceryRoutes, GroceryTrip};

const RECEIVING_CAPACITY: u16 = 8;
const RESERVE_CAPACITY: u16 = 12;
const SALES_CAPACITY: u16 = 6;
const FIXTURE_HOLD_TICKS: u64 = 4;
const CATCHMENT_METRES: u64 = 36_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompoundGroceryLoad {
    pub plot: PrimaryPlot,
    pub shed: Point,
    pub quantity: u16,
    pub departed: u64,
    pub due: u64,
    /// The first visible local vehicle tick when this shop admits an actual van.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub onsite: Option<u64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum CompoundGroceryTransferKind {
    ToReserve,
    ToSales,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompoundGroceryTransfer {
    pub kind: CompoundGroceryTransferKind,
    pub quantity: u16,
    pub started: u64,
    pub due: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CompoundGroceryStock {
    pub shop: Point,
    pub receiving: u16,
    pub reserve: u16,
    pub sales: u16,
    pub received: u32,
    pub incoming: Option<CompoundGroceryLoad>,
    pub transfer: Option<CompoundGroceryTransfer>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stations {
    receiving: Point,
    reserve: Point,
    sales: Point,
    reserve_ticks: u64,
    sales_ticks: u64,
}

impl Stations {
    fn new(plan: &CompoundGrocery) -> Self {
        Self {
            receiving: plan.receiving.point,
            reserve: plan.reserve.point,
            sales: plan.sales.point,
            reserve_ticks: handling_ticks(plan.reserve_route.len()),
            sales_ticks: handling_ticks(plan.replenishment_route.len()),
        }
    }

    fn manages(self, point: Point) -> bool {
        [self.receiving, self.reserve, self.sales].contains(&point)
    }

    fn to(self, kind: CompoundGroceryTransferKind) -> (Point, u16, u64) {
        match kind {
            CompoundGroceryTransferKind::ToReserve => {
                (self.reserve, RESERVE_CAPACITY, self.reserve_ticks)
            }
            CompoundGroceryTransferKind::ToSales => (self.sales, SALES_CAPACITY, self.sales_ticks),
        }
    }

    fn from(self, kind: CompoundGroceryTransferKind) -> Point {
        match kind {
            CompoundGroceryTransferKind::ToReserve => self.receiving,
            CompoundGroceryTransferKind::ToSales => self.reserve,
        }
    }
}

/// The addresses are checked against the generated fixture program during load.
/// Keeping them with a running shop avoids planning an interior each world tick.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GroceryLedger {
    pub(super) shop: Point,
    opened: u64,
    stations: Stations,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    incoming: Option<CompoundGroceryLoad>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    receipts: Vec<CompoundGroceryLoad>,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    evicted_received: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    transfer: Option<CompoundGroceryTransfer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_staged: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    handler: Option<GroceryTrip>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    van: Option<GroceryVanTrip>,
    #[serde(skip)]
    routes: Option<GroceryRoutes>,
    #[serde(skip)]
    delivery: Option<CompoundGroceryDelivery>,
}

fn is_zero_u64(v: &u64) -> bool {
    *v == 0
}

fn distance(a: Point, b: Point) -> u64 {
    u64::from(a.x.abs_diff(b.x)) + u64::from(a.y.abs_diff(b.y))
}

fn handling_ticks(points: usize) -> u64 {
    // One tick to handle the lot, with a local trip scaled to the signed route.
    1 + (points.saturating_sub(1) as u64).div_ceil(6).max(1)
}

fn at(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

pub(super) fn fit(
    source: &WorldSource,
    plan: &BuildingPlan,
    floor: &FloorPlan,
) -> Option<CompoundGrocery> {
    let WorldSource::Region(region) = source else {
        return None;
    };
    region.compound_grocery(plan, floor)
}

pub(super) fn fixture_capacity(plan: &CompoundGrocery, point: Point) -> Option<u16> {
    [
        (plan.receiving.point, RECEIVING_CAPACITY),
        (plan.reserve.point, RESERVE_CAPACITY),
        (plan.sales.point, SALES_CAPACITY),
    ]
    .into_iter()
    .find_map(|(fixture, capacity)| (fixture == point).then_some(capacity))
}

pub(super) fn fixture_stand(plan: &CompoundGrocery, point: Point) -> Option<Point> {
    [plan.receiving, plan.reserve, plan.sales]
        .into_iter()
        .find_map(|fixture| (fixture.point == point).then_some(fixture.stand))
}

impl CompoundGroceryLoad {
    fn new(
        plot: PrimaryPlot,
        shed: Point,
        destination: Point,
        quantity: u16,
        departed: u64,
        delivery: Option<&CompoundGroceryDelivery>,
    ) -> Self {
        let entry = delivery.map_or(destination, |fit| fit.route[0].point);
        let duration = 8 + distance(plot.anchor, shed).div_ceil(3) + freight::transit(shed, entry);
        let arrival = departed.saturating_add(duration);
        Self {
            plot,
            shed,
            quantity,
            departed,
            due: delivery.map_or(arrival, |fit| arrival.saturating_add(unload_end(fit))),
            onsite: delivery.map(|_| arrival),
        }
    }

    fn valid(self, shop: &GroceryLedger, region: &RegionalWorld, clock: u64) -> bool {
        let expected = Self::new(
            self.plot,
            self.shed,
            shop.stations.receiving,
            self.quantity,
            self.departed,
            shop.delivery.as_ref(),
        );
        (1..=RECEIVING_CAPACITY).contains(&self.quantity)
            && self.plot.crop == PrimaryCrop::Orchard
            && distance(self.shed, shop.shop) <= CATCHMENT_METRES
            && self.departed >= shop.opened
            && self.departed <= clock
            && self.onsite == expected.onsite
            && (self.due == expected.due || (self.onsite.is_some() && self.due > expected.due))
            && region.farmsteads().iter().any(|&farm| {
                farm.id == self.plot.farm
                    && farm.shed == self.shed
                    && region.primary_plot(farm, PrimaryCrop::Orchard) == Some(self.plot)
            })
    }
}

impl GroceryLedger {
    fn new(
        shop: Point,
        plan: &CompoundGrocery,
        opened: u64,
        staffed: bool,
        delivery: Option<CompoundGroceryDelivery>,
    ) -> Self {
        Self {
            shop,
            opened,
            stations: Stations::new(plan),
            incoming: None,
            receipts: Vec::new(),
            evicted_received: 0,
            transfer: None,
            last_staged: None,
            handler: None,
            van: None,
            routes: staffed.then(|| GroceryRoutes::new(plan)),
            delivery,
        }
    }

    pub(super) fn restore_routes(
        &mut self,
        fit: &CompoundGrocery,
        region: &RegionalWorld,
        clock: u64,
        world: &Sandbox,
    ) -> bool {
        let staffed = region.version() >= GROCERY_HANDLING_REGION_GENERATOR_VERSION;
        self.routes = staffed.then(|| GroceryRoutes::new(fit));
        self.delivery = world.grocery_delivery_plan(self.shop, fit);
        if self.opened == 0 || self.opened > clock || self.stations != Stations::new(fit) {
            return false;
        }
        if self.handler.is_some() != (staffed && self.transfer.is_some()) {
            return false;
        }
        let mut previous_due = self.opened;
        for load in &self.receipts {
            if load.departed < previous_due || load.due > clock || !load.valid(self, region, clock)
            {
                return false;
            }
            previous_due = self.delivery.as_ref().map_or(load.due, |fit| {
                load.due.saturating_add(departure_edges(fit))
            });
        }
        let player = (world.player_level() == 0).then(|| world.player());
        let shared_bay = world
            .preserves_market_for(self.shop)
            .is_some_and(|link| link.grocer == self.shop);
        if !self.valid_delivery(clock, player, world.door_open(fit.rear_door), shared_bay) {
            return false;
        }
        self.incoming.is_none_or(|load| {
            load.departed >= previous_due && load.due > clock && load.valid(self, region, clock)
        }) && self
            .last_staged
            .is_none_or(|tick| (self.opened..=clock).contains(&tick))
            && self.transfer.is_none_or(|transfer| {
                let (_, capacity, duration) = self.stations.to(transfer.kind);
                (1..=capacity.min(RECEIVING_CAPACITY)).contains(&transfer.quantity)
                    && (self.opened..=clock).contains(&transfer.started)
                    && clock < transfer.due
                    && match self.motion() {
                        None => transfer.due == transfer.started.saturating_add(duration),
                        Some((handler, route)) => {
                            handler.valid(route, transfer, clock, player)
                                && (world.door_open(fit.sales_door)
                                    || !handler.occupies(route, fit.sales_door))
                        }
                    }
            })
    }

    fn motion(&self) -> Option<(GroceryTrip, &[Point])> {
        let kind = self.transfer?.kind;
        Some((self.handler?, self.routes.as_ref()?.route(kind)))
    }

    pub(super) fn held_at(&self, point: Point) -> u16 {
        self.incoming
            .filter(|_| point == self.stations.receiving)
            .map_or(0, |load| load.quantity)
            + self
                .transfer
                .filter(|batch| point == self.stations.to(batch.kind).0)
                .map_or(0, |batch| batch.quantity)
    }

    pub(super) fn held_positions(&self) -> impl Iterator<Item = (Point, StoreyPosition, u16)> + '_ {
        [
            self.stations.receiving,
            self.stations.reserve,
            self.stations.sales,
        ]
        .into_iter()
        .filter_map(|point| {
            let held = self.held_at(point);
            (held > 0).then_some((self.shop, at(point), held))
        })
    }

    pub(super) fn in_work(&self) -> u16 {
        self.transfer.map_or(0, |transfer| transfer.quantity)
    }

    pub(super) fn total_received(&self) -> u64 {
        self.evicted_received.saturating_add(
            self.receipts
                .iter()
                .map(|load| u64::from(load.quantity))
                .sum::<u64>(),
        )
    }

    pub(super) fn push_receipt(&mut self, load: CompoundGroceryLoad) {
        if self.receipts.len() >= MAX_RECENT_RECEIPTS {
            let evicted = self.receipts.remove(0);
            self.evicted_received = self
                .evicted_received
                .saturating_add(u64::from(evicted.quantity));
        }
        self.receipts.push(load);
    }

    fn advance(&mut self, world: &mut Sandbox, region: &RegionalWorld, tick: u64) -> Option<u64> {
        if self.advance_delivery(tick)
            && let Some(load) = self.incoming.take()
        {
            self.change(
                &mut world.stock,
                self.stations.receiving,
                load.quantity as i16,
            );
            self.push_receipt(load);
        }
        if let Some(transfer) = self.transfer
            && self.advance_transfer(transfer, tick)
        {
            let (destination, _, _) = self.stations.to(transfer.kind);
            self.change(&mut world.stock, destination, transfer.quantity as i16);
            if transfer.kind == CompoundGroceryTransferKind::ToReserve {
                self.last_staged = Some(tick);
            }
            self.transfer = None;
            self.handler = None;
        }
        self.plan_vehicle(world, tick);
        self.plan_unloader(world);
        let received_ready = self
            .receipts
            .last()
            .map_or(0, |load| load.due.saturating_add(FIXTURE_HOLD_TICKS));
        let reserve_ready = self
            .last_staged
            .map_or(0, |staged| staged.saturating_add(FIXTURE_HOLD_TICKS));
        // Grant the dry delivery the service aisle for its round trip from
        // the bay. The existing clerk finishes an already committed carry
        // before the dry carrier is allowed to enter.
        let service_clear = self.transfer.is_none() && !world.preserves_uses_grocery_bay(self.shop);
        let sales_waiting = service_clear
            && tick >= reserve_ready
            && self.stage(world, CompoundGroceryTransferKind::ToSales, tick);
        let reserve_waiting = self.transfer.is_none()
            && service_clear
            && !sales_waiting
            && tick >= received_ready
            && self.stage(world, CompoundGroceryTransferKind::ToReserve, tick);
        self.plan_movement(world);
        if self.incoming.is_none()
            && self.van.is_none()
            && self.apples(&world.stock, self.stations.receiving) == 0
        {
            self.order(world, region, tick);
        }
        [
            self.incoming.map(|load| load.due),
            self.delivery_wake(tick),
            self.transfer.map(|batch| batch.due),
            Some(received_ready),
            Some(reserve_ready),
            (self.handler.is_some() || sales_waiting || reserve_waiting)
                .then(|| tick.saturating_add(1)),
        ]
        .into_iter()
        .flatten()
        .filter(|&next| next > tick)
        .min()
    }

    fn advance_transfer(&mut self, transfer: CompoundGroceryTransfer, tick: u64) -> bool {
        match (&mut self.handler, &self.routes) {
            (Some(handler), Some(routes)) => handler.advance(routes.route(transfer.kind)),
            _ => transfer.due == tick,
        }
    }

    fn plan_movement(&mut self, world: &mut Sandbox) {
        let unloader = self.unloader_motion();
        let (Some(handler), Some(transfer), Some(routes)) =
            (self.handler, self.transfer, &self.routes)
        else {
            return;
        };
        let (at, next) = handler.intended(routes.route(transfer.kind));
        let waiting_for_unloader =
            unloader.is_some_and(|(worker, route)| worker.occupies(route, next));
        let handler = self.handler.as_mut().expect("active grocery handler");
        handler.waiting = at != next
            && (worker_blocked(world, next)
                || waiting_for_unloader
                || world.preserves_unloader_blocks(self.shop, next));
        if at != next && next == routes.sales_door && !world.door_open(next) {
            // Work the real door from the adjacent holding square before moving into it.
            if !handler.waiting {
                world.toggle_door_at(
                    StoreyPosition {
                        point: next,
                        level: 0,
                    },
                    true,
                );
            }
            handler.waiting = true;
        }
        if handler.waiting {
            let transfer = self.transfer.as_mut().expect("active grocery transfer");
            transfer.due = transfer.due.saturating_add(1);
        }
    }

    /// Returns whether a ready lot stayed on its source because its stand was occupied.
    fn stage(&mut self, world: &mut Sandbox, kind: CompoundGroceryTransferKind, tick: u64) -> bool {
        let (destination, capacity, timer) = self.stations.to(kind);
        let source = self.stations.from(kind);
        let quantity = self
            .apples(&world.stock, source)
            .min(capacity - self.apples(&world.stock, destination))
            .min(RECEIVING_CAPACITY);
        if quantity == 0 {
            return false;
        }
        let duration = if let Some(routes) = &self.routes {
            let route = routes.route(kind);
            if worker_blocked(world, route[0]) || self.unloader_occupies(route[0]) {
                return true;
            }
            self.handler = Some(GroceryTrip::default());
            GroceryTrip::duration(route)
        } else {
            timer
        };
        self.change(&mut world.stock, source, -(quantity as i16));
        self.transfer = Some(CompoundGroceryTransfer {
            kind,
            quantity,
            started: tick,
            due: tick.saturating_add(duration),
        });
        false
    }

    fn order(&mut self, world: &mut Sandbox, region: &RegionalWorld, tick: u64) {
        let mut candidates: Vec<_> = region
            .farmsteads()
            .iter()
            .copied()
            .filter(|farm| distance(farm.shed, self.shop) <= CATCHMENT_METRES)
            .collect();
        candidates.sort_unstable_by_key(|farm| (distance(farm.shed, self.shop), farm.id));
        let mut offers = candidates.into_iter().filter_map(|farm| {
            let plot = region.primary_plot(farm, PrimaryCrop::Orchard)?;
            let quantity = world.plot_remaining(plot).min(RECEIVING_CAPACITY);
            (quantity > 0).then_some((plot, farm.shed, quantity))
        });
        // Prefer a full case when that is available in the same catchment.
        let nearest = offers.next();
        let selected = nearest
            .filter(|&(_, _, quantity)| quantity == RECEIVING_CAPACITY)
            .or_else(|| offers.find(|&(_, _, quantity)| quantity == RECEIVING_CAPACITY))
            .or(nearest);
        if let Some((plot, shed, quantity)) = selected {
            world.stock.harvest_plot(plot, 0, quantity);
            self.incoming = Some(CompoundGroceryLoad::new(
                plot,
                shed,
                self.stations.receiving,
                quantity,
                tick,
                self.delivery.as_ref(),
            ));
            self.van = self.delivery.as_ref().map(|_| GroceryVanTrip::default());
            world.stock.revision = world.stock.revision.wrapping_add(1);
        }
    }

    fn apples(&self, stock: &Stock, point: Point) -> u16 {
        apples(stock, self.shop, point)
    }

    fn change(&self, stock: &mut Stock, point: Point, delta: i16) {
        stock.change((self.shop, at(point)), ItemKind::Apple, delta);
    }
}

fn worker_blocked(world: &Sandbox, point: Point) -> bool {
    (world.player_level() == 0 && world.player() == point) || world.resident_at(at(point))
}

fn apples(stock: &Stock, shop: Point, point: Point) -> u16 {
    stock
        .changes
        .get(&(shop, at(point)))
        .and_then(|items| items.get(&ItemKind::Apple))
        .map_or(0, |&quantity| {
            u16::try_from(quantity).expect("validated grocery fixture stock")
        })
}

impl Stock {
    pub(crate) fn apple_uses_grocery_bay(&self, shop: Point, clock: u64) -> bool {
        self.groceries
            .get(&shop)
            .is_some_and(|grocery| grocery.uses_bay(clock))
    }

    pub(super) fn grocery_manages(&self, shop: Point, point: Point) -> Option<bool> {
        self.groceries
            .get(&shop)
            .map(|grocery| grocery.stations.manages(point))
    }

    pub(super) fn grocery_evicted_apples(&self) -> u64 {
        self.groceries.values().map(|g| g.evicted_received).sum()
    }

    pub(super) fn grocery_loads(&self) -> impl Iterator<Item = (&CompoundGroceryLoad, bool)> {
        self.groceries.values().flat_map(|state| {
            state
                .incoming
                .iter()
                .map(|load| (load, false))
                .chain(state.receipts.iter().map(|load| (load, true)))
        })
    }

    pub(super) fn grocery_held(&self, shop: Point, position: StoreyPosition) -> u16 {
        if position.level != 0 {
            return 0;
        }
        self.groceries
            .get(&shop)
            .map_or(0, |state| state.held_at(position.point))
    }
}

impl Sandbox {
    pub(crate) fn apple_uses_grocery_bay(&self, shop: Point, clock: u64) -> bool {
        self.stock.apple_uses_grocery_bay(shop, clock)
    }

    pub(crate) fn grocery_clerk_has_transfer(&self, shop: Point) -> bool {
        self.stock
            .groceries
            .get(&shop)
            .is_some_and(|grocery| grocery.transfer.is_some())
    }

    pub(super) fn grocery_stock_accepts(
        &self,
        shop: Point,
        at: StoreyPosition,
        item: ItemKind,
    ) -> bool {
        item == ItemKind::Apple
            || at.level != 0
            || !self
                .stock
                .grocery_manages(shop, at.point)
                .unwrap_or_else(|| {
                    self.grocery_plan(shop)
                        .is_some_and(|plan| fixture_capacity(&plan, at.point).is_some())
                })
    }

    pub(super) fn grocery_plan(&self, shop: Point) -> Option<CompoundGrocery> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        if region.version() < COMPOUND_GROCERY_REGION_GENERATOR_VERSION
            || region.tract_shop_kind(shop) != Some(TractShopKind::Produce)
        {
            return None;
        }
        let b = self
            .buildings_in_chunk(shop.chunk())
            .into_iter()
            .find(|b| b.id == shop)?;
        region.compound_grocery(&b, b.resolved_storeys.as_ref()?.floor(0)?)
    }

    pub(super) fn grocery_delivery_plan(
        &self,
        shop: Point,
        plan: &CompoundGrocery,
    ) -> Option<CompoundGroceryDelivery> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        if region.version() < GROCERY_DELIVERY_REGION_GENERATOR_VERSION {
            return None;
        }
        let building = self
            .buildings_in_chunk(shop.chunk())
            .into_iter()
            .find(|building| building.id == shop)?;
        region.compound_grocery_delivery(&building, plan)
    }

    /// Stock from the actual signed fixtures, including batches currently carried by staff.
    pub fn compound_grocery_stock(&self, shop: Point) -> Option<CompoundGroceryStock> {
        let state = self.stock.groceries.get(&shop);
        let stations = match state {
            Some(state) => state.stations,
            None => Stations::new(&self.grocery_plan(shop)?),
        };
        Some(CompoundGroceryStock {
            shop,
            receiving: apples(&self.stock, shop, stations.receiving),
            reserve: apples(&self.stock, shop, stations.reserve),
            sales: apples(&self.stock, shop, stations.sales),
            received: state.map_or(0, |state| state.total_received() as u32),
            incoming: state.and_then(|state| state.incoming),
            transfer: state.and_then(|state| state.transfer),
        })
    }

    pub fn total_grocery_receipts(&self, shop: Point) -> u64 {
        self.stock
            .groceries
            .get(&shop)
            .map_or(0, GroceryLedger::total_received)
    }

    pub fn grocery_recent_receipt_count(&self, shop: Point) -> usize {
        self.stock
            .groceries
            .get(&shop)
            .map_or(0, |s| s.receipts.len())
    }

    /// The stable handling shift at a signed compound grocery, even between lots.
    pub fn compound_grocery_handler_id(&self, shop: Point) -> Option<u64> {
        (self.generation_version() >= GROCERY_HANDLING_REGION_GENERATOR_VERSION
            && (self.stock.groceries.contains_key(&shop) || self.grocery_plan(shop).is_some()))
        .then(|| grocery_handler_identity(self.seed(), shop))
    }

    /// A real carried lot and the worker's signed support for this interval.
    pub fn compound_grocery_handler(&self, shop: Point) -> Option<CompoundGroceryHandlerPose> {
        let state = self.stock.groceries.get(&shop)?;
        let (handler, route) = state.motion()?;
        let transfer = state.transfer?;
        Some(handler.pose(
            grocery_handler_identity(self.seed(), shop),
            route,
            state.stations.from(transfer.kind),
            state.stations.to(transfer.kind).0,
            transfer,
        ))
    }

    /// The signed last mile of a real incoming lot or its empty departure.
    pub fn compound_grocery_van(&self, shop: Point) -> Option<CompoundGroceryVanPose> {
        self.stock
            .groceries
            .get(&shop)?
            .van_pose(self.seed(), self.inhabitant_tick())
    }

    /// All currently visible dock deliveries. Callers can filter by their view bounds.
    pub fn compound_grocery_vans(
        &self,
    ) -> impl Iterator<Item = (Point, CompoundGroceryVanPose)> + '_ {
        let seed = self.seed();
        let clock = self.inhabitant_tick();
        self.stock
            .groceries
            .values()
            .filter_map(move |state| state.van_pose(seed, clock).map(|pose| (state.shop, pose)))
    }

    pub(crate) fn grocery_handler_blocks_ground(&self, point: Point) -> bool {
        let WorldSource::Region(region) = self.worldgen() else {
            return false;
        };
        !self.stock.groceries.is_empty()
            && region.version() >= GROCERY_HANDLING_REGION_GENERATOR_VERSION
            && (region
                .compound_at(point)
                .is_some_and(|site| self.grocery_handler_blocks_at(site.produce.entrance, point))
                || (region.version() >= GROCERY_DELIVERY_REGION_GENERATOR_VERSION
                    && self.stock.groceries.values().any(|shop| {
                        shop.unloader_occupies(point)
                            || shop.vehicle_occupies(point, self.inhabitant_tick())
                    })))
    }

    pub(crate) fn grocery_handler_blocks_at(&self, shop: Point, point: Point) -> bool {
        self.stock.groceries.get(&shop).is_some_and(|shop| {
            shop.unloader_occupies(point)
                || shop
                    .motion()
                    .is_some_and(|(handler, route)| handler.occupies(route, point))
        })
    }

    pub(super) fn activate_grocery(&mut self, region: &RegionalWorld, first: u64) {
        if region.version() < COMPOUND_GROCERY_REGION_GENERATOR_VERSION || self.player_level() != 0
        {
            return;
        }
        let Some(shop) = region
            .compound_at(self.player())
            .map(|site| site.produce.entrance)
        else {
            return;
        };
        if !self.stock.groceries.contains_key(&shop)
            && let Some(plan) = self.grocery_plan(shop)
        {
            let delivery = self.grocery_delivery_plan(shop, &plan);
            self.stock.groceries.insert(
                shop,
                GroceryLedger::new(
                    shop,
                    &plan,
                    first,
                    region.version() >= GROCERY_HANDLING_REGION_GENERATOR_VERSION,
                    delivery,
                ),
            );
            self.stock.market_wake = market_receiving::MarketWake::Unscheduled;
        }
    }

    pub(super) fn advance_groceries(&mut self, region: &RegionalWorld, tick: u64) -> Option<u64> {
        if self.stock.groceries.is_empty() {
            return None;
        }
        let mut groceries = std::mem::take(&mut self.stock.groceries);
        let next = groceries
            .values_mut()
            .filter_map(|grocery| grocery.advance(self, region, tick))
            .min();
        self.stock.groceries = groceries;
        next
    }
}
