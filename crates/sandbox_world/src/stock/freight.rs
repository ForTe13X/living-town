//! Dispatch finished batches to a real receiving fixture on a serviced parcel.
//! Local wood-mill deliveries follow the generated service lane. Regional freight uses endpoint distance.
use super::yard::local_duration;
use super::*;
use crate::WorldSource;
use worldgen::regional::{WorksAddress, WorksReceivingRoute, WorksTenantKind};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shipment {
    pub origin: Point,
    pub rack: StoreyPosition,
    pub customer: Point,
    pub receiver: StoreyPosition,
    pub item: ItemKind,
    pub quantity: u16,
    pub departed: u64,
    pub due: u64,
}

fn accepts(
    item: ItemKind,
    bin: &StockContainer,
    source: &WorldSource,
    recipe: RecipeVersion,
) -> bool {
    if !bin.admits(item) {
        return false;
    }
    if let Some(family) = recipe.clinical_reserve(source, bin.at) {
        return supply_items(family).contains(&item);
    }
    let room = bin.room;
    match item {
        ItemKind::Cloth => matches!(room, RoomKind::Retail | RoomKind::Nursing | RoomKind::Rest),
        ItemKind::Board => matches!(
            room,
            RoomKind::Workshop | RoomKind::Storage | RoomKind::Service
        ),
        ItemKind::Preserves => {
            matches!(room, RoomKind::Retail | RoomKind::Kitchen | RoomKind::Staff)
        }
        _ => false,
    }
}
pub(super) fn transit(a: Point, b: Point) -> u64 {
    // Sixteen ticks to load and unload, then eight map metres per world tick.
    16 + (u64::from(a.x.abs_diff(b.x)) + u64::from(a.y.abs_diff(b.y))).div_ceil(8)
}
/// A receiving yard has one signed drive and a specific working stop.
/// A long clock advance may schedule the same run hundreds of times.
/// Keep its distances for this batch only, and skip the scan altogether
/// when no truck uses the run. Nothing derived is written into the save.
pub(super) struct TruckRun<'a> {
    approach: Pickup<'a>,
    drive: &'a [Point],
    bay: Point,
    times: std::cell::OnceCell<TravelTimes>,
}

enum Pickup<'a> {
    Timed(u64),
    Local {
        drive: &'a [Point],
        bay: Point,
        road: usize,
    },
}

struct TravelTimes {
    approach: u64,
    unload: u64,
    exit: u64,
}

pub(super) const TRUCK_METRES_PER_TICK: u64 = 2;

pub(super) fn route_index(route: &[Point], near: Point) -> usize {
    route
        .iter()
        .enumerate()
        .min_by_key(|(_, point)| point.x.abs_diff(near.x) + point.y.abs_diff(near.y))
        .map_or(0, |(index, _)| index)
}

impl<'a> TruckRun<'a> {
    pub(super) fn timed(lead: u64, drive: &'a [Point], bay: Point) -> Self {
        Self {
            approach: Pickup::Timed(lead),
            drive,
            bay,
            times: Default::default(),
        }
    }

    pub(super) fn local(
        origin: &'a [Point],
        pickup: Point,
        road: &[Point],
        drive: &'a [Point],
        bay: Point,
    ) -> Self {
        Self {
            approach: Pickup::Local {
                drive: origin,
                bay: pickup,
                road: road.len().saturating_sub(1),
            },
            drive,
            bay,
            times: Default::default(),
        }
    }

    fn times(&self) -> &TravelTimes {
        self.times.get_or_init(|| {
            let travel = |metres: usize| (metres as u64).div_ceil(TRUCK_METRES_PER_TICK);
            let approach = match self.approach {
                Pickup::Timed(ticks) => ticks,
                Pickup::Local { drive, bay, road } => {
                    let tail = drive.len().saturating_sub(route_index(drive, bay) + 1);
                    2 + travel(tail.saturating_add(road))
                }
            };
            let dock = route_index(self.drive, self.bay);
            TravelTimes {
                approach,
                unload: 2 + travel(dock),
                exit: 1 + travel(self.drive.len().saturating_sub(dock + 1)),
            }
        })
    }

    pub(super) fn delivery(&self, departed: u64) -> (u64, u64) {
        let times = self.times();
        let onsite = departed.saturating_add(times.approach);
        (onsite, onsite.saturating_add(times.unload))
    }

