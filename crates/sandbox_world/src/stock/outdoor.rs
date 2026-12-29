//! Outdoor courts use the same fixture ledger and inventory as indoor shelves.
use super::market_receiving::MARKET_COUNTER_CAPACITY;
use super::*;
use std::sync::Arc;
use worldgen::regional::{
    FarmWorkCourt, FarmWorkCourtKind, FeedMill, FrontageOperation, FrontageOperationKind,
    GrainElevator, LivestockFarm, MarketReceivingStation, MarketStall, MarketStallKind,
};

fn farm_recipe(court: &FarmWorkCourt) -> [(ItemKind, u16); 2] {
    use ItemKind::*;
    match court.kind {
        FarmWorkCourtKind::Packing => [(Apple, 2), (Cloth, 1)],
        FarmWorkCourtKind::Utility => [(Nails, 1), (Wrench, 1)],
    }
}

fn frontage_recipe(court: &FrontageOperation, world: &Sandbox) -> [(ItemKind, u16); 2] {
    use ItemKind::*;
    match court.kind {
        FrontageOperationKind::ServiceBench => [(Nails, 1), (Wrench, 1)],
        FrontageOperationKind::ShopCounter => match world.shop_goods_at(court.yard.operator) {
            ShopGoods::Books => [(Notebook, 2), (Pencil, 1)],
            ShopGoods::Groceries => [(Apple, 2), (Preserves, 1)],
            ShopGoods::Clothing => [(Cloth, 2), (Spool, 1)],
            ShopGoods::Hardware => [(Nails, 2), (Wrench, 1)],
        },
    }
}

fn market_recipe(kind: MarketStallKind) -> &'static [(ItemKind, u16)] {
    use ItemKind::*;
    match kind {
        MarketStallKind::Produce => &[(Apple, 4)],
        MarketStallKind::Pantry => &[(Bread, 2), (Preserves, 2)],
        MarketStallKind::Craft => &[(StonewareMug, 2), (GlazedBowl, 2)],
    }
}

