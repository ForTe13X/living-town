//! 3-Layer AI Architecture (Layer 1 Reactive Interrupts, Layer 2 Utility Scorer with
//! `+25%` commitment hysteresis + 6-axis `Traits`, Layer 3 `HtnPlanner`, Smart Object
//! `AdvertisedAffordance` registry, and per-site/district `Blackboard`).

#![warn(clippy::unwrap_used)]

pub mod affordances;
pub mod blackboard;
pub mod htn;
pub(crate) mod positions;
mod refit;
pub mod social_acting;
pub mod traits;
pub mod utility;

use crate::agents::{AgentId, FLAG_ALIVE};
use crate::desiring_machine::evaluate_live_desire_pulses;
use crate::needs::{CharacterDrivesPacked, DesireTag, NeedsPacked};
use crate::{Sandbox, WorldSource};
use affordances::{AffordanceKind, AffordanceRegistry};
use blackboard::Blackboard;
use htn::{HtnPlan, HtnPlanner};
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use traits::Traits;
use utility::{
    AiGoal, EmergencyInterrupt, EntertainmentVenue, ScoredDecision, UtilityContext,
    UtilityProfileExt, UtilityScorer,
};
use worldgen::{Point, PropRole, furnishing::service::FloorFixtures, storeys::StoreyPosition};

/// Snapshot of currently open & accessible venue categories around an agent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenVenueAvailability {
    pub has_grocery: bool,
    pub has_toiletry_shop: bool,
    pub has_diner: bool,
    pub has_cinema: bool,
    pub has_arcade: bool,
    pub has_bar: bool,
    pub has_cafe: bool,
    pub has_park: bool,
    pub has_library: bool,
    pub has_gym: bool,
    pub has_public_restroom: bool,
}

impl OpenVenueAvailability {
    pub const fn all_open() -> Self {
        Self {
            has_grocery: true,
            has_toiletry_shop: true,
            has_diner: true,
            has_cinema: true,
            has_arcade: true,
            has_bar: true,
            has_cafe: true,
            has_park: true,
            has_library: true,
            has_gym: true,
            has_public_restroom: true,
        }
    }

    pub fn from_registry(registry: &AffordanceRegistry) -> Self {
        Self {
            has_grocery: registry.has_kind(AffordanceKind::RetailShelf, None),
            has_toiletry_shop: registry.has_kind(AffordanceKind::ToiletryShelf, None)
                || registry.has_kind(AffordanceKind::RetailShelf, None),
            has_diner: registry.has_kind(AffordanceKind::RestaurantTable, None),
            has_cinema: registry.has_kind(AffordanceKind::CinemaSeat, None)
                || registry.has_kind(AffordanceKind::EntertainmentSeat, None)
                || registry.has_kind(AffordanceKind::StageSeat, None),
            has_arcade: registry.has_kind(AffordanceKind::ArcadeCabinet, None),
            has_bar: registry.has_kind(AffordanceKind::BarCounter, None)
                || registry.has_kind(AffordanceKind::PartyFloor, None),
            has_cafe: registry.has_kind(AffordanceKind::CafeTable, None)
                || registry.has_kind(AffordanceKind::CoffeeMachine, None),
            has_park: registry.has_kind(AffordanceKind::ParkBench, None)
                || registry.has_kind(AffordanceKind::SportsCourt, None),
            has_library: registry.has_kind(AffordanceKind::Bookcase, None)
                || registry.has_kind(AffordanceKind::BookshopShelf, None),
            has_gym: registry.has_kind(AffordanceKind::GymEquipment, None),
            has_public_restroom: registry.has_kind(AffordanceKind::Toilet, None),
        }
    }
}

/// Output of the live per-agent `DesiringMachine` evaluator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentDesireDecision {
    pub desire: DesireTag,
    pub goal: AiGoal,
    pub dominant_driver: &'static str,
    pub score: i32,
    pub novelty_delta: u8,
}

