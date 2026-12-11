//! Finite steel and finished sleeve shipments between signed stock shelves.
use super::*;
use crate::WorldSource;
use worldgen::regional::{
    MACHINE_SHOP_REGION_GENERATOR_VERSION, MachineShopFreight, RegionalWorld,
};

const STEEL_RESERVE: u16 = 8;
const LOAD_LIMIT: u16 = 2;

#[derive(Clone, Copy)]
pub(super) enum Shelf {
    WarehouseSteel,
    ShopSteel,
    ShopSleeves,
    WarehouseSleeves,
}

impl Shelf {
    fn address(self, link: &MachineShopFreight) -> (Point, StoreyPosition) {
        let (owner, point) = match self {
            Self::WarehouseSteel => (link.warehouse, link.raw_stock),
            Self::ShopSteel => (link.shop, link.receiving),
            Self::ShopSleeves => (link.shop, link.dispatch),
            Self::WarehouseSleeves => (link.warehouse, link.finished_stock),
        };
        (owner, StoreyPosition { point, level: 0 })
    }

    fn item(self) -> ItemKind {
        match self {
            Self::WarehouseSteel | Self::ShopSteel => ItemKind::SteelStock,
            Self::ShopSleeves | Self::WarehouseSleeves => ItemKind::BearingSleeve,
        }
    }

    fn baseline(self) -> u16 {
        match self {
            Self::WarehouseSteel => STEEL_RESERVE,
            _ => 0,
        }
    }

    fn capacity(self) -> u16 {
        match self {
            Self::WarehouseSteel => STEEL_RESERVE,
            _ => 4,
        }
    }

    fn units(self, stock: &Stock, link: &MachineShopFreight) -> u16 {
        let delta = stock
            .changes
            .get(&self.address(link))
            .and_then(|edits| edits.get(&self.item()))
            .copied()
            .unwrap_or_default();
        self.baseline()
            .checked_add_signed(delta)
            .expect("validated machine shop fixture stock")
    }
}

const SHELVES: [Shelf; 4] = [
    Shelf::WarehouseSteel,
    Shelf::ShopSteel,
    Shelf::ShopSleeves,
    Shelf::WarehouseSleeves,
];

fn shelves(
    region: &RegionalWorld,
    building: Point,
) -> impl Iterator<Item = (StoreyPosition, Shelf)> + '_ {
    region
        .machine_shop_freight(building)
        .or_else(|| {
            region
                .machine_shop_freights()
                .find(|link| link.warehouse == building)
        })
        .into_iter()
        .flat_map(move |link| {
            SHELVES.into_iter().filter_map(move |shelf| {
                let (owner, at) = shelf.address(link);
                (owner == building).then_some((at, shelf))
            })
        })
}

pub(super) fn fit_floor(source: &WorldSource, building: Point, level: i8, bins: &mut FloorStock) {
    if level != 0 {
        return;
    }
    let WorldSource::Region(region) = source else {
        return;
    };
    for (at, shelf) in shelves(region, building) {
        let Some(bin) = bins.get_mut(&at.point) else {
            continue;
        };
        bin.display_capacity = Some(shelf.capacity());
        bin.stacks.clear();
        if shelf.baseline() > 0 {
            bin.stacks.push(ItemStack {
                item: shelf.item(),
                quantity: shelf.baseline(),
            });
        }
    }
}

fn shelf_at(source: &WorldSource, building: Point, at: StoreyPosition) -> Option<Shelf> {
    let WorldSource::Region(region) = source else {
        return None;
    };
    if at.level != 0 {
        return None;
    }
    shelves(region, building).find_map(|(position, shelf)| (position == at).then_some(shelf))
}

pub(super) fn signed_shelf(source: &WorldSource, building: Point, at: StoreyPosition) -> bool {
    shelf_at(source, building, at).is_some()
}

