//! Player-NPC fixture action parity (`AgentId(0)`) and live NPC inspection snapshots.

#![warn(clippy::unwrap_used)]

use crate::agents::{
    AgentId, FLAG_IN_TRANSIT, FLAG_SLEEPING, TrajectorySample, atomic_code, venue_tag,
};
use crate::ai::affordances::AffordanceKind;
use crate::ai::utility::LeisureActivity;
use crate::economy::FacilityRole;
use crate::economy::accounts::AccountId;
use crate::interaction_fx::{InteractionVerb, SkuInteractionEvent};
use crate::needs::{CharacterDrivesPacked, ConditionFlags, DesireTag, NeedsPacked};
use crate::routines::atomic::{ActiveAtomic, AtomicKind, ClothingState, WorkBuffer, atomic_spec};
use crate::stock::ItemKind;
use crate::{Sandbox, WeatherKind, WorldSource};
use serde::{Deserialize, Serialize};
use worldgen::regional::NonGridFixtureKind;
use worldgen::{Point, storeys::StoreyPosition};

/// Compact 1-byte work-role codes shared across `InspectedAgentLiveSnapshot`,
/// `Sandbox::agent_work_role_code`, `FacilityRole::work_role_code`, and client workwear mapping.
pub mod work_role_code {
    pub const NONE: u8 = 0;
    pub const AGRICULTURE_FARM: u8 = 1;
    pub const MANUFACTURING_WORKSHOP: u8 = 2;
    pub const LOGISTICS_FREIGHT: u8 = 3;
    pub const RETAIL_CLERK: u8 = 4;
    pub const KITCHEN_HOSPITALITY: u8 = 5;
    pub const HEALTHCARE_CLINIC: u8 = 6;
    pub const SANITATION_UTILITY: u8 = 7;
    pub const CIVIC_EDUCATION: u8 = 8;
    pub const ENTERTAINMENT_LEISURE: u8 = 9;
    pub const STUDENT: u8 = 10;
    pub const RETIREE: u8 = 11;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlayerFixtureActionKind {
    Toilet,
    Shower,
    Vanity,
    Bed,
    Stove,
    DinerSeat,
    EntertainmentSeat,
    ShopShelf,
    Workstation,
    ClinicTreatment,
    LaundryWash,
    BankPostal,
    LibraryStudy,
    WardrobeChange,
    CleanRestroom,
    RepairUtility,
}

impl PlayerFixtureActionKind {
    pub const ALL: [Self; 16] = [
        Self::Toilet,
        Self::Shower,
        Self::Vanity,
        Self::Bed,
        Self::Stove,
        Self::DinerSeat,
        Self::EntertainmentSeat,
        Self::ShopShelf,
        Self::Workstation,
        Self::ClinicTreatment,
        Self::LaundryWash,
        Self::BankPostal,
        Self::LibraryStudy,
        Self::WardrobeChange,
        Self::CleanRestroom,
        Self::RepairUtility,
    ];

    pub const fn prompt_label(self) -> &'static str {
        match self {
            Self::Toilet => "Use Restroom",
            Self::Shower => "Take Shower",
            Self::Vanity => "Wash Up",
            Self::Bed => "Rest on Bed",
            Self::Stove => "Cook Meal",
            Self::DinerSeat => "Order Meal",
            Self::EntertainmentSeat => "Enjoy Venue",
            Self::ShopShelf => "Buy Goods",
            Self::Workstation => "Clock In Shift",
            Self::ClinicTreatment => "Visit Clinic",
            Self::LaundryWash => "Wash Laundry",
            Self::BankPostal => "Bank / Post",
            Self::LibraryStudy => "Study",
            Self::WardrobeChange => "Change Clothes",
            Self::CleanRestroom => "Clean Restroom",
            Self::RepairUtility => "Repair Utility",
        }
    }