/// Lightweight real-time `DesiringMachine` decision function coupling live `NeedsPacked`,
/// `CharacterDrivesPacked`, personal wallet balance, hour of day, 6-axis `Traits`, and live
/// venue availability with Derridean `novelty_trace` rotation so NPCs vary venues organically.
pub fn evaluate_agent_desire(
    needs: NeedsPacked,
    drives: CharacterDrivesPacked,
    wallet_cents: i64,
    hour: u8,
    traits: Traits,
    open_venues: OpenVenueAvailability,
) -> AgentDesireDecision {
    // Hard physiological & restroom emergencies take absolute priority.
    if drives.bladder_critical() {
        return AgentDesireDecision {
            desire: DesireTag::Restroom,
            goal: AiGoal::UseRestroom,
            dominant_driver: "Physiology_CriticalBladder",
            score: 10_000,
            novelty_delta: 0,
        };
    }
    if needs.thirst >= 92 {
        return AgentDesireDecision {
            desire: DesireTag::Drink,
            goal: AiGoal::DrinkWater,
            dominant_driver: "Physiology_CriticalThirst",
            score: 9_800,
            novelty_delta: 0,
        };
    }
    if needs.hunger >= 92 {
        return AgentDesireDecision {
            desire: DesireTag::Eat,
            goal: AiGoal::EatMeal,
            dominant_driver: "Physiology_CriticalHunger",
            score: 9_700,
            novelty_delta: 0,
        };
    }
    if needs.fatigue >= 96 {
        return AgentDesireDecision {
            desire: DesireTag::Rest,
            goal: AiGoal::Sleep,
            dominant_driver: "Physiology_CriticalFatigue",
            score: 9_600,
            novelty_delta: 0,
        };
    }

    let pulses = evaluate_live_desire_pulses(needs, drives, traits, hour);
    let mut best = AgentDesireDecision {
        desire: DesireTag::Rest,
        goal: AiGoal::Idle,
        dominant_driver: pulses.dominant_driver,
        score: 200 + i32::from(needs.fatigue) * 4 + i32::from(drives.sleep_debt) * 2,
        novelty_delta: 0,
    };

    let mut consider = |cand: AgentDesireDecision| {
        if cand.score > best.score {
            best = cand;
        }
    };

    if drives.bladder_urgent() {
        consider(AgentDesireDecision {
            desire: DesireTag::Restroom,
            goal: AiGoal::UseRestroom,
            dominant_driver: "Physiology_BladderUrgency",
            score: 820 + i32::from(drives.bladder) * 8,
            novelty_delta: 0,
        });
    }

    if needs.hygiene < 45 {
        consider(AgentDesireDecision {
            desire: DesireTag::Wash,
            goal: AiGoal::WashUp,
            dominant_driver: "Foucault_CareOfSelf",
            score: 520 + i32::from(100u8.saturating_sub(needs.hygiene)) * 8,
            novelty_delta: 0,
        });
    }

    if needs.health <= 60 {
        consider(AgentDesireDecision {
            desire: DesireTag::SeekMedical,
            goal: AiGoal::SeekMedical,
            dominant_driver: "Physiology_MedicalNeed",
            score: 860 + i32::from(100u8.saturating_sub(needs.health)) * 7,
            novelty_delta: 0,
        });
    }

    if needs.warmth < 30 {
        consider(AgentDesireDecision {
            desire: DesireTag::SeekWarmth,
            goal: AiGoal::SeekWarmth,
            dominant_driver: "Physiology_ThermalShelter",
            score: 760 + i32::from(50u8.saturating_sub(needs.warmth)) * 14,
            novelty_delta: 0,
        });
    }

    if needs.stress >= 68 || drives.comfort <= 30 {
        consider(AgentDesireDecision {
            desire: DesireTag::RelieveStress,
            goal: AiGoal::RelieveStress,
            dominant_driver: "Foucault_CareOfSelf",
            score: 640
                + i32::from(needs.stress.saturating_sub(50)) * 10
                + i32::from(50u8.saturating_sub(drives.comfort)) * 8,
            novelty_delta: 6,
        });
    }

    if drives.has_flag(CharacterDrivesPacked::DRIVE_FLAG_LAUNDRY_NEEDED) && (7..=21).contains(&hour)
    {
        consider(AgentDesireDecision {
            desire: DesireTag::DoLaundry,
            goal: AiGoal::DoLaundry,
            dominant_driver: "Foucault_CareOfSelf",
            score: 760,
            novelty_delta: 4,
        });
    }

    if drives.has_flag(CharacterDrivesPacked::DRIVE_FLAG_APPAREL_NEEDED)
        && (8..=20).contains(&hour)
        && wallet_cents >= 1_200
    {
        consider(AgentDesireDecision {
            desire: DesireTag::BuyApparel,
            goal: AiGoal::BuyApparel,
            dominant_driver: "Household_Provisioning",
            score: 740,
            novelty_delta: 6,
        });
    }

    if needs.hunger >= 55 {
        consider(AgentDesireDecision {
            desire: DesireTag::Eat,
            goal: AiGoal::EatMeal,
            dominant_driver: "Physiology_Hunger",
            score: i32::from(needs.hunger) * 10,
            novelty_delta: 0,
        });
    }

    if needs.thirst >= 55 {
        consider(AgentDesireDecision {
            desire: DesireTag::Drink,
            goal: AiGoal::DrinkWater,
            dominant_driver: "Physiology_Thirst",
            score: i32::from(needs.thirst) * 9,
            novelty_delta: 0,
        });
    }

    // Dining out driven by hunger + sociability + affordability + venue open status.
    let meal_hour = (11..=14).contains(&hour) || (17..=21).contains(&hour);
    if open_venues.has_diner && wallet_cents >= 1_800 && needs.hunger >= 40 && meal_hour {
        let dine_score = 320 + i32::from(needs.hunger) * 7 + pulses.recognition_social / 3
            - Traits::bonus(traits.frugality, 140)
            - if drives.novelty_trace >= 60 { 120 } else { 0 };
        consider(AgentDesireDecision {
            desire: DesireTag::DineOut,
            goal: AiGoal::DineOut,
            dominant_driver: "Hegel_MutualRecognition",
            score: dine_score,
            novelty_delta: 18,
        });
    }

    // Shopping errands for food or toiletries when flagged, open, and affordable.
    let daytime_or_evening = (8..=21).contains(&hour);
    if daytime_or_evening
        && open_venues.has_grocery
        && wallet_cents >= 800
        && (drives.has_flag(CharacterDrivesPacked::DRIVE_FLAG_SHOPPING_NEEDED)
            || needs.hunger >= 65)
    {
        consider(AgentDesireDecision {
            desire: DesireTag::ShopFood,
            goal: AiGoal::ShopGroceries,
            dominant_driver: "Household_Provisioning",
            score: 640 + i32::from(needs.hunger) * 4,
            novelty_delta: 6,
        });
    }
    if daytime_or_evening
        && open_venues.has_toiletry_shop
        && wallet_cents >= 500
        && (drives.has_flag(CharacterDrivesPacked::DRIVE_FLAG_SHOPPING_NEEDED)
            || needs.hygiene < 48)
    {
        consider(AgentDesireDecision {
            desire: DesireTag::ShopToiletry,
            goal: AiGoal::ShopToiletries,
            dominant_driver: "Foucault_CareOfSelf",
            score: 610 + i32::from(100u8.saturating_sub(needs.hygiene)) * 4,
            novelty_delta: 6,
        });
    }

    // Socializing driven by loneliness + sociability + Hegel recognition.
    if (open_venues.has_cafe || open_venues.has_bar || open_venues.has_park)
        && (9..=22).contains(&hour)
    {
        let loneliness = i32::from(100u8.saturating_sub(drives.social));
        let soc_score = 260 + loneliness * 6 + pulses.recognition_social / 2;
        consider(AgentDesireDecision {
            desire: DesireTag::Socialize,
            goal: AiGoal::Socialize,
            dominant_driver: "Hegel_MutualRecognition",
            score: soc_score,
            novelty_delta: 14,
        });
    }

    // Entertainment venue selection across 7 archetypes with Derridean `novelty_trace` rotation!
    // Every +20 novelty trace shifts the fresh-horizon slot so NPCs explore different venues
    // across evenings instead of looping on one favorite spot forever.
    let rotation_phase = usize::from(drives.novelty_trace / 20) % EntertainmentVenue::ALL.len();
    let novelty_active = drives.novelty_trace >= 20;
    let boredom = i32::from(100u8.saturating_sub(drives.fun));
    let late_evening = (18..=23).contains(&hour);

    for (idx, venue) in EntertainmentVenue::ALL.into_iter().enumerate() {
        if !venue.is_open(open_venues) || wallet_cents < venue.typical_cost_cents() {
            continue;
        }
        let affinity = match venue {
            EntertainmentVenue::Cinema => {
                pulses.sensory_camp / 2
                    + Traits::bonus(traits.curiosity, 110)
                    + if late_evening { 70 } else { 0 }
                    - Traits::bonus(traits.frugality, 70)
            }
            EntertainmentVenue::Arcade => {
                pulses.sensory_camp / 2 + Traits::bonus(traits.curiosity, 130)
                    - Traits::bonus(traits.sociability, 35)
            }
            EntertainmentVenue::Bar => {
                pulses.recognition_social / 2
                    + Traits::bonus(traits.sociability, 115)
                    + Traits::bonus(traits.night_owl, 120)
                    + if late_evening { 95 } else { -80 }
                    - Traits::bonus(traits.frugality, 90)
            }
            EntertainmentVenue::Cafe => {
                (pulses.recognition_social + pulses.care_of_self) / 4
                    + Traits::bonus(traits.sociability, 75)
                    + if (7..=18).contains(&hour) { 65 } else { 10 }
            }
            EntertainmentVenue::Park => {
                pulses.care_of_self / 2
                    + Traits::bonus(traits.health_conscious, 90)
                    + Traits::bonus(traits.frugality, 110)
                    + if (7..=19).contains(&hour) { 55 } else { -90 }
            }
            EntertainmentVenue::Library => {
                pulses.care_of_self / 2
                    + Traits::bonus(traits.curiosity, 130)
                    + Traits::bonus(traits.frugality, 105)
                    - Traits::bonus(traits.sociability, 40)
            }
            EntertainmentVenue::Gym => {
                pulses.sublimation_craft / 2 + Traits::bonus(traits.health_conscious, 165)
                    - i32::from(needs.fatigue) * 4
            }
        };

        let novelty_adjust = if !novelty_active {
            0
        } else if idx == rotation_phase {
            // Fresh Lacanian/Derridean horizon draws the agent toward an unvisited venue class.
            260 + i32::from(drives.novelty_trace) * 3
        } else if idx
            == (rotation_phase + EntertainmentVenue::ALL.len() - 1) % EntertainmentVenue::ALL.len()
        {
            // Recently visited slot incurs Derridean saturation drag.
            -pulses.novelty_penalty.min(340)
        } else {
            // Deterministic spread across remaining open venues.
            -((pulses.novelty_penalty / 4).min(90))
        };

        let venue_score = 260 + boredom * 5 + affinity + novelty_adjust;
        consider(AgentDesireDecision {
            desire: DesireTag::Entertainment,
            goal: AiGoal::SeekEntertainment(venue),
            dominant_driver: pulses.dominant_driver,
            score: venue_score,
            novelty_delta: 22,
        });
    }

    best
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AiBrainState {
    pub traits: Traits,
    pub current_goal: AiGoal,
    pub goal_switches: u32,
    pub last_interrupt: Option<EmergencyInterrupt>,
    pub plan: HtnPlan,
}

impl Default for AiBrainState {
    fn default() -> Self {
        Self {
            traits: Traits::default(),
            current_goal: AiGoal::Idle,
            goal_switches: 0,
            last_interrupt: None,
            plan: HtnPlan::default(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct AiWorldState {
    pub affordances: AffordanceRegistry,
    pub blackboard: Blackboard,
    pub brains: FxHashMap<AgentId, AiBrainState>,
}

fn affordance_requirements(kind: AffordanceKind) -> (bool, bool, u8) {
    let power = matches!(
        kind,
        AffordanceKind::CoffeeMachine
            | AffordanceKind::Stove
            | AffordanceKind::Toaster
            | AffordanceKind::Fridge
            | AffordanceKind::Television
            | AffordanceKind::CinemaSeat
            | AffordanceKind::ArcadeCabinet
            | AffordanceKind::KaraokeStage
            | AffordanceKind::HeatSource
            | AffordanceKind::HotelReception
            | AffordanceKind::LaundryMachine
    );
    let water = matches!(
        kind,
        AffordanceKind::Shower
            | AffordanceKind::CoffeeMachine
            | AffordanceKind::Toilet
            | AffordanceKind::Vanity
            | AffordanceKind::LaundryMachine
            | AffordanceKind::SanitationStation
    );
    // Toilets, showers, vanities, beds, and workstations are strictly single-occupant so
    // two NPCs never clip into the same stall, shower, bed, or desk!
    let max_users = match kind {
        AffordanceKind::Toilet
        | AffordanceKind::Shower
        | AffordanceKind::Vanity
        | AffordanceKind::Bed
        | AffordanceKind::Stove
        | AffordanceKind::Fridge
        | AffordanceKind::CoffeeMachine
        | AffordanceKind::Toaster
        | AffordanceKind::ClinicBed
        | AffordanceKind::HotelReception
        | AffordanceKind::Workstation
        | AffordanceKind::DeskChair
        | AffordanceKind::SchoolDesk
        | AffordanceKind::LibraryDesk
        | AffordanceKind::DiningChair
        | AffordanceKind::CinemaSeat
        | AffordanceKind::StageSeat
        | AffordanceKind::EntertainmentSeat
        | AffordanceKind::ArcadeCabinet
        | AffordanceKind::GymEquipment
        | AffordanceKind::SanitationStation
        | AffordanceKind::UtilityPanel => 1,
        AffordanceKind::CafeTable
        | AffordanceKind::RestaurantTable
        | AffordanceKind::ParkBench
        | AffordanceKind::BankCounter
        | AffordanceKind::StockroomPallet
        | AffordanceKind::LoadingDock => 2,
        AffordanceKind::BarCounter
        | AffordanceKind::RetailShelf
        | AffordanceKind::ToiletryShelf
        | AffordanceKind::ApparelRack
        | AffordanceKind::HeatSource
        | AffordanceKind::QuietLounge
        | AffordanceKind::Bookcase
        | AffordanceKind::BookshopShelf => 4,
        _ => 2,
    };
    (power, water, max_users)
}

/// In fitted rooms each standing point belongs to one physical chair,
/// including those grouped at a common table or in a waiting room.
pub(crate) fn town_requirements(kind: AffordanceKind) -> (bool, bool, u8) {
    let (power, water, slots) = affordance_requirements(kind);
    let seat = matches!(
        kind,
        AffordanceKind::QuietLounge | AffordanceKind::RestaurantTable
    );
    (power, water, if seat { 1 } else { slots })
}

/// A loose dresser or counter in a dwelling does not authorize sales
/// or paid work. Mixed floors still have a shop outside the lease.
fn home_furniture(plan: &worldgen::BuildingPlan, p: Point) -> bool {
    matches!(
        plan.kind,
        worldgen::BuildingKind::House | worldgen::BuildingKind::Apartment
    ) || plan
        .dwellings
        .iter()
        .any(|u| u.entrance.level == 0 && u.cells.binary_search(&p).is_ok())
}

fn affordance_from_prop(role: PropRole, kind: worldgen::BuildingKind) -> Option<AffordanceKind> {
    Some(match role {
        PropRole::Cot => AffordanceKind::Bed,
        PropRole::Table | PropRole::Chair => match kind {
            worldgen::BuildingKind::Shop => AffordanceKind::DeskChair,
            worldgen::BuildingKind::Civic => AffordanceKind::DeskChair,
            _ => AffordanceKind::DiningChair,
        },
        PropRole::Shelf => AffordanceKind::RetailShelf,
        PropRole::Counter
        | PropRole::TextileMachine
        | PropRole::WoodMachine
        | PropRole::FoodMachine
        | PropRole::MetalMachine
        | PropRole::MachineFrame
        | PropRole::DepositBox => AffordanceKind::Workstation,
        PropRole::CinemaScreen | PropRole::FilmProjector => AffordanceKind::CinemaSeat,
        PropRole::Lamp | PropRole::BedFoot | PropRole::PottedFicus | PropRole::LitterBin => {
            return None;
        }
    })
}

fn register_slots(
    registry: &mut AffordanceRegistry,
    building: Point,
    level: i8,
    equipment: &FloorFixtures,
) {
    for slot in &equipment.slots {
        let Some(kind) = AffordanceKind::from_fixture(slot.kind) else {
            continue;
        };
        let (power, water, max_users) = affordance_requirements(kind);
        let at = StoreyPosition {
            point: slot.point,
            level,
        };
        if let Some((side, support)) = equipment.installation_for(slot) {
            registry.register_installed(kind, side, support, building, power, water);
        } else {
            registry.register(kind, at, building, power, water, 100, max_users);
        }
    }
}

/// Props provide the geometry for typed fittings as well as ordinary
/// furniture. A washroom shelf represents the toilet, never a retail offer.
fn register_plan_services(
    registry: &mut AffordanceRegistry,
    plan: &worldgen::BuildingPlan,
    equipment: &FloorFixtures,
    score: u16,
    shop: Option<crate::town_business::ShopProgram>,
) {
    if let Some(program) = shop {
        // These leases name the public working side, like the anchors in
        // a fitted town. Equipment behind the counter remains a staff post.
        for (desk, kind) in [
            (program.checkout, AffordanceKind::ShopCounter),
            (program.food, AffordanceKind::CafeTable),
        ] {
            if let Some(desk) = desk {
                registry.register(
                    kind,
                    StoreyPosition {
                        point: desk.customer,
                        level: 0,
                    },
                    plan.id,
                    true,
                    kind == AffordanceKind::CafeTable,
                    score,
                    1,
                );
            }
        }
    }
    register_slots(registry, plan.id, 0, equipment);
    for prop in &plan.props {
        if equipment.slots.iter().any(|slot| slot.point == prop.point)
            || matches!(
                prop.role,
                PropRole::Shelf
                    | PropRole::Counter
                    | PropRole::Table
                    | PropRole::Chair
                    | PropRole::Cot
            ) && home_furniture(plan, prop.point)
            || plan.room_tiles.iter().any(|&(p, r)| {
                p == prop.point
                    && (r == worldgen::RoomKind::Bath
                        || r == worldgen::RoomKind::Kitchen
                            && matches!(prop.role, PropRole::Counter | PropRole::Shelf))
            })
        {
            continue;
        }
        if let Some(kind) = affordance_from_prop(prop.role, plan.kind) {
            let kind = match (shop, prop.role) {
                (Some(program), PropRole::Table | PropRole::Shelf)
                    if program.role() == crate::economy::FacilityRole::ClothingShop =>
                {
                    AffordanceKind::ApparelRack
                }
                (Some(_), PropRole::Table | PropRole::Shelf) => AffordanceKind::RetailShelf,
                (Some(_), PropRole::Chair) => AffordanceKind::DeskChair,
                _ => kind,
            };
            let (power, water, max_users) = affordance_requirements(kind);
            registry.register(
                kind,
                StoreyPosition {
                    point: prop.point,
                    level: 0,
                },
                plan.id,
                power,
                water,
                score,
                max_users,
            );
        }
    }
}

impl Sandbox {
    pub fn ai_affordances(&self) -> &AffordanceRegistry {
        &self.ai_state.affordances
    }

    pub fn ai_affordances_mut(&mut self) -> &mut AffordanceRegistry {
        &mut self.ai_state.affordances
    }

    pub fn ai_blackboard(&self) -> &Blackboard {
        &self.ai_state.blackboard
    }

    pub fn ai_blackboard_mut(&mut self) -> &mut Blackboard {
        &mut self.ai_state.blackboard
    }

    pub fn ai_brain(&self, agent: AgentId) -> Option<&AiBrainState> {
        self.ai_state.brains.get(&agent)
    }

    /// Claim exclusive/capacity-checked fixture occupancy for `agent_id` until `until_tick`.
    pub fn claim_affordance(&mut self, agent_id: AgentId, key: u64, until_tick: u64) -> bool {
        let now = self.inhabitant_tick();
        self.ai_state
            .affordances
            .claim_affordance_at(agent_id, key, now, until_tick)
    }

    /// Release `agent_id`'s occupancy claim on fixture affordance `key`.
    pub fn release_affordance(&mut self, agent_id: AgentId, key: u64) {
        self.ai_state.affordances.release_affordance(agent_id, key);
    }

    /// Register Smart Object affordances from a generated building's `FixtureSlot`s,
    /// `DomesticRoom::fixtures`, `GuestRoom::bath` & beds, `ThirdPlaceSite`, `PlacedVariantSite`,
    /// and `R2VenueKind`s.
    pub fn index_building_affordances(&mut self, building: Point) {
        let source = self.generator.clone();
        let WorldSource::Region(region) = source.as_ref() else {
            return;
        };
        if let Some((plan, program)) = self.grid_plan(region, building) {
            Self::publish_building(&mut self.ai_state.affordances, region, &plan, program);
        }
    }

    /// An inspection does not issue service IDs, claim a position, or
    /// mutate the save. Opening a building publishes the same catalogue.
    pub(crate) fn survey_grid_services(&self, building: Point) -> Option<AffordanceRegistry> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        let mut catalog = AffordanceRegistry::default();
        if let Some((plan, program)) = self.grid_plan(region, building) {
            Self::publish_building(&mut catalog, region, &plan, program);
        }
        Some(catalog)
    }

    /// A saved directory can predate a change in occupancy. Check
    /// ground-floor tenure when connecting an address, even when there
    /// is already a live catalogue with claims we must preserve.
    pub(crate) fn visitor_catalogue(
        &self,
        site: Point,
        indexed: bool,
    ) -> Option<std::borrow::Cow<'_, AffordanceRegistry>> {
        use std::borrow::Cow;
        let live = self.ai_affordances();
        let mut ads = live.affordances_in_building(site).peekable();
        let existing = indexed || ads.peek().is_some();
        if existing {
            let installed = ads.find(|a| self.visitor_plumbing(a))?;
            // Town interiors already resolve the use of the individual
            // storey when identifying the installed fixture.
            if installed.working.is_none() {
                return Some(Cow::Borrowed(live));
            }
        }
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        let (plan, program) = self.grid_plan(region, site)?;
        if plan.residential_floor(0) {
            return None;
        }
        if existing {
            return Some(Cow::Borrowed(live));
        }
        let mut survey = AffordanceRegistry::default();
        Self::publish_building(&mut survey, region, &plan, program);
        let open = survey
            .affordances_in_building(site)
            .any(|a| self.visitor_plumbing(a));
        open.then_some(Cow::Owned(survey))
    }

    fn grid_plan(
        &self,
        region: &worldgen::regional::RegionalWorld,
        building: Point,
    ) -> Option<(
        worldgen::BuildingPlan,
        Option<crate::town_business::ShopProgram>,
    )> {
        // A town entrance can have the same integer address as a
        // displaced grid lot. Use the same ownership as walking and
        // drawing, including a session's pinned starting building.
        let pinned = self.pinned_legacy_building();
        if region.is_legacy_building_suppressed(building, pinned) {
            return None;
        }
        let plan = region
            .active_buildings_in_chunk(building.chunk(), pinned)
            .into_iter()
            .find(|p| p.id == building)?;
        let shop = self.shop_program(&plan);
        Some((plan, shop))
    }

    fn publish_building(
        registry: &mut AffordanceRegistry,
        region: &worldgen::regional::RegionalWorld,
        plan: &worldgen::BuildingPlan,
        program: Option<crate::town_business::ShopProgram>,
    ) {
        let building = plan.id;
        let door = plan.door;
        let equipment = region.floor_fixtures(plan, 0);
        register_plan_services(registry, plan, &equipment, 95, program);
        if let Some(storeys) = plan.resolved_storeys.as_deref() {
            for floor in storeys.floors.iter().filter(|f| f.level != 0) {
                let level = floor.level;
                let equipment = region.floor_fixtures(plan, level);
                register_slots(registry, building, level, &equipment);
            }
            for (&level, rooms) in &storeys.domestic_rooms {
                for room in rooms {
                    for fixture in &room.fixtures {
                        if let Some(kind) = AffordanceKind::from_domestic_role(fixture.role)
                            && !((kind.washroom() || kind == AffordanceKind::Bed)
                                && plan.residential_floor(level))
                        {
                            let stand = fixture.working.first().copied().unwrap_or(fixture.point);
                            let (power, water, max_users) = affordance_requirements(kind);
                            registry.register(
                                kind,
                                StoreyPosition {
                                    point: stand,
                                    level,
                                },
                                building,
                                power,
                                water,
                                110,
                                max_users,
                            );
                        }
                    }
                }
            }
            for (&level, guest_rooms) in &storeys.lodging {
                for guest in guest_rooms {
                    for bed in &guest.beds {
                        registry.register(
                            AffordanceKind::Bed,
                            StoreyPosition {
                                point: bed.approach,
                                level,
                            },
                            building,
                            false,
                            false,
                            110,
                            1,
                        );
                    }
                    for bath_fix in &guest.bath {
                        let kind = AffordanceKind::from_guest_bath_kind(bath_fix.kind);
                        let (power, water, max_users) = affordance_requirements(kind);
                        registry.register(
                            kind,
                            StoreyPosition {
                                point: bath_fix.slot.point,
                                level,
                            },
                            building,
                            power,
                            water,
                            110,
                            max_users,
                        );
                    }
                    if let Some(desk) = guest.desk {
                        registry.register(
                            AffordanceKind::DeskChair,
                            StoreyPosition {
                                point: desk.point,
                                level,
                            },
                            building,
                            false,
                            false,
                            90,
                            1,
                        );
                    }
                }
            }
        }
        if let Some(venue) = region.building_r2_venue(building) {
            registry.register(
                AffordanceKind::for_r2_venue(venue),
                StoreyPosition {
                    point: door,
                    level: 0,
                },
                building,
                false,
                false,
                120,
                8,
            );
        }
        // Public gathering points belong to the site. Its furniture has
        // already passed through the same survey as every other plan.
        if let Some(tp) = region.third_place_at_building(building) {
            let site_kind = match tp.kind {
                worldgen::regional::ThirdPlaceKind::Cafe => AffordanceKind::CafeTable,
                worldgen::regional::ThirdPlaceKind::TavernPub => AffordanceKind::BarCounter,
                worldgen::regional::ThirdPlaceKind::CivicPlaza => AffordanceKind::ParkBench,
            };
            let (power, water, max_users) = affordance_requirements(site_kind);
            registry.register(
                site_kind,
                StoreyPosition {
                    point: tp.spawn_point,
                    level: 0,
                },
                building,
                power,
                water,
                115,
                max_users,
            );
        }

        // The typology anchor is independent of its fitted rooms.
        if let Some(mv) = region.modular_variant_at_building(building) {
            let typology_kind = match mv.variant.typology {
                worldgen::regional::BuildingTypology::Dining => {
                    Some(AffordanceKind::RestaurantTable)
                }
                worldgen::regional::BuildingTypology::Nightlife => Some(AffordanceKind::BarCounter),
                worldgen::regional::BuildingTypology::CafeBakery => Some(AffordanceKind::CafeTable),
                worldgen::regional::BuildingTypology::Retail => Some(AffordanceKind::RetailShelf),
                worldgen::regional::BuildingTypology::Lodging
                | worldgen::regional::BuildingTypology::Residential => Some(AffordanceKind::Bed),
                worldgen::regional::BuildingTypology::Industrial => {
                    Some(AffordanceKind::Workstation)
                }
                worldgen::regional::BuildingTypology::Civic => Some(AffordanceKind::DeskChair),
                worldgen::regional::BuildingTypology::Transit => Some(AffordanceKind::BusStop),
            };
            if let Some(kind) = typology_kind {
                let (power, water, max_users) = affordance_requirements(kind);
                registry.register(
                    kind,
                    StoreyPosition {
                        point: mv.spawn_point,
                        level: 0,
                    },
                    building,
                    power,
                    water,
                    110,
                    max_users,
                );
            }
        }
    }

    /// Index deterministic walkable interior fixture anchors (`NonGridInteriorFixtures`) for a
    /// `v400` non-grid building (`Bed`, `Toilet`, `Shower`, `Vanity`, `Stove`/`Fridge`,
    /// `DiningChair`, `Workstation`, `RetailShelf`, `EntertainmentSeat`, etc.).
    pub fn index_non_grid_interior_affordances(&mut self, bldg_id: u64) -> usize {
        let source = self.generator.clone();
        let WorldSource::Region(region) = source.as_ref() else {
            return 0;
        };
        let Some(fixtures) = region.shared_town_interior(bldg_id) else {
            return 0;
        };
        self.index_town_fixtures(&fixtures)
    }

    pub(crate) fn index_town_fixtures(
        &mut self,
        fixtures: &worldgen::regional::NonGridInteriorFixtures,
    ) -> usize {
        let building_key = fixtures.door;
        let before = self.ai_state.affordances.len();
        let mut bed_sides = None;
        // Beds, sinks and shelves are views of this same anchor list.
        for anchor in &fixtures.anchors {
            let at = StoreyPosition {
                point: anchor.point,
                level: anchor.level,
            };
            let Some(kind) = AffordanceKind::town_service(fixtures, at) else {
                continue;
            };
            let (power, water, max_users) = town_requirements(kind);
            let registry = &mut self.ai_state.affordances;
            if registry
                .at_position(at)
                .any(|a| a.kind == kind && a.building == building_key)
            {
                continue;
            }
            let working = if kind == AffordanceKind::Bed {
                bed_sides
                    .get_or_insert_with(|| crate::housing::town_bed_sides(fixtures))
                    .get(&at)
                    .copied()
            } else {
                None
            };
            registry.declare(
                kind,
                at,
                building_key,
                (working, None),
                (power, water, max_users),
                110,
            );
        }

        self.ai_state.affordances.len().saturating_sub(before)
    }

    /// Evaluate live desiring-machine intent for one agent using their real needs, drives,
    /// deterministic personality traits, wallet cents, current world hour, and venue availability.
    pub fn evaluate_agent_desire_live(
        &self,
        agent: AgentId,
        wallet_cents: i64,
        open_venues: OpenVenueAvailability,
    ) -> Option<AgentDesireDecision> {
        if !self.agents.is_alive(agent) {
            return None;
        }
        let stable_id = self.agents.get_warm(agent)?.stable_id;
        let needs = self.agents.needs_of(agent);
        let drives = self.agents.drives_of(agent);
        let traits = self
            .ai_state
            .brains
            .get(&agent)
            .map_or_else(|| Traits::from_stable_id(stable_id), |b| b.traits);
        let hour = (self.world_clock().minute_of_day / 60).min(23) as u8;
        Some(evaluate_agent_desire(
            needs,
            drives,
            wallet_cents,
            hour,
            traits,
            open_venues,
        ))
    }

    /// Evaluate 3-layer AI for one agent (`Layer 1` -> `Layer 2` + `DesiringMachine` -> `Layer 3`).
    pub fn evaluate_agent_ai(
        &mut self,
        agent: AgentId,
        ctx: UtilityContext,
    ) -> Option<ScoredDecision> {
        if !self.agents.is_alive(agent) {
            return None;
        }
        let warm = self.agents.get_warm(agent)?;
        let stable_id = warm.stable_id;
        let age_years = warm.age_years;
        let needs = self.agents.needs_of(agent);
        let drives = self.agents.drives_of(agent);
        let conditions = self.agents.conditions_of(agent);
        let apparel = self.agents.apparel_of(agent);
        let open_venues = OpenVenueAvailability::from_registry(&self.ai_state.affordances);
        let personal_wallet = self.agent_wallet_cents(stable_id);
        let household_wallet = self
            .household_of(agent)
            .map(|h| {
                self.economy
                    .accounts
                    .balance(crate::economy::accounts::AccountId::Household(h.id))
            })
            .unwrap_or(5_000);
        let wallet_cents = if personal_wallet > 0 {
            personal_wallet
        } else {
            household_wallet
        };
        let brain = self
            .ai_state
            .brains
            .entry(agent)
            .or_insert_with(|| AiBrainState {
                traits: Traits::from_stable_id(stable_id),
                ..Default::default()
            });
        let profile_ext = UtilityProfileExt {
            age_years,
            apparel,
            ..UtilityProfileExt::from_drives(drives, open_venues)
        };
        let decision = UtilityScorer::select_goal_with_profile(
            brain.current_goal,
            needs,
            drives,
            conditions,
            brain.traits,
            ctx,
            wallet_cents,
            open_venues,
            profile_ext,
        );
        self.agents
            .set_current_desire(agent, decision.goal.to_desire_tag());
        if decision.switched {
            brain.goal_switches = brain.goal_switches.saturating_add(1);
            brain.current_goal = decision.goal;
            let pos = if let Some(k) = self.agents.get_kinematic(agent) {
                Point::new(k.pos_x, k.pos_y)
            } else {
                self.player
            };
            let power_available = self.routines.utilities.power_on
                && self
                    .utilities_sim
                    .districts
                    .get(&crate::utilities_sim::district_anchor_for(
                        &self.generator,
                        pos,
                    ))
                    .is_none_or(|d| d.power_on);
            let variant = self
                .routines
                .agents
                .get(&agent)
                .and_then(|s| s.chain.as_ref())
                .map_or(
                    crate::routines::atomic::BreakfastVariant::GrilledToast,
                    |c| c.breakfast_variant,
                );
            let has_moka = self
                .agents
                .bag_of(agent)
                .iter()
                .any(|s| s.item == crate::stock::ItemKind::MokaPot && s.quantity > 0);
            brain.plan = HtnPlanner::decompose_for_agent(
                decision.goal,
                matches!(
                    decision.goal,
                    AiGoal::CommuteToWork
                        | AiGoal::WorkShift
                        | AiGoal::EveningLeisure(_)
                        | AiGoal::SeekEntertainment(_)
                        | AiGoal::Socialize
                        | AiGoal::ShopGroceries
                        | AiGoal::ShopToiletries
                        | AiGoal::DineOut
                        | AiGoal::SeekMedical
                        | AiGoal::DoLaundry
                        | AiGoal::BuyApparel
                        | AiGoal::AttendSchool
                        | AiGoal::VisitLibrary
                        | AiGoal::CivicErrand
                        | AiGoal::RepairUtility
                ),
                variant,
                power_available,
                has_moka,
            );
        }
        brain.last_interrupt = decision.interrupt;
        Some(decision)
    }

    pub fn step_all_agent_ai(&mut self, ctx_template: UtilityContext) -> usize {
        let mut evaluated = 0usize;
        let len = self.agents.kinematics().len();
        for idx in 1..len {
            if (self.agents.kinematics()[idx].flags & FLAG_ALIVE) == 0 {
                continue;
            }
            let id = AgentId(idx as u32);
            if self.evaluate_agent_ai(id, ctx_template).is_some() {
                evaluated += 1;
            }
        }
        evaluated
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{ShiftTemplate, WorldClock};
    use crate::needs::ConditionFlags;

    #[test]
    fn critical_bladder_preempts_work_into_use_restroom_and_occupancy_blocks_second_npc() {
        let needs = NeedsPacked::default();
        let drives = CharacterDrivesPacked {
            bladder: CharacterDrivesPacked::BLADDER_CRITICAL_THRESHOLD,
            ..CharacterDrivesPacked::default()
        };
        let ctx = UtilityContext {
            clock: WorldClock::new(10 * 60, 100),
            shift: ShiftTemplate::Day,
            has_open_blackboard_job: None,
            pantry_low: false,
            alarm_ringing: false,
            has_workplace: true,
        };
        let decision = UtilityScorer::select_goal_with_drives(
            AiGoal::WorkShift,
            needs,
            drives,
            ConditionFlags::NONE,
            Traits::from_stable_id(101),
            ctx,
            5_000,
            OpenVenueAvailability::all_open(),
        );
        assert_eq!(
            decision.interrupt,
            Some(EmergencyInterrupt::CriticalBladder)
        );
        assert_eq!(decision.goal, AiGoal::UseRestroom);
        assert!(decision.switched);

        // Exclusive occupancy claiming prevents two NPCs from clipping into the same toilet stall!
        let mut reg = AffordanceRegistry::new();
        let stall = reg.register(
            AffordanceKind::Toilet,
            StoreyPosition {
                point: Point::new(10, 10),
                level: 0,
            },
            Point::new(10, 12),
            false,
            true,
            100,
            1,
        );
        let npc_a = AgentId(1);
        let npc_b = AgentId(2);
        assert!(reg.claim_affordance_at(npc_a, stall, 100, 110));
        assert!(
            !reg.claim_affordance_at(npc_b, stall, 105, 115),
            "second NPC must not claim occupied single-user toilet stall"
        );
        assert!(
            reg.find_nearest_available(
                AffordanceKind::Toilet,
                StoreyPosition {
                    point: Point::new(10, 10),
                    level: 0,
                },
                None,
                105,
                Some(npc_b),
            )
            .is_none()
        );
        // Once expired at tick 110 (or released), npc_b can claim cleanly.
        assert!(reg.claim_affordance_at(npc_b, stall, 110, 120));
        reg.release_affordance(npc_b, stall);
        assert!(reg.claim_affordance_at(npc_a, stall, 112, 122));
    }

    #[test]
    fn desiring_machine_rotates_venues_on_novelty_trace_and_respects_wallet_affordability() {
        let needs = NeedsPacked {
            hunger: 20,
            thirst: 20,
            fatigue: 25,
            hygiene: 85,
            morale: 60,
            ..NeedsPacked::default()
        };
        let traits = Traits::from_stable_id(42_777);
        let open = OpenVenueAvailability::all_open();

        // Rich NPC rotates across multiple distinct entertainment venues as novelty_trace rises!
        let mut chosen_goals = std::collections::BTreeSet::new();
        let mut drives = CharacterDrivesPacked {
            bladder: 10,
            fun: 15,
            social: 75,
            comfort: 80,
            sleep_debt: 5,
            novelty_trace: 0,
            desire_tag: DesireTag::Rest.as_u8(),
            drive_flags: 0,
        };
        for step in 0..4u8 {
            drives.novelty_trace = step * 25;
            let dec = evaluate_agent_desire(needs, drives, 15_000, 20, traits, open);
            if let AiGoal::SeekEntertainment(v) = dec.goal {
                chosen_goals.insert(v);
            }
        }
        assert!(
            chosen_goals.len() >= 3,
            "Expected novelty_trace to rotate across >= 3 distinct venues, got {chosen_goals:?}"
        );

        // Broke NPC (`0` cents) must never pick a paid venue (Cinema/Bar/Arcade/Cafe/Gym/DineOut)!
        let broke_drives = CharacterDrivesPacked {
            bladder: 10,
            fun: 10,
            social: 75,
            comfort: 80,
            sleep_debt: 5,
            novelty_trace: 0,
            desire_tag: DesireTag::Rest.as_u8(),
            drive_flags: 0,
        };
        let broke = evaluate_agent_desire(needs, broke_drives, 0, 14, traits, open);
        match broke.goal {
            AiGoal::SeekEntertainment(v) => {
                assert_eq!(
                    v.typical_cost_cents(),
                    0,
                    "broke NPC picked paid venue {v:?}"
                );
            }
            AiGoal::DineOut | AiGoal::ShopGroceries | AiGoal::ShopToiletries => {
                panic!("broke NPC should not choose paid goal {:?}", broke.goal);
            }
            _ => {}
        }
    }

    #[test]
    fn htn_decomposes_all_wave5_goals_into_valid_affordance_plans() {
        for goal in [
            AiGoal::UseRestroom,
            AiGoal::WashUp,
            AiGoal::SeekEntertainment(EntertainmentVenue::Cinema),
            AiGoal::SeekEntertainment(EntertainmentVenue::Arcade),
            AiGoal::SeekEntertainment(EntertainmentVenue::Park),
            AiGoal::Socialize,
            AiGoal::ShopGroceries,
            AiGoal::ShopToiletries,
            AiGoal::DineOut,
            AiGoal::WorkShift,
            AiGoal::SeekMedical,
            AiGoal::SeekWarmth,
            AiGoal::RelieveStress,
            AiGoal::DoLaundry,
            AiGoal::BuyApparel,
            AiGoal::AttendSchool,
            AiGoal::VisitLibrary,
            AiGoal::CivicErrand,
            AiGoal::CleanRestroom,
            AiGoal::RepairUtility,
            AiGoal::RestockShelf,
            AiGoal::TreatPatient,
            AiGoal::DispatchFreight,
        ] {
            let plan = HtnPlanner::decompose(goal, true);
            assert_eq!(plan.goal, Some(goal));
            assert!(!plan.steps.is_empty(), "empty HTN plan for {goal:?}");
        }
    }

    #[test]
    fn utility_scorer_wave6_scores_medical_warmth_stress_hygiene_laundry_apparel_school_and_duties()
    {
        let traits = Traits::from_stable_id(505);
        let open = OpenVenueAvailability::all_open();
        let daytime_ctx = UtilityContext {
            clock: WorldClock::new(10 * 60, 100), // weekday 10:00
            shift: ShiftTemplate::Day,
            has_open_blackboard_job: None,
            pantry_low: false,
            alarm_ringing: false,
            has_workplace: true,
        };

        // 1. Injury/illness (`CUT` / low health) -> `SeekMedical`
        let mut cut_flags = ConditionFlags::NONE;
        cut_flags.set(ConditionFlags::CUT, true);
        let med_dec = UtilityScorer::select_goal_with_drives(
            AiGoal::Idle,
            NeedsPacked {
                health: 55,
                ..NeedsPacked::default()
            },
            CharacterDrivesPacked::default(),
            cut_flags,
            traits,
            daytime_ctx,
            5_000,
            open,
        );
        assert_eq!(med_dec.goal, AiGoal::SeekMedical);
        assert_eq!(med_dec.goal.to_desire_tag(), DesireTag::SeekMedical);

        // 2. `COLD` + `WET` -> `SeekWarmth`
        let mut cold_wet = ConditionFlags::NONE;
        cold_wet.set(ConditionFlags::COLD, true);
        cold_wet.set(ConditionFlags::WET, true);
        let warm_dec = UtilityScorer::select_goal_with_drives(
            AiGoal::Idle,
            NeedsPacked {
                warmth: 26,
                ..NeedsPacked::default()
            },
            CharacterDrivesPacked::default(),
            cold_wet,
            traits,
            daytime_ctx,
            5_000,
            open,
        );
        assert_eq!(warm_dec.goal, AiGoal::SeekWarmth);
        assert_eq!(warm_dec.goal.to_desire_tag(), DesireTag::SeekWarmth);

        // 3. Daytime `hygiene < 45` -> `WashUp`
        let wash_dec = UtilityScorer::select_goal_with_drives(
            AiGoal::Idle,
            NeedsPacked {
                hygiene: 30,
                ..NeedsPacked::default()
            },
            CharacterDrivesPacked::default(),
            ConditionFlags::NONE,
            traits,
            UtilityContext {
                has_workplace: false,
                ..daytime_ctx
            },
            5_000,
            open,
        );
        assert_eq!(wash_dec.goal, AiGoal::WashUp);

        // 4. High stress (`>= 68`) or low comfort (`<= 30`) -> `RelieveStress`
        let stress_dec = UtilityScorer::select_goal_with_drives(
            AiGoal::Idle,
            NeedsPacked {
                stress: 78,
                ..NeedsPacked::default()
            },
            CharacterDrivesPacked {
                comfort: 25,
                ..CharacterDrivesPacked::default()
            },
            ConditionFlags::NONE,
            traits,
            daytime_ctx,
            5_000,
            open,
        );
        assert_eq!(stress_dec.goal, AiGoal::RelieveStress);
        assert_eq!(stress_dec.goal.to_desire_tag(), DesireTag::RelieveStress);

        // 5. Soiled clothes -> `DoLaundry`; worn clothes -> `BuyApparel`
        let mut laundry_drives = CharacterDrivesPacked::default();
        laundry_drives.set_flag(CharacterDrivesPacked::DRIVE_FLAG_LAUNDRY_NEEDED, true);
        let laundry_dec = UtilityScorer::select_goal_with_drives(
            AiGoal::Idle,
            NeedsPacked::default(),
            laundry_drives,
            ConditionFlags::NONE,
            traits,
            UtilityContext {
                has_workplace: false,
                ..daytime_ctx
            },
            5_000,
            open,
        );
        assert_eq!(laundry_dec.goal, AiGoal::DoLaundry);
        assert_eq!(laundry_dec.goal.to_desire_tag(), DesireTag::DoLaundry);

        let mut apparel_drives = CharacterDrivesPacked::default();
        apparel_drives.set_flag(CharacterDrivesPacked::DRIVE_FLAG_APPAREL_NEEDED, true);
        let apparel_dec = UtilityScorer::select_goal_with_drives(
            AiGoal::Idle,
            NeedsPacked::default(),
            apparel_drives,
            ConditionFlags::NONE,
            traits,
            UtilityContext {
                has_workplace: false,
                ..daytime_ctx
            },
            5_000,
            open,
        );
        assert_eq!(apparel_dec.goal, AiGoal::BuyApparel);
        assert_eq!(apparel_dec.goal.to_desire_tag(), DesireTag::BuyApparel);

        // 6. Youth (`age < 18`) attends school on weekday mornings & library in afternoon (NEVER WorkShift!)
        let youth_school = UtilityScorer::select_goal_with_profile(
            AiGoal::Idle,
            NeedsPacked::default(),
            CharacterDrivesPacked::default(),
            ConditionFlags::NONE,
            traits,
            daytime_ctx,
            1_000,
            open,
            UtilityProfileExt {
                age_years: 10,
                ..UtilityProfileExt::default()
            },
        );
        assert_eq!(youth_school.goal, AiGoal::AttendSchool);

        let youth_afternoon = UtilityScorer::select_goal_with_profile(
            AiGoal::Idle,
            NeedsPacked::default(),
            CharacterDrivesPacked::default(),
            ConditionFlags::NONE,
            traits,
            UtilityContext {
                clock: WorldClock::new(16 * 60, 100),
                ..daytime_ctx
            },
            1_000,
            open,
            UtilityProfileExt {
                age_years: 10,
                ..UtilityProfileExt::default()
            },
        );
        assert_eq!(youth_afternoon.goal, AiGoal::VisitLibrary);

        // 7. Retiree (`age >= 65`) never works factory shifts; takes civic/library errands.
        let retiree_day = UtilityScorer::select_goal_with_profile(
            AiGoal::Idle,
            NeedsPacked::default(),
            CharacterDrivesPacked::default(),
            ConditionFlags::NONE,
            traits,
            daytime_ctx,
            5_000,
            open,
            UtilityProfileExt {
                age_years: 74,
                ..UtilityProfileExt::default()
            },
        );
        assert!(matches!(
            retiree_day.goal,
            AiGoal::CivicErrand | AiGoal::VisitLibrary
        ));

        // 8. Specialized labor duties outscore generic WorkShift when triggered.
        let repair_duty = UtilityScorer::select_goal_with_profile(
            AiGoal::Idle,
            NeedsPacked::default(),
            CharacterDrivesPacked::default(),
            ConditionFlags::NONE,
            traits,
            daytime_ctx,
            5_000,
            open,
            UtilityProfileExt {
                has_utility_fault_duty: true,
                ..UtilityProfileExt::default()
            },
        );
        assert_eq!(repair_duty.goal, AiGoal::RepairUtility);

        let clean_duty = UtilityScorer::select_goal_with_profile(
            AiGoal::Idle,
            NeedsPacked::default(),
            CharacterDrivesPacked::default(),
            ConditionFlags::NONE,
            traits,
            daytime_ctx,
            5_000,
            open,
            UtilityProfileExt {
                has_dirty_restroom_duty: true,
                ..UtilityProfileExt::default()
            },
        );
        assert_eq!(clean_duty.goal, AiGoal::CleanRestroom);
    }
}