    pub(super) fn exit(&self, unloaded: u64) -> u64 {
        unloaded.saturating_add(self.times().exit)
    }
}

impl Sandbox {
    pub fn freight_in_transit(&self) -> &[Shipment] {
        &self.stock.freight
    }
    pub fn freight_delivered(&self) -> &BTreeMap<ItemKind, u32> {
        &self.stock.delivered
    }
    pub(super) fn regional_bin(&self, id: Point, at: StoreyPosition) -> Option<StockContainer> {
        self.regional_bin_with_recipe(id, at, self.stock.recipe)
    }

    pub(super) fn regional_bin_with_recipe(
        &self,
        id: Point,
        at: StoreyPosition,
        recipe: RecipeVersion,
    ) -> Option<StockContainer> {
        let b = self
            .buildings_in_chunk(id.chunk())
            .into_iter()
            .find(|b| b.id == id)?;
        let f = b.resolved_storeys.as_ref()?.floor(at.level)?;
        let mut base = floor_stock(self.worldgen(), &b, f, recipe);
        Some(self.stock.apply(id, base.remove(&at.point)?))
    }
    pub(super) fn local_address(&self, origin: Point, customer: Point) -> Option<&WorksAddress> {
        let WorldSource::Region(w) = self.worldgen() else {
            return None;
        };
        w.works_districts()
            .iter()
            .find(|d| d.mill == origin)?
            .tenants
            .iter()
            .find(|a| a.tenant.door == customer)
    }
    pub(super) fn local_freight_route(
        &self,
        origin: Point,
        customer: Point,
        receiver: Option<Point>,
    ) -> Option<(&WorksAddress, WorksReceivingRoute<'_>)> {
        let address = self.local_address(origin, customer)?;
        let rack = receiver.unwrap_or_else(|| address.tenant.receiving_rack());
        Some((address, address.receiving_route(rack)?))
    }