    pub const fn atomic_code(self) -> u8 {
        match self {
            Self::Toilet => atomic_code::USE_TOILET,
            Self::Shower => atomic_code::TAKE_SHOWER,
            Self::Vanity => atomic_code::WASH_HANDS,
            Self::Bed => atomic_code::SLEEP,
            Self::Stove => atomic_code::EAT_MEAL,
            Self::DinerSeat => atomic_code::DINE_OUT,
            Self::EntertainmentSeat => atomic_code::ENTERTAINMENT,
            Self::ShopShelf => atomic_code::SHOP_GROCERIES,
            Self::Workstation => atomic_code::WORK_SHIFT,
            Self::ClinicTreatment => atomic_code::SEEK_MEDICAL,
            Self::LaundryWash => atomic_code::DO_LAUNDRY,
            Self::BankPostal => atomic_code::CIVIC_ERRAND,
            Self::LibraryStudy => atomic_code::VISIT_LIBRARY,
            Self::WardrobeChange => atomic_code::CHANGE_CLOTHES,
            Self::CleanRestroom => atomic_code::CLEAN_RESTROOM,
            Self::RepairUtility => atomic_code::REPAIR_UTILITY,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerUsableFixture {
    pub kind: PlayerFixtureActionKind,
    pub at: StoreyPosition,
    pub building: Point,
    pub label: &'static str,
    pub cost_cents: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerFixtureActionOutcome {
    pub kind: PlayerFixtureActionKind,
    pub at: StoreyPosition,
    pub accepted: bool,
    pub cost_cents: i64,
    pub earned_cents: i64,
    pub summary: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InspectedAgentLiveSnapshot {
    pub agent_id: AgentId,
    pub stable_id: u64,
    pub display_name: String,
    pub role_label: String,
    pub position: StoreyPosition,
    pub goal_point: Point,
    pub home_point: Option<Point>,
    pub workplace_point: Option<Point>,
    pub third_place_point: Option<Point>,
    pub needs: NeedsPacked,
    pub drives: CharacterDrivesPacked,
    pub current_atomic: u8,
    pub current_atomic_label: &'static str,
    pub current_desire: u8,
    pub current_desire_label: &'static str,
    pub stage_label: &'static str,
    pub sleeping: bool,
    pub in_transit: bool,
    pub carrying: Option<ItemKind>,
    pub wallet_cents: i64,
    pub household_cents: i64,
    pub pantry_food_units: u32,
    pub bath_toiletry_units: u32,
    pub work_shifts_completed: u32,
    pub trajectory_24h: Vec<TrajectorySample>,
    #[serde(default)]
    pub occupation_label: String,
    #[serde(default)]
    pub sector_label: String,
    #[serde(default)]
    pub wage_cents_per_hour: i64,
    #[serde(default)]
    pub conditions: ConditionFlags,
    #[serde(default)]
    pub stress: u8,
    #[serde(default)]
    pub apparel_wear_01: f32,
    #[serde(default)]
    pub has_winter_coat: bool,
    #[serde(default)]
    pub has_rain_gear: bool,
    #[serde(default)]
    pub work_role_code: u8,
}

const RETAIL_PRIORITY_ITEMS: [ItemKind; 26] = [
    ItemKind::Bread,
    ItemKind::Milk,
    ItemKind::Apple,
    ItemKind::Egg,
    ItemKind::SaladGreens,
    ItemKind::Soap,
    ItemKind::BlankPaper,
    ItemKind::Bandage,
    ItemKind::Tea,
    ItemKind::ConvenienceSandwich,
    ItemKind::FishFillet,
    ItemKind::PastaPack,
    ItemKind::CraftSoda,
    ItemKind::PastryBox,
    ItemKind::OliveOil,
    ItemKind::ColdMedicine,
    ItemKind::Shampoo,
    ItemKind::Detergent,
    ItemKind::WinterCoat,
    ItemKind::RainBoots,
    ItemKind::Umbrella,
    ItemKind::BedLinens,
    ItemKind::LightBulb,
    ItemKind::BatteryPack,
    ItemKind::CastIronPan,
    ItemKind::CutFlowers,
];

const HOME_COOK_ITEMS: [ItemKind; 15] = [
    ItemKind::PreparedBreakfast,
    ItemKind::Bread,
    ItemKind::Meat,
    ItemKind::Ham,
    ItemKind::Bacon,
    ItemKind::Egg,
    ItemKind::SaladGreens,
    ItemKind::Apple,
    ItemKind::Milk,
    ItemKind::Beans,
    ItemKind::ConvenienceSandwich,
    ItemKind::FishFillet,
    ItemKind::PastaPack,
    ItemKind::PastryBox,
    ItemKind::OliveOil,
];

fn map_affordance_to_player_fixture(
    kind: AffordanceKind,
    building_role: Option<FacilityRole>,
) -> Option<PlayerFixtureActionKind> {
    Some(match kind {
        AffordanceKind::Toilet => PlayerFixtureActionKind::Toilet,
        AffordanceKind::Shower => PlayerFixtureActionKind::Shower,
        AffordanceKind::Vanity => PlayerFixtureActionKind::Vanity,
        AffordanceKind::Bed => match building_role {
            Some(FacilityRole::Clinic) => PlayerFixtureActionKind::ClinicTreatment,
            _ => PlayerFixtureActionKind::Bed,
        },
        AffordanceKind::ClinicBed => PlayerFixtureActionKind::ClinicTreatment,
        AffordanceKind::LaundryMachine => PlayerFixtureActionKind::LaundryWash,
        AffordanceKind::BankCounter | AffordanceKind::PostalCounter => {
            PlayerFixtureActionKind::BankPostal
        }
        AffordanceKind::LibraryDesk | AffordanceKind::SchoolDesk | AffordanceKind::LibraryPress => {
            PlayerFixtureActionKind::LibraryStudy
        }
        AffordanceKind::ApparelRack => PlayerFixtureActionKind::WardrobeChange,
        AffordanceKind::SanitationStation => PlayerFixtureActionKind::CleanRestroom,
        AffordanceKind::UtilityPanel => PlayerFixtureActionKind::RepairUtility,
        AffordanceKind::Stove
        | AffordanceKind::Fridge
        | AffordanceKind::CoffeeMachine
        | AffordanceKind::Toaster
        | AffordanceKind::HeatSource => PlayerFixtureActionKind::Stove,
        AffordanceKind::RestaurantTable | AffordanceKind::CafeTable => {
            PlayerFixtureActionKind::DinerSeat
        }
        AffordanceKind::DiningChair => match building_role {
            Some(FacilityRole::Diner | FacilityRole::Cafe) => PlayerFixtureActionKind::DinerSeat,
            _ => PlayerFixtureActionKind::Stove,
        },
        AffordanceKind::Bookcase | AffordanceKind::BookshopShelf => match building_role {
            Some(FacilityRole::Library | FacilityRole::School) => {
                PlayerFixtureActionKind::LibraryStudy
            }
            _ => PlayerFixtureActionKind::EntertainmentSeat,
        },
        AffordanceKind::EntertainmentSeat
        | AffordanceKind::CinemaSeat
        | AffordanceKind::ArcadeCabinet
        | AffordanceKind::KaraokeStage
        | AffordanceKind::BarCounter
        | AffordanceKind::PartyFloor
        | AffordanceKind::GymEquipment
        | AffordanceKind::SportsCourt
        | AffordanceKind::ParkBench
        | AffordanceKind::QuietLounge
        | AffordanceKind::StageSeat => PlayerFixtureActionKind::EntertainmentSeat,
        AffordanceKind::RetailShelf | AffordanceKind::ToiletryShelf => match building_role {
            Some(FacilityRole::ClothingShop) => PlayerFixtureActionKind::WardrobeChange,
            _ => PlayerFixtureActionKind::ShopShelf,
        },
        AffordanceKind::Workstation
        | AffordanceKind::DeskChair
        | AffordanceKind::Kiln
        | AffordanceKind::PotteryWheel
        | AffordanceKind::StockroomPallet
        | AffordanceKind::LoadingDock => match building_role {
            Some(FacilityRole::Clinic) => PlayerFixtureActionKind::ClinicTreatment,
            Some(FacilityRole::CivicBankPost) => PlayerFixtureActionKind::BankPostal,
            Some(FacilityRole::Library | FacilityRole::School) => {
                PlayerFixtureActionKind::LibraryStudy
            }
            Some(FacilityRole::UtilityPlant) => PlayerFixtureActionKind::RepairUtility,
            Some(FacilityRole::SanitationDepot) => PlayerFixtureActionKind::CleanRestroom,
            Some(FacilityRole::Laundromat) => PlayerFixtureActionKind::LaundryWash,
            _ => PlayerFixtureActionKind::Workstation,
        },
        _ => return None,
    })
}

fn map_non_grid_fixture_to_player(
    kind: NonGridFixtureKind,
    building_role: Option<FacilityRole>,
) -> PlayerFixtureActionKind {
    match kind {
        NonGridFixtureKind::Toilet => PlayerFixtureActionKind::Toilet,
        NonGridFixtureKind::Shower => PlayerFixtureActionKind::Shower,
        NonGridFixtureKind::Vanity => PlayerFixtureActionKind::Vanity,
        NonGridFixtureKind::Bed => match building_role {
            Some(FacilityRole::Clinic) => PlayerFixtureActionKind::ClinicTreatment,
            _ => PlayerFixtureActionKind::Bed,
        },
        NonGridFixtureKind::Stove | NonGridFixtureKind::Fridge => PlayerFixtureActionKind::Stove,
        NonGridFixtureKind::DiningSeat => match building_role {
            Some(FacilityRole::Diner | FacilityRole::Cafe) => PlayerFixtureActionKind::DinerSeat,
            _ => PlayerFixtureActionKind::Stove,
        },
        NonGridFixtureKind::Workstation => match building_role {
            Some(FacilityRole::Clinic) => PlayerFixtureActionKind::ClinicTreatment,
            Some(FacilityRole::Laundromat) => PlayerFixtureActionKind::LaundryWash,
            Some(FacilityRole::CivicBankPost) => PlayerFixtureActionKind::BankPostal,
            Some(FacilityRole::Library | FacilityRole::School) => {
                PlayerFixtureActionKind::LibraryStudy
            }
            Some(FacilityRole::SanitationDepot) => PlayerFixtureActionKind::CleanRestroom,
            Some(FacilityRole::UtilityPlant) => PlayerFixtureActionKind::RepairUtility,
            _ => PlayerFixtureActionKind::Workstation,
        },
        NonGridFixtureKind::RetailShelf => match building_role {
            Some(FacilityRole::ClothingShop) => PlayerFixtureActionKind::WardrobeChange,
            _ => PlayerFixtureActionKind::ShopShelf,
        },
        NonGridFixtureKind::BookshopShelf => match building_role {
            Some(FacilityRole::Library | FacilityRole::School) => {
                PlayerFixtureActionKind::LibraryStudy
            }
            _ => PlayerFixtureActionKind::EntertainmentSeat,
        },
        NonGridFixtureKind::EntertainmentSeat
        | NonGridFixtureKind::ArcadeCabinet
        | NonGridFixtureKind::StageSeat => PlayerFixtureActionKind::EntertainmentSeat,
    }
}

fn default_fixture_cost_cents(kind: PlayerFixtureActionKind, role: Option<FacilityRole>) -> i64 {
    match kind {
        PlayerFixtureActionKind::DinerSeat => match role {
            Some(FacilityRole::Cafe) => 450,
            _ => 850,
        },
        PlayerFixtureActionKind::EntertainmentSeat => match role {
            Some(FacilityRole::PublicRestroom | FacilityRole::Library) => 0,
            Some(FacilityRole::Cafe) => 350,
            _ => 600,
        },
        PlayerFixtureActionKind::ShopShelf => 250,
        PlayerFixtureActionKind::ClinicTreatment => 1_200,
        PlayerFixtureActionKind::LaundryWash => match role {
            Some(FacilityRole::Laundromat) => 300,
            _ => 0,
        },
        PlayerFixtureActionKind::WardrobeChange => match role {
            Some(FacilityRole::ClothingShop) => 2_200,
            _ => 0,
        },
        _ => 0,
    }
}

impl Sandbox {
    /// Discover a player-usable fixture (`Toilet`, `Shower`, `Vanity`, `Bed`, `Stove`,
    /// `DinerSeat`, `EntertainmentSeat`, `ShopShelf`, `Workstation`) at `point` or any
    /// orthogonally adjacent tile on the player's current storey (`self.player_level()`).
    pub fn player_usable_fixture_at(&self, point: Point) -> Option<PlayerUsableFixture> {
        self.player_usable_fixture_at_storey(StoreyPosition {
            point,
            level: self.player_level,
        })
    }

    /// Discover a player-usable fixture at `at` or any orthogonally adjacent tile on `at.level`.
    pub fn player_usable_fixture_at_storey(
        &self,
        at: StoreyPosition,
    ) -> Option<PlayerUsableFixture> {
        let probes = [
            at,
            StoreyPosition {
                point: Point::new(at.point.x + 1, at.point.y),
                level: at.level,
            },
            StoreyPosition {
                point: Point::new(at.point.x - 1, at.point.y),
                level: at.level,
            },
            StoreyPosition {
                point: Point::new(at.point.x, at.point.y + 1),
                level: at.level,
            },
            StoreyPosition {
                point: Point::new(at.point.x, at.point.y - 1),
                level: at.level,
            },
        ];

        // 1. Check live indexed Smart Object affordances first (covers homes, venues, and non-grid).
        let candidate_kinds = [
            AffordanceKind::Toilet,
            AffordanceKind::Shower,
            AffordanceKind::Vanity,
            AffordanceKind::Bed,
            AffordanceKind::Stove,
            AffordanceKind::Fridge,
            AffordanceKind::CoffeeMachine,
            AffordanceKind::Toaster,
            AffordanceKind::RestaurantTable,
            AffordanceKind::CafeTable,
            AffordanceKind::DiningChair,
            AffordanceKind::EntertainmentSeat,
            AffordanceKind::CinemaSeat,
            AffordanceKind::ArcadeCabinet,
            AffordanceKind::KaraokeStage,
            AffordanceKind::BarCounter,
            AffordanceKind::PartyFloor,
            AffordanceKind::GymEquipment,
            AffordanceKind::SportsCourt,
            AffordanceKind::ParkBench,
            AffordanceKind::BookshopShelf,
            AffordanceKind::Bookcase,
            AffordanceKind::StageSeat,
            AffordanceKind::RetailShelf,
            AffordanceKind::ToiletryShelf,
            AffordanceKind::Workstation,
            AffordanceKind::DeskChair,
            AffordanceKind::ClinicBed,
            AffordanceKind::LaundryMachine,
            AffordanceKind::BankCounter,
            AffordanceKind::PostalCounter,
            AffordanceKind::LibraryDesk,
            AffordanceKind::SchoolDesk,
            AffordanceKind::ApparelRack,
            AffordanceKind::SanitationStation,
            AffordanceKind::UtilityPanel,
            AffordanceKind::QuietLounge,
            AffordanceKind::HeatSource,
        ];
        let mut best: Option<(u32, PlayerUsableFixture)> = None;
        for kind in candidate_kinds {
            if let Some(aff) = self.ai_state.affordances.find_nearest(kind, at, None) {
                let dist = aff
                    .at
                    .point
                    .x
                    .abs_diff(at.point.x)
                    .saturating_add(aff.at.point.y.abs_diff(at.point.y));
                if aff.at.level == at.level && dist <= 1 {
                    let role = self.routines.facility_roles.get(&aff.building).copied();
                    if let Some(pkind) = map_affordance_to_player_fixture(aff.kind, role) {
                        let cost = if pkind == PlayerFixtureActionKind::ShopShelf {
                            self.cheapest_stocked_retail_price(aff.building)
                                .unwrap_or_else(|| default_fixture_cost_cents(pkind, role))
                        } else {
                            default_fixture_cost_cents(pkind, role)
                        };
                        let cand = PlayerUsableFixture {
                            kind: pkind,
                            at: aff.at,
                            building: aff.building,
                            label: pkind.prompt_label(),
                            cost_cents: cost,
                        };
                        if best.is_none_or(|(bd, _)| dist < bd) {
                            best = Some((dist, cand));
                        }
                    }
                }
            }
        }
        if let Some((_, found)) = best {
            return Some(found);
        }

        // 2. Direct worldgen query for unindexed non-grid interiors or legacy ground fixtures.
        if let WorldSource::Region(region) = self.worldgen() {
            if region.features().non_grid_towns {
                for probe in probes {
                    if let Some(b) = region.non_grid_building_at_door_or_interior(probe.point)
                        && let Some(fixtures) = region.non_grid_interior_fixtures(b.id)
                    {
                        let role = self.routines.facility_roles.get(&b.door_world).copied();
                        for anchor in &fixtures.anchors {
                            let dist = anchor
                                .point
                                .x
                                .abs_diff(at.point.x)
                                .saturating_add(anchor.point.y.abs_diff(at.point.y));
                            if anchor.level == at.level && dist <= 1 {
                                let pkind = map_non_grid_fixture_to_player(anchor.kind, role);
                                return Some(PlayerUsableFixture {
                                    kind: pkind,
                                    at: StoreyPosition {
                                        point: anchor.point,
                                        level: anchor.level,
                                    },
                                    building: b.door_world,
                                    label: pkind.prompt_label(),
                                    cost_cents: default_fixture_cost_cents(pkind, role),
                                });
                            }
                        }
                    }
                }
            }
            if at.level == 0 {
                for probe in probes {
                    if let Some(bid) = self.effective_building_id_at(probe.point)
                        && let Some(plan) = region
                            .buildings_in_chunk(bid.chunk())
                            .into_iter()
                            .find(|p| p.id == bid)
                    {
                        let role = self.routines.facility_roles.get(&bid).copied();
                        for slot in region.building_fixtures(&plan) {
                            let dist = slot
                                .point
                                .x
                                .abs_diff(at.point.x)
                                .saturating_add(slot.point.y.abs_diff(at.point.y));
                            if dist <= 1
                                && let Some(ak) = AffordanceKind::from_fixture(slot.kind)
                                && let Some(pkind) = map_affordance_to_player_fixture(ak, role)
                            {
                                return Some(PlayerUsableFixture {
                                    kind: pkind,
                                    at: StoreyPosition {
                                        point: slot.point,
                                        level: 0,
                                    },
                                    building: bid,
                                    label: pkind.prompt_label(),
                                    cost_cents: default_fixture_cost_cents(pkind, role),
                                });
                            }
                        }
                    }
                }
            }
        }

        // 3. Fallback to registered economy facility role when standing at a venue entrance.
        for probe in probes {
            if let Some(&role) = self.routines.facility_roles.get(&probe.point) {
                let pkind = match role {
                    FacilityRole::Grocery => PlayerFixtureActionKind::ShopShelf,
                    FacilityRole::ClothingShop => PlayerFixtureActionKind::WardrobeChange,
                    FacilityRole::Laundromat => PlayerFixtureActionKind::LaundryWash,
                    FacilityRole::Diner | FacilityRole::Cafe => PlayerFixtureActionKind::DinerSeat,
                    FacilityRole::Entertainment => PlayerFixtureActionKind::EntertainmentSeat,
                    FacilityRole::PublicRestroom => PlayerFixtureActionKind::Toilet,
                    FacilityRole::Clinic => PlayerFixtureActionKind::ClinicTreatment,
                    FacilityRole::Library | FacilityRole::School => {
                        PlayerFixtureActionKind::LibraryStudy
                    }
                    FacilityRole::CivicBankPost => PlayerFixtureActionKind::BankPostal,
                    FacilityRole::SanitationDepot => PlayerFixtureActionKind::CleanRestroom,
                    FacilityRole::UtilityPlant => PlayerFixtureActionKind::RepairUtility,
                    FacilityRole::Farm
                    | FacilityRole::Mill
                    | FacilityRole::Bakery
                    | FacilityRole::Dairy
                    | FacilityRole::SoapPaperWorks
                    | FacilityRole::TextileApparelWorks
                    | FacilityRole::Factory
                    | FacilityRole::Warehouse => PlayerFixtureActionKind::Workstation,
                };
                return Some(PlayerUsableFixture {
                    kind: pkind,
                    at: probe,
                    building: probe.point,
                    label: pkind.prompt_label(),
                    cost_cents: default_fixture_cost_cents(pkind, Some(role)),
                });
            }
        }
        None
    }

    fn cheapest_stocked_retail_price(&self, shop: Point) -> Option<i64> {
        RETAIL_PRIORITY_ITEMS
            .iter()
            .filter(|&&item| self.economy.spoilage.site_qty(shop, item) > 0)
            .map(|&item| self.economy.prices.price_cents(shop, item))
            .min()
    }

    /// Currently active fixture action for the active protagonist, if any.
    pub fn player_active_fixture_action(&self) -> Option<PlayerFixtureActionKind> {
        let active = self.active_protagonist_id;
        self.routines
            .agents
            .get(&active)
            .and_then(|s| s.active_player_fixture)
    }

    /// Execute a grounded fixture action for the active protagonist (delegates directly to
    /// [`Self::start_fixture_action`] for 1:1 protagonist==NPC technical parity).
    pub fn start_player_fixture_action(
        &mut self,
        fixture: PlayerUsableFixture,
    ) -> PlayerFixtureActionOutcome {
        let active = self.active_protagonist_id;
        self.start_fixture_action(active, fixture)
    }

    /// Unified 16-fixture executor shared identically by BOTH the active protagonist and all
    /// autonomous NPCs (using unified `economy_agent_id`, `AccountId::for_agent`, unified bag
    /// custody, and emitting `SkuInteractionEvent` to `interaction_fx`).
    pub fn start_fixture_action(
        &mut self,
        agent: AgentId,
        fixture: PlayerUsableFixture,
    ) -> PlayerFixtureActionOutcome {
        let is_protag = self.is_active_protagonist(agent);
        if is_protag {
            self.ensure_player_agent();
        } else if !self.agents.is_alive(agent) {
            return PlayerFixtureActionOutcome {
                kind: fixture.kind,
                at: fixture.at,
                accepted: false,
                cost_cents: 0,
                earned_cents: 0,
                summary: "Actor is not alive".to_string(),
            };
        }
        let econ_sid = self.economy_agent_id(agent);
        let payer_account = AccountId::for_agent(econ_sid);
        if econ_sid == 0 {
            self.economy.ensure_player_account(25_000);
        } else {
            self.ensure_agent_wallet(econ_sid, 2_000);
        }
        let now = self.inhabitant_tick();
        let mut needs = self.agents.needs_of(agent);
        let mut drives = self.agents.drives_of(agent);
        let _ = self.abort_agent_atomic(agent, true);

        let mut accepted = true;
        let mut cost_cents = 0i64;
        let mut earned_cents = 0i64;
        let summary: String;
        let mut atomic_kind = AtomicKind::UseToilet;
        let mut atomic_u8 = fixture.kind.atomic_code();
        let mut desire = DesireTag::Rest;
        let mut vtag = venue_tag::HOME;
        let mut fx_verb = InteractionVerb::EquipUse;
        let mut fx_item: Option<ItemKind> = None;

        match fixture.kind {
            PlayerFixtureActionKind::Toilet => {
                let res = self.consume_toiletry_supply(fixture.building, false);
                drives.apply_restroom_relief();
                needs.hygiene = needs.hygiene.saturating_add(4).min(100);
                needs.stress = needs.stress.saturating_sub(6);
                atomic_kind = AtomicKind::UseToilet;
                desire = DesireTag::Restroom;
                vtag = venue_tag::RESTROOM;
                fx_verb = InteractionVerb::Wash;
                fx_item = Some(ItemKind::BlankPaper);
                let st = self.routines.agents.entry(agent).or_default();
                st.toiletry_uses = st.toiletry_uses.saturating_add(1);
                summary = if res.stocked {
                    "Used restroom".to_string()
                } else {
                    "Used restroom (low supplies)".to_string()
                };
            }
            PlayerFixtureActionKind::Shower => {
                if !self.building_has_water(fixture.building) {
                    accepted = false;
                    summary = "No running water for shower".to_string();
                } else {
                    let _ = self.consume_toiletry_supply(fixture.building, true);
                    drives.apply_shower_comfort(25);
                    needs.hygiene = needs.hygiene.saturating_add(35).min(100);
                    needs.stress = needs.stress.saturating_sub(10);
                    needs.morale = needs.morale.saturating_add(6).min(100);
                    atomic_kind = AtomicKind::TakeShower;
                    desire = DesireTag::Wash;
                    vtag = venue_tag::RESTROOM;
                    fx_verb = InteractionVerb::Wash;
                    fx_item = Some(ItemKind::Shampoo);
                    let st = self.routines.agents.entry(agent).or_default();
                    st.toiletry_uses = st.toiletry_uses.saturating_add(1);
                    summary = "Took a warm shower".to_string();
                }
            }
            PlayerFixtureActionKind::Vanity => {
                if !self.building_has_water(fixture.building) {
                    accepted = false;
                    summary = "No running water at sink".to_string();
                } else {
                    let _ = self.consume_toiletry_supply(fixture.building, false);
                    drives.apply_wash_hands();
                    needs.hygiene = needs.hygiene.saturating_add(16).min(100);
                    needs.thirst = needs.thirst.saturating_sub(25);
                    drives.record_drink_intake(10);
                    atomic_kind = AtomicKind::BrushTeeth;
                    atomic_u8 = atomic_code::WASH_HANDS;
                    desire = DesireTag::Wash;
                    vtag = venue_tag::RESTROOM;
                    fx_verb = InteractionVerb::Wash;
                    fx_item = Some(ItemKind::Soap);
                    let st = self.routines.agents.entry(agent).or_default();
                    st.toiletry_uses = st.toiletry_uses.saturating_add(1);
                    summary = "Washed hands and drank water".to_string();
                }
            }
            PlayerFixtureActionKind::Bed => {
                let _ = self.rest_on_bed_for(agent, fixture.at.point);
                needs.fatigue = needs.fatigue.saturating_sub(30);
                needs.stress = needs.stress.saturating_sub(8);
                drives.record_sleep_recovery(30);
                atomic_kind = AtomicKind::Sleep;
                desire = DesireTag::Rest;
                vtag = venue_tag::HOME;
                fx_verb = InteractionVerb::EquipUse;
                fx_item = Some(ItemKind::BedLinens);
                if let Some(km) = self.agents.get_kinematic_mut(agent) {
                    km.flags |= FLAG_SLEEPING;
                }
                let st = self.routines.agents.entry(agent).or_default();
                st.sleeping = true;
                summary = "Rested on bed".to_string();
            }
            PlayerFixtureActionKind::Stove => {
                let mut consumed_food = None;
                for item in HOME_COOK_ITEMS {
                    if self
                        .economy
                        .spoilage
                        .consume_from_site(fixture.building, item, 1)
                        > 0
                    {
                        consumed_food = Some(item);
                        break;
                    }
                    if self.remove_agent_bag_item(agent, item, 1) > 0 {
                        consumed_food = Some(item);
                        break;
                    }
                }
                if let Some(food) = consumed_food {
                    self.economy
                        .waste
                        .deposit_waste(fixture.at, fixture.building, 1);
                    needs.hunger = needs.hunger.saturating_sub(35);
                    needs.thirst = needs.thirst.saturating_sub(10);
                    needs.morale = needs.morale.saturating_add(5).min(100);
                    if let Some(w) = self.agents.get_warm_mut(agent) {
                        w.meals = w.meals.saturating_add(1);
                    }
                    atomic_kind = AtomicKind::EatMeal;
                    desire = DesireTag::Eat;
                    vtag = venue_tag::HOME;
                    fx_verb = InteractionVerb::Cook;
                    fx_item = Some(food);
                    summary = format!("Prepared and ate {}", food.label());
                } else {
                    accepted = false;
                    summary = "No food available in pantry or bag".to_string();
                }
            }
            PlayerFixtureActionKind::DinerSeat => {
                match self.record_dining_visit(fixture.building, econ_sid, 2) {
                    Ok(paid) => {
                        cost_cents = paid;
                        needs.hunger = needs.hunger.saturating_sub(42);
                        needs.thirst = needs.thirst.saturating_sub(18);
                        needs.morale = needs.morale.saturating_add(8).min(100);
                        needs.stress = needs.stress.saturating_sub(6);
                        drives.apply_social(10);
                        drives.apply_entertainment(8, 5);
                        if let Some(w) = self.agents.get_warm_mut(agent) {
                            w.meals = w.meals.saturating_add(1);
                        }
                        atomic_kind = AtomicKind::LeisureActivity(LeisureActivity::Restaurants);
                        atomic_u8 = atomic_code::DINE_OUT;
                        desire = DesireTag::DineOut;
                        vtag = venue_tag::DINER;
                        fx_verb = InteractionVerb::ConsumeEat;
                        fx_item = Some(ItemKind::PreparedBreakfast);
                        summary = format!("Ordered meal (${:.2})", paid as f64 / 100.0);
                    }
                    Err(_) => {
                        accepted = false;
                        summary = "Diner unavailable or insufficient funds".to_string();
                    }
                }
            }
            PlayerFixtureActionKind::EntertainmentSeat => {
                let fee = fixture.cost_cents.max(0);
                match self.record_entertainment_visit(fixture.building, econ_sid, fee) {
                    Ok(paid) => {
                        cost_cents = paid;
                        drives.apply_entertainment(28, 12);
                        drives.apply_social(16);
                        needs.morale = needs.morale.saturating_add(10).min(100);
                        needs.stress = needs.stress.saturating_sub(12);
                        atomic_kind = AtomicKind::LeisureActivity(LeisureActivity::Gaming);
                        atomic_u8 = atomic_code::ENTERTAINMENT;
                        desire = DesireTag::Entertainment;
                        vtag = venue_tag::ENTERTAINMENT;
                        fx_verb = InteractionVerb::EquipUse;
                        fx_item = Some(ItemKind::GamingHandheld);
                        let st = self.routines.agents.entry(agent).or_default();
                        st.entertainment_visits = st.entertainment_visits.saturating_add(1);
                        summary = if paid > 0 {
                            format!("Enjoyed venue (${:.2})", paid as f64 / 100.0)
                        } else {
                            "Enjoyed public venue".to_string()
                        };
                    }
                    Err(_) => {
                        accepted = false;
                        summary = "Insufficient funds for venue admission".to_string();
                    }
                }
            }
            PlayerFixtureActionKind::ShopShelf => {
                let chosen = RETAIL_PRIORITY_ITEMS
                    .iter()
                    .copied()
                    .find(|&item| self.economy.spoilage.site_qty(fixture.building, item) > 0);
                if let Some(item) = chosen {
                    match self.purchase_retail_item_for_agent(fixture.building, econ_sid, item, 1) {
                        Ok(paid) => {
                            cost_cents = paid;
                            if is_protag {
                                self.sync_pocket_from_protagonist_bag();
                            }
                            if let Some(w) = self.agents.get_warm_mut(agent) {
                                w.set_carrying(Some(item));
                            }
                            let is_toiletry = matches!(
                                item,
                                ItemKind::Soap
                                    | ItemKind::BlankPaper
                                    | ItemKind::Shampoo
                                    | ItemKind::Detergent
                            );
                            atomic_kind = AtomicKind::LeisureActivity(LeisureActivity::Shopping);
                            atomic_u8 = if is_toiletry {
                                atomic_code::SHOP_TOILETRIES
                            } else {
                                atomic_code::SHOP_GROCERIES
                            };
                            desire = if is_toiletry {
                                DesireTag::ShopToiletry
                            } else {
                                DesireTag::ShopFood
                            };
                            vtag = venue_tag::SHOP;
                            fx_verb = InteractionVerb::Purchase;
                            fx_item = Some(item);
                            summary =
                                format!("Bought {} (${:.2})", item.label(), paid as f64 / 100.0);
                        }
                        Err(_) => {
                            accepted = false;
                            summary = "Could not complete purchase (funds or stock)".to_string();
                        }
                    }
                } else {
                    accepted = false;
                    summary = "Shelf is currently out of stock".to_string();
                }
            }
            PlayerFixtureActionKind::Workstation => {
                let role = self
                    .routines
                    .facility_roles
                    .get(&fixture.building)
                    .copied()
                    .unwrap_or(FacilityRole::Factory);
                match self.pay_work_shift_wage(fixture.building, econ_sid, 2.0, role) {
                    Ok(wage) => {
                        earned_cents = wage;
                        needs.fatigue = needs.fatigue.saturating_add(12).min(100);
                        needs.stress = needs.stress.saturating_add(4).min(100);
                        if let Some(w) = self.agents.get_warm_mut(agent) {
                            w.jobs = w.jobs.saturating_add(1);
                        }
                        atomic_kind = AtomicKind::WorkShift;
                        atomic_u8 = atomic_code::WORK_SHIFT;
                        desire = DesireTag::Work;
                        vtag = venue_tag::WORKPLACE;
                        fx_verb = InteractionVerb::WorkTool;
                        fx_item = Some(ItemKind::Wrench);
                        let st = self.routines.agents.entry(agent).or_default();
                        st.work_shifts_completed = st.work_shifts_completed.saturating_add(1);
                        st.workday_blocks_completed = st.workday_blocks_completed.saturating_add(1);
                        summary = format!("Completed work shift (+${:.2})", wage as f64 / 100.0);
                    }
                    Err(_) => {
                        accepted = false;
                        summary = "Workplace payroll unavailable".to_string();
                    }
                }
            }
            PlayerFixtureActionKind::ClinicTreatment => {
                match self.treat_clinic_patient_for_agent(fixture.building, econ_sid) {
                    Ok(res) => {
                        cost_cents = res.copay_cents;
                        needs = self.agents.needs_of(agent);
                        let mut conds = self.agents.conditions_of(agent);
                        if conds.any_medical() {
                            let _ = needs.apply_medical_treatment(&mut conds);
                            self.agents.set_conditions(agent, conds);
                        }
                        atomic_kind = AtomicKind::TreatInjury;
                        atomic_u8 = atomic_code::SEEK_MEDICAL;
                        desire = DesireTag::SeekMedical;
                        vtag = venue_tag::CLINIC;
                        fx_verb = InteractionVerb::Treat;
                        fx_item = Some(res.stock_consumed.unwrap_or(ItemKind::ColdMedicine));
                        let st = self.routines.agents.entry(agent).or_default();
                        st.clinic_visits_completed = st.clinic_visits_completed.saturating_add(1);
                        summary = format!(
                            "Received clinic care (health {}, ${:.2})",
                            needs.health,
                            cost_cents as f64 / 100.0
                        );
                    }
                    Err(_) => {
                        let mut conds = self.agents.conditions_of(agent);
                        let healed = needs.apply_medical_treatment(&mut conds);
                        self.agents.set_conditions(agent, conds);
                        atomic_kind = AtomicKind::TreatInjury;
                        atomic_u8 = atomic_code::SEEK_MEDICAL;
                        desire = DesireTag::SeekMedical;
                        vtag = venue_tag::CLINIC;
                        fx_verb = InteractionVerb::Treat;
                        fx_item = Some(ItemKind::Bandage);
                        summary = if healed > 0 {
                            format!("Applied first aid (+{healed} health)")
                        } else {
                            "Checked in at clinic".to_string()
                        };
                    }
                }
            }
            PlayerFixtureActionKind::LaundryWash => {
                use crate::laundry::ResidentLaundryOutcome;
                let role = self.routines.facility_roles.get(&fixture.building).copied();
                if role == Some(FacilityRole::Laundromat) && fixture.cost_cents > 0 {
                    let fee = fixture.cost_cents;
                    if self
                        .economy
                        .accounts
                        .transfer(payer_account, AccountId::Business(fixture.building), fee)
                        .is_ok()
                    {
                        cost_cents = fee;
                    }
                }
                match self.wash_resident_garment(agent, fixture.building) {
                    ResidentLaundryOutcome::NoWater => {
                        accepted = false;
                        summary = "No running water for laundry".to_string();
                    }
                    ResidentLaundryOutcome::Washed { hygiene_gain, .. } => {
                        needs = self.agents.needs_of(agent);
                        drives.set_flag(CharacterDrivesPacked::DRIVE_FLAG_LAUNDRY_NEEDED, false);
                        atomic_kind = AtomicKind::ChangeClothes;
                        atomic_u8 = atomic_code::DO_LAUNDRY;
                        desire = DesireTag::DoLaundry;
                        vtag = if role == Some(FacilityRole::Laundromat) {
                            venue_tag::SHOP
                        } else {
                            venue_tag::HOME
                        };
                        fx_verb = InteractionVerb::Wash;
                        fx_item = Some(ItemKind::Detergent);
                        let st = self.routines.agents.entry(agent).or_default();
                        st.laundry_washes_completed = st.laundry_washes_completed.saturating_add(1);
                        summary = format!("Washed clothes (+{hygiene_gain} hygiene)");
                    }
                    ResidentLaundryOutcome::NotSoiled | ResidentLaundryOutcome::UnknownAgent => {
                        let mut apparel = self.agents.apparel_of(agent);
                        apparel.wash_clean(now);
                        self.agents.set_apparel(agent, apparel);
                        needs.hygiene = needs.hygiene.saturating_add(4).min(100);
                        needs.morale = needs.morale.saturating_add(3).min(100);
                        drives.set_flag(CharacterDrivesPacked::DRIVE_FLAG_LAUNDRY_NEEDED, false);
                        atomic_kind = AtomicKind::ChangeClothes;
                        atomic_u8 = atomic_code::DO_LAUNDRY;
                        desire = DesireTag::DoLaundry;
                        vtag = venue_tag::HOME;
                        fx_verb = InteractionVerb::Wash;
                        fx_item = Some(ItemKind::Detergent);
                        let st = self.routines.agents.entry(agent).or_default();
                        st.laundry_washes_completed = st.laundry_washes_completed.saturating_add(1);
                        summary = "Refreshed laundry".to_string();
                    }
                }
            }
            PlayerFixtureActionKind::BankPostal => {
                needs.stress = needs.stress.saturating_sub(6);
                needs.morale = needs.morale.saturating_add(4).min(100);
                drives.apply_social(6);
                atomic_kind = AtomicKind::LeisureActivity(LeisureActivity::Reading);
                atomic_u8 = atomic_code::CIVIC_ERRAND;
                desire = DesireTag::CivicErrand;
                vtag = venue_tag::CIVIC_PARK;
                fx_verb = InteractionVerb::ReadFlip;
                fx_item = Some(ItemKind::DepositSlip);
                summary = "Completed bank & postal errand".to_string();
            }
            PlayerFixtureActionKind::LibraryStudy => {
                needs.stress = needs.stress.saturating_sub(14);
                needs.morale = needs.morale.saturating_add(8).min(100);
                drives.apply_entertainment(16, 10);
                drives.apply_social(6);
                atomic_kind = AtomicKind::LeisureActivity(LeisureActivity::Reading);
                atomic_u8 = atomic_code::VISIT_LIBRARY;
                desire = DesireTag::VisitLibrary;
                vtag = venue_tag::CIVIC_PARK;
                fx_verb = InteractionVerb::ReadFlip;
                fx_item = Some(ItemKind::ReferenceBook);
                summary = "Studied quietly at library".to_string();
            }
            PlayerFixtureActionKind::WardrobeChange => {
                let role = self.routines.facility_roles.get(&fixture.building).copied();
                let weather = self.weather();
                let is_winter = weather.ambient_temp_c_tenths < 80;
                let is_rain = matches!(weather.kind, WeatherKind::Rain | WeatherKind::Storm);
                let mut apparel = self.agents.apparel_of(agent);
                let mut purchased_item = if is_rain {
                    ItemKind::Umbrella
                } else if is_winter {
                    ItemKind::WinterCoat
                } else {
                    ItemKind::Cloth
                };
                if role == Some(FacilityRole::ClothingShop) {
                    match self.purchase_apparel_for_agent(
                        fixture.building,
                        econ_sid,
                        is_winter,
                        is_rain,
                    ) {
                        Ok(res) => {
                            cost_cents = res.cost_cents;
                            apparel
                                .buy_replacement(res.winter_coat_acquired, res.rain_gear_acquired);
                            if res.rain_gear_acquired {
                                purchased_item = ItemKind::Umbrella;
                            } else if res.winter_coat_acquired {
                                purchased_item = ItemKind::WinterCoat;
                            }
                            needs = self.agents.needs_of(agent);
                            drives
                                .set_flag(CharacterDrivesPacked::DRIVE_FLAG_APPAREL_NEEDED, false);
                            let st = self.routines.agents.entry(agent).or_default();
                            st.apparel_purchases_completed =
                                st.apparel_purchases_completed.saturating_add(1);
                            summary = format!(
                                "Purchased fresh apparel (${:.2})",
                                cost_cents as f64 / 100.0
                            );
                        }
                        Err(_) => {
                            summary = "Changed into weather-appropriate attire".to_string();
                        }
                    }
                } else {
                    summary = "Changed into weather-appropriate attire".to_string();
                }
                let next_clothing = apparel.select_weather_clothing_state(
                    weather.ambient_temp_c_tenths,
                    is_rain,
                    false,
                    false,
                );
                self.agents.set_apparel(agent, apparel);
                let st = self.routines.agents.entry(agent).or_default();
                st.clothing = if st.clothing == next_clothing {
                    ClothingState::Everyday
                } else {
                    next_clothing
                };
                needs.morale = needs.morale.saturating_add(4).min(100);
                atomic_kind = AtomicKind::ChangeClothes;
                atomic_u8 = if role == Some(FacilityRole::ClothingShop) {
                    atomic_code::BUY_APPAREL
                } else {
                    atomic_code::CHANGE_CLOTHES
                };
                desire = if role == Some(FacilityRole::ClothingShop) {
                    DesireTag::BuyApparel
                } else {
                    DesireTag::Wash
                };
                vtag = if role == Some(FacilityRole::ClothingShop) {
                    venue_tag::SHOP
                } else {
                    venue_tag::HOME
                };
                fx_verb = if role == Some(FacilityRole::ClothingShop) {
                    InteractionVerb::Purchase
                } else {
                    InteractionVerb::EquipUse
                };
                fx_item = Some(purchased_item);
            }
            PlayerFixtureActionKind::CleanRestroom => {
                let stock = self.clean_and_restock_restroom(fixture.building, econ_sid);
                let wage = self
                    .pay_work_shift_wage(
                        fixture.building,
                        econ_sid,
                        1.0,
                        FacilityRole::SanitationDepot,
                    )
                    .unwrap_or(0);
                earned_cents = wage;
                needs.fatigue = needs.fatigue.saturating_add(6).min(100);
                needs.morale = needs.morale.saturating_add(4).min(100);
                if let Some(w) = self.agents.get_warm_mut(agent) {
                    w.jobs = w.jobs.saturating_add(1);
                }
                atomic_kind = AtomicKind::WorkShift;
                atomic_u8 = atomic_code::CLEAN_RESTROOM;
                desire = DesireTag::CleanRestroom;
                vtag = venue_tag::RESTROOM;
                fx_verb = InteractionVerb::Wash;
                fx_item = Some(ItemKind::Soap);
                let st = self.routines.agents.entry(agent).or_default();
                st.restrooms_cleaned = st.restrooms_cleaned.saturating_add(1);
                summary = format!(
                    "Cleaned & restocked restroom (TP {}, soap {})",
                    stock.toilet_paper_rolls, stock.soap_uses
                );
            }
            PlayerFixtureActionKind::RepairUtility => {
                let district = self.district_anchor_at(fixture.building);
                let rep_sim = self.repair_district_utility(district);
                let rep_econ = self.record_utility_repair_for_agent(district, econ_sid);
                if rep_sim || rep_econ {
                    earned_cents = self
                        .pay_work_shift_wage(
                            fixture.building,
                            econ_sid,
                            1.0,
                            FacilityRole::UtilityPlant,
                        )
                        .unwrap_or(0);
                    needs.fatigue = needs.fatigue.saturating_add(8).min(100);
                    needs.morale = needs.morale.saturating_add(6).min(100);
                    if let Some(w) = self.agents.get_warm_mut(agent) {
                        w.jobs = w.jobs.saturating_add(1);
                    }
                    let st = self.routines.agents.entry(agent).or_default();
                    st.utilities_repaired = st.utilities_repaired.saturating_add(1);
                    summary = "Repaired district power & water".to_string();
                } else {
                    summary = "Inspected utility panel (all systems nominal)".to_string();
                }
                atomic_kind = AtomicKind::WorkShift;
                atomic_u8 = atomic_code::REPAIR_UTILITY;
                desire = DesireTag::RepairUtility;
                vtag = venue_tag::WORKPLACE;
                fx_verb = InteractionVerb::ToggleLight;
                fx_item = Some(ItemKind::LightBulb);
            }
        }

        if accepted {
            drives.set_desire(desire);
            self.agents.set_needs(agent, needs);
            self.agents.set_drives(agent, drives);
            self.agents.set_current_atomic(agent, atomic_u8);
            self.agents.set_current_desire(agent, desire);

            let spec = atomic_spec(atomic_kind);
            let st = self.routines.agents.entry(agent).or_default();
            if is_protag {
                st.active_player_fixture = Some(fixture.kind);
            }
            st.active_atomic = Some(ActiveAtomic {
                kind: atomic_kind,
                started_tick: now,
                remaining_ticks: spec.duration_ticks.clamp(3, 12),
                total_ticks: spec.duration_ticks.clamp(3, 12),
                work_buffer: WorkBuffer::default(),
                outputs: Vec::new(),
                interrupt: spec.interrupt,
                allows_concurrent_media: spec.allows_concurrent_media,
                requires_power: false,
                requires_water: false,
                used_water_measure: false,
                atomic_code_override: Some(atomic_u8),
            });
            self.agents.record_trajectory_point(
                agent,
                TrajectorySample {
                    tick: now,
                    x: fixture.at.point.x,
                    y: fixture.at.point.y,
                    level: fixture.at.level,
                    atomic: atomic_u8,
                    desire: desire.as_u8(),
                    venue_tag: vtag,
                },
            );
            let net_cents = earned_cents.saturating_sub(cost_cents);
            let clamped_cents = net_cents.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
            self.push_interaction_fx(SkuInteractionEvent {
                tick: now,
                actor: agent,
                target_actor: None,
                pos: fixture.at,
                verb: fx_verb,
                item: fx_item,
                hs_family: None,
                cents_delta: clamped_cents,
            });
        }

        PlayerFixtureActionOutcome {
            kind: fixture.kind,
            at: fixture.at,
            accepted,
            cost_cents,
            earned_cents,
            summary,
        }
    }

    /// O(1) compact work-role code lookup (`work_role_code::*`) for CC0 client workwear & HUDs.
    pub fn agent_work_role_code(&self, agent_id: AgentId) -> u8 {
        if let Some(m) = self.households.member_of_agent(agent_id) {
            let code = m.work_role_code();
            if code != work_role_code::NONE {
                return code;
            }
            if m.bracket == crate::households::AgeBracket::Adult
                && let Some(wp) = m.workplace
                && let Some(role) = self.routines.facility_roles.get(&wp)
            {
                return role.work_role_code();
            }
            return code;
        }
        self.routines
            .agents
            .get(&agent_id)
            .and_then(|r| r.chain.as_ref().and_then(|c| c.workplace))
            .and_then(|wp| self.routines.facility_roles.get(&wp))
            .map_or(work_role_code::NONE, |role| role.work_role_code())
    }

    /// Query live simulation state, drives, needs, wallet, home pantry/bath stock, and 24h
    /// trajectory for an inspected resident by `AgentId`.
    pub fn inspected_agent_live_snapshot(
        &self,
        agent_id: AgentId,
    ) -> Option<InspectedAgentLiveSnapshot> {
        let km = self.agents.get_kinematic(agent_id)?;
        let warm = self.agents.get_warm(agent_id)?;
        let stable_id = warm.stable_id;
        let econ_sid = self.economy_agent_id(agent_id);
        let hh = self.household_of(agent_id);
        let is_player = agent_id == AgentId(0) && stable_id == 0 && hh.is_none();
        let member = hh.and_then(|h| h.members.iter().find(|m| m.agent == agent_id).copied());

        let display_name = if is_player {
            "Player".to_string()
        } else if let Some(h) = hh {
            let names = h.display_names();
            let pos = h
                .members
                .iter()
                .position(|m| m.agent == agent_id)
                .unwrap_or(0);
            names
                .get(pos)
                .cloned()
                .unwrap_or_else(|| crate::agents::AgentStore::name_for_stable_id(stable_id))
        } else {
            crate::agents::AgentStore::name_for_stable_id(stable_id)
        };

        let home_point = hh.map(|h| h.home.point).or_else(|| {
            self.routines
                .agents
                .get(&agent_id)
                .and_then(|r| r.chain.as_ref().map(|c| c.home))
        });
        let workplace_point = member.and_then(|m| m.workplace).or_else(|| {
            self.routines
                .agents
                .get(&agent_id)
                .and_then(|r| r.chain.as_ref().and_then(|c| c.workplace))
        });
        let third_place_point = self
            .routines
            .agents
            .get(&agent_id)
            .and_then(|r| r.third_place);

        let facility_role = member.and_then(|m| m.occupation_role).or_else(|| {
            workplace_point.and_then(|wp| self.routines.facility_roles.get(&wp).copied())
        });
        let occupation_label = if is_player {
            "Explorer".to_string()
        } else if let Some(m) = member {
            if m.occupation_role.is_some() || m.bracket != crate::households::AgeBracket::Adult {
                m.occupation_label().to_string()
            } else if let Some(role) = facility_role {
                role.occupation_label().to_string()
            } else {
                m.occupation_label().to_string()
            }
        } else if let Some(role) = facility_role {
            role.occupation_label().to_string()
        } else {
            "Resident".to_string()
        };
        let sector_label = if is_player {
            "Independent".to_string()
        } else if let Some(m) = member {
            if m.work_sector.is_some() || m.bracket != crate::households::AgeBracket::Adult {
                m.sector_label().to_string()
            } else if let Some(role) = facility_role {
                role.labor_sector().label().to_string()
            } else {
                m.sector_label().to_string()
            }
        } else if let Some(role) = facility_role {
            role.labor_sector().label().to_string()
        } else {
            "Civic".to_string()
        };
        let wage_cents_per_hour = if is_player {
            0
        } else if let Some(m) = member {
            if m.wage_cents_per_hour > 0 {
                m.wage_cents_per_hour
            } else if m.bracket == crate::households::AgeBracket::Adult
                && let (Some(wp), Some(role)) = (workplace_point, facility_role)
            {
                self.offered_wage_cents_at(wp, role)
            } else {
                0
            }
        } else {
            0
        };
        let role_label = occupation_label.clone();

        let needs = self.agents.needs_of(agent_id);
        let conditions = self.agents.conditions_of(agent_id);
        let drives = self.agents.drives_of(agent_id);
        let apparel = self.agents.apparel_of(agent_id);
        let routine = self.routines.agents.get(&agent_id);
        let current_atomic = self.agents.current_atomic_of(agent_id);
        let current_desire_tag = self.agents.current_desire_of(agent_id);
        let clock = self.world_clock();
        let stage_label = routine
            .and_then(|r| r.chain.as_ref())
            .map(
                |c| match c.stage_for_minute(clock.minute_of_day, clock.is_weekend()) {
                    crate::routines::chains::LifeCycleStage::MorningWakeUpHygiene => {
                        "Morning Hygiene"
                    }
                    crate::routines::chains::LifeCycleStage::BreakfastAndMedia => "Breakfast",
                    crate::routines::chains::LifeCycleStage::DressingAndCommute => "Commuting",
                    crate::routines::chains::LifeCycleStage::WorkdayAndReturn => "Workday",
                    crate::routines::chains::LifeCycleStage::EveningLeisure => "Evening Leisure",
                    crate::routines::chains::LifeCycleStage::BedtimeAndSleep => "Sleeping",
                },
            )
            .unwrap_or("Free Roam");

        let wallet_cents = if econ_sid == 0 {
            self.economy.accounts.balance(AccountId::Player)
        } else {
            self.agent_wallet_cents(econ_sid)
        };
        let household_cents = hh.map_or(0, |h| {
            self.economy.accounts.balance(AccountId::Household(h.id))
        });
        let pantry_food_units =
            home_point.map_or(0, |hp| self.economy.spoilage.site_food_units(hp));
        let bath_toiletry_units = home_point.map_or(0, |hp| {
            let (tp, soap) = self.venue_toiletry_units(hp);
            u32::from(tp).saturating_add(u32::from(soap))
        });
        let work_shifts_completed = routine.map_or(0, |r| r.work_shifts_completed);
        let trajectory_24h = self
            .agents
            .trajectory_of(agent_id)
            .map_or_else(Vec::new, |ring| ring.to_chronological_vec());
        let work_role_code = self.agent_work_role_code(agent_id);

        Some(InspectedAgentLiveSnapshot {
            agent_id,
            stable_id,
            display_name,
            role_label,
            position: StoreyPosition {
                point: Point::new(km.pos_x, km.pos_y),
                level: km.level,
            },
            goal_point: Point::new(km.goal_x, km.goal_y),
            home_point,
            workplace_point,
            third_place_point,
            needs,
            drives,
            current_atomic,
            current_atomic_label: atomic_code::label(current_atomic),
            current_desire: current_desire_tag.as_u8(),
            current_desire_label: current_desire_tag.label(),
            stage_label,
            sleeping: (km.flags & FLAG_SLEEPING) != 0 || routine.is_some_and(|r| r.sleeping),
            in_transit: (km.flags & FLAG_IN_TRANSIT) != 0,
            carrying: warm.carrying_item(),
            wallet_cents,
            household_cents,
            pantry_food_units,
            bath_toiletry_units,
            work_shifts_completed,
            trajectory_24h,
            occupation_label,
            sector_label,
            wage_cents_per_hour,
            conditions,
            stress: needs.stress,
            apparel_wear_01: apparel.wear_01,
            has_winter_coat: apparel.has_winter_coat,
            has_rain_gear: apparel.has_rain_gear,
            work_role_code,
        })
    }

    /// Convenience lookup by `stable_id` (`PickableResidentId(stable_id)`) for client LMB/hover picking.
    pub fn inspected_agent_live_snapshot_by_stable_id(
        &self,
        stable_id: u64,
    ) -> Option<InspectedAgentLiveSnapshot> {
        let agent_id = if stable_id == 0 {
            AgentId(0)
        } else {
            self.agents.slot_for_stable_id(stable_id)?
        };
        self.inspected_agent_live_snapshot(agent_id)
    }
}
