//! Conserved orchard freight through signed market receiving fixtures.
use super::*;
use crate::{WorldSource, inhabitants::market_porter_identity};
use worldgen::regional::{
    MARKET_PORTER_REGION_GENERATOR_VERSION, MarketCartRoute, MarketReceiving, PrimaryPlot,
    RegionalWorld,
};

const LOAD_CAPACITY: u16 = 8;
pub(super) const MARKET_COUNTER_CAPACITY: u16 = 4;
const UNLOAD_TICKS: u64 = 3;
const INSPECT_TICKS: u64 = 2;
const SORT_TICKS: u64 = 4;
const CART_HANDOFF_TICKS: u64 = 2;

#[derive(Default)]
pub(super) enum MarketWake {
    #[default]
    Unscheduled,
    OnTick(u64),
    AfterStockChange,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarketProduceLoad {
    pub market: Point,
    pub plot: PrimaryPlot,
    pub quantity: u16,
    pub departed: u64,
    /// First visible tick on the fitted truck route.
    pub onsite: u64,
    pub due: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarketSorting {
    pub quantity: u16,
    pub started: u64,
    pub due: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarketCartTrip {
    pub stall: Point,
    pub quantity: u16,
    pub departed: u64,
    pub due: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct MarketVehiclePose {
    pub at: Point,
    pub next: Point,
    /// North, east, south, west.
    pub facing: u8,
    pub cargo: u16,
    pub returning: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum MarketPorterPhase {
    Waiting,
    Hauling,
    Handoff,
    Returning,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct MarketPorterPose {
    pub id: u64,
    pub cart: MarketVehiclePose,
    pub phase: MarketPorterPhase,
    /// Distance travelled since leaving the reserve stand, including the empty return.
    pub walked_metres: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct MarketReceivingStock {
    pub site: Point,
    pub intake: u16,
    pub reserve: u16,
    pub received: u32,
    pub delivery: Option<MarketProduceLoad>,
    pub sorting: Option<MarketSorting>,
    pub transfer: Option<MarketCartTrip>,
    pub truck: Option<MarketVehiclePose>,
    pub cart: Option<MarketVehiclePose>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MarketLedger {
    pub(super) market: Point,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    delivery: Option<MarketProduceLoad>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    receipts: Vec<MarketProduceLoad>,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    evicted_received: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sorting: Option<MarketSorting>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cart: Option<MarketCartTrip>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    porter: Option<StaffedCart>,
}

/// The saved index counts completed route and handoff ticks. A yield keeps that
/// index fixed so the cart and its destination reservation survive reloads.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StaffedCart {
    progressed: u64,
    waiting: bool,
}

fn is_zero_u64(v: &u64) -> bool {
    *v == 0
}

fn at(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

fn distance(a: Point, b: Point) -> u64 {
    u64::from(a.x.abs_diff(b.x)) + u64::from(a.y.abs_diff(b.y))
}

fn vehicle_pose(
    path: &[Point],
    index: usize,
    next: usize,
    cargo: u16,
    returning: bool,
) -> MarketVehiclePose {
    let at = path[index];
    let next = path[next];
    let direction = if at != next {
        (next.x - at.x, next.y - at.y)
    } else {
        let behind = path.get(if returning {
            index + 1
        } else {
            index.saturating_sub(1)
        });
        behind.map_or((0, -1), |prev| (at.x - prev.x, at.y - prev.y))
    };
    let facing = if direction.0.abs() > direction.1.abs() {
        if direction.0 > 0 { 1 } else { 3 }
    } else if direction.1 > 0 {
        2
    } else {
        0
    };
    MarketVehiclePose {
        at,
        next,
        facing,
        cargo,
        returning,
    }
}

fn bay_index(site: &MarketReceiving) -> usize {
    site.truck_route
        .iter()
        .position(|&point| point == site.vehicle_bay)
        .expect("signed truck bay")
}

impl MarketProduceLoad {
    fn new(site: &MarketReceiving, quantity: u16, departed: u64) -> Self {
        // The regional leg uses the existing travel scale. The delivery and
        // outbound movements follow the actual market truck lane at one cell per tick.
        let onsite = departed.saturating_add(
            8 + distance(site.source_shed, site.source.anchor).div_ceil(3)
                + freight::transit(site.source_access, site.delivery_road),
        );
        let due = onsite.saturating_add(bay_index(site) as u64 + UNLOAD_TICKS);
        Self {
            market: site.court,
            plot: site.source,
            quantity,
            departed,
            onsite,
            due,
        }
    }

    fn home(self, site: &MarketReceiving) -> u64 {
        self.due
            .saturating_add((site.truck_route.len() - 1 - bay_index(site)) as u64)
    }

    fn pose(self, site: &MarketReceiving, clock: u64) -> Option<MarketVehiclePose> {
        if clock < self.onsite || clock >= self.home(site) {
            return None;
        }
        let bay = bay_index(site);
        let returning = clock >= self.due;
        let (index, next, cargo) = if returning {
            let index = bay + (clock - self.due) as usize;
            (index, index + 1, 0)
        } else {
            let index = ((clock - self.onsite) as usize).min(bay);
            (index, (index + 1).min(bay), self.quantity)
        };
        // The truck lane stays one-way after the unloading stop.
        Some(vehicle_pose(
            &site.truck_route,
            index,
            next,
            cargo,
            returning,
        ))
    }

    fn valid(self, site: &MarketReceiving, clock: u64) -> bool {
        self.quantity > 0
            && self.quantity <= LOAD_CAPACITY.min(site.receiving.capacity)
            && self.departed > 0
            && self.departed <= clock
            && self == Self::new(site, self.quantity, self.departed)
    }
}

impl MarketCartTrip {
    fn new(route: &MarketCartRoute, quantity: u16, departed: u64) -> Self {
        Self {
            stall: route.stall,
            quantity,
            departed,
            due: departed
                .saturating_add(route.path.len().saturating_sub(1) as u64 + CART_HANDOFF_TICKS),
        }
    }

    fn route(self, site: &MarketReceiving) -> Option<&MarketCartRoute> {
        site.cart_routes
            .iter()
            .find(|route| route.stall == self.stall)
    }

    fn home(self, route: &MarketCartRoute) -> u64 {
        self.due
            .saturating_add(route.path.len().saturating_sub(1) as u64)
    }

    fn pose(self, route: &MarketCartRoute, clock: u64) -> MarketVehiclePose {
        let end = route.path.len() - 1;
        if clock < self.due {
            let index = ((clock - self.departed) as usize).min(end);
            vehicle_pose(
                &route.path,
                index,
                (index + 1).min(end),
                self.quantity,
                false,
            )
        } else {
            let index = end.saturating_sub((clock - self.due) as usize);
            vehicle_pose(&route.path, index, index.saturating_sub(1), 0, true)
        }
    }
}

impl StaffedCart {
    fn path_length(route: &MarketCartRoute) -> u64 {
        (route.path.len() - 1) as u64
    }

    fn handoff(route: &MarketCartRoute) -> u64 {
        Self::path_length(route) + CART_HANDOFF_TICKS
    }

    fn movement(self, trip: MarketCartTrip, route: &MarketCartRoute) -> MarketVehiclePose {
        let length = Self::path_length(route);
        let handoff = Self::handoff(route);
        let (index, next, cargo, returning) = if self.progressed < handoff {
            (
                self.progressed.min(length),
                (self.progressed + 1).min(length),
                trip.quantity,
                false,
            )
        } else {
            let index = length - (self.progressed - handoff);
            (index, index.saturating_sub(1), 0, true)
        };
        vehicle_pose(&route.path, index as usize, next as usize, cargo, returning)
    }

    fn pose(self, id: u64, trip: MarketCartTrip, route: &MarketCartRoute) -> MarketPorterPose {
        let mut cart = self.movement(trip, route);
        let phase = if self.waiting {
            cart.next = cart.at;
            MarketPorterPhase::Waiting
        } else if cart.returning {
            MarketPorterPhase::Returning
        } else if cart.at == cart.next {
            MarketPorterPhase::Handoff
        } else {
            MarketPorterPhase::Hauling
        };
        MarketPorterPose {
            id,
            cart,
            phase,
            walked_metres: (self.progressed.min(Self::path_length(route))
                + self.progressed.saturating_sub(Self::handoff(route)))
                as u32,
        }
    }

    fn valid(
        self,
        trip: MarketCartTrip,
        route: &MarketCartRoute,
        clock: u64,
        player: Option<Point>,
    ) -> bool {
        let handoff = Self::handoff(route);
        if self.progressed >= handoff + Self::path_length(route)
            || self.progressed > clock - trip.departed
        {
            return false;
        }
        let movement = self.movement(trip, route);
        let overlaps_player =
            player == Some(movement.at) || (!self.waiting && player == Some(movement.next));
        !overlaps_player
            && (!self.waiting || movement.at != movement.next)
            && if self.progressed < handoff {
                trip.due
                    == clock.saturating_add(handoff - self.progressed + u64::from(self.waiting))
            } else {
                trip.due >= trip.departed.saturating_add(handoff)
                    && clock >= trip.due.saturating_add(self.progressed - handoff)
            }
    }
}

impl Stock {
    fn market_apples(&self, market: Point, point: Point) -> u16 {
        self.changes
            .get(&(market, at(point)))
            .and_then(|items| items.get(&ItemKind::Apple))
            .map_or(0, |&units| {
                u16::try_from(units).expect("validated market apples")
            })
    }

    fn change_market_apples(&mut self, market: Point, point: Point, delta: i16) {
        self.change((market, at(point)), ItemKind::Apple, delta);
    }

    pub(super) fn market_evicted_apples(&self) -> u64 {
        self.markets.values().map(|m| m.evicted_received).sum()
    }

    pub(super) fn market_loads(&self) -> impl Iterator<Item = (&MarketProduceLoad, bool)> {
        self.markets.values().flat_map(|state| {
            state
                .delivery
                .iter()
                .map(|load| (load, false))
                .chain(state.receipts.iter().map(|load| (load, true)))
        })
    }

    pub(super) fn market_stall_held(&self, site: Point, stall: Point, clock: u64) -> u16 {
        self.markets
            .get(&site)
            .and_then(|state| state.cart)
            .filter(|trip| trip.stall == stall && clock < trip.due)
            .map_or(0, |trip| trip.quantity)
    }

    pub(super) fn market_station_held(&self, site: Point, intake: bool) -> u16 {
        self.markets.get(&site).map_or(0, |state| {
            if intake {
                state.delivery.map_or(0, |load| load.quantity)
            } else {
                state.sorting.map_or(0, |batch| batch.quantity)
            }
        })
    }
}

impl MarketLedger {
    fn new(market: Point) -> Self {
        Self {
            market,
            delivery: None,
            receipts: Vec::new(),
            evicted_received: 0,
            sorting: None,
            cart: None,
            porter: None,
        }
    }

    pub(super) fn total_received(&self) -> u64 {
        self.evicted_received.saturating_add(
            self.receipts
                .iter()
                .map(|load| u64::from(load.quantity))
                .sum::<u64>(),
        )
    }

    pub(super) fn push_receipt(&mut self, load: MarketProduceLoad) {
        if self.receipts.len() >= MAX_RECENT_RECEIPTS {
            let evicted = self.receipts.remove(0);
            self.evicted_received = self
                .evicted_received
                .saturating_add(u64::from(evicted.quantity));
        }
        self.receipts.push(load);
    }

    fn is_empty(&self) -> bool {
        self.delivery.is_none()
            && self.receipts.is_empty()
            && self.evicted_received == 0
            && self.sorting.is_none()
            && self.cart.is_none()
    }

    pub(super) fn in_work(&self, clock: u64) -> u16 {
        self.sorting.map_or(0, |batch| batch.quantity)
            + self
                .cart
                .filter(|trip| clock < trip.due)
                .map_or(0, |trip| trip.quantity)
    }

    pub(super) fn valid(
        &self,
        site: &MarketReceiving,
        clock: u64,
        staffed: bool,
        player: Option<Point>,
    ) -> bool {
        if self.is_empty() || self.market != site.court {
            return false;
        }
        if self.porter.is_some() != (staffed && self.cart.is_some()) {
            return false;
        }
        let mut home = 0;
        for load in &self.receipts {
            if !load.valid(site, clock) || load.due > clock || load.departed < home {
                return false;
            }
            home = load.home(site);
        }
        self.delivery
            .is_none_or(|load| load.valid(site, clock) && load.departed >= home && load.due > clock)
            && self.sorting.is_none_or(|batch| {
                (1..=LOAD_CAPACITY.min(site.reserve.capacity)).contains(&batch.quantity)
                    && batch.started > 0
                    && batch.started <= clock
                    && clock < batch.due
                    && batch.due == batch.started.saturating_add(SORT_TICKS)
            })
            && self.cart.is_none_or(|trip| {
                (1..=MARKET_COUNTER_CAPACITY).contains(&trip.quantity)
                    && trip.departed > 0
                    && trip.departed <= clock
                    && trip.route(site).is_some_and(|route| {
                        self.porter.map_or_else(
                            || {
                                trip == MarketCartTrip::new(route, trip.quantity, trip.departed)
                                    && clock < trip.home(route)
                            },
                            |porter| porter.valid(trip, route, clock, player),
                        )
                    })
            })
    }

    fn advance(
        &mut self,
        world: &mut Sandbox,
        site: &MarketReceiving,
        tick: u64,
        staffed: bool,
        player: Option<Point>,
    ) -> Option<u64> {
        if let Some(load) = self.delivery.filter(|load| load.due == tick) {
            world.stock.change_market_apples(
                site.court,
                site.receiving.point,
                load.quantity as i16,
            );
            self.push_receipt(load);
            self.delivery = None;
        }
        if let Some(batch) = self.sorting.filter(|batch| batch.due == tick) {
            world
                .stock
                .change_market_apples(site.court, site.reserve.point, batch.quantity as i16);
            self.sorting = None;
        }
        if staffed {
            self.advance_porter(&mut world.stock, site);
        } else if let Some(trip) = self.cart {
            if trip.due == tick {
                world
                    .stock
                    .change_market_apples(site.court, trip.stall, trip.quantity as i16);
            }
            let route = trip.route(site).expect("validated market cart route");
            if trip.home(route) <= tick {
                self.cart = None;
            }
        }

        let launch_held = self.fill_counter(&mut world.stock, site, tick, staffed, player);
        self.plan_porter(site, player);
        self.sort_intake(&mut world.stock, site, tick);
        self.order(world, site, tick);

        let mut next_events = [
            self.delivery.map(|load| load.due),
            self.receipts.last().map(|load| load.home(site)),
            self.receipts
                .last()
                .map(|load| load.due.saturating_add(INSPECT_TICKS)),
            self.sorting.map(|batch| batch.due),
            None,
            None,
        ];
        if staffed {
            if launch_held {
                next_events[4] = Some(tick.saturating_add(1));
            } else if let (Some(trip), Some(porter)) = (self.cart, self.porter)
                && let Some(route) = trip.route(site)
            {
                let on_route = player.is_some_and(|p| route.path.contains(&p));
                if porter.waiting || on_route {
                    next_events[4] = Some(tick.saturating_add(1));
                } else {
                    let handoff = StaffedCart::handoff(route);
                    let total = handoff + StaffedCart::path_length(route);
                    if porter.progressed < handoff {
                        next_events[4] = Some(tick.saturating_add(handoff - porter.progressed));
                    } else if porter.progressed < total {
                        next_events[4] = Some(tick.saturating_add(total - porter.progressed));
                    }
                }
            }
        } else if let Some(trip) = self.cart {
            next_events[5] = Some(if tick < trip.due {
                trip.due
            } else {
                trip.route(site).map_or(trip.due, |route| trip.home(route))
            });
        }
        next_events
            .into_iter()
            .flatten()
            .filter(|&next| next > tick)
            .min()
    }

    fn advance_porter(&mut self, stock: &mut Stock, site: &MarketReceiving) {
        let (Some(trip), Some(porter)) = (self.cart, &mut self.porter) else {
            return;
        };
        if porter.waiting {
            return;
        }
        let route = trip.route(site).expect("validated market cart route");
        let handoff = StaffedCart::handoff(route);
        porter.progressed += 1;
        if porter.progressed == handoff {
            stock.change_market_apples(site.court, trip.stall, trip.quantity as i16);
        }
        if porter.progressed == handoff + StaffedCart::path_length(route) {
            self.porter = None;
            self.cart = None;
        }
    }

    fn plan_porter(&mut self, site: &MarketReceiving, player: Option<Point>) {
        let (Some(trip), Some(porter)) = (&mut self.cart, &mut self.porter) else {
            return;
        };
        let route = trip.route(site).expect("validated market cart route");
        let movement = porter.movement(*trip, route);
        porter.waiting = movement.at != movement.next && player == Some(movement.next);
        if porter.waiting && !movement.returning {
            trip.due = trip.due.saturating_add(1);
        }
    }

    fn fill_counter(
        &mut self,
        stock: &mut Stock,
        site: &MarketReceiving,
        tick: u64,
        staffed: bool,
        player: Option<Point>,
    ) -> bool {
        let reserve = stock.market_apples(site.court, site.reserve.point);
        if self.cart.is_some() || reserve == 0 {
            return false;
        }
        let Some((filled, route)) = site
            .cart_routes
            .iter()
            .map(|route| (stock.market_apples(site.court, route.stall), route))
            .filter(|(filled, _)| *filled < MARKET_COUNTER_CAPACITY)
            .min_by_key(|(filled, route)| (*filled, route.stall))
        else {
            return false;
        };
        if staffed && player == route.path.first().copied() {
            return true;
        }
        let quantity = reserve.min(MARKET_COUNTER_CAPACITY - filled);
        stock.change_market_apples(site.court, site.reserve.point, -(quantity as i16));
        self.cart = Some(MarketCartTrip::new(route, quantity, tick));
        self.porter = staffed.then(StaffedCart::default);
        false
    }

    fn porter_pose(&self, site: &MarketReceiving, id: u64) -> Option<MarketPorterPose> {
        let trip = self.cart?;
        Some(self.porter?.pose(id, trip, trip.route(site)?))
    }

    fn sort_intake(&mut self, stock: &mut Stock, site: &MarketReceiving, tick: u64) {
        if self.sorting.is_some()
            || self
                .receipts
                .last()
                .is_some_and(|load| tick < load.due.saturating_add(INSPECT_TICKS))
        {
            return;
        }
        let intake = stock.market_apples(site.court, site.receiving.point);
        let reserve = stock.market_apples(site.court, site.reserve.point);
        let quantity = intake
            .min(site.reserve.capacity - reserve)
            .min(LOAD_CAPACITY);
        if quantity > 0 {
            stock.change_market_apples(site.court, site.receiving.point, -(quantity as i16));
            self.sorting = Some(MarketSorting {
                quantity,
                started: tick,
                due: tick.saturating_add(SORT_TICKS),
            });
        }
    }

    fn order(&mut self, world: &mut Sandbox, site: &MarketReceiving, tick: u64) {
        if self.delivery.is_some()
            || self
                .receipts
                .last()
                .is_some_and(|load| tick < load.home(site))
        {
            return;
        }
        let intake = world.stock.market_apples(site.court, site.receiving.point);
        let quantity = world
            .plot_remaining(site.source)
            .min(site.receiving.capacity - intake)
            .min(LOAD_CAPACITY);
        if quantity > 0 {
            world.stock.harvest_plot(site.source, 0, quantity);
            self.delivery = Some(MarketProduceLoad::new(site, quantity, tick));
            world.stock.revision = world.stock.revision.wrapping_add(1);
        }
    }
}

impl Sandbox {
    /// The receiving shift is signed by the court, even between cart trips.
    pub fn market_porter_id(&self, court: Point) -> Option<u64> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        (region.version() >= MARKET_PORTER_REGION_GENERATOR_VERSION
            && region.market_receiving(court).is_some())
        .then(|| market_porter_identity(region.seed(), court))
    }

    /// The position, heading, and cargo of the active receiving shift.
    pub fn market_porter(&self, court: Point) -> Option<MarketPorterPose> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        let site = region.market_receiving(court)?;
        self.stock
            .markets
            .get(&court)?
            .porter_pose(site, market_porter_identity(region.seed(), court))
    }

    pub(crate) fn market_cart_blocks_ground(&self, point: Point) -> bool {
        let WorldSource::Region(region) = self.worldgen() else {
            return false;
        };
        region.version() >= MARKET_PORTER_REGION_GENERATOR_VERSION
            && region.market_receivers_in_chunk(point.chunk()).any(|site| {
                self.stock
                    .markets
                    .get(&site.court)
                    .and_then(|state| state.porter_pose(site, 0))
                    .is_some_and(|porter| point == porter.cart.at || point == porter.cart.next)
            })
    }

    pub fn market_receiving_stock(&self, id: Point) -> Option<MarketReceivingStock> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        let site = region.market_receiving(id)?;
        let clock = self.inhabitant_tick();
        let state = self.stock.markets.get(&id);
        let delivery = state.and_then(|state| state.delivery);
        let transfer = state.and_then(|state| state.cart);
        let last = state.and_then(|state| state.receipts.last().copied());
        let cart = if region.version() >= MARKET_PORTER_REGION_GENERATOR_VERSION {
            state.and_then(|state| state.porter_pose(site, 0).map(|porter| porter.cart))
        } else {
            transfer.and_then(|trip| trip.route(site).map(|route| trip.pose(route, clock)))
        };
        Some(MarketReceivingStock {
            site: id,
            intake: self.stock.market_apples(id, site.receiving.point),
            reserve: self.stock.market_apples(id, site.reserve.point),
            received: state.map_or(0, |state| state.total_received() as u32),
            delivery,
            sorting: state.and_then(|state| state.sorting),
            transfer,
            truck: delivery.or(last).and_then(|load| load.pose(site, clock)),
            cart,
        })
    }

    pub fn total_market_receipts(&self, id: Point) -> u64 {
        self.stock
            .markets
            .get(&id)
            .map_or(0, MarketLedger::total_received)
    }

    pub fn market_recent_receipt_count(&self, id: Point) -> usize {
        self.stock.markets.get(&id).map_or(0, |s| s.receipts.len())
    }

    pub(super) fn advance_markets_since(&mut self, region: &RegionalWorld, first: u64, clock: u64) {
        let sites = region.market_receivers();
        if !self.stock.recipe.has_farm_supply() {
            return;
        }
        self.activate_grocery(region, first);
        if sites.is_empty()
            && self.stock.groceries.is_empty()
            && !self.has_preserves_market_carrier()
        {
            return;
        }
        let staffed = region.version() >= MARKET_PORTER_REGION_GENERATOR_VERSION;
        let player = (self.player_level() == 0).then(|| self.player());
        let mut tick = match self.stock.market_wake {
            MarketWake::Unscheduled => first,
            MarketWake::OnTick(next) => next.max(first),
            MarketWake::AfterStockChange => return,
        };
        let mut markets = std::mem::take(&mut self.stock.markets);
        let mut site_ledgers: smallvec::SmallVec<[MarketLedger; 16]> = sites
            .iter()
            .map(|site| {
                markets
                    .remove(&site.court)
                    .unwrap_or_else(|| MarketLedger::new(site.court))
            })
            .collect();
        let mut site_next: smallvec::SmallVec<[u64; 32]> = smallvec::smallvec![tick; sites.len()];
        let mut site_last: smallvec::SmallVec<[u64; 32]> = smallvec::smallvec![tick; sites.len()];
        let mut has_prev: smallvec::SmallVec<[bool; 32]> = smallvec::smallvec![false; sites.len()];

        while tick <= clock {
            let mut market_next: Option<u64> = None;
            for (idx, site) in sites.iter().enumerate() {
                if site_next[idx] > tick {
                    if site_next[idx] != u64::MAX {
                        market_next =
                            Some(market_next.map_or(site_next[idx], |m| m.min(site_next[idx])));
                    }
                    continue;
                }
                let state = &mut site_ledgers[idx];
                if staffed && has_prev[idx] {
                    let dt_minus_1 = (tick - site_last[idx]).saturating_sub(1);
                    if dt_minus_1 > 0
                        && let Some(porter) = state.porter.as_mut()
                        && !porter.waiting
                    {
                        porter.progressed = porter.progressed.saturating_add(dt_minus_1);
                    }
                }
                let next = state.advance(self, site, tick, staffed, player);
                site_last[idx] = tick;
                has_prev[idx] = true;
                site_next[idx] = next.unwrap_or(u64::MAX);
                if let Some(n) = next {
                    market_next = Some(market_next.map_or(n, |m| m.min(n)));
                }
            }
            // Both recipients draw from the same finite orchard harvests in
            // chronological order, with public market orders first on ties.
            let next = market_next
                .into_iter()
                .chain(self.advance_groceries(region, tick))
                .chain(self.advance_preserves_markets(region, tick))
                .min();
            let Some(next) = next else {
                for (site, state) in sites.iter().zip(site_ledgers) {
                    if !state.is_empty() {
                        markets.insert(site.court, state);
                    }
                }
                self.stock.markets = markets;
                self.stock.market_wake = MarketWake::AfterStockChange;
                return;
            };
            if next > clock {
                let mut has_active_porter = false;
                if staffed {
                    for (idx, state) in site_ledgers.iter_mut().enumerate() {
                        if let Some(porter) = state.porter.as_mut() {
                            has_active_porter = true;
                            if has_prev[idx] && !porter.waiting {
                                let rem = clock.saturating_sub(site_last[idx]);
                                if rem > 0 {
                                    porter.progressed = porter.progressed.saturating_add(rem);
                                }
                            }
                        }
                    }
                }
                tick = if has_active_porter {
                    clock.saturating_add(1)
                } else {
                    next
                };
                break;
            }
            tick = next;
        }
        for (site, state) in sites.iter().zip(site_ledgers) {
            if !state.is_empty() {
                markets.insert(site.court, state);
            }
        }
        self.stock.markets = markets;
        self.stock.market_wake = MarketWake::OnTick(tick);
    }

    pub(crate) fn schedule_preserves_carrier(&mut self) {
        self.stock.market_wake = MarketWake::Unscheduled;
    }
}