    fn travel_time(&self, origin: Point, customer: Point, receiver: Point) -> u64 {
        self.local_freight_route(origin, customer, Some(receiver))
            .map_or_else(
                || transit(origin, customer),
                |(_, lane)| local_duration(lane.route),
            )
    }
    fn has_freight_space(&self, id: Point, bin: &StockContainer, quantity: u16) -> bool {
        let reserved: u32 = self
            .stock
            .freight
            .iter()
            .filter(|s| s.customer == id && s.receiver == bin.at)
            .map(|s| u32::from(s.quantity))
            .sum();
        let occupied: u32 = bin.stacks.iter().map(|s| u32::from(s.quantity)).sum();
        occupied + reserved + u32::from(quantity) <= u32::from(bin.capacity())
    }
    fn customer(
        &self,
        origin: Point,
        item: ItemKind,
        quantity: u16,
    ) -> Option<(Point, StoreyPosition)> {
        let WorldSource::Region(w) = self.worldgen() else {
            return None;
        };
        if item == ItemKind::Board
            && let Some(district) = w.works_districts().iter().find(|d| d.mill == origin)
        {
            let mut addresses: Vec<_> = district
                .tenants
                .iter()
                .filter(|a| a.tenant.kind != WorksTenantKind::Office)
                .collect();
            addresses.sort_unstable_by_key(|a| {
                (
                    a.tenant.kind != WorksTenantKind::Warehouse,
                    a.mill_delivery_route.len(),
                    a.tenant.door,
                )
            });
            for address in addresses {
                let id = address.tenant.door;
                for lane in address.receiving_routes() {
                    let at = StoreyPosition {
                        point: lane.receiver,
                        level: 0,
                    };
                    if let Some(bin) = self.regional_bin(id, at)
                        && accepts(item, &bin, self.worldgen(), self.stock.recipe)
                        && self.has_freight_space(id, &bin, quantity)
                    {
                        return Some((id, at));
                    }
                }
            }
        }
        let mut sites: Vec<_> = w.freight_customers().filter(|b| b.id != origin).collect();
        sites.sort_unstable_by_key(|b| (transit(origin, b.id), b.id));
        sites.into_iter().find_map(|b| {
            let f = b.resolved_storeys.as_ref()?.floor(0)?;
            let hardware_receiving = if item == ItemKind::Board {
                w.compound_for_building(b.id)
                    .filter(|site| site.shop_kind(b.id) == Some(TractShopKind::Hardware))
                    .map(|site| site.stationery.stock)
            } else {
                None
            };
            let bin = floor_stock(self.worldgen(), b, f, self.stock.recipe)
                .into_values()
                .filter(|c| hardware_receiving.is_none_or(|point| c.at.point == point))
                .filter(|c| accepts(item, c, self.worldgen(), self.stock.recipe))
                .filter(|c| self.grocery_stock_accepts(b.id, c.at, item))
                .filter(|c| !crate::preserves_market::is_sales_shelf(self.worldgen(), b.id, c.at))
                .filter(|c| machine_shop::accepts(self.worldgen(), b.id, c.at, item))
                .map(|c| self.stock.apply(b.id, c))
                .find(|c| self.has_freight_space(b.id, c, quantity))?;
            Some((b.id, bin.at))
        })
    }
    pub(crate) fn dispatch_finished(
        &mut self,
        site: Point,
        rack: StoreyPosition,
        stand: StoreyPosition,
        item: ItemKind,
        clock: u64,
    ) {
        const LOAD: u16 = 2;
        if item == ItemKind::Preserves
            && rack.level == 0
            && self
                .preserves_market_for(site)
                .is_some_and(|link| link.factory == site)
            && self
                .corrugated_link(site)
                .is_some_and(|link| link.preserves == rack.point)
        {
            return;
        }
        let retain = if item == ItemKind::Preserves
            && rack.level == 0
            && self
                .corrugated_link(site)
                .is_some_and(|link| link.factory == site && link.preserves == rack.point)
        {
            crate::corrugated::PRESERVES_PER_CASE
        } else {
            1
        };
        if !self.stock_from(site, rack, stand).is_some_and(|c| {
            c.stacks
                .iter()
                .any(|s| s.item == item && s.quantity >= LOAD + retain)
        }) {
            return;
        }
        let Some((customer, receiver)) = self.customer(site, item, LOAD) else {
            return;
        };
        if self.local_address(site, customer).is_some() && self.porter_busy(site) {
            return;
        }
        self.stock.change((site, rack), item, -(LOAD as i16));
        let due = clock.saturating_add(self.travel_time(site, customer, receiver.point));
        self.stock.freight.push(Shipment {
            origin: site,
            rack,
            customer,
            receiver,
            item,
            quantity: LOAD,
            departed: clock,
            due,
        });
    }
    pub(crate) fn receive_freight(&mut self, clock: u64) {
        self.receive_freight_since(clock, clock)
    }