pub(super) fn accepts(
    source: &WorldSource,
    building: Point,
    at: StoreyPosition,
    item: ItemKind,
) -> bool {
    shelf_at(source, building, at).is_none_or(|shelf| item == shelf.item())
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct MachineShopStock {
    pub shop: Point,
    pub warehouse: Point,
    pub warehouse_steel: u16,
    pub shop_steel: u16,
    pub shop_sleeves: u16,
    pub warehouse_sleeves: u16,
    pub in_transit: Option<Shipment>,
    pub steel_received: u32,
    pub sleeves_received: u32,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MachineShopLedger {
    pub(super) shop: Point,
    opened: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    in_transit: Option<Shipment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    received: Vec<Shipment>,
}

impl MachineShopLedger {
    fn new(shop: Point, opened: u64) -> Self {
        Self {
            shop,
            opened,
            in_transit: None,
            received: Vec::new(),
        }
    }

    fn counts(&self, item: ItemKind) -> u32 {
        self.received
            .iter()
            .filter(|load| load.item == item)
            .map(|load| u32::from(load.quantity))
            .sum()
    }

    pub(super) fn valid(&self, link: &MachineShopFreight, clock: u64) -> bool {
        if self.shop != link.shop || self.opened == 0 || self.opened > clock {
            return false;
        }
        let mut ready = self.opened;
        for load in &self.received {
            if !valid_load(link, load, ready, clock) || load.due > clock {
                return false;
            }
            ready = load.due;
        }
        self.in_transit
            .as_ref()
            .is_none_or(|load| valid_load(link, load, ready, clock) && clock < load.due)
    }

    fn advance(&mut self, stock: &mut Stock, link: &MachineShopFreight, first: u64, clock: u64) {
        let mut dispatch_at = first;
        loop {
            if let Some(load) = self.in_transit.take() {
                if load.due > clock {
                    self.in_transit = Some(load);
                    return;
                }
                stock.change(
                    (load.customer, load.receiver),
                    load.item,
                    load.quantity as i16,
                );
                dispatch_at = dispatch_at.max(load.due);
                self.received.push(load);
            }
            let Some(load) = next_shipment(stock, link, dispatch_at) else {
                return;
            };
            stock.change((load.origin, load.rack), load.item, -(load.quantity as i16));
            self.in_transit = Some(load);
        }
    }
}

fn shelves_for(item: ItemKind) -> Option<(Shelf, Shelf)> {
    match item {
        ItemKind::SteelStock => Some((Shelf::WarehouseSteel, Shelf::ShopSteel)),
        ItemKind::BearingSleeve => Some((Shelf::ShopSleeves, Shelf::WarehouseSleeves)),
        _ => None,
    }
}

fn shipment(
    link: &MachineShopFreight,
    from: Shelf,
    to: Shelf,
    quantity: u16,
    departed: u64,
) -> Shipment {
    let (origin, rack) = from.address(link);
    let (customer, receiver) = to.address(link);
    let duration = 16 + u64::from(link.route_metres).div_ceil(8);
    Shipment {
        origin,
        rack,
        customer,
        receiver,
        item: from.item(),
        quantity,
        departed,
        due: departed.saturating_add(duration),
    }
}

fn next_shipment(stock: &Stock, link: &MachineShopFreight, tick: u64) -> Option<Shipment> {
    [ItemKind::BearingSleeve, ItemKind::SteelStock]
        .into_iter()
        .filter_map(shelves_for)
        .find_map(|(from, to)| {
            let free = to.capacity() - to.units(stock, link);
            let quantity = from.units(stock, link).min(free).min(LOAD_LIMIT);
            (quantity > 0).then(|| shipment(link, from, to, quantity, tick))
        })
}

fn valid_load(link: &MachineShopFreight, load: &Shipment, ready: u64, clock: u64) -> bool {
    (1..=LOAD_LIMIT).contains(&load.quantity)
        && (ready..=clock).contains(&load.departed)
        && shelves_for(load.item).is_some_and(|(from, to)| {
            shipment(link, from, to, load.quantity, load.departed) == *load
        })
}

impl Stock {
    pub(super) fn machine_shop_loads(&self) -> impl Iterator<Item = &Shipment> {
        self.machine_shops
            .values()
            .filter_map(|state| state.in_transit.as_ref())
    }

    pub(super) fn machine_shop_held(&self, building: Point, at: StoreyPosition) -> u16 {
        self.machine_shop_loads()
            .filter(|load| load.customer == building && load.receiver == at)
            .map(|load| load.quantity)
            .sum()
    }
}

impl Sandbox {
    pub(crate) fn machine_shop_link(&self, shop: Point) -> Option<&MachineShopFreight> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        region.machine_shop_freight(shop)
    }

    /// Actual rack stock and loads for a fitted machine shop and its supplier.
    pub fn machine_shop_stock(&self, shop: Point) -> Option<MachineShopStock> {
        let link = self.machine_shop_link(shop)?;
        let stock = &self.stock;
        let ledger = stock.machine_shops.get(&shop);
        Some(MachineShopStock {
            shop,
            warehouse: link.warehouse,
            warehouse_steel: Shelf::WarehouseSteel.units(stock, link),
            shop_steel: Shelf::ShopSteel.units(stock, link),
            shop_sleeves: Shelf::ShopSleeves.units(stock, link),
            warehouse_sleeves: Shelf::WarehouseSleeves.units(stock, link),
            in_transit: ledger.and_then(|state| state.in_transit.clone()),
            steel_received: ledger.map_or(0, |state| state.counts(ItemKind::SteelStock)),
            sleeves_received: ledger.map_or(0, |state| state.counts(ItemKind::BearingSleeve)),
        })
    }

    pub(super) fn advance_machine_shops(&mut self, first: u64, clock: u64) {
        if self.generation_version() < MACHINE_SHOP_REGION_GENERATOR_VERSION
            || first == 0
            || first > clock
        {
            return;
        }
        let source = self.generator.clone();
        let WorldSource::Region(region) = source.as_ref() else {
            return;
        };
        if let Some(id) = self.active_building_plan().map(|plan| plan.id)
            && let Some(link) = region.machine_shop_freight(id).or_else(|| {
                region
                    .machine_shop_freights()
                    .find(|link| link.warehouse == id)
            })
        {
            self.stock
                .machine_shops
                .entry(link.shop)
                .or_insert_with(|| MachineShopLedger::new(link.shop, first));
        }
        let mut active = std::mem::take(&mut self.stock.machine_shops);
        for state in active.values_mut() {
            let link = region
                .machine_shop_freight(state.shop)
                .expect("active machine shop link");
            state.advance(&mut self.stock, link, first, clock);
        }
        self.stock.machine_shops = active;
    }
}
