//! Seeded fixture contents and sparse, conserved stock transfers.

mod compound_grocery;
mod copies;
pub use compound_grocery::{
    CompoundGroceryHandlerPose, CompoundGroceryLoad, CompoundGroceryStock, CompoundGroceryTransfer,
    CompoundGroceryTransferKind, CompoundGroceryVanPose, GroceryDeliveryPhase,
    GroceryHandlingPhase, GroceryUnloaderPose,
};
mod feed;
mod freight;
mod grain;
use copies::Custody;
pub use copies::StockCopy;
mod harvest;
mod home_pantry;
mod livestock;
mod machine_shop;
mod market_receiving;
mod outdoor;
mod wall_shelf;
mod yard;
pub use feed::{FeedBatch, FeedDelivery, FeedMaterial, FeedMillStock};
pub use freight::Shipment;
pub use grain::{GrainElevatorStock, GrainShipment};
pub use harvest::{Harvest, ProduceLoad};
pub use livestock::{
    LivestockActivity, LivestockDelivery, LivestockFarmStock, LivestockPose, PastureAnimalPose,
    PastureSpecies, PastureYieldTotals,
};
pub use machine_shop::MachineShopStock;
pub use market_receiving::{
    MarketCartTrip, MarketPorterPhase, MarketPorterPose, MarketProduceLoad, MarketReceivingStock,
    MarketSorting, MarketVehiclePose,
};
use yard::CartReturn;
pub use yard::WorksFreightCart;
mod persistence;
mod pottery_display;
pub use pottery_display::pottery_display_recipe;
mod production;
mod recreation;
use crate::{Sandbox, cardinal_neighbors, library_print};
pub(crate) use persistence::StockSnapshot;
pub use production::{Process, daily_life_process_bom};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::OnceLock};
use worldgen::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    furnishing::{InteriorUse, SupplyFamily, kitchen::KitchenModule, stock_surface},
    regional::{ShopDisplayKind, ShopGoods, TractShopKind},
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan, StoreyPosition},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    Bread,
    Apple,
    Beans,
    Tea,
    Soap,
    Cloth,
    Notebook,
    Pencil,
    Spool,
    Nails,
    Wrench,
    Timber,
    Bandage,
    Antiseptic,
    Fiber,
    RoughBoard,
    Board,
    FruitMash,
    Preserves,
    DepositSlip,
    CoinRoll,
    AdmissionTicket,
    Popcorn,
    FilmCan,
    ReferenceBook,
    StonewareMug,
    Clay,
    WaterMeasure,
    UnfiredMug,
    Igniter,
    GlazedBowl,
    EarthenwareJug,
    CeramicPlate,
    LocalNewspaper,
    DailyNewspaper,
    VideoCassette,
    SnowGlobe,
    PictureBook,
    Magazine,
    Paperback,
    PortableCdPlayer,
    PhotoBook,
    MusicDisc,
    CornGrain,
    SoybeanMeal,
    PelletedFeed,
    SteelStock,
    SteelBlank,
    TurnedSleeve,
    BearingSleeve,
    Basketball,
    BlankPaper,
    ReadingGuide,
    CrudeSoyOil,
    Ham,
    Bacon,
    Egg,
    Orange,
    SaladGreens,
    Mushrooms,
    CoffeeGrounds,
    BrewedCoffee,
    OrangeJuice,
    PreparedBreakfast,
    ConvenienceSandwich,
    GamingHandheld,
    Toothbrush,
    MokaPot,
    Milk,
    Meat,
    Manure,
    FishFillet,
    PastaPack,
    CraftSoda,
    PastryBox,
    OliveOil,
    ColdMedicine,
    Shampoo,
    Detergent,
    WinterCoat,
    RainBoots,
    Umbrella,
    BedLinens,
    LightBulb,
    BatteryPack,
    CastIronPan,
    CutFlowers,
}