    pub(crate) fn receive_freight_since(&mut self, first: u64, clock: u64) {
        self.stock.returning.retain(|r| clock < r.home);
        self.receive_produce(clock);
        self.advance_machine_shops(first, clock);
        self.open_approaching_loading_bays(first, clock);
        if !self.stock.freight.iter().any(|s| s.due <= clock) {
            return;
        }
        for s in std::mem::take(&mut self.stock.freight) {
            if s.due > clock
                || !self.regional_bin(s.customer, s.receiver).is_some_and(|c| {
                    accepts(s.item, &c, self.worldgen(), self.stock.recipe)
                        && self.grocery_stock_accepts(s.customer, s.receiver, s.item)
                        && !crate::preserves_market::is_sales_shelf(
                            self.worldgen(),
                            s.customer,
                            s.receiver,
                        )
                        && machine_shop::accepts(self.worldgen(), s.customer, s.receiver, s.item)
                        && c.stacks.iter().map(|g| g.quantity).sum::<u16>() + s.quantity <= CAPACITY
                })
            {
                self.stock.freight.push(s);
                continue;
            }
            self.stock
                .change((s.customer, s.receiver), s.item, s.quantity as i16);
            if let Some((address, lane)) =
                self.local_freight_route(s.origin, s.customer, Some(s.receiver.point))
            {
                let unloaded = first.max(s.due);
                let trip =
                    CartReturn::new(&s, unloaded, lane.route, address.tenant.receiving_rack());
                if let Some(anchor) = lane.bay.map(|bay| bay.anchor) {
                    self.opened_doors.insert(anchor);
                }
                if clock < trip.home {
                    self.stock.returning.push(trip);
                }
            }
            let delivered = self.stock.delivered.entry(s.item).or_default();
            *delivered = delivered.saturating_add(u32::from(s.quantity));
        }
    }
    pub(super) fn validate_shipment(
        &self,
        s: &Shipment,
        clock: u64,
        recipe: RecipeVersion,
    ) -> bool {
        s.origin.in_bounds()
            && s.customer.in_bounds()
            && s.rack.point.in_bounds()
            && s.receiver.point.in_bounds()
            && s.quantity == 2
            && s.origin != s.customer
            && s.departed <= clock
            && s.due
                == s.departed.saturating_add(self.travel_time(
                    s.origin,
                    s.customer,
                    s.receiver.point,
                ))
            && match self.worldgen() {
                WorldSource::Region(region) if region.works_tenant_at(s.customer).is_some() => {
                    self.local_address(s.origin, s.customer).is_some_and(|a| {
                        s.receiver.level == 0
                            && a.receiving_route(s.receiver.point).is_some()
                            && a.tenant.kind != WorksTenantKind::Office
                            && s.item == ItemKind::Board
                    })
                }
                _ => true,
            }
            && self.industrial_site_at(s.origin).is_some_and(|site| {
                site.id == s.origin
                    && site.factory.is_some_and(|sector| match sector {
                        worldgen::regional::FactorySector::TextileMill => s.item == ItemKind::Cloth,
                        worldgen::regional::FactorySector::WoodProducts => {
                            s.item == ItemKind::Board
                        }
                        worldgen::regional::FactorySector::FoodProcessing => {
                            s.item == ItemKind::Preserves
                        }
                        worldgen::regional::FactorySector::Metalworking => false,
                    })
            })
            && self
                .regional_bin(s.origin, s.rack)
                .is_some_and(|c| c.role == PropRole::Shelf)
            && self
                .regional_bin(s.customer, s.receiver)
                .is_some_and(|c| accepts(s.item, &c, self.worldgen(), recipe))
            && self.grocery_stock_accepts(s.customer, s.receiver, s.item)
            && machine_shop::accepts(self.worldgen(), s.customer, s.receiver, s.item)
    }
}