pub(crate) enum OutdoorFixture<'a> {
    Farm(&'a FarmWorkCourt),
    Frontage(Arc<FrontageOperation>),
    Grain(&'a GrainElevator),
    Feed(&'a FeedMill),
    Livestock(&'a LivestockFarm),
    Market {
        owner: Point,
        stall: &'a MarketStall,
    },
    MarketReceiving {
        owner: Point,
        station: &'a MarketReceivingStation,
        intake: bool,
    },
}

impl OutdoorFixture<'_> {
    fn fixture(&self) -> Point {
        match self {
            Self::Farm(court) => court.bench,
            Self::Frontage(court) => court.fixture,
            Self::Grain(site) => site.loadout.point,
            Self::Feed(site) => site.finished.point,
            Self::Livestock(site) => site.feed.point,
            Self::Market { stall, .. } => stall.point,
            Self::MarketReceiving { station, .. } => station.point,
        }
    }

    pub(crate) fn owner(&self) -> Point {
        match self {
            Self::Farm(court) => court.farm,
            Self::Frontage(court) => court.yard.operator,
            Self::Grain(site) => site.id,
            Self::Feed(site) => site.id,
            Self::Livestock(site) => site.id,
            Self::Market { owner, .. } | Self::MarketReceiving { owner, .. } => *owner,
        }
    }

    pub(super) fn stand(&self) -> Point {
        match self {
            Self::Farm(court) => court.stand,
            Self::Frontage(court) => court.approach,
            Self::Grain(site) => site.loadout.stand,
            Self::Feed(site) => site.finished.stand,
            Self::Livestock(site) => site.feed.stand,
            Self::Market { stall, .. } => stall.stand,
            Self::MarketReceiving { station, .. } => station.stand,
        }
    }

    fn base(&self, world: &Sandbox, stock: &Stock, clock: u64) -> StockContainer {
        let (facing, room, items, capacity) = match self {
            Self::Farm(court) => (
                court.facing,
                RoomKind::Workshop,
                Vec::from(farm_recipe(court)),
                4,
            ),
            Self::Frontage(court) => {
                let room = match court.kind {
                    FrontageOperationKind::ServiceBench => RoomKind::Workshop,
                    FrontageOperationKind::ShopCounter => RoomKind::Retail,
                };
                (
                    court.facing,
                    room,
                    Vec::from(frontage_recipe(court, world)),
                    4,
                )
            }
            Self::Grain(site) => (
                site.loadout.facing,
                RoomKind::Storage,
                stock
                    .grain
                    .get(&site.id)
                    .filter(|state| state.staged > 0)
                    .map(|state| (ItemKind::CornGrain, state.staged))
                    .into_iter()
                    .collect(),
                site.loadout.capacity,
            ),
            Self::Feed(site) => {
                let state = stock.feed.get(&site.id);
                let staged = state.map_or(0, |state| state.staged);
                let reserved = state.map_or(0, |state| state.reserved());
                (
                    site.finished.facing,
                    RoomKind::Storage,
                    (staged > 0)
                        .then_some((ItemKind::PelletedFeed, staged))
                        .into_iter()
                        .collect(),
                    site.finished.capacity - reserved,
                )
            }
            Self::Livestock(site) => {
                let state = stock.livestock.get(&site.id);
                let staged = state.map_or(0, |state| state.staged);
                let reserved = state.map_or(0, |state| state.reserved());
                (
                    site.feed.facing,
                    RoomKind::Storage,
                    (staged > 0)
                        .then_some((ItemKind::PelletedFeed, staged))
                        .into_iter()
                        .collect(),
                    site.feed.capacity - reserved,
                )
            }
            Self::Market { owner, stall } => {
                let supplied = stall.kind == MarketStallKind::Produce
                    && matches!(world.worldgen(), crate::WorldSource::Region(region)
                        if region.market_receiving(*owner).is_some_and(|site|
                            site.cart_routes.iter().any(|route| route.stall == stall.point)));
                (
                    stall.facing,
                    RoomKind::Retail,
                    if supplied {
                        vec![]
                    } else {
                        market_recipe(stall.kind).to_vec()
                    },
                    MARKET_COUNTER_CAPACITY - stock.market_stall_held(*owner, stall.point, clock),
                )
            }
            Self::MarketReceiving {
                owner,
                station,
                intake,
            } => (
                station.facing,
                RoomKind::Storage,
                vec![],
                station.capacity - stock.market_station_held(*owner, *intake),
            ),
        };
        StockContainer {
            at: StoreyPosition {
                point: self.fixture(),
                level: 0,
            },
            room,
            role: PropRole::Counter,
            facing,
            stacks: items
                .into_iter()
                .map(|(item, quantity)| ItemStack { item, quantity })
                .collect(),
            display_capacity: Some(capacity),
            weight_limit: None,
            wall_mounted: false,
        }
    }

    pub(super) fn stock(&self, world: &Sandbox) -> StockContainer {
        let owner = self.owner();
        world.stock.apply(
            owner,
            self.base(world, &world.stock, world.inhabitant_tick()),
        )
    }

    fn accepts(&self, world: &Sandbox, item: ItemKind) -> bool {
        use ItemKind::*;
        match self {
            Self::Farm(court) => match court.kind {
                FarmWorkCourtKind::Packing => matches!(item, Apple | Cloth | Soap),
                FarmWorkCourtKind::Utility => matches!(item, Nails | Wrench | Cloth),
            },
            Self::Frontage(court) => match court.kind {
                FrontageOperationKind::ServiceBench => matches!(item, Nails | Wrench | Cloth),
                FrontageOperationKind::ShopCounter => frontage_recipe(court, world)
                    .into_iter()
                    .any(|(kind, _)| item == kind),
            },
            Self::Grain(_) => item == CornGrain,
            Self::Feed(_) | Self::Livestock(_) => item == PelletedFeed,
            Self::Market { stall, .. } => market_recipe(stall.kind)
                .iter()
                .any(|&(kind, _)| item == kind),
            Self::MarketReceiving { .. } => item == Apple,
        }
    }
}

impl Sandbox {
    pub fn outdoor_fixture_blocks(&self, point: Point) -> bool {
        self.parked_vehicle_blocks(point) || self.fixed_outdoor_fixture_blocks(point)
    }

    pub(crate) fn town_trunk_at(&self, point: Point) -> bool {
        matches!(self.worldgen(), crate::WorldSource::Region(r)
            if r.features().non_grid_towns && r.town_trunk_at(point,self.pinned_legacy_building()))
    }

    pub(crate) fn fixed_outdoor_fixture_blocks(&self, point: Point) -> bool {
        if self.town_trunk_at(point) {
            return true;
        }
        if self.in_non_grid_cleared_area(point)
            || matches!(self.worldgen(),crate::WorldSource::Region(region) if region.fitted_deck_at(point).is_some())
        {
            return false;
        }
        matches!(self.worldgen(), crate::WorldSource::Region(region)
        if region.farm_work_court_at(point).is_some_and(|court| court.bench == point)
            || region.frontage_operation_blocks_at(point)
            || region.grain_elevator_at(point).is_some_and(|(_, role)| role.blocks())
            || region.subway_transfer_blocks_at(point)
            || region.ground_detail_blocks_at(point)
            || region.neighborhood_park_at(point).is_some_and(|park| {
                matches!(
                    park.tile(point),
                    Some(
                        worldgen::regional::TractTile::ParkBench { .. }
                            | worldgen::regional::TractTile::PavilionPost
                    )
                ) || park
                    .pause_court()
                    .is_some_and(|court| court.seats.iter().any(|seat| seat.bench == point))
            })
            || region.bus_loops().any(|line| {
                line.stops.iter().any(|stop| {
                    stop.pole == point
                        || stop
                            .shelter
                            .is_some_and(|shelter| shelter.pad[3..].contains(&point))
                })
            }))
    }

    fn outdoor_court(&self, point: Point) -> Option<OutdoorFixture<'_>> {
        let crate::WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        if let Some((site, _)) = region.livestock_farm_at(point)
            && (site.feed.point == point || site.feed.stand == point)
        {
            return Some(OutdoorFixture::Livestock(site));
        }
        if let Some((site, _)) = region.feed_mill_at(point)
            && (site.finished.point == point || site.finished.stand == point)
        {
            return Some(OutdoorFixture::Feed(site));
        }
        if let Some((site, _)) = region.grain_elevator_at(point)
            && (site.loadout.point == point || site.loadout.stand == point)
        {
            return Some(OutdoorFixture::Grain(site));
        }
        if let Some((site, _)) = region.market_receiving_at(point) {
            for (station, intake) in [(&site.receiving, true), (&site.reserve, false)] {
                if station.point == point || station.stand == point {
                    return Some(OutdoorFixture::MarketReceiving {
                        owner: site.court,
                        station,
                        intake,
                    });
                }
            }
        }
        if let Some(pavilion) = region.market_pavilion_at(point)
            && let Some(stall) = pavilion.stall_at(point)
        {
            return Some(OutdoorFixture::Market {
                owner: pavilion.court.id,
                stall,
            });
        }
        region
            .farm_work_court_at(point)
            .map(OutdoorFixture::Farm)
            .or_else(|| {
                region
                    .frontage_operation_at(point)
                    .map(OutdoorFixture::Frontage)
            })
    }

    pub(crate) fn outdoor_fixture_at(&self, at: StoreyPosition) -> Option<OutdoorFixture<'_>> {
        if at.level != 0 {
            return None;
        }
        self.outdoor_court(at.point)
            .filter(|court| court.fixture() == at.point)
    }

    pub(super) fn outdoor_stock_base(
        &self,
        owner: Point,
        at: StoreyPosition,
        stock: &Stock,
        clock: u64,
    ) -> Option<StockContainer> {
        self.outdoor_fixture_at(at)
            .filter(|court| court.owner() == owner)
            .map(|court| court.base(self, stock, clock))
    }

    /// The loose items currently resting on the signed outdoor fixture.
    pub fn outdoor_stock(&self, point: Point) -> Option<StockContainer> {
        self.outdoor_fixture_at(StoreyPosition { point, level: 0 })
            .map(|court| court.stock(self))
    }

    pub fn farm_workbench_stock(&self, point: Point) -> Option<StockContainer> {
        let court = self.outdoor_fixture_at(StoreyPosition { point, level: 0 })?;
        matches!(court, OutdoorFixture::Farm(_)).then(|| court.stock(self))
    }

    pub(super) fn reachable_outdoor_stock(&self) -> Option<StockContainer> {
        if self.player_level() != 0 {
            return None;
        }
        let court = self.outdoor_court(self.player())?;
        (self.player() == court.stand()).then(|| court.stock(self))
    }

    pub(super) fn outdoor_stock_accepts(&self, at: StoreyPosition, item: ItemKind) -> bool {
        self.outdoor_fixture_at(at)
            .is_none_or(|court| court.accepts(self, item))
    }
}