impl ItemKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::LocalNewspaper => "Local newspaper",
            Self::DailyNewspaper => "Daily newspaper",
            Self::VideoCassette => "Video cassette",
            Self::SnowGlobe => "Glass snow globe",
            Self::PictureBook => "Children’s picture book",
            Self::Magazine => "Magazine",
            Self::Paperback => "Paperback novel",
            Self::PortableCdPlayer => "Portable CD player",
            Self::PhotoBook => "Photograph album",
            Self::MusicDisc => "Music disc",
            Self::CornGrain => "Sack of corn grain",
            Self::SoybeanMeal => "Sack of soybean meal",
            Self::PelletedFeed => "Sack of pelleted feed",
            Self::SteelStock => "Cut-length steel round",
            Self::SteelBlank => "Sleeve blank",
            Self::TurnedSleeve => "Turned sleeve",
            Self::BearingSleeve => "Inspected bearing sleeve",
            Self::Basketball => "Basketball",
            Self::BlankPaper => "Blank print sheet",
            Self::ReadingGuide => "Library reading guide",
            Self::CrudeSoyOil => "Can of crude soybean oil",
            Self::Ham => "Sliced ham",
            Self::Bacon => "Smoked bacon",
            Self::Egg => "Fresh egg",
            Self::Orange => "Sweet orange",
            Self::SaladGreens => "Salad greens",
            Self::Mushrooms => "Fresh mushrooms",
            Self::CoffeeGrounds => "Ground coffee",
            Self::BrewedCoffee => "Brewed coffee",
            Self::OrangeJuice => "Fresh orange juice",
            Self::PreparedBreakfast => "Prepared breakfast plate",
            Self::ConvenienceSandwich => "Convenience sandwich",
            Self::GamingHandheld => "Handheld game console",
            Self::Toothbrush => "Toothbrush",
            Self::MokaPot => "Stovetop moka pot",
            Self::Milk => "Bottle of fresh milk",
            Self::Meat => "Cut of fresh meat",
            Self::Manure => "Bag of composted manure",
            Self::FishFillet => "Chilled fish fillet",
            Self::PastaPack => "Pack of dry pasta",
            Self::CraftSoda => "Bottle of craft soda",
            Self::PastryBox => "Box of bakery pastries",
            Self::OliveOil => "Bottle of olive oil",
            Self::ColdMedicine => "Cold & fever medicine",
            Self::Shampoo => "Bottle of shampoo",
            Self::Detergent => "Laundry detergent",
            Self::WinterCoat => "Insulated winter coat",
            Self::RainBoots => "Waterproof rain boots",
            Self::Umbrella => "Folding umbrella",
            Self::BedLinens => "Quilted bed linens",
            Self::LightBulb => "LED light bulb",
            Self::BatteryPack => "Dry-cell battery pack",
            Self::CastIronPan => "Cast-iron skillet",
            Self::CutFlowers => "Bouquet of cut flowers",
            Self::ReferenceBook => "Clothbound reference book",
            Self::StonewareMug => "Stoneware mug",
            Self::Clay => "Potter's clay",
            Self::WaterMeasure => "Water measure (250 mL)",
            Self::UnfiredMug => "Unfired clay mug",
            Self::Igniter => "Reusable fire starter",
            Self::GlazedBowl => "Glazed bowl",
            Self::EarthenwareJug => "Earthenware jug",
            Self::CeramicPlate => "Ceramic plate",
            Self::DepositSlip => "Deposit slip",
            Self::CoinRoll => "Wrapped coin roll",
            Self::AdmissionTicket => "Cinema ticket",
            Self::Popcorn => "Carton of popcorn",
            Self::FilmCan => "Film canister",
            Self::Bandage => "Rolled bandage",
            Self::Antiseptic => "Antiseptic bottle",
            Self::Fiber => "Carded fiber bundle",
            Self::RoughBoard => "Rough-sawn board",
            Self::Board => "Planed board",
            Self::FruitMash => "Cooked apple mash",
            Self::Preserves => "Jar of apple preserves",
            Self::Bread => "Bread roll",
            Self::Apple => "Orchard apple",
            Self::Beans => "Tinned beans",
            Self::Tea => "Bottled tea",
            Self::Soap => "Soap bar",
            Self::Cloth => "Folded linen",
            Self::Notebook => "Pocket notebook",
            Self::Pencil => "Carpenter's pencil",
            Self::Spool => "Thread spool",
            Self::Nails => "Box of nails",
            Self::Wrench => "Adjustable wrench",
            Self::Timber => "Cut timber",
        }
    }
    /// Pantry and shopping decisions must distinguish immediate portions
    /// from food which still needs heat. Bread and ham support both uses.
    pub(crate) const READY_MEALS: [Self; 10] = [
        Self::PreparedBreakfast,
        Self::Bread,
        Self::Ham,
        Self::SaladGreens,
        Self::Apple,
        Self::Milk,
        Self::ConvenienceSandwich,
        Self::PastryBox,
        Self::Orange,
        Self::Preserves,
    ];

    pub(crate) const STOVE_INPUTS: [Self; 9] = [
        Self::Egg,
        Self::FishFillet,
        Self::Meat,
        Self::Bacon,
        Self::Mushrooms,
        Self::Ham,
        Self::PastaPack,
        Self::Beans,
        Self::Bread,
    ];

    pub(crate) fn ready_to_eat(self) -> bool {
        Self::READY_MEALS.contains(&self)
    }

    pub(crate) fn supplies_meal(self) -> bool {
        self.ready_to_eat() || Self::STOVE_INPUTS.contains(&self)
    }

    /// Prefer ready food when filling a shared pantry. Each ingredient
    /// has one stock balance even when it has both uses.
    pub(crate) fn meal_items() -> impl Iterator<Item = Self> {
        Self::READY_MEALS.into_iter().chain(
            Self::STOVE_INPUTS
                .into_iter()
                .filter(|item| !item.ready_to_eat()),
        )
    }

    pub const fn is_food(self) -> bool {
        matches!(
            self,
            Self::Bread
                | Self::Apple
                | Self::Beans
                | Self::Tea
                | Self::Preserves
                | Self::Popcorn
                | Self::Ham
                | Self::Bacon
                | Self::Egg
                | Self::Orange
                | Self::SaladGreens
                | Self::Mushrooms
                | Self::BrewedCoffee
                | Self::OrangeJuice
                | Self::PreparedBreakfast
                | Self::ConvenienceSandwich
                | Self::Milk
                | Self::Meat
                | Self::FishFillet
                | Self::PastaPack
                | Self::CraftSoda
                | Self::PastryBox
                | Self::OliveOil
        )
    }

    pub const fn is_reusable_tool(self) -> bool {
        matches!(
            self,
            Self::MokaPot
                | Self::StonewareMug
                | Self::Toothbrush
                | Self::PortableCdPlayer
                | Self::MusicDisc
                | Self::GamingHandheld
                | Self::Wrench
                | Self::Igniter
                | Self::Umbrella
                | Self::CastIronPan
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemStack {
    pub item: ItemKind,
    pub quantity: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StockContainer {
    pub at: StoreyPosition,
    pub room: RoomKind,
    pub role: PropRole,
    pub facing: u8,
    pub stacks: Vec<ItemStack>,
    /// Maximum units that fit on a signed display surface.
    pub display_capacity: Option<u16>,
    /// Weight capacity for a fitted freestanding container, in game weight units.
    pub weight_limit: Option<u16>,
    pub wall_mounted: bool,
}

impl StockContainer {
    pub fn has_space(&self) -> bool {
        if let Some(limit) = self.weight_capacity() {
            return self.contents_weight_hundredths() < u32::from(limit) * 100;
        }
        self.stacks
            .iter()
            .map(|s| u32::from(s.quantity))
            .sum::<u32>()
            < u32::from(self.capacity())
    }

    pub fn capacity(&self) -> u16 {
        if let Some(limit) = self.weight_capacity().or(self.display_capacity) {
            limit
        } else if self.role == PropRole::FilmProjector {
            1
        } else {
            CAPACITY
        }
    }

    fn admits(&self, item: ItemKind) -> bool {
        self.role != PropRole::FilmProjector || item == ItemKind::FilmCan
    }
}

fn kitchen_module(b: &BuildingPlan, at: StoreyPosition) -> Option<&KitchenModule> {
    b.kitchen_runs(at.level)
        .iter()
        .flat_map(|run| &run.modules)
        .find(|module| module.point == at.point)
}

/// A stock container and every actor using it must agree on the same
/// approach. Existing shelves retain their original quantities and limits.
pub(crate) fn fitted_bedroom_storage(
    source: &crate::WorldSource,
    building: &BuildingPlan,
    floor: &FloorPlan,
) -> BTreeMap<Point, worldgen::furnishing::domestic::BedroomStorage> {
    use worldgen::furnishing::domestic::BedroomStorage;
    let level = floor.level;
    let mut fitted: BTreeMap<_, _> = building
        .domestic_rooms(level)
        .iter()
        .flat_map(|room| &room.bedroom)
        .flat_map(|room| &room.storage)
        .map(|&bay| (bay.slot.point, bay))
        .collect();
    // Loose shelves may be raised without a separate bedroom programme.
    // Only survey the affected floors, once when the floor is stocked.
    if let crate::WorldSource::Region(r) = source
        && building.residential_floor(level)
        && floor.props.iter().any(|p| p.role == PropRole::Cot)
        && floor.props.iter().any(|p| {
            p.role == PropRole::Shelf
                && !fitted.contains_key(&p.point)
                && floor.cell(p.point) == Some(FloorCellKind::Room(RoomKind::Rest))
        })
    {
        for cabinet in r
            .floor_fixtures(building, level)
            .beds
            .into_iter()
            .filter_map(|b| b.overhead)
        {
            let point = cabinet.at.point;
            fitted.entry(point).or_insert(BedroomStorage {
                slot: PropSlot {
                    point,
                    facing: cabinet.facing,
                    role: PropRole::Shelf,
                },
                stand: cabinet.approach,
                reused: true,
            });
        }
    }
    fitted
}

fn kitchen_worktop(bin: &mut StockContainer, module: &KitchenModule) {
    use ItemKind::{CeramicPlate, Cloth, GlazedBowl, StonewareMug};
    if !module.reused {
        let pieces = if module.role == PropRole::Counter {
            [(StonewareMug, 1), (CeramicPlate, 1), (Cloth, 1)]
        } else {
            [(GlazedBowl, 1), (StonewareMug, 2), (Cloth, 1)]
        };
        bin.stacks = pieces
            .into_iter()
            .map(|(item, quantity)| ItemStack { item, quantity })
            .collect();
        bin.display_capacity = Some(6);
    } else {
        if bin.has_space() && bin.stacks.iter().all(|stack| stack.item.is_food()) {
            bin.stacks.push(ItemStack {
                item: StonewareMug,
                quantity: 1,
            });
        }
        bin.display_capacity = Some(bin.capacity());
    }
    bin.stacks.sort_unstable_by_key(|stack| stack.item);
}

pub fn supports_container(room: RoomKind, role: PropRole) -> bool {
    stock_surface(room, role).is_some()
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RecipeVersion {
    Initial,
    RoomProgram,
    #[default]
    Departments,
    Manufacturing,
    FarmSupply,
    ClinicalStores,
    DailyLife,
}

impl RecipeVersion {
    pub(crate) fn for_version(generator_version: u32) -> Self {
        if generator_version >= worldgen::regional::PCG_V2_REGION_GENERATOR_VERSION {
            Self::DailyLife
        } else if generator_version >= worldgen::regional::OPEN_WARD_REGION_GENERATOR_VERSION {
            Self::ClinicalStores
        } else if generator_version >= worldgen::regional::ROOM_FITOUT_REGION_GENERATOR_VERSION {
            Self::FarmSupply
        } else {
            Self::Departments
        }
    }
    fn has_factory_logistics(self) -> bool {
        self == Self::Manufacturing || self.has_farm_supply()
    }
    fn has_farm_supply(self) -> bool {
        matches!(
            self,
            Self::FarmSupply | Self::ClinicalStores | Self::DailyLife
        )
    }
    pub(crate) fn has_daily_life(self) -> bool {
        self == Self::DailyLife
    }
    fn clinical_reserve(
        self,
        source: &crate::WorldSource,
        at: StoreyPosition,
    ) -> Option<SupplyFamily> {
        if matches!(self, Self::ClinicalStores | Self::DailyLife)
            && let crate::WorldSource::Region(region) = source
        {
            region.clinical_reserve(at)
        } else {
            None
        }
    }
    fn initial() -> Self {
        Self::Initial
    }
    fn is_initial(&self) -> bool {
        *self == Self::Initial
    }
}

pub const MAX_RECENT_RECEIPTS: usize = 32;
const CAPACITY: u16 = 24;
type FixtureKey = (Point, StoreyPosition);
#[derive(Default)]
pub(crate) struct Stock {
    pub(crate) recipe: RecipeVersion,
    pub(crate) changes: BTreeMap<FixtureKey, BTreeMap<ItemKind, i16>>,
    copies: BTreeMap<StockCopy, Custody>,
    pub(crate) pocket: BTreeMap<ItemKind, u16>,
    pub(crate) other_actor_pockets: BTreeMap<crate::agents::AgentId, BTreeMap<ItemKind, u16>>,
    pub(crate) meals: u32,
    consumed: BTreeMap<ItemKind, u64>,
    pub(crate) revision: u64,
    pub(crate) production: BTreeMap<Process, u32>,
    pub(crate) pottery: BTreeMap<Point, crate::pottery::Ledger>,
    freight: Vec<Shipment>,
    returning: Vec<CartReturn>,
    delivered: BTreeMap<ItemKind, u32>,
    harvests: Vec<Harvest>,
    incoming: Vec<ProduceLoad>,
    produce_received: Vec<ProduceLoad>,
    evicted_produce_received: BTreeMap<ItemKind, u64>,
    grain: BTreeMap<Point, grain::GrainLedger>,
    feed: BTreeMap<Point, feed::FeedLedger>,
    pub(crate) oilseed: BTreeMap<Point, crate::oilseed::OilseedLedger>,
    pub(crate) construction: BTreeMap<Point, crate::construction::ConstructionLedger>,
    pub(crate) corrugated: BTreeMap<Point, crate::corrugated::CorrugatedLedger>,
    livestock: BTreeMap<Point, livestock::LivestockLedger>,
    markets: BTreeMap<Point, market_receiving::MarketLedger>,
    pub(crate) groceries: BTreeMap<Point, compound_grocery::GroceryLedger>,
    machine_shops: BTreeMap<Point, machine_shop::MachineShopLedger>,
    market_wake: market_receiving::MarketWake,
}

// Mix signed coordinates as unsigned 32-bit words. Neither visit order nor
// another shelf's number of draws affects the choice made for this fixture.
pub(crate) fn draw(mut state: u64, words: &[i32]) -> u64 {
    for word in words {
        state ^= u64::from(*word as u32) + 0x9e37_79b9;
        state = (state ^ (state >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        state = (state ^ (state >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        state ^= state >> 31;
    }
    state
}

pub(super) fn supply_items(family: SupplyFamily) -> &'static [ItemKind] {
    use ItemKind::*;
    match family {
        SupplyFamily::Medical => &[Bandage, Antiseptic, Soap, Cloth],
        SupplyFamily::Hardware => &[Wrench, Nails, Timber, Pencil],
        SupplyFamily::Groceries => &[Beans, Tea, Bread, Apple],
        SupplyFamily::Textiles => &[Cloth, Spool],
        SupplyFamily::Stationery => &[Notebook, Pencil],
        SupplyFamily::Wash => &[Soap, Cloth],
        SupplyFamily::Personal => &[Notebook, Cloth, Pencil, Spool],
        SupplyFamily::General => &[Cloth, Beans, Soap, Spool, Nails],
        SupplyFamily::Passage => &[Notebook, Pencil, Soap],
    }
}

#[derive(Clone, Copy)]
struct SupplyList {
    program: InteriorUse,
    reserve: Option<SupplyFamily>,
    specialty: ShopGoods,
    works: Option<worldgen::regional::WorksTenantKind>,
    legacy: Option<BuildingKind>,
    venue: Option<worldgen::regional::CivicVenue>,
    tract_shop: Option<TractShopKind>,
}

impl SupplyList {
    fn assortment(self, room: RoomKind) -> &'static [ItemKind] {
        use ItemKind::*;
        use worldgen::regional::CivicVenue;
        if let Some(family) = self.reserve {
            return supply_items(family);
        }
        if let Some(kind) = self.tract_shop {
            match (kind, room) {
                (_, RoomKind::Staff) => return &[Bread, Beans, Tea],
                (TractShopKind::Produce, RoomKind::Retail | RoomKind::Storage) => {
                    return &[Apple, Preserves, Bread, Beans];
                }
                (TractShopKind::Stationery, RoomKind::Retail) => {
                    return &[Notebook, Pencil, LocalNewspaper];
                }
                (TractShopKind::Stationery, RoomKind::Storage | RoomKind::Workshop) => {
                    return &[Notebook, Pencil, Wrench, Nails, Cloth];
                }
                (TractShopKind::Hardware, RoomKind::Retail) => {
                    return &[Nails, Wrench, Cloth];
                }
                (TractShopKind::Hardware, RoomKind::Storage | RoomKind::Workshop) => {
                    return &[Nails, Wrench, Timber, Board];
                }
                _ => {}
            }
        }
        use worldgen::regional::WorksTenantKind as Works;
        match (self.works, room) {
            (Some(Works::Office), RoomKind::Service | RoomKind::Reception) => {
                return &[Notebook, Pencil];
            }
            (Some(Works::Office), RoomKind::Staff) => return &[Tea],
            (Some(Works::Office), RoomKind::Reading | RoomKind::Storage) => {
                return &[Notebook, Pencil];
            }
            (Some(Works::Retail), RoomKind::Retail) => return &[Cloth, Notebook, Pencil, Spool],
            (
                Some(Works::Warehouse | Works::Retail | Works::Service),
                RoomKind::Storage | RoomKind::Workshop,
            ) => return &[Wrench, Nails, Timber, Pencil],
            (Some(Works::Warehouse), RoomKind::Service) => return &[Notebook, Pencil],
            _ => {}
        }
        match (self.venue, room) {
            (Some(CivicVenue::Bank), RoomKind::Service | RoomKind::Staff) => {
                return &[DepositSlip, CoinRoll, Pencil];
            }
            (Some(CivicVenue::Cinema), RoomKind::Reading) => {
                return &[AdmissionTicket, Popcorn, Tea];
            }
            (Some(CivicVenue::Cinema), RoomKind::Meeting) => return &[FilmCan],
            _ => {}
        }
        // The first stock release keyed shared stores by their building shell.
        // Existing edited inventories retain their exact generated baselines.
        let family = match (self.legacy, room) {
            (Some(BuildingKind::Shop), RoomKind::Storage) => {
                InteriorUse::Retail.supplies(room, self.specialty)
            }
            (Some(BuildingKind::Outpost(_) | BuildingKind::Workshop), RoomKind::Storage) => {
                SupplyFamily::Hardware
            }
            (Some(kind), RoomKind::Retail) if kind != BuildingKind::Shop => SupplyFamily::Groceries,
            _ => self.program.supplies(room, self.specialty),
        };
        supply_items(family)
    }
}

type FloorStock = BTreeMap<Point, StockContainer>;
#[derive(Clone, Debug)]
pub(super) struct StockLayout {
    bins: FloorStock,
    bedroom: BTreeMap<Point, worldgen::furnishing::domestic::BedroomStorage>,
}

pub(super) type FloorStockCache = OnceLock<BTreeMap<i8, OnceLock<StockLayout>>>;

fn laundry_accepts(
    source: &crate::WorldSource,
    building: Point,
    at: StoreyPosition,
    item: ItemKind,
) -> bool {
    item == ItemKind::Cloth
        || !matches!(source, crate::WorldSource::Region(region) if region
            .hall_hotel_building_on(building, 0)
            .and_then(|hotel| hotel.laundry())
            .is_some_and(|plan| plan.site == building
                && plan.fixture(worldgen::hall_hotel::LaundryFixtureKind::FoldTable)
                    .is_some_and(|table| table.at == at)))
}

fn floor_stock(
    source: &crate::WorldSource,
    b: &BuildingPlan,
    floor: &FloorPlan,
    recipe: RecipeVersion,
) -> FloorStock {
    stock_layout(source, b, floor, recipe).bins
}

fn stock_layout(
    source: &crate::WorldSource,
    b: &BuildingPlan,
    floor: &FloorPlan,
    recipe: RecipeVersion,
) -> StockLayout {
    let seed = source.seed();
    let owner = |point: Point| {
        b.dwellings
            .iter()
            .find(|d| d.entrance.level == floor.level && d.cells.binary_search(&point).is_ok())
            .map(|d| d.entrance.point)
    };
    // The previous recipe classified an entire public floor or private unit.
    // Rebuild its original assortments only for saves made by that generator.
    let mut programs = BTreeMap::<Option<Point>, InteriorUse>::new();
    if recipe == RecipeVersion::RoomProgram {
        for s in &floor.props {
            if let Some(FloorCellKind::Room(room)) = floor.cell(s.point) {
                let current = programs.entry(owner(s.point)).or_default();
                *current = (*current).max(InteriorUse::of_fixture(room, s.role));
            }
        }
    }
    // Input and dispatch racks on a process floor carry its line's supplies.
    // Determine the sector from the physical controls on this storey.
    let process = floor.props.iter().find_map(|s| {
        worldgen::regional::FactorySector::from_control(s.role)
            .map(|_| InteriorUse::of_fixture(RoomKind::Workshop, s.role))
    });
    let local_stores = if matches!(
        recipe,
        RecipeVersion::Departments
            | RecipeVersion::Manufacturing
            | RecipeVersion::FarmSupply
            | RecipeVersion::ClinicalStores
            | RecipeVersion::DailyLife
    ) && process.is_none()
    {
        let patients = b.patient_rooms();
        let spaces = if patients.is_empty() {
            &b.dwellings
        } else {
            &patients
        };
        worldgen::furnishing::storage_departments(floor, spaces)
    } else {
        BTreeMap::new()
    };
    let version = match source {
        crate::WorldSource::Region(region) => region.version(),
        crate::WorldSource::Expedition(_) => worldgen::GENERATOR_VERSION,
    };
    let tract_shop = tract_shop_kind(source, b.id);
    let specialty = shop_goods(seed, b.id, version, tract_shop);
    let compound = match (source, floor.level) {
        (crate::WorldSource::Region(region), 0) => region.compound_for_building(b.id),
        _ => None,
    };
    let signature_staple = compound
        .zip(tract_shop)
        .and_then(|(site, kind)| match kind {
            TractShopKind::Produce => Some((site.produce.counter, ItemKind::Apple)),
            TractShopKind::Stationery => Some((site.stationery.stock, ItemKind::Notebook)),
            TractShopKind::Hardware => None,
        });
    let works = match source {
        crate::WorldSource::Region(region) => region.works_tenant_at(b.id).map(|a| a.tenant.kind),
        _ => None,
    };
    let warehouse_staff_meals = works == Some(worldgen::regional::WorksTenantKind::Warehouse)
        && floor.level == 0
        && matches!(source, crate::WorldSource::Region(region)
            if region.version() >= worldgen::regional::WAREHOUSE_KEEPER_REGION_GENERATOR_VERSION);
    use worldgen::furnishing::lodging::{GuestBathKind, guest_rooms};
    let guest_rooms = guest_rooms(b, floor.level);
    let bath_fixtures: BTreeMap<_, _> = guest_rooms
        .iter()
        .flat_map(|r| {
            r.bath
                .iter()
                .map(|fixture| (fixture.slot.point, fixture.kind))
        })
        .collect();
    let linen_shelves: std::collections::BTreeSet<_> = guest_rooms
        .iter()
        .filter_map(|r| r.service.map(|s| s.point))
        .collect();
    let guest_storage: std::collections::BTreeSet<_> = guest_rooms
        .iter()
        .filter_map(|r| r.wardrobe.or(r.nightstand).or(r.desk).map(|s| s.point))
        .collect();
    let twin_drawers: std::collections::BTreeSet<_> = guest_rooms
        .iter()
        .filter(|r| r.shared_twin_surface().is_some())
        .filter_map(|r| r.nightstand.map(|s| s.point))
        .collect();
    let guest_books: BTreeMap<_, _> = guest_rooms
        .iter()
        .filter_map(|r| r.bookshelf.map(|s| (s.point, 4 + u16::from(s.facing))))
        .collect();
    let guest_counters: BTreeMap<_, _> = guest_rooms
        .iter()
        .flat_map(|room| {
            room.counters
                .iter()
                .enumerate()
                .map(|(index, bay)| (bay.point, index))
        })
        .collect();
    let gallery_reception = floor.level == 0
        && b.kind == BuildingKind::Motel
        && matches!(source, crate::WorldSource::Region(r)
            if r.version() >= worldgen::regional::GALLERY_MOTEL_REGION_GENERATOR_VERSION
                && r.motel_building_at(b.id).is_some_and(|m| m.gallery().is_some()));
    let mut fixture_stock = BTreeMap::new();
    let mut display_capacities = BTreeMap::new();
    let mut weight_limits = BTreeMap::new();
    let upper_hall = floor.level == 1
        && matches!(source, crate::WorldSource::Region(region)
            if region.neighborhood_hall(b.id).is_some());
    if floor.level == 1
        && b.kind == BuildingKind::Civic
        && (upper_hall
            || matches!(source, crate::WorldSource::Region(region)
            if region.civic_site_at(b.id).is_some_and(|site| site.id == b.id && site.has_upper())))
    {
        for slot in &floor.props {
            let room = floor.cell(slot.point);
            if !(room == Some(FloorCellKind::Room(RoomKind::Reading))
                || upper_hall && room == Some(FloorCellKind::Room(RoomKind::Meeting)))
            {
                continue;
            }
            let pack = |item, quantity| ItemStack { item, quantity };
            let contents = match slot.role {
                PropRole::Shelf => {
                    let count =
                        5 + (draw(seed, &[b.id.x, b.id.y, slot.point.x, slot.point.y]) % 4) as u16;
                    vec![pack(ItemKind::ReferenceBook, count)]
                }
                PropRole::Table => vec![pack(ItemKind::Notebook, 2), pack(ItemKind::Pencil, 1)],
                _ => continue,
            };
            fixture_stock.insert(slot.point, Some(contents));
        }
    }
    if let Some(site) = compound.filter(|_| tract_shop == Some(TractShopKind::Hardware)) {
        use ItemKind::{Board, Nails, Wrench};
        let pack = |item, quantity| ItemStack { item, quantity };
        fixture_stock.insert(
            site.stationery.stock,
            Some(vec![pack(Nails, 5), pack(Wrench, 2), pack(Board, 2)]),
        );
        fixture_stock.insert(site.stationery.counter, Some(vec![pack(Nails, 2)]));
        display_capacities.insert(site.stationery.counter, 6);
    }
    use worldgen::furnishing::activity::{ActivityRole, activity_groups};
    for group in activity_groups(b, floor.level) {
        let mut bookcase = 0;
        let single_desk = !group
            .fixtures
            .iter()
            .any(|f| f.role == ActivityRole::LampDesk);
        for f in &group.fixtures {
            let pack = |item, quantity| ItemStack { item, quantity };
            // The two-part study has one drawer under its lamp. The compact desk keeps that drawer.
            let storage_role = if single_desk && f.role == ActivityRole::ComputerDesk {
                ActivityRole::LampDesk
            } else {
                f.role
            };
            let contents = match storage_role {
                ActivityRole::LampDesk => {
                    weight_limits.insert(f.point, 20);
                    Some(vec![pack(ItemKind::Notebook, 3), pack(ItemKind::Pencil, 2)])
                }
                ActivityRole::FileCabinet => {
                    weight_limits.insert(f.point, 15);
                    Some(Vec::new())
                }
                ActivityRole::Bookcase => {
                    weight_limits.insert(f.point, 30);
                    let count = if bookcase == 0 { 2 } else { 1 };
                    bookcase += 1;
                    Some(vec![pack(ItemKind::Paperback, count)])
                }
                ActivityRole::ComputerDesk
                | ActivityRole::DiningTable
                | ActivityRole::DeskChair
                | ActivityRole::DiningChair
                | ActivityRole::PianoLeft
                | ActivityRole::PianoRight => None,
            };
            fixture_stock.insert(f.point, contents);
        }
    }
    if let Some(s) = crate::pottery::shop(source, b.id) {
        let pack = |item, quantity| ItemStack { item, quantity };
        if floor.level == s.level {
            for w in &s.wheels {
                for p in w {
                    fixture_stock.insert(p.point, None);
                }
            }
            for p in s.bench.iter().chain(s.press.iter()).chain(&s.sink_run) {
                fixture_stock.insert(p.point, None);
            }
            fixture_stock.insert(s.clay.point, Some(vec![pack(ItemKind::Clay, 3)]));
            fixture_stock.insert(s.sink.point, Some(vec![pack(ItemKind::WaterMeasure, 3)]));
            fixture_stock.insert(s.rack.point, Some(Vec::new()));
            if let Some(k) = s.kiln {
                fixture_stock.insert(
                    k[0].point,
                    Some(vec![pack(ItemKind::Timber, 3), pack(ItemKind::Igniter, 1)]),
                );
                fixture_stock.insert(k[1].point, None);
            }
        }
        if floor.level == 0 {
            for c in &s.checkout_run {
                fixture_stock.insert(c.point, None);
            }
            fixture_stock.insert(s.checkout.point, Some(Vec::new()));
            for (i, shelf) in s.reserve.iter().enumerate() {
                let contents = match i {
                    0 => vec![pack(ItemKind::Clay, 2)],
                    1 => vec![pack(ItemKind::WaterMeasure, 2)],
                    2 => vec![pack(ItemKind::Timber, 2)],
                    3 => vec![pack(ItemKind::ReferenceBook, 1)],
                    4 => vec![pack(ItemKind::WaterMeasure, 1)],
                    _ => vec![],
                };
                fixture_stock.insert(shelf.point, Some(contents));
            }
            if s.fitted_sales_displays {
                for &slot in s.wares.iter().chain(s.entrance_tables.iter().flatten()) {
                    let (capacity, stacks) =
                        pottery_display_recipe(seed, s, slot).expect("registered sales fixture");
                    display_capacities.insert(slot.point, capacity);
                    fixture_stock.insert(slot.point, Some(stacks));
                }
            } else {
                for (i, d) in s.wares.iter().enumerate() {
                    let kinds = [
                        ItemKind::GlazedBowl,
                        ItemKind::EarthenwareJug,
                        ItemKind::CeramicPlate,
                    ];
                    let large = s.program == worldgen::regional::PotteryProgram::Production;
                    let contents = match i {
                        0 => vec![],
                        4 | 8 if large => {
                            vec![pack(ItemKind::ReferenceBook, if i == 4 { 2 } else { 1 })]
                        }
                        6 | 9 if large => vec![],
                        _ => vec![pack(kinds[(i - 1) % 3], 1 + (i % 3) as u16)],
                    };
                    fixture_stock.insert(d.point, Some(contents));
                }
            }
        }
    }
    if let crate::WorldSource::Region(region) = source {
        for a in region
            .clinical_alcoves(b.id)
            .iter()
            .filter(|a| a.level == floor.level)
        {
            // These are finite initial contents. All subsequent custody changes use the ledger.
            fixture_stock.insert(a.chair.point, None);
            fixture_stock.insert(a.iv_stand.point, None);
            for slot in a.counters.into_iter().chain([a.work_cart, a.store_cart]) {
                fixture_stock.insert(slot.point, Some(vec![]));
            }
            let pack = |item, quantity| ItemStack { item, quantity };
            fixture_stock.insert(a.counters[0].point, Some(vec![pack(ItemKind::Bandage, 1)]));
            fixture_stock.insert(
                a.shelves[0].point,
                Some(vec![
                    pack(ItemKind::Bandage, 3),
                    pack(ItemKind::Antiseptic, 2),
                ]),
            );
        }
    }
    if let Some(branch) = crate::bank::branch(source, b.id).filter(|b| b.level == floor.level) {
        for case in &branch.public_counter {
            fixture_stock.insert(case.point, None);
        }
        for cabinet in &branch.terminal_files {
            fixture_stock.insert(cabinet.point, Some(Vec::new()));
        }
        if let Some(table) = branch.waiting_sofa.as_ref().and_then(|s| s.coffee_table) {
            fixture_stock.insert(table.point, Some(Vec::new()));
        }
        for s in &branch.counter_run {
            fixture_stock.insert(s.point, Some(Vec::new()));
        }
        fixture_stock.insert(
            branch.teller.point,
            Some(vec![ItemStack {
                item: ItemKind::CoinRoll,
                quantity: 4,
            }]),
        );
        fixture_stock.insert(
            crate::bank::slip_counter(branch).point,
            Some(vec![ItemStack {
                item: ItemKind::DepositSlip,
                quantity: 6,
            }]),
        );
        if let Some(office) = &branch.office {
            for desk in office
                .desk
                .iter()
                .chain(&office.secondary_desk)
                .chain(&office.visitor_table)
            {
                fixture_stock.insert(desk.point, None);
            }
            fixture_stock.insert(
                office.visitor_table[0].point,
                Some(vec![
                    ItemStack {
                        item: ItemKind::Notebook,
                        quantity: 1,
                    },
                    ItemStack {
                        item: ItemKind::Pencil,
                        quantity: 1,
                    },
                ]),
            );
            for shelf in &office.records {
                fixture_stock.insert(
                    shelf.point,
                    Some(vec![ItemStack {
                        item: ItemKind::Notebook,
                        quantity: 2,
                    }]),
                );
            }
            if let Some(files) = office.files {
                fixture_stock.insert(files.point, Some(Vec::new()));
            }
            fixture_stock.insert(
                office.shelf.point,
                Some(vec![ItemStack {
                    item: ItemKind::ReferenceBook,
                    quantity: 8,
                }]),
            );
        }
    }
    if floor.level == 0
        && let crate::WorldSource::Region(region) = source
        && let Some(hall) = region.neighborhood_hall(b.id)
    {
        fixture_stock.insert(
            hall.reception_counter,
            Some(vec![
                ItemStack {
                    item: ItemKind::Notebook,
                    quantity: 2,
                },
                ItemStack {
                    item: ItemKind::Pencil,
                    quantity: 4,
                },
            ]),
        );
        fixture_stock.insert(
            hall.records_counter,
            Some(vec![ItemStack {
                item: ItemKind::ReferenceBook,
                quantity: 3,
            }]),
        );
        if floor.cell(hall.records_shelf) == Some(FloorCellKind::Room(RoomKind::Reading)) {
            fixture_stock.insert(
                hall.records_shelf,
                Some(vec![
                    ItemStack {
                        item: ItemKind::ReferenceBook,
                        quantity: 4,
                    },
                    ItemStack {
                        item: ItemKind::Notebook,
                        quantity: 3,
                    },
                    ItemStack {
                        item: ItemKind::Pencil,
                        quantity: 4,
                    },
                ]),
            );
        }
    }
    if floor.level == 0
        && let crate::WorldSource::Region(region) = source
        && let Some(studio) = region.vocational_site(b.id)
    {
        let count = |item, quantity| ItemStack { item, quantity };
        fixture_stock.insert(
            studio.reception.at,
            Some(vec![
                count(ItemKind::Notebook, 3),
                count(ItemKind::Pencil, 4),
            ]),
        );
        fixture_stock.insert(
            studio.stock.at,
            Some(vec![count(ItemKind::Clay, 4 + studio.wheels.len() as u16)]),
        );
        for sink in &studio.wash {
            fixture_stock.insert(sink.at, Some(vec![count(ItemKind::WaterMeasure, 4)]));
        }
        for wheel in &studio.wheels {
            fixture_stock.insert(wheel.at, None);
        }
        fixture_stock.insert(studio.instructor.at, None);
    }
    let venue = b.civic_venue();
    let projected_cinema = venue == Some(worldgen::regional::CivicVenue::Cinema)
        && worldgen::regional::venue::auditoriums(b).is_some();
    let lounge_storage: std::collections::BTreeSet<_> = match source {
        crate::WorldSource::Region(region) => {
            worldgen::furnishing::seating::seating_groups(seed, region.version(), b, floor)
                .into_iter()
                .flat_map(|group| {
                    [
                        group.side_table,
                        group.coffee_table.map(|table| table.point),
                        group
                            .television
                            .filter(|tv| tv.low_stand)
                            .map(|tv| tv.point),
                    ]
                    .into_iter()
                    .flatten()
                })
                .collect()
        }
        _ => Default::default(),
    };
    if floor.level == 0
        && let crate::WorldSource::Region(region) = source
        && let Some(branch) = region.postal_branch(b.id)
    {
        for fixture in &branch.fixtures {
            fixture_stock.insert(fixture.at, None);
        }
        for slot in &floor.props {
            if branch.amenity_occupies(slot.point) {
                fixture_stock.insert(slot.point, None);
            }
        }
    }
    if b.kind == BuildingKind::Hotel
        && let crate::WorldSource::Region(region) = source
        && let Some(laundry) = region
            .hall_hotel_building_on(b.id, 0)
            .and_then(|hotel| hotel.laundry())
        && laundry.entry.level == floor.level
    {
        use worldgen::hall_hotel::LaundryFixtureKind;
        for fixture in &laundry.fixtures {
            if fixture.kind == LaundryFixtureKind::FoldTable {
                fixture_stock.insert(fixture.at.point, Some(Vec::new()));
                display_capacities.insert(fixture.at.point, 4);
            } else {
                fixture_stock.insert(fixture.at.point, None);
            }
        }
    }
    if floor.level == 0
        && let Some(print_room) = library_print::fitted_room(source, b.id)
    {
        use worldgen::regional::PrintFixtureKind;
        // A fitted press room stocks only its paper rack and pickup tray.
        for prop in &floor.props {
            fixture_stock.insert(prop.point, None);
        }
        for fixture in &print_room.fixtures {
            let (contents, capacity) = match fixture.kind {
                PrintFixtureKind::Supply => (
                    Some(vec![ItemStack {
                        item: ItemKind::BlankPaper,
                        quantity: library_print::LIBRARY_PRINT_INITIAL_SHEETS,
                    }]),
                    Some(library_print::LIBRARY_PRINT_SUPPLY_CAPACITY),
                ),
                PrintFixtureKind::Output => (
                    Some(Vec::new()),
                    Some(library_print::LIBRARY_PRINT_OUTPUT_CAPACITY),
                ),
                PrintFixtureKind::Intake | PrintFixtureKind::Press => (None, None),
            };
            fixture_stock.insert(fixture.at, contents);
            if let Some(capacity) = capacity {
                display_capacities.insert(fixture.at, capacity);
                weight_limits.remove(&fixture.at);
            }
        }
    }
    let mut stock: FloorStock = floor
        .props
        .iter()
        .filter_map(|&slot| {
            let FloorCellKind::Room(room) = floor.cell(slot.point)? else {
                return None;
            };
            if let Some(contents) = fixture_stock.get(&slot.point) {
                let stacks = contents.clone()?;
                return Some((
                    slot.point,
                    StockContainer {
                        wall_mounted: false,
                        display_capacity: display_capacities.get(&slot.point).copied(),
                        weight_limit: weight_limits.get(&slot.point).copied(),
                        at: StoreyPosition {
                            point: slot.point,
                            level: floor.level,
                        },
                        room,
                        role: slot.role,
                        facing: slot.facing,
                        stacks,
                    },
                ));
            }
            let guest_books = guest_books.get(&slot.point).map(|&quantity| ItemStack {
                item: ItemKind::ReferenceBook,
                quantity,
            });
            let reception_items = gallery_reception
                && room == RoomKind::Meeting
                && matches!(slot.role, PropRole::Shelf | PropRole::Counter);
            if guest_books.is_some() || reception_items {
                let stacks = match guest_books {
                    Some(books) => vec![books],
                    None if slot.role == PropRole::Counter => vec![
                        ItemStack {
                            item: ItemKind::Notebook,
                            quantity: 2,
                        },
                        ItemStack {
                            item: ItemKind::Pencil,
                            quantity: 3,
                        },
                    ],
                    // The fitted bookcase adds its own bounded assortment below.
                    None => Vec::new(),
                };
                return Some((
                    slot.point,
                    StockContainer {
                        wall_mounted: false,
                        display_capacity: None,
                        weight_limit: None,
                        at: StoreyPosition {
                            point: slot.point,
                            level: floor.level,
                        },
                        room,
                        role: slot.role,
                        facing: slot.facing,
                        stacks,
                    },
                ));
            }
            if let Some(&kind) = bath_fixtures.get(&slot.point) {
                return (kind == GuestBathKind::Sink).then(|| {
                    (
                        slot.point,
                        StockContainer {
                            wall_mounted: false,
                            display_capacity: None,
                            weight_limit: None,
                            at: StoreyPosition {
                                point: slot.point,
                                level: floor.level,
                            },
                            room,
                            role: slot.role,
                            facing: slot.facing,
                            stacks: vec![
                                ItemStack {
                                    item: ItemKind::Soap,
                                    quantity: 1,
                                },
                                ItemStack {
                                    item: ItemKind::Cloth,
                                    quantity: 1,
                                },
                            ],
                        },
                    )
                });
            }
            if !supports_container(room, slot.role)
                && !lounge_storage.contains(&slot.point)
                && !linen_shelves.contains(&slot.point)
                && !guest_storage.contains(&slot.point)
                && !twin_drawers.contains(&slot.point)
                && !guest_counters.contains_key(&slot.point)
            {
                return None;
            }
            let program = match recipe {
                RecipeVersion::Initial => InteriorUse::General,
                RecipeVersion::RoomProgram => programs[&owner(slot.point)],
                RecipeVersion::Departments
                | RecipeVersion::Manufacturing
                | RecipeVersion::FarmSupply
                | RecipeVersion::ClinicalStores
                | RecipeVersion::DailyLife => process
                    .or_else(|| local_stores.get(&slot.point).copied())
                    .unwrap_or_default(),
            };
            let supplies = SupplyList {
                program,
                reserve: recipe.clinical_reserve(
                    source,
                    StoreyPosition {
                        point: slot.point,
                        level: floor.level,
                    },
                ),
                specialty,
                works,
                legacy: recipe.is_initial().then_some(b.kind),
                venue,
                tract_shop: tract_shop.filter(|_| floor.level == 0),
            };
            let mut bin = generated(seed, b.id, supplies, floor.level, room, slot);
            if warehouse_staff_meals && room == RoomKind::Staff && slot.role == PropRole::Counter {
                // Shared portions last through a staffed shift and are consumed from this counter.
                bin.stacks = [
                    (ItemKind::Bread, 3),
                    (ItemKind::Beans, 3),
                    (ItemKind::Tea, 2),
                ]
                .into_iter()
                .map(|(item, quantity)| ItemStack { item, quantity })
                .collect();
            }
            if let Some(display) = compound.and_then(|site| {
                site.displays
                    .iter()
                    .find(|display| display.shop == b.id && display.point == slot.point)
            }) {
                let rotation = draw(
                    seed ^ 0x3468_f143,
                    &[b.id.x, b.id.y, slot.point.x, slot.point.y],
                );
                let variation = (rotation % 3) as u16;
                use ItemKind::*;
                let stock = match (tract_shop, display.kind) {
                    (Some(TractShopKind::Hardware), ShopDisplayKind::RepairPier) => {
                        [(Wrench, 2 + variation), (Nails, 4), (Cloth, 2)]
                    }
                    (Some(TractShopKind::Hardware), ShopDisplayKind::RepairDisplay) => {
                        [(Board, 2), (Wrench, 2), (Nails, 4 + variation)]
                    }
                    (Some(TractShopKind::Hardware), ShopDisplayKind::WritingCabinet) => {
                        [(Wrench, 2), (Nails, 3 + variation), (Cloth, 1)]
                    }
                    (_, ShopDisplayKind::ProduceIsland) => {
                        [(Apple, 6 + variation), (Preserves, 2), (Bread, 3)]
                    }
                    (_, ShopDisplayKind::RepairPier) => {
                        [(Notebook, 4 + variation), (Pencil, 3), (LocalNewspaper, 2)]
                    }
                    (_, ShopDisplayKind::RepairDisplay) => {
                        [(Cloth, 3 + variation), (Wrench, 2), (Nails, 3)]
                    }
                    (_, ShopDisplayKind::MarketStall) => {
                        [(Apple, 4 + variation), (Preserves, 2), (Bread, 2)]
                    }
                    (_, ShopDisplayKind::WritingCabinet) => {
                        [(Notebook, 2 + variation), (Pencil, 3), (LocalNewspaper, 3)]
                    }
                };
                bin.stacks = stock
                    .into_iter()
                    .map(|(item, quantity)| ItemStack { item, quantity })
                    .collect();
                bin.stacks.sort_unstable_by_key(|stack| stack.item);
                bin.display_capacity = Some(14);
            }
            if let Some((_, item)) = signature_staple.filter(|&(point, _)| point == slot.point)
                && !bin.stacks.iter().any(|stack| stack.item == item)
            {
                bin.stacks.push(ItemStack { item, quantity: 1 });
                bin.stacks.sort_unstable_by_key(|stack| stack.item);
            }
            if let Some(&index) = guest_counters.get(&slot.point) {
                let item = if index % 2 == 0 {
                    ItemKind::StonewareMug
                } else {
                    ItemKind::Tea
                };
                bin.stacks = vec![ItemStack { item, quantity: 2 }];
            } else if linen_shelves.contains(&slot.point) {
                bin.stacks = vec![ItemStack {
                    item: ItemKind::Cloth,
                    quantity: 4,
                }];
            } else if twin_drawers.contains(&slot.point) {
                bin.stacks = vec![
                    ItemStack {
                        item: ItemKind::Notebook,
                        quantity: 1,
                    },
                    ItemStack {
                        item: ItemKind::Pencil,
                        quantity: 2,
                    },
                ];
            } else if guest_storage.contains(&slot.point) {
                bin.stacks.retain(|s| s.item != ItemKind::Cloth);
            }
            if projected_cinema && room == RoomKind::Reading && slot.role == PropRole::Table {
                bin.stacks = vec![
                    ItemStack {
                        item: ItemKind::Tea,
                        quantity: 2,
                    },
                    ItemStack {
                        item: ItemKind::AdmissionTicket,
                        quantity: 4,
                    },
                    ItemStack {
                        item: ItemKind::Popcorn,
                        quantity: 16,
                    },
                ];
            }
            if slot.role == PropRole::FilmProjector {
                bin.stacks = vec![ItemStack {
                    item: ItemKind::FilmCan,
                    quantity: 1,
                }];
            }
            if recipe.has_factory_logistics()
                && let Some(use_) = process
                && slot.role == PropRole::Shelf
            {
                let raw = match use_ {
                    InteriorUse::Weaving => ItemKind::Fiber,
                    InteriorUse::Woodworking => ItemKind::Timber,
                    InteriorUse::Metalworking => ItemKind::SteelStock,
                    _ => ItemKind::Apple,
                };
                if recipe.has_farm_supply() || room == RoomKind::Storage {
                    bin.stacks.clear();
                } else {
                    bin.stacks = vec![ItemStack {
                        item: raw,
                        quantity: 6,
                    }];
                }
            }
            Some((slot.point, bin))
        })
        .collect();
    if let crate::WorldSource::Region(region) = source {
        use worldgen::furnishing::dressing::{DressingKind, room_dressings};
        for room in worldgen::furnishing::upper_home::upper_rooms(seed, region.version(), b, floor)
        {
            for (index, shelf) in room.shelves.iter().enumerate() {
                let Some(FloorCellKind::Room(kind)) = floor.cell(shelf.anchor) else {
                    continue;
                };
                stock.insert(
                    shelf.anchor,
                    StockContainer {
                        at: StoreyPosition {
                            point: shelf.anchor,
                            level: floor.level,
                        },
                        room: kind,
                        role: PropRole::Shelf,
                        facing: shelf.facing,
                        wall_mounted: true,
                        display_capacity: None,
                        weight_limit: None,
                        stacks: wall_shelf::assortment(
                            seed,
                            b.id,
                            shelf.anchor,
                            floor.level,
                            index,
                        ),
                    },
                );
            }
        }
        for dressing in room_dressings(seed, region.version(), b, floor) {
            if stock.get(&dressing.anchor).is_some_and(|s| s.wall_mounted)
                || fixture_stock.contains_key(&dressing.anchor)
                || bath_fixtures.contains_key(&dressing.anchor)
                || (dressing.kind == DressingKind::Bookcase
                    && guest_books.contains_key(&dressing.anchor))
            {
                continue;
            }
            let (item, requested) = match dressing.kind {
                DressingKind::Bookcase => {
                    (ItemKind::ReferenceBook, 9 + u16::from(dressing.variant))
                }
                DressingKind::Earthenware => {
                    (ItemKind::StonewareMug, 1 + u16::from(dressing.variant % 3))
                }
                _ => continue,
            };
            if let Some(bin) = stock.get_mut(&dressing.anchor) {
                let occupied = bin.stacks.iter().map(|s| s.quantity).sum::<u16>();
                let quantity = requested.min(bin.capacity().saturating_sub(occupied));
                if quantity > 0 {
                    bin.stacks.push(ItemStack { item, quantity });
                    bin.stacks.sort_unstable_by_key(|s| s.item);
                }
            }
        }
    }
    home_pantry::fit(seed, b, floor, &mut stock);
    if recipe.has_daily_life() {
        let push_up_to = |bin: &mut StockContainer, item: ItemKind, max_qty: u16| {
            if bin.stacks.iter().any(|s| s.item == item) {
                return;
            }
            let mut added = 0u16;
            while added < max_qty && bin.can_hold_one(item) {
                if let Some(stack) = bin.stacks.iter_mut().find(|s| s.item == item) {
                    stack.quantity = stack.quantity.saturating_add(1);
                } else {
                    bin.stacks.push(ItemStack { item, quantity: 1 });
                }
                added += 1;
            }
        };
        for bin in stock.values_mut().filter(|c| c.room == RoomKind::Kitchen) {
            if bin.role == PropRole::Counter
                && !bin.stacks.iter().any(|s| s.item == ItemKind::MokaPot)
            {
                bin.stacks.push(ItemStack {
                    item: ItemKind::MokaPot,
                    quantity: 1,
                });
                bin.stacks.sort_unstable_by_key(|s| s.item);
            } else if bin.role == PropRole::Shelf {
                for (item, quantity) in [
                    (ItemKind::CoffeeGrounds, 2),
                    (ItemKind::Ham, 1),
                    (ItemKind::Bacon, 1),
                    (ItemKind::Egg, 2),
                    (ItemKind::Orange, 2),
                    (ItemKind::SaladGreens, 1),
                    (ItemKind::Mushrooms, 1),
                    (ItemKind::ConvenienceSandwich, 1),
                    (ItemKind::Milk, 1),
                    (ItemKind::PastaPack, 1),
                    (ItemKind::OliveOil, 1),
                ] {
                    push_up_to(bin, item, quantity);
                }
                bin.stacks.sort_unstable_by_key(|s| s.item);
            }
        }
        for bin in stock.values_mut().filter(|c| c.room == RoomKind::Bath) {
            for (item, quantity) in [
                (ItemKind::Toothbrush, 1),
                (ItemKind::Soap, 2),
                (ItemKind::BlankPaper, 2),
                (ItemKind::Shampoo, 1),
            ] {
                push_up_to(bin, item, quantity);
            }
            bin.stacks.sort_unstable_by_key(|s| s.item);
        }
        // Ordinary retail shelves in v300/v400 carry full daily-life staples across all four
        // shop specialties (Groceries, Clothing, Hardware, Books) without disturbing signed
        // compound-grocery or specialty display counters.
        if compound.is_none() {
            let extra_items: &[(ItemKind, u16)] = match specialty {
                ShopGoods::Groceries
                    if matches!(tract_shop, None | Some(TractShopKind::Produce)) =>
                {
                    &[
                        (ItemKind::Bread, 2),
                        (ItemKind::Milk, 2),
                        (ItemKind::SaladGreens, 2),
                        (ItemKind::Soap, 2),
                        (ItemKind::BlankPaper, 2),
                        (ItemKind::Bandage, 1),
                        (ItemKind::FishFillet, 1),
                        (ItemKind::PastaPack, 2),
                        (ItemKind::CraftSoda, 2),
                        (ItemKind::PastryBox, 1),
                        (ItemKind::OliveOil, 1),
                        (ItemKind::ColdMedicine, 1),
                        (ItemKind::Shampoo, 1),
                        (ItemKind::Detergent, 1),
                        (ItemKind::CutFlowers, 1),
                    ]
                }
                ShopGoods::Clothing if tract_shop.is_none() => &[
                    (ItemKind::WinterCoat, 1),
                    (ItemKind::RainBoots, 1),
                    (ItemKind::Umbrella, 1),
                    (ItemKind::BedLinens, 1),
                    (ItemKind::Detergent, 1),
                ],
                ShopGoods::Hardware
                    if matches!(tract_shop, None | Some(TractShopKind::Hardware)) =>
                {
                    &[
                        (ItemKind::LightBulb, 2),
                        (ItemKind::BatteryPack, 2),
                        (ItemKind::CastIronPan, 1),
                        (ItemKind::Umbrella, 1),
                    ]
                }
                ShopGoods::Books
                    if matches!(tract_shop, None | Some(TractShopKind::Stationery)) =>
                {
                    &[
                        (ItemKind::CutFlowers, 1),
                        (ItemKind::CraftSoda, 1),
                        (ItemKind::PastryBox, 1),
                        (ItemKind::BatteryPack, 1),
                    ]
                }
                _ => &[],
            };
            if !extra_items.is_empty() {
                for bin in stock.values_mut().filter(|c| {
                    c.room == RoomKind::Retail
                        && c.role == PropRole::Shelf
                        && c.display_capacity.is_none()
                }) {
                    for &(item, quantity) in extra_items {
                        push_up_to(bin, item, quantity);
                    }
                    bin.stacks.sort_unstable_by_key(|s| s.item);
                }
            }
        }
    }
    for module in b
        .kitchen_runs(floor.level)
        .iter()
        .flat_map(|run| &run.modules)
    {
        if let Some(bin) = stock.get_mut(&module.point) {
            kitchen_worktop(bin, module);
        }
    }
    let bedroom = fitted_bedroom_storage(source, b, floor);
    for (&point, bay) in &bedroom {
        if let Some(bin) = stock.get_mut(&point) {
            bin.facing = bay.slot.facing;
            if bay.reused {
                bin.display_capacity = Some(bin.capacity());
            } else {
                bin.display_capacity = Some(6);
                for stack in &mut bin.stacks {
                    stack.quantity = stack.quantity.min(2);
                }
            }
        }
    }
    if let Some(grocery) = compound_grocery::fit(source, b, floor) {
        for (&point, bin) in &mut stock {
            if let Some(capacity) = compound_grocery::fixture_capacity(&grocery, point) {
                bin.stacks.clear();
                bin.display_capacity = Some(capacity);
            } else {
                bin.stacks.retain(|stack| stack.item != ItemKind::Apple);
            }
        }
    }
    machine_shop::fit_floor(source, b.id, floor.level, &mut stock);
    recreation::fit_floor(source, b.id, floor.level, &mut stock);
    if floor.level == 0
        && let Some(link) = crate::preserves_market::link(source, b.id)
        && link.grocer == b.id
        && let Some(bin) = stock.get_mut(&link.sales.point)
    {
        bin.stacks.clear();
        bin.display_capacity = Some(crate::preserves_market::SALES_CAPACITY);
    }
    StockLayout {
        bins: stock,
        bedroom,
    }
}

fn generated(
    seed: u64,
    building: Point,
    supplies: SupplyList,
    level: i8,
    room: RoomKind,
    slot: PropSlot,
) -> StockContainer {
    if slot.role == PropRole::DepositBox {
        return StockContainer {
            wall_mounted: false,
            display_capacity: None,
            weight_limit: None,
            at: StoreyPosition {
                point: slot.point,
                level,
            },
            room,
            role: slot.role,
            facing: slot.facing,
            stacks: vec![],
        };
    }
    let items = supplies.assortment(room);
    let value = draw(
        seed ^ 0x7374_6f63_6b00,
        &[
            building.x,
            building.y,
            i32::from(level),
            slot.point.x,
            slot.point.y,
        ],
    );
    let start = (value % items.len() as u64) as usize;
    let count = if slot.role == PropRole::Shelf {
        2 + ((value >> 8) & 1) as usize
    } else {
        1 + ((value >> 8) & 1) as usize
    };
    let mut stacks = Vec::new();
    for i in 0..count.min(items.len()) {
        let item = items[(start + i) % items.len()];
        let units =
            1 + ((value >> (12 + i * 4)) % if slot.role == PropRole::Shelf { 4 } else { 2 }) as u16;
        stacks.push(ItemStack {
            item,
            quantity: units,
        });
    }
    stacks.sort_unstable_by_key(|s| s.item);
    StockContainer {
        wall_mounted: false,
        display_capacity: None,
        weight_limit: None,
        at: StoreyPosition {
            level,
            point: slot.point,
        },
        room,
        role: slot.role,
        facing: slot.facing,
        stacks,
    }
}

impl Stock {
    pub(crate) fn change(&mut self, key: FixtureKey, item: ItemKind, delta: i16) {
        let entries = self.changes.entry(key).or_default();
        let n = entries.entry(item).or_default();
        *n += delta;
        if *n == 0 {
            entries.remove(&item);
        }
        if entries.is_empty() {
            self.changes.remove(&key);
        }
        self.revision = self.revision.wrapping_add(1);
        if item == ItemKind::Apple {
            self.market_wake = market_receiving::MarketWake::Unscheduled;
        }
    }

    pub(crate) fn apply(&self, building: Point, mut bin: StockContainer) -> StockContainer {
        let held = self
            .grocery_held(building, bin.at)
            .saturating_add(self.machine_shop_held(building, bin.at));
        if held > 0 {
            bin.display_capacity = Some(bin.capacity().saturating_sub(held));
        }
        if let Some(entries) = self.changes.get(&(building, bin.at)) {
            for (&item, &delta) in entries {
                if let Some(s) = bin.stacks.iter_mut().find(|s| s.item == item) {
                    s.quantity = s.quantity.saturating_add_signed(delta);
                } else if delta > 0 {
                    bin.stacks.push(ItemStack {
                        item,
                        quantity: delta as u16,
                    });
                }
            }
            bin.stacks.retain(|s| s.quantity > 0);
            bin.stacks.sort_unstable_by_key(|s| s.item);
        }
        bin
    }
}

fn tract_shop_kind(source: &crate::WorldSource, building: Point) -> Option<TractShopKind> {
    match source {
        crate::WorldSource::Region(region) => region.tract_shop_kind(building),
        crate::WorldSource::Expedition(_) => None,
    }
}

fn shop_goods(seed: u64, building: Point, version: u32, tract: Option<TractShopKind>) -> ShopGoods {
    match tract {
        Some(TractShopKind::Produce) => ShopGoods::Groceries,
        Some(TractShopKind::Stationery) => ShopGoods::Books,
        Some(TractShopKind::Hardware) => ShopGoods::Hardware,
        None => ShopGoods::at_version(seed, building, version),
    }
}

impl Sandbox {
    pub fn tract_shop_kind(&self, building: Point) -> Option<TractShopKind> {
        tract_shop_kind(self.worldgen(), building)
    }

    pub fn shop_goods_at(&self, building: Point) -> ShopGoods {
        shop_goods(
            self.seed(),
            building,
            self.generation_version(),
            self.tract_shop_kind(building),
        )
    }

    /// Specialty displayed by retail fixtures in the active building. Old
    /// inventories retain their original non-shop grocery assortment.
    pub fn retail_specialty(&self) -> Option<ShopGoods> {
        let b = self.active_building_plan()?;
        Some(
            if self.stock.recipe.is_initial() && b.kind != BuildingKind::Shop {
                ShopGoods::Groceries
            } else {
                self.shop_goods_at(b.id)
            },
        )
    }

    fn base_stock(&self, level: i8) -> Option<&FloorStock> {
        Some(&self.stock_layout(level)?.bins)
    }

    fn stock_layout(&self, level: i8) -> Option<&StockLayout> {
        let cache = &self.interior.as_ref()?.stock_floors;
        let plan = self.active_building_plan()?;
        let storeys = self.active_interior()?;
        let floors = cache.get_or_init(|| {
            storeys
                .floors
                .iter()
                .map(|f| (f.level, OnceLock::new()))
                .collect()
        });
        let floor = storeys.floor(level)?;
        Some(
            floors
                .get(&level)?
                .get_or_init(|| stock_layout(self.worldgen(), plan, floor, self.stock.recipe)),
        )
    }

    pub(super) fn fixture_has_item(&self, at: StoreyPosition, item: ItemKind) -> bool {
        let Some((id, bin)) = self
            .active_building_plan()
            .and_then(|b| Some((b.id, self.base_stock(at.level)?.get(&at.point)?)))
        else {
            return false;
        };
        self.stock
            .apply(id, bin.clone())
            .stacks
            .iter()
            .any(|s| s.item == item && s.quantity > 0)
    }

    pub fn stock_on_floor(&self, level: i8) -> Vec<StockContainer> {
        let Some(plan) = self.active_building_plan() else {
            return vec![];
        };
        self.base_stock(level)
            .into_iter()
            .flat_map(|bins| bins.values())
            .map(|bin| self.stock.apply(plan.id, bin.clone()))
            .collect()
    }
    /// A read-only street view uses the same recipe and persisted changes as an
    /// occupied floor. Its caller supplies the actual grade plan and sight cells.
    pub fn retail_stock_in_view(
        &self,
        plan: &BuildingPlan,
        floor: &FloorPlan,
        points: &std::collections::BTreeSet<Point>,
    ) -> Vec<StockContainer> {
        if plan.kind != BuildingKind::Shop
            || (plan.storeys != 1 && crate::pottery::shop(self.worldgen(), plan.id).is_none())
            || !plan.dwellings.is_empty()
            || plan.storefront.is_some()
            || floor.level != 0
            || points.is_empty()
        {
            return Vec::new();
        }
        floor_stock(self.worldgen(), plan, floor, self.stock.recipe)
            .into_values()
            .filter(|bin| bin.room == RoomKind::Retail && points.contains(&bin.at.point))
            .map(|bin| self.stock.apply(plan.id, bin))
            .collect()
    }
    /// Resolve only the fixtures belonging to one home or public workplace.
    pub(crate) fn stock_at_points(
        &self,
        level: i8,
        points: &std::collections::BTreeSet<Point>,
    ) -> BTreeMap<Point, StockContainer> {
        let (Some(plan), Some(base)) = (self.active_building_plan(), self.base_stock(level)) else {
            return Default::default();
        };
        // The signed produce stations have their own replenishment job. Other
        // household and workplace routines cannot claim those lots as supplies.
        let idle_grocery = if level == 0 && !self.stock.groceries.contains_key(&plan.id) {
            self.grocery_plan(plan.id)
        } else {
            None
        };
        points
            .iter()
            .filter(|&&p| {
                level != 0
                    || !self.stock.grocery_manages(plan.id, p).unwrap_or_else(|| {
                        idle_grocery.as_ref().is_some_and(|grocery| {
                            compound_grocery::fixture_capacity(grocery, p).is_some()
                        })
                    })
            })
            .filter_map(|p| Some((*p, self.stock.apply(plan.id, base.get(p)?.clone()))))
            .collect()
    }
    pub fn active_stock(&self) -> Vec<StockContainer> {
        self.stock_on_floor(self.player_level())
    }
    /// A signed bin's seeded count plus the ordinary fixture ledger, even off site.
    pub(super) fn stock_units(
        &self,
        building: Point,
        at: StoreyPosition,
        item: ItemKind,
        initial: u16,
    ) -> u16 {
        let change = self
            .stock
            .changes
            .get(&(building, at))
            .and_then(|edit| edit.get(&item))
            .copied()
            .unwrap_or_default();
        u16::try_from(i32::from(initial) + i32::from(change)).expect("valid fixture stock")
    }

    pub fn stock_revision(&self) -> u64 {
        self.stock.revision
    }
    pub fn meals_eaten(&self) -> u32 {
        self.stock.meals
    }
    pub fn inventory(&self) -> Vec<ItemStack> {
        let mut merged = self.stock.pocket.clone();
        let active = self.active_protagonist_id();
        for stack in self.agents.bag_of(active) {
            if stack.quantity > 0 {
                let entry = merged.entry(stack.item).or_default();
                *entry = entry.saturating_add(stack.quantity);
            }
        }
        merged
            .into_iter()
            .filter(|&(_, quantity)| quantity > 0)
            .map(|(item, quantity)| ItemStack { item, quantity })
            .collect()
    }

    /// Conserved fixture-originated pocket totals across all actors for `StockSnapshot`.
    pub(crate) fn conserved_fixture_pocket_totals(&self) -> Vec<ItemStack> {
        let mut totals = self.stock.pocket.clone();
        for pocket in self.stock.other_actor_pockets.values() {
            for (&item, &qty) in pocket {
                if qty > 0 {
                    let entry = totals.entry(item).or_default();
                    *entry = entry.saturating_add(qty);
                }
            }
        }
        totals
            .into_iter()
            .filter(|&(_, quantity)| quantity > 0)
            .map(|(item, quantity)| ItemStack { item, quantity })
            .collect()
    }

    /// Total carried quantity of `item` for `agent` across unified `AgentStore.bags` and any
    /// fixture-conserved pocket owned by `agent`.
    pub fn agent_bag_item_count(&self, agent: crate::agents::AgentId, item: ItemKind) -> u16 {
        let bag_qty = self
            .agents
            .bag_of(agent)
            .iter()
            .find(|s| s.item == item)
            .map_or(0, |s| s.quantity);
        let pocket_qty = if self.is_active_protagonist(agent) {
            self.stock.pocket.get(&item).copied().unwrap_or(0)
        } else {
            self.stock
                .other_actor_pockets
                .get(&agent)
                .and_then(|p| p.get(&item))
                .copied()
                .unwrap_or(0)
        };
        bag_qty.saturating_add(pocket_qty)
    }

    /// Total carried quantity of `item` for the currently active protagonist.
    pub fn protagonist_item_count(&self, item: ItemKind) -> u16 {
        self.agent_bag_item_count(self.active_protagonist_id(), item)
    }

    /// Add `qty` units of `item` into `agent`'s unified `AgentStore` bag (mirroring revision
    /// bumps when `agent` is the active protagonist so live HUDs refresh immediately).
    pub(crate) fn add_agent_bag_item(
        &mut self,
        agent: crate::agents::AgentId,
        item: ItemKind,
        qty: u16,
    ) -> bool {
        if qty == 0 {
            return false;
        }
        if self.agents.is_alive(agent) {
            self.agents.add_bag_item(agent, item, qty);
            if self.is_active_protagonist(agent) {
                self.stock.revision = self.stock.revision.wrapping_add(1);
            }
            return true;
        }
        if self.is_active_protagonist(agent) {
            let entry = self.stock.pocket.entry(item).or_default();
            let Some(next) = entry.checked_add(qty) else {
                return false;
            };
            *entry = next;
            self.stock.revision = self.stock.revision.wrapping_add(1);
            return true;
        }
        false
    }

    /// Remove up to `qty` units of `item` from `agent` across `AgentStore.bags` and any
    /// fixture-conserved pocket owned by `agent` (unifying `ShopShelf` -> `Stove` custody!).
    pub(crate) fn remove_agent_bag_item(
        &mut self,
        agent: crate::agents::AgentId,
        item: ItemKind,
        qty: u16,
    ) -> u16 {
        if qty == 0 {
            return 0;
        }
        let from_bag = self.agents.remove_bag_item(agent, item, qty);
        let rem = qty.saturating_sub(from_bag);
        let from_pocket = if rem == 0 {
            0
        } else if self.is_active_protagonist(agent) {
            self.remove_pocket_qty(item, rem)
        } else if let Some(pocket) = self.stock.other_actor_pockets.get_mut(&agent) {
            let taken = if let Some(q) = pocket.get_mut(&item) {
                let t = (*q).min(rem);
                *q -= t;
                if *q == 0 {
                    pocket.remove(&item);
                }
                t
            } else {
                0
            };
            if pocket.is_empty() {
                self.stock.other_actor_pockets.remove(&agent);
            }
            taken
        } else {
            0
        };
        let total = from_bag.saturating_add(from_pocket);
        if total > 0 && self.is_active_protagonist(agent) {
            self.stock.revision = self.stock.revision.wrapping_add(1);
        }
        total
    }

    /// Stash the departing protagonist's fixture-originated pocket under `agent` before
    /// switching `active_protagonist_id` so their shelf items remain conserved & private to them.
    pub(crate) fn flush_pocket_to_agent_bag(&mut self, agent: crate::agents::AgentId) {
        let pocket = std::mem::take(&mut self.stock.pocket);
        if !pocket.is_empty() {
            let dst = self.stock.other_actor_pockets.entry(agent).or_default();
            for (item, qty) in pocket {
                if qty > 0 {
                    let entry = dst.entry(item).or_default();
                    *entry = entry.saturating_add(qty);
                }
            }
        }
    }

    /// Project the newly active protagonist's fixture-originated pocket into `stock.pocket`
    /// and bump `stock.revision` so `inventory()` reflects the possessed actor cleanly.
    pub(crate) fn sync_pocket_from_protagonist_bag(&mut self) {
        let active = self.active_protagonist_id();
        self.stock.pocket = self
            .stock
            .other_actor_pockets
            .remove(&active)
            .unwrap_or_default();
        self.stock.revision = self.stock.revision.wrapping_add(1);
    }

    /// Snapshot per-actor fixture pockets for `LivingWorldBinarySnapshot` when non-trivial.
    pub(crate) fn saved_actor_fixture_pockets(
        &self,
    ) -> Vec<(crate::agents::AgentId, Vec<ItemStack>)> {
        if self.stock.other_actor_pockets.is_empty() {
            return Vec::new();
        }
        let mut all = BTreeMap::<crate::agents::AgentId, Vec<ItemStack>>::new();
        let active = self.active_protagonist_id();
        if !self.stock.pocket.is_empty() {
            all.insert(
                active,
                self.stock
                    .pocket
                    .iter()
                    .filter(|&(_, &q)| q > 0)
                    .map(|(&item, &quantity)| ItemStack { item, quantity })
                    .collect(),
            );
        }
        for (&agent, pocket) in &self.stock.other_actor_pockets {
            if !pocket.is_empty() {
                all.insert(
                    agent,
                    pocket
                        .iter()
                        .filter(|&(_, &q)| q > 0)
                        .map(|(&item, &quantity)| ItemStack { item, quantity })
                        .collect(),
                );
            }
        }
        all.into_iter().collect()
    }

    /// Restore per-actor fixture pocket attribution after `restore_stock` has validated the
    /// aggregate conserved `StockSnapshot.pocket`.
    pub(crate) fn restore_actor_fixture_pockets(
        &mut self,
        entries: Vec<(crate::agents::AgentId, Vec<ItemStack>)>,
    ) {
        if entries.is_empty() {
            return;
        }
        let mut check_totals = BTreeMap::<ItemKind, u16>::new();
        for (_, stacks) in &entries {
            for s in stacks {
                let entry = check_totals.entry(s.item).or_default();
                *entry = entry.saturating_add(s.quantity);
            }
        }
        if check_totals != self.stock.pocket {
            return;
        }
        let active = self.active_protagonist_id();
        self.stock.pocket.clear();
        self.stock.other_actor_pockets.clear();
        for (agent, stacks) in entries {
            let map: BTreeMap<ItemKind, u16> = stacks
                .into_iter()
                .filter(|s| s.quantity > 0)
                .map(|s| (s.item, s.quantity))
                .collect();
            if map.is_empty() {
                continue;
            }
            if agent == active {
                self.stock.pocket = map;
            } else {
                self.stock.other_actor_pockets.insert(agent, map);
            }
        }
    }

    pub(crate) fn fixture_accessible(
        &self,
        floor: &FloorPlan,
        target: Point,
        stand: StoreyPosition,
    ) -> bool {
        if stand.level != floor.level || !cardinal_neighbors(target, stand.point) {
            return false;
        }
        let walkable = match floor.cell(stand.point) {
            Some(FloorCellKind::Room(_)) => true,
            Some(FloorCellKind::Door) => self.door_open_at(stand),
            _ => false,
        };
        walkable
            && match floor.edge_between(stand.point, target).map(|e| e.kind) {
                None => true,
                Some(FloorEdgeKind::Door { anchor }) => self.door_open_at(StoreyPosition {
                    point: anchor,
                    level: floor.level,
                }),
                _ => false,
            }
    }

    fn allowed_bin_stand(&self, bin: &StockContainer, stand: StoreyPosition) -> bool {
        // Unfolding a bed beneath a shelf takes the storage bay out of
        // service, whether the two fronts coincide or face different aisles.
        // Both the hand prompt and transfers from a cached bin go through here.
        if bin.role == PropRole::Shelf
            && bin.room == RoomKind::Rest
            && let Some(bay) = self
                .stock_layout(bin.at.level)
                .and_then(|f| f.bedroom.get(&bin.at.point))
        {
            return stand.level == bin.at.level
                && bay.stand == stand.point
                && !self.bed_occupied(bin.at);
        }
        if let Some(plan) = self.active_building_plan() {
            if bin.at.level == 0
                && let Some(site) = self.preserves_market_for(plan.id)
                && site.grocer == plan.id
                && site.sales.point == bin.at.point
            {
                return stand.level == 0 && stand.point == site.sales.stand;
            }
            if plan.kind == BuildingKind::Hotel
                && let crate::WorldSource::Region(region) = self.worldgen()
                && let Some(fixture) = region
                    .hall_hotel_building_on(plan.id, 0)
                    .and_then(|hotel| hotel.laundry())
                    .and_then(|laundry| laundry.fixture_at(bin.at))
            {
                return stand == fixture.approach;
            }
            if let Some(fixture) = library_print::fitted_fixture(self.worldgen(), plan.id, bin.at) {
                return stand.level == 0 && stand.point == fixture.approach;
            }
            if let Some(cart) = recreation::cart_at(self.worldgen(), plan.id, bin.at) {
                return stand.level == bin.at.level && stand.point == cart.cart_contact;
            }
            if machine_shop::signed_shelf(self.worldgen(), plan.id, bin.at) {
                let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(bin.facing)];
                return stand.level == bin.at.level
                    && stand.point == Point::new(bin.at.point.x + dx, bin.at.point.y + dy);
            }
        }
        if let Some((plan, floor)) = self.active_building_plan().zip(
            self.active_interior()
                .and_then(|plan| plan.floor(bin.at.level)),
        ) && let Some(grocery) = compound_grocery::fit(self.worldgen(), plan, floor)
            && let Some(contact) = compound_grocery::fixture_stand(&grocery, bin.at.point)
        {
            return stand.point == contact && stand.level == bin.at.level;
        }
        if bin.room != RoomKind::Kitchen {
            return true;
        }
        self.active_building_plan().is_none_or(|b| {
            if let Some(module) = kitchen_module(b, bin.at) {
                return module.approach == stand.point && bin.at.level == stand.level;
            }
            bin.role != PropRole::Shelf
                || worldgen::furnishing::activity::kitchen_cupboards(b, bin.at.level)
                    .find(|p| p.point == bin.at.point)
                    .is_none_or(|p| p.approach == stand.point && bin.at.level == stand.level)
        })
    }

    /// All fixtures the player can touch, including empty containers. Fixtures
    /// facing the player come first, with a stable grid order for shared aisles.
    pub fn stock_within_reach(&self) -> Vec<StockContainer> {
        let Some(plan) = self.active_building_plan() else {
            return self.reachable_outdoor_stock().into_iter().collect();
        };
        if (self.feed_mill_site(plan.id).is_some() || self.livestock_farm_site(plan.id).is_some())
            && let Some(bin) = self.reachable_outdoor_stock()
        {
            return vec![bin];
        }
        let level = self.player_level();
        let Some(floor) = self.active_interior().and_then(|p| p.floor(level)) else {
            return Vec::new();
        };
        let stand = StoreyPosition {
            point: self.player(),
            level,
        };
        let Some(base) = self.base_stock(level) else {
            return vec![];
        };
        let cart = recreation::cart(self.worldgen(), plan.id, level).map(|cart| cart.ball_cart);
        let mut bins: Vec<_> = [(0, 0), (0, -1), (1, 0), (0, 1), (-1, 0)]
            .into_iter()
            .filter_map(|(dx, dy)| base.get(&Point::new(stand.point.x + dx, stand.point.y + dy)))
            .filter(|bin| {
                (bin.wall_mounted && bin.at == stand)
                    || self.fixture_accessible(floor, bin.at.point, stand)
                        && self.allowed_bin_stand(bin, stand)
            })
            .map(|bin| self.stock.apply(plan.id, bin.clone()))
            .collect();
        bins.sort_unstable_by_key(|bin| {
            let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(bin.facing)];
            (
                cart != Some(bin.at.point),
                Point::new(bin.at.point.x + dx, bin.at.point.y + dy) != stand.point,
                bin.at,
            )
        });
        bins
    }

    pub fn nearby_stock(&self) -> Option<StockContainer> {
        self.stock_within_reach().into_iter().next()
    }

    fn stock_from(
        &self,
        building: Point,
        at: StoreyPosition,
        stand: StoreyPosition,
    ) -> Option<StockContainer> {
        if let Some(court) = self.outdoor_fixture_at(at) {
            return (court.owner() == building && stand.level == 0 && stand.point == court.stand())
                .then(|| court.stock(self));
        }
        let plan = self.active_building_plan()?;
        if plan.id != building {
            return None;
        }
        let floor = self.active_interior()?.floor(at.level)?;
        let bin = self.base_stock(at.level)?.get(&at.point)?;
        if !(bin.wall_mounted && at == stand)
            && (!self.fixture_accessible(floor, at.point, stand)
                || !self.allowed_bin_stand(bin, stand))
        {
            return None;
        }
        Some(self.stock.apply(building, bin.clone()))
    }

    /// Transfer one unit into an actor's custody from an adjacent open side.
    pub(crate) fn withdraw_stock(
        &mut self,
        building: Point,
        at: StoreyPosition,
        stand: StoreyPosition,
        item: ItemKind,
    ) -> bool {
        if !self
            .stock_from(building, at, stand)
            .is_some_and(|bin| bin.stacks.iter().any(|s| s.item == item))
        {
            return false;
        }
        self.stock.change((building, at), item, -1);
        true
    }

    pub(crate) fn use_preserves_for_packing(&mut self, factory: Point, shelf: Point) -> bool {
        let at = StoreyPosition {
            point: shelf,
            level: 0,
        };
        if self.active_building_plan().map(|plan| plan.id) != Some(factory) {
            return false;
        }
        let Some(bin) = self.base_stock(0).and_then(|bins| bins.get(&shelf)) else {
            return false;
        };
        let jars = crate::corrugated::PRESERVES_PER_CASE;
        if bin.role != PropRole::Shelf
            || !self
                .stock
                .apply(factory, bin.clone())
                .stacks
                .iter()
                .any(|stack| stack.item == ItemKind::Preserves && stack.quantity >= jars)
        {
            return false;
        }
        self.stock
            .change((factory, at), ItemKind::Preserves, -(jars as i16));
        true
    }

    pub(crate) fn stock_preserves_tray(&mut self, shop: Point, shelf: Point, stand: Point) -> bool {
        let at = StoreyPosition {
            point: shelf,
            level: 0,
        };
        let quantity = crate::corrugated::PRESERVES_PER_CASE;
        if !self
            .stock_from(
                shop,
                at,
                StoreyPosition {
                    point: stand,
                    level: 0,
                },
            )
            .is_some_and(|bin| {
                bin.role == PropRole::Shelf
                    && bin
                        .capacity()
                        .saturating_sub(bin.stacks.iter().map(|stack| stack.quantity).sum::<u16>())
                        >= quantity
            })
        {
            return false;
        }
        self.stock
            .change((shop, at), ItemKind::Preserves, quantity as i16);
        true
    }

    pub(crate) fn preserves_shelf_jars(&self, shop: Point, point: Point) -> u16 {
        self.stock
            .changes
            .get(&(shop, StoreyPosition { point, level: 0 }))
            .and_then(|items| items.get(&ItemKind::Preserves))
            .copied()
            .and_then(|quantity| u16::try_from(quantity).ok())
            .unwrap_or(0)
    }

    /// Release one carried unit into a reachable fixture with spare capacity.
    /// Declared assortment of a dedicated medical reserve or linen room.
    pub fn clinical_reserve_items(&self, at: StoreyPosition) -> Option<&'static [ItemKind]> {
        self.stock
            .recipe
            .clinical_reserve(self.worldgen(), at)
            .map(supply_items)
    }

    fn accepts_deposit(
        &self,
        building: Point,
        at: StoreyPosition,
        stand: StoreyPosition,
        item: ItemKind,
    ) -> bool {
        if !laundry_accepts(self.worldgen(), building, at, item)
            || !library_print::accepts(self.worldgen(), building, at, item)
            || self
                .clinical_reserve_items(at)
                .is_some_and(|items| !items.contains(&item))
            || !self.outdoor_stock_accepts(at, item)
            || !self.grocery_stock_accepts(building, at, item)
            || !crate::preserves_market::shelf_accepts(self.worldgen(), building, at, item)
            || !machine_shop::accepts(self.worldgen(), building, at, item)
            || !recreation::accepts(self.worldgen(), building, at, item)
            || !self
                .stock_from(building, at, stand)
                .is_some_and(|bin| bin.can_hold_one(item))
        {
            return false;
        }
        true
    }

    pub(crate) fn deposit_stock(
        &mut self,
        building: Point,
        at: StoreyPosition,
        stand: StoreyPosition,
        item: ItemKind,
    ) -> bool {
        if !self.accepts_deposit(building, at, stand, item) {
            return false;
        }
        self.stock.change((building, at), item, 1);
        true
    }

    pub(crate) fn consume_stock_food(
        &mut self,
        building: Point,
        at: StoreyPosition,
        stand: StoreyPosition,
    ) -> Option<ItemKind> {
        let item = self
            .stock_from(building, at, stand)?
            .stacks
            .iter()
            .find(|s| s.item.is_food())?
            .item;
        self.stock.change((building, at), item, -1);
        *self.stock.consumed.entry(item).or_default() += 1;
        Some(item)
    }

    pub fn take_item(&mut self, at: StoreyPosition, item: ItemKind) -> bool {
        if !self.activity.is_free() {
            return false;
        }
        let Some(building) = self.fixture_owner(at) else {
            return false;
        };
        let stand = StoreyPosition {
            point: self.player(),
            level: self.player_level(),
        };
        let copy = if item.individually_tracked() {
            let Some(id) = self.fixture_item_copies(at, item).into_iter().next() else {
                return false;
            };
            Some(id)
        } else {
            None
        };
        if self.stock.pocket.get(&item) == Some(&u16::MAX)
            || !self.withdraw_stock(building, at, stand, item)
        {
            return false;
        }
        *self.stock.pocket.entry(item).or_default() += 1;
        if let Some(id) = copy {
            self.move_copy(id, Custody::for_actor(self.active_protagonist_id()));
        }
        true
    }

    fn return_target(
        &self,
        at: StoreyPosition,
        item: ItemKind,
    ) -> Option<(Point, Option<StockCopy>)> {
        if !self.activity.is_free() || !self.stock.pocket.contains_key(&item) {
            return None;
        }
        let building = self.fixture_owner(at)?;
        let stand = StoreyPosition {
            point: self.player(),
            level: self.player_level(),
        };
        let copy = if item.individually_tracked() {
            Some(
                self.carried_item_copies(item)
                    .into_iter()
                    .min_by_key(|id| (id.building != building || id.at != at, *id))?,
            )
        } else {
            None
        };
        self.accepts_deposit(building, at, stand, item)
            .then_some((building, copy))
    }

    /// Recheck the exact fixture, access side, capacity, assortment and
    /// carried copy both when drawing a control and when acting on it.
    pub fn can_put_item(&self, at: StoreyPosition, item: ItemKind) -> bool {
        self.return_target(at, item).is_some()
    }

    pub fn put_item(&mut self, at: StoreyPosition, item: ItemKind) -> bool {
        let Some((building, copy)) = self.return_target(at, item) else {
            return false;
        };
        self.stock.change((building, at), item, 1);
        if let Some(id) = copy {
            self.move_copy(id, Custody::Fixture { building, at });
        }
        self.remove_carried(item);
        true
    }

    fn fixture_owner(&self, at: StoreyPosition) -> Option<Point> {
        self.outdoor_fixture_at(at)
            .map(|court| court.owner())
            .or_else(|| self.active_building_plan().map(|plan| plan.id))
    }

    /// The customer hands the teller a form while the teller takes a roll from the drawer.
    /// Swapping the two units together also works when the drawer is full.
    pub(crate) fn exchange_bank_slip(
        &mut self,
        building: Point,
        drawer: StoreyPosition,
        clerk: StoreyPosition,
        player: bool,
    ) -> bool {
        if player && !self.stock.pocket.contains_key(&ItemKind::DepositSlip) {
            return false;
        }
        if !self
            .stock_from(building, drawer, clerk)
            .is_some_and(|b| b.stacks.iter().any(|s| s.item == ItemKind::CoinRoll))
        {
            return false;
        }
        if player {
            self.remove_carried(ItemKind::DepositSlip);
        }
        self.stock
            .change((building, drawer), ItemKind::CoinRoll, -1);
        self.stock
            .change((building, drawer), ItemKind::DepositSlip, 1);
        true
    }

    pub(crate) fn receive_bank_roll(&mut self) -> bool {
        let n = self.stock.pocket.entry(ItemKind::CoinRoll).or_default();
        let Some(q) = n.checked_add(1) else {
            return false;
        };
        *n = q;
        self.stock.revision = self.stock.revision.wrapping_add(1);
        true
    }

    pub(crate) fn charge_pottery(
        &mut self,
        building: Point,
        at: StoreyPosition,
        kiln: bool,
        player: bool,
    ) -> bool {
        use ItemKind::{Clay, Igniter, Timber, UnfiredMug, WaterMeasure};
        let carried: &[ItemKind] = if kiln {
            &[UnfiredMug]
        } else {
            &[Clay, WaterMeasure]
        };
        if player && !carried.iter().all(|i| self.stock.pocket.contains_key(i)) {
            return false;
        }
        if kiln {
            let Some(shop) = crate::pottery::shop(self.worldgen(), building) else {
                return false;
            };
            let Some(pair) = shop.kiln else { return false };
            let stand = StoreyPosition {
                point: worldgen::regional::PotteryShop::working_side(pair[0]),
                level: shop.level,
            };
            let Some(bin) = self.stock_from(building, at, stand) else {
                return false;
            };
            let in_bin = |item| bin.stacks.iter().any(|s| s.item == item && s.quantity > 0);
            let brought_timber = player && self.stock.pocket.contains_key(&Timber);
            let brought_igniter = player && self.stock.pocket.contains_key(&Igniter);
            if !(brought_timber || in_bin(Timber)) || !(brought_igniter || in_bin(Igniter)) {
                return false;
            }
            if brought_timber {
                self.remove_carried(Timber);
            } else {
                self.stock.change((building, at), Timber, -1);
            }
        }
        if player {
            for &i in carried {
                self.remove_carried(i);
            }
            self.stock.revision = self.stock.revision.wrapping_add(1);
        }
        true
    }

    pub(crate) fn refund_clay_and_water(&mut self) -> bool {
        let items = [ItemKind::Clay, ItemKind::WaterMeasure];
        if items
            .iter()
            .any(|i| self.stock.pocket.get(i) == Some(&u16::MAX))
        {
            return false;
        }
        for i in items {
            self.pocket_unit(i);
        }
        true
    }

    pub(crate) fn pocket_unit(&mut self, item: ItemKind) -> bool {
        let q = self.stock.pocket.entry(item).or_default();
        let Some(next) = q.checked_add(1) else {
            return false;
        };
        *q = next;
        self.stock.revision = self.stock.revision.wrapping_add(1);
        true
    }

    pub(crate) fn remove_carried(&mut self, item: ItemKind) {
        if let Some(q) = self.stock.pocket.get_mut(&item) {
            *q = q.saturating_sub(1);
            if *q == 0 {
                self.stock.pocket.remove(&item);
            }
        }
    }

    pub(crate) fn remove_pocket_qty(&mut self, item: ItemKind, qty: u16) -> u16 {
        let Some(q) = self.stock.pocket.get_mut(&item) else {
            return 0;
        };
        let taken = (*q).min(qty);
        *q -= taken;
        if *q == 0 {
            self.stock.pocket.remove(&item);
        }
        if taken > 0 {
            self.stock.revision = self.stock.revision.wrapping_add(1);
        }
        taken
    }

    pub(crate) fn take_carried_food(&mut self, item: ItemKind) -> bool {
        if !item.is_food() || !self.stock.pocket.contains_key(&item) {
            return false;
        }
        self.remove_carried(item);
        *self.stock.consumed.entry(item).or_default() += 1;
        self.stock.revision = self.stock.revision.wrapping_add(1);
        true
    }

    pub(crate) fn consume_held_meal(&mut self, item: ItemKind) {
        debug_assert!(item.is_food());
        *self.stock.consumed.entry(item).or_default() += 1;
        self.stock.revision = self.stock.revision.wrapping_add(1);
    }

    /// Synchronize a retail purchase (`delta < 0`) or freight replenishment (`delta > 0`) onto a
    /// live ground-floor retail `StockContainer` when `shop_pt` is the currently active building,
    /// bumping `stock.revision` so visible shelves reflect live economy state 1:1.
    pub fn eat_item(&mut self, item: ItemKind) -> bool {
        let active = self.active_protagonist_id();
        if self.stock.meals < u32::MAX && self.take_carried_food(item) {
            self.stock.meals += 1;
            return true;
        }
        if item.is_food() && self.agents.remove_bag_item(active, item, 1) == 1 {
            if let Some(w) = self.agents.get_warm_mut(active) {
                w.meals = w.meals.saturating_add(1);
            }
            self.stock.revision = self.stock.revision.wrapping_add(1);
            return true;
        }
        false
    }
}
#[cfg(test)]
mod tests;