#[cfg(test)]
#[path = "freight/overflow_tests.rs"]
mod overflow_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::regional::{FactorySector, SiteKind};

    #[test]
    fn a_local_run_rounds_the_combined_approach_once_and_keeps_the_first_tied_dock() {
        let drive = [0, 2, 4, 6, 8].map(|x| Point::new(x, -4));
        let bay = Point::new(3, -4);
        let road = [Point::new(8, -4), Point::new(8, -3)];
        let run = TruckRun::local(&drive, bay, &road, &drive, bay);
        // Three remaining origin steps and one on the road, then a one-step dock.
        assert_eq!(run.delivery(10), (14, 17));
        assert_eq!(run.exit(17), 20);
        assert_eq!(run.delivery(16), (20, 23));
        assert_eq!(run.delivery(u64::MAX - 1), (u64::MAX, u64::MAX));
        let empty = TruckRun::timed(2, &[], bay);
        assert_eq!(empty.delivery(0), (2, 4));
        assert_eq!(empty.exit(4), 5);
    }

    #[test]
    fn hardware_board_orders_use_the_signed_reserve_and_respect_its_capacity() {
        let mut world = Sandbox::new_region(731).unwrap();
        let WorldSource::Region(region) = world.worldgen() else {
            unreachable!();
        };
        let site = region
            .highstreet_compounds()
            .find(|site| site.hardware.is_some())
            .expect("seed 731 has a fitted hardware shop");
        let shop = site.stationery;
        let origin = Point::new(
            shop.entrance.x - site.forward[0],
            shop.entrance.y - site.forward[1],
        );
        let reserve = StoreyPosition {
            point: shop.stock,
            level: 0,
        };
        assert_eq!(
            world.customer(origin, ItemKind::Board, 2),
            Some((shop.entrance, reserve))
        );
        let bin = world.regional_bin(shop.entrance, reserve).unwrap();
        assert_eq!(bin.room, RoomKind::Storage);
        let occupied: u16 = bin.stacks.iter().map(|stack| stack.quantity).sum();
        world.stock.change(
            (shop.entrance, reserve),
            ItemKind::Board,
            (bin.capacity() - occupied) as i16,
        );
        assert!(
            world
                .customer(origin, ItemKind::Board, 2)
                .is_none_or(|(customer, _)| customer != shop.entrance),
            "a full hardware reserve must not reroute to another shelf in the shop"
        );
    }

    #[test]
    fn woven_cloth_reaches_a_named_clinical_shelf_once_after_loading_in_transit() {
        let base = Sandbox::new_region(97).unwrap();
        let hospital = base.fresh_site_visit(SiteKind::Hospital).unwrap();
        let reserve = hospital
            .active_stock()
            .into_iter()
            .find(|c| {
                c.role == PropRole::Shelf
                    && hospital.clinical_reserve_items(c.at)
                        == Some(supply_items(SupplyFamily::Medical))
            })
            .unwrap();
        let customer = hospital.active_building_plan().unwrap().id;
        let mut mill = base
            .fresh_site_visit(SiteKind::Factory(Some(FactorySector::TextileMill)))
            .unwrap();
        let origin = mill.active_building_plan().unwrap().id;
        let stock = mill.active_stock();
        let rack = stock
            .iter()
            .find(|c| c.room == RoomKind::Storage && c.role == PropRole::Shelf)
            .unwrap()
            .at;

        // Supply the usual receiver with a shipment explicitly addressed to
        // this shelf. Other nearby customers would compete for an unaddressed lot.
        for _ in 0..2 {
            let raw = mill
                .active_stock()
                .into_iter()
                .find(|c| c.stacks.iter().any(|s| s.item == ItemKind::Spool))
                .unwrap();
            let delta = [(0, -1), (1, 0), (0, 1), (-1, 0)][raw.facing as usize];
            let stand = StoreyPosition {
                level: 0,
                point: Point::new(raw.at.point.x + delta.0, raw.at.point.y + delta.1),
            };
            assert!(mill.restore_position(stand));
            assert!(mill.withdraw_stock(origin, raw.at, stand, ItemKind::Spool));
            let mut parcel = Some(ItemKind::Spool);
            assert!(mill.operate_machine(Process::Weave, &mut parcel));
            assert_eq!(parcel, Some(ItemKind::Cloth));
        }
        assert!(accepts(
            ItemKind::Cloth,
            &reserve,
            mill.worldgen(),
            mill.stock.recipe
        ));
        for other in [ItemKind::Board, ItemKind::Preserves] {
            assert!(!accepts(
                other,
                &reserve,
                mill.worldgen(),
                mill.stock.recipe
            ));
        }
        let (selected, at) = mill
            .customer(Point::new(customer.x + 1, customer.y), ItemKind::Cloth, 2)
            .unwrap();
        assert_eq!(selected, customer);
        assert!(accepts(
            ItemKind::Cloth,
            &mill.regional_bin(selected, at).unwrap(),
            mill.worldgen(),
            mill.stock.recipe
        ));
        let before = reserve
            .stacks
            .iter()
            .filter(|s| s.item == ItemKind::Cloth)
            .map(|s| s.quantity)
            .sum::<u16>();
        let due = transit(origin, customer);
        mill.stock.freight.push(Shipment {
            origin,
            rack,
            customer,
            receiver: reserve.at,
            item: ItemKind::Cloth,
            quantity: 2,
            departed: 0,
            due,
        });
        let saved = mill.to_json().unwrap();
        let mut restored = Sandbox::from_json(&saved).unwrap();
        assert_eq!(restored.to_json().unwrap(), saved);
        restored.receive_freight(due - 1);
        assert_eq!(restored.freight_in_transit().len(), 1);
        restored.receive_freight(due);
        restored.receive_freight(due);
        assert!(restored.freight_in_transit().is_empty());
        assert_eq!(restored.freight_delivered().get(&ItemKind::Cloth), Some(&2));
        let landed = Sandbox::from_json(&restored.to_json().unwrap()).unwrap();
        let bin = landed.regional_bin(customer, reserve.at).unwrap();
        assert_eq!(
            bin.stacks
                .iter()
                .find(|s| s.item == ItemKind::Cloth)
                .unwrap()
                .quantity,
            before + 2
        );
    }

    #[test]
    fn timber_delivery_opens_a_shared_bay_and_a_waiting_cart_leaves_it_clear() {
        use crate::{ActionResult, WORLD_TICK};
        use worldgen::regional::{RegionalWorld, WorksDistrictKind};

        let region = RegionalWorld::new(170219).unwrap();
        let district = region
            .works_visit(WorksDistrictKind::ArterialBlock)
            .unwrap();
        let road = StoreyPosition {
            point: district.road,
            level: 0,
        };
        let mill = *region
            .industrial_sites()
            .iter()
            .find(|s| s.id == district.mill)
            .unwrap();
        let receiver = district
            .tenants
            .iter()
            .find(|a| a.tenant.kind == WorksTenantKind::Warehouse)
            .unwrap();
        let customer = receiver.tenant.door;
        let bay = *receiver.loading_bay().unwrap();
        let plan = mill.plan();
        let floor = plan.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
        let start = floor
            .cells
            .iter()
            .find(|c| {
                matches!(c.kind, FloorCellKind::Room(RoomKind::Storage))
                    && floor.props.iter().all(|p| p.point != c.point)
            })
            .unwrap()
            .point;
        let mut world = Sandbox::from_region_at(region, start).unwrap();
        let advance_to = |w: &mut Sandbox, tick: u64| {
            let steps = u32::try_from(tick - w.inhabitant_tick()).unwrap();
            w.advance_time(WORLD_TICK * steps);
        };

        // Use the ordinary woodlot order, machine ledger and dispatch. Starting
        // in the mill avoids depending on a particular worker's shift schedule.
        world.order_produce(mill.id, 0);
        let order = world.produce_in_transit()[0];
        assert!(world.restore_position(road));
        advance_to(&mut world, order.due);
        assert!(world.produce_received().contains(&order));
        assert!(world.restore_position(StoreyPosition {
            point: start,
            level: 0
        }));
        let output = world
            .active_stock()
            .into_iter()
            .find(|b| {
                b.room == RoomKind::Storage
                    && b.role == PropRole::Shelf
                    && b.admits(ItemKind::Board)
            })
            .unwrap()
            .at;
        let work_side = |w: &Sandbox, at: StoreyPosition| {
            [(1, 0), (0, 1), (-1, 0), (0, -1)]
                .map(|(dx, dy)| StoreyPosition {
                    point: Point::new(at.point.x + dx, at.point.y + dy),
                    level: at.level,
                })
                .into_iter()
                .find(|&p| w.is_walkable(p.point) && w.stock_from(mill.id, at, p).is_some())
                .unwrap()
        };
        let input_side = work_side(&world, order.rack);
        let output_side = work_side(&world, output);
        for _ in 0..3 {
            assert!(world.withdraw_stock(mill.id, order.rack, input_side, ItemKind::Timber));
            let mut parcel = Some(ItemKind::Timber);
            assert!(world.operate_machine(Process::Saw, &mut parcel));
            assert!(world.operate_machine(Process::Plane, &mut parcel));
            assert_eq!(parcel, Some(ItemKind::Board));
            assert!(world.deposit_stock(mill.id, output, output_side, ItemKind::Board));
        }
        world.dispatch_finished(mill.id, output, output_side, ItemKind::Board, order.due);
        assert!(world.restore_position(road));
        let shipment = world.freight_in_transit()[0].clone();
        assert_eq!(shipment.customer, customer);
        let porter = world.works_freight_carts()[0].porter_id;

        advance_to(&mut world, shipment.due - 9);
        assert!(!world.door_open(bay.anchor));
        assert!(!world.loading_bay_freight_busy(bay.anchor));
        assert!(!world.works_freight_carts()[0].at_receiving);
        let control = bay.control.unwrap();
        let stand = StoreyPosition {
            point: Point::new(control.x - bay.inward[0], control.y - bay.inward[1]),
            level: 0,
        };
        let mut at_control = world.restore_json(&world.to_json().unwrap()).unwrap();
        assert!(at_control.restore_position(stand));
        assert!(!at_control.is_walkable(control));
        assert_eq!(at_control.works_loading_control_in_reach(), Some(control));
        assert_eq!(at_control.interact(control), ActionResult::DoorOpened);
        assert!(
            bay.leaves
                .into_iter()
                .all(|point| at_control.door_open(point))
        );
        assert_eq!(at_control.interact(control), ActionResult::DoorClosed);
        let mut batched = world.restore_json(&world.to_json().unwrap()).unwrap();
        world.advance_time(WORLD_TICK / 2);
        assert!(!world.door_open(bay.anchor));
        world.advance_time(WORLD_TICK / 2);
        assert!(world.door_open(bay.anchor));
        assert!(world.loading_bay_freight_busy(bay.anchor));
        at_control.advance_time(WORLD_TICK);
        assert_eq!(at_control.interact(control), ActionResult::DoorOccupied);
        assert_eq!(world.works_freight_carts()[0].quantity, shipment.quantity);
        assert!(world.works_freight_carts()[0].at_receiving);
        let save = world.to_json().unwrap();
        let json: serde_json::Value = serde_json::from_str(&save).unwrap();
        assert_eq!(json["opened_doors"], serde_json::json!([bay.anchor]));

        let mut cold = Sandbox::from_json(&save).unwrap();
        assert_eq!(cold.to_json().unwrap(), save);
        assert!(cold.loading_bay_freight_busy(bay.anchor));
        assert!(cold.works_freight_carts()[0].at_receiving);
        let mut stalled = world.restore_json(&save).unwrap();
        advance_to(&mut world, shipment.due);
        assert!(world.freight_in_transit().is_empty());
        assert_eq!(world.freight_delivered().get(&ItemKind::Board), Some(&2));
        let return_record = serde_json::to_value(&world.stock.returning[0]).unwrap();
        assert!(return_record.get("alternate_receiver").is_none());
        let empty = &world.works_freight_carts()[0];
        assert_eq!((empty.quantity, empty.porter_id), (0, porter));
        assert!(!empty.at_receiving);
        assert_eq!(empty.position, [bay.anchor.x as f32, bay.anchor.y as f32]);
        assert!(world.loading_bay_freight_busy(bay.anchor));

        advance_to(&mut world, shipment.due + 4);
        advance_to(&mut cold, shipment.due + 4);
        advance_to(&mut batched, shipment.due + 4);
        assert!(!world.loading_bay_freight_busy(bay.anchor));
        assert!(world.door_open(bay.anchor));
        assert_eq!(world.to_json().unwrap(), cold.to_json().unwrap());
        assert_eq!(world.to_json().unwrap(), batched.to_json().unwrap());

        // Apply temporary rack occupancy to exercise the ordinary due handler's
        // backpressure without adding a second dispatch to this witness.
        let occupied = stalled
            .regional_bin(customer, shipment.receiver)
            .unwrap()
            .stacks
            .iter()
            .map(|s| s.quantity)
            .sum::<u16>();
        let fill = (CAPACITY - occupied) as i16;
        assert!(fill >= 2);
        stalled
            .stock
            .change((customer, shipment.receiver), ItemKind::Board, fill);
        advance_to(&mut stalled, shipment.due);
        assert_eq!(
            stalled.freight_in_transit(),
            std::slice::from_ref(&shipment)
        );
        assert!(!stalled.loading_bay_freight_busy(bay.anchor));
        let approach = bay.approaches[1];
        let apron = [approach.x as f32, approach.y as f32];
        let cart = &stalled.works_freight_carts()[0];
        assert_eq!((cart.position, cart.walking), (apron, false));
        assert!(stalled.restore_position(StoreyPosition {
            point: approach,
            level: 0
        }));
        assert_eq!(stalled.interact(bay.anchor), ActionResult::DoorClosed);
        advance_to(&mut stalled, shipment.due + 2);
        assert!(!stalled.door_open(bay.anchor));
        assert!(stalled.works_freight_carts()[0].at_receiving);
        assert_eq!(
            stalled.freight_in_transit(),
            std::slice::from_ref(&shipment)
        );
        stalled
            .stock
            .change((customer, shipment.receiver), ItemKind::Board, -fill);
        advance_to(&mut stalled, shipment.due + 3);
        assert!(stalled.door_open(bay.anchor));
        assert!(stalled.loading_bay_freight_busy(bay.anchor));
        let cart = &stalled.works_freight_carts()[0];
        assert_eq!(
            (cart.position, cart.quantity, cart.porter_id),
            (apron, 0, porter)
        );
        assert_eq!(stalled.freight_delivered().get(&ItemKind::Board), Some(&2));
    }
}
