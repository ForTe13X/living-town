//! `R5` UN ISIC Rev.4 / ICATUS 2016 + Actor–Object Assemblage Telemetry Prototype.
//!
//! Strictly observer-only accounting: `Sandbox::record_assemblage_event` logs
//! actor–object events into a bounded `VecDeque` (`MAX_ASSEMBLAGE_LOG = 512`) and
//! accumulates per-agent ICATUS time-use minutes and per-ISIC-section economic
//! value in `i64` cents **without** ever mutating `Stock` or `AccountLedger`.

#![warn(clippy::unwrap_used)]

use crate::actions::{ActionVerb, VehicleMode};
use crate::agents::AgentId;
use crate::ai::affordances::AffordanceKind;
use crate::ai::utility::LeisureActivity;
use crate::inhabitants::Activity as InhabitantActivity;
use crate::routines::atomic::{AtomicKind, MediaChannel};
use crate::stock::ItemKind;
use crate::{PlayerActivity, Sandbox};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use worldgen::config::{CivicArchetypeKind, FixtureKind, R2VenueKind};
use worldgen::furnishing::InteriorUse;
use worldgen::regional::{CivicVenue, IndustryKind, WorksTenantKind};
use worldgen::{BuildingKind, OutpostKind};

pub const MAX_ASSEMBLAGE_LOG: usize = 512;

/// UN ISIC Rev.4 21-section economic activity classification (`A`–`U`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum IsicSection {
    /// A: Agriculture, forestry and fishing
    A,
    /// B: Mining and quarrying
    B,
    /// C: Manufacturing
    C,
    /// D: Electricity, gas, steam and air conditioning supply
    D,
    /// E: Water supply; sewerage, waste management and remediation activities
    E,
    /// F: Construction
    F,
    /// G: Wholesale and retail trade; repair of motor vehicles and motorcycles
    G,
    /// H: Transportation and storage
    H,
    /// I: Accommodation and food service activities
    I,
    /// J: Information and communication
    J,
    /// K: Financial and insurance activities
    K,
    /// L: Real estate activities
    L,
    /// M: Professional, scientific and technical activities
    M,
    /// N: Administrative and support service activities
    N,
    /// O: Public administration and defence; compulsory social security
    O,
    /// P: Education
    P,
    /// Q: Human health and social work activities
    Q,
    /// R: Arts, entertainment and recreation
    R,
    /// S: Other service activities
    S,
    /// T: Activities of households as employers; undifferentiated goods- and services-producing activities of households for own use
    T,
    /// U: Activities of extraterritorial organizations and bodies
    U,
}

impl IsicSection {
    pub const ALL: [Self; 21] = [
        Self::A,
        Self::B,
        Self::C,
        Self::D,
        Self::E,
        Self::F,
        Self::G,
        Self::H,
        Self::I,
        Self::J,
        Self::K,
        Self::L,
        Self::M,
        Self::N,
        Self::O,
        Self::P,
        Self::Q,
        Self::R,
        Self::S,
        Self::T,
        Self::U,
    ];

    pub const fn code(self) -> char {
        match self {
            Self::A => 'A',
            Self::B => 'B',
            Self::C => 'C',
            Self::D => 'D',
            Self::E => 'E',
            Self::F => 'F',
            Self::G => 'G',
            Self::H => 'H',
            Self::I => 'I',
            Self::J => 'J',
            Self::K => 'K',
            Self::L => 'L',
            Self::M => 'M',
            Self::N => 'N',
            Self::O => 'O',
            Self::P => 'P',
            Self::Q => 'Q',
            Self::R => 'R',
            Self::S => 'S',
            Self::T => 'T',
            Self::U => 'U',
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::A => "Agriculture, forestry and fishing",
            Self::B => "Mining and quarrying",
            Self::C => "Manufacturing",
            Self::D => "Electricity, gas, steam and air conditioning supply",
            Self::E => "Water supply; sewerage and waste management",
            Self::F => "Construction",
            Self::G => "Wholesale and retail trade; repair of motor vehicles",
            Self::H => "Transportation and storage",
            Self::I => "Accommodation and food service activities",
            Self::J => "Information and communication",
            Self::K => "Financial and insurance activities",
            Self::L => "Real estate activities",
            Self::M => "Professional, scientific and technical activities",
            Self::N => "Administrative and support service activities",
            Self::O => "Public administration and defence",
            Self::P => "Education",
            Self::Q => "Human health and social work activities",
            Self::R => "Arts, entertainment and recreation",
            Self::S => "Other service activities",
            Self::T => "Activities of households for own use",
            Self::U => "Activities of extraterritorial organizations",
        }
    }

    pub const fn from_building_kind(kind: BuildingKind) -> Self {
        match kind {
            BuildingKind::Outpost(OutpostKind::Storehouse) => Self::H,
            BuildingKind::Outpost(OutpostKind::FieldStation) => Self::M,
            BuildingKind::House | BuildingKind::Apartment => Self::T,
            BuildingKind::Workshop => Self::C,
            BuildingKind::Shop => Self::G,
            BuildingKind::Civic => Self::O,
            BuildingKind::Motel | BuildingKind::Hotel => Self::I,
            BuildingKind::Hospital => Self::Q,
        }
    }

    pub const fn from_r2_venue(venue: R2VenueKind) -> Self {
        match venue {
            R2VenueKind::Gym
            | R2VenueKind::SportsCourt
            | R2VenueKind::KaraokeLounge
            | R2VenueKind::PartyHall => Self::R,
            R2VenueKind::Restaurant => Self::I,
        }
    }

    pub const fn from_civic_archetype(arch: CivicArchetypeKind) -> Self {
        match arch {
            CivicArchetypeKind::School => Self::P,
            CivicArchetypeKind::Church | CivicArchetypeKind::Cemetery => Self::S,
            CivicArchetypeKind::GasStation | CivicArchetypeKind::Supermarket => Self::G,
            CivicArchetypeKind::FireStation => Self::O,
            CivicArchetypeKind::Substation => Self::D,
        }
    }

    pub const fn from_industry_kind(kind: IndustryKind) -> Self {
        match kind {
            IndustryKind::Warehouse => Self::H,
            IndustryKind::Fabrication => Self::C,
        }
    }

    pub const fn from_works_tenant(kind: WorksTenantKind) -> Self {
        match kind {
            WorksTenantKind::Office => Self::N,
            WorksTenantKind::Warehouse => Self::H,
            WorksTenantKind::Retail => Self::G,
            WorksTenantKind::Service => Self::S,
        }
    }

    pub const fn from_civic_venue(venue: CivicVenue) -> Self {
        match venue {
            CivicVenue::Bank => Self::K,
            CivicVenue::Cinema => Self::R,
        }
    }

    pub const fn from_interior_use(use_: InteriorUse) -> Self {
        match use_ {
            InteriorUse::Domestic => Self::T,
            InteriorUse::Weaving
            | InteriorUse::Woodworking
            | InteriorUse::FoodProcessing
            | InteriorUse::Metalworking
            | InteriorUse::Workshop => Self::C,
            InteriorUse::Clinical | InteriorUse::Nursing => Self::Q,
            InteriorUse::Retail => Self::G,
            InteriorUse::Reading => Self::J,
            InteriorUse::Catering => Self::I,
            InteriorUse::Reception | InteriorUse::Meeting => Self::N,
            InteriorUse::Service => Self::S,
            InteriorUse::General => Self::S,
        }
    }

    pub const fn from_affordance(aff: AffordanceKind) -> Option<Self> {
        Some(match aff {
            AffordanceKind::Bed
            | AffordanceKind::Toilet
            | AffordanceKind::Shower
            | AffordanceKind::Vanity
            | AffordanceKind::CoffeeMachine
            | AffordanceKind::Stove
            | AffordanceKind::Toaster
            | AffordanceKind::Fridge
            | AffordanceKind::DiningChair
            | AffordanceKind::Television
            | AffordanceKind::Radio
            | AffordanceKind::DeskChair
            | AffordanceKind::Piano => Self::T,
            AffordanceKind::Bookcase
            | AffordanceKind::BookshopShelf
            | AffordanceKind::LibraryDesk => Self::J,
            AffordanceKind::Workstation | AffordanceKind::Kiln | AffordanceKind::PotteryWheel => {
                Self::C
            }
            AffordanceKind::LaundryMachine => Self::S,
            AffordanceKind::PostalCounter
            | AffordanceKind::BusStop
            | AffordanceKind::SubwayStop
            | AffordanceKind::RailStop
            | AffordanceKind::AirportCoachStop
            | AffordanceKind::AirportTerminal
            | AffordanceKind::ParkingBay
            | AffordanceKind::SubwayLift
            | AffordanceKind::LoadingDock => Self::H,
            AffordanceKind::LibraryPress => Self::J,
            AffordanceKind::HospitalLift | AffordanceKind::ClinicBed => Self::Q,
            AffordanceKind::HotelReception
            | AffordanceKind::HotelEscalator
            | AffordanceKind::RestaurantTable
            | AffordanceKind::BarCounter
            | AffordanceKind::CafeTable => Self::I,
            AffordanceKind::GymEquipment
            | AffordanceKind::SportsCourt
            | AffordanceKind::KaraokeStage
            | AffordanceKind::PartyFloor
            | AffordanceKind::ArcadeCabinet
            | AffordanceKind::CinemaSeat
            | AffordanceKind::EntertainmentSeat
            | AffordanceKind::ParkBench
            | AffordanceKind::StageSeat
            | AffordanceKind::QuietLounge => Self::R,
            AffordanceKind::RetailShelf
            | AffordanceKind::ShopCounter
            | AffordanceKind::ToiletryShelf
            | AffordanceKind::ApparelRack
            | AffordanceKind::StockroomPallet => Self::G,
            AffordanceKind::HeatSource | AffordanceKind::UtilityPanel => Self::D,
            AffordanceKind::SanitationStation => Self::E,
            AffordanceKind::BankCounter => Self::K,
            AffordanceKind::SchoolDesk => Self::P,
        })
    }
}

/// UN ICATUS 2016 major divisions (`1`–`9`) for human time-use accounting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum IcatusDivision {
    Employment = 1,
    OwnUseProduction = 2,
    UnpaidDomestic = 3,
    UnpaidCaregiving = 4,
    Volunteer = 5,
    Learning = 6,
    SocializingCommunity = 7,
    CultureLeisureMediaSports = 8,
    SelfCareMaintenance = 9,
}

impl IcatusDivision {
    pub const ALL: [Self; 9] = [
        Self::Employment,
        Self::OwnUseProduction,
        Self::UnpaidDomestic,
        Self::UnpaidCaregiving,
        Self::Volunteer,
        Self::Learning,
        Self::SocializingCommunity,
        Self::CultureLeisureMediaSports,
        Self::SelfCareMaintenance,
    ];

    pub const fn number(self) -> u8 {
        self as u8
    }

    pub const fn from_atomic_kind(kind: AtomicKind) -> Self {
        match kind {
            AtomicKind::WakeUp
            | AtomicKind::UseToilet
            | AtomicKind::TakeShower
            | AtomicKind::DrinkTea
            | AtomicKind::DrinkWater
            | AtomicKind::EatMeal
            | AtomicKind::Kitchen(crate::routines::MealTask::Eat(_))
            | AtomicKind::ChangeClothes
            | AtomicKind::LunchBreak
            | AtomicKind::WashHands
            | AtomicKind::BrushTeeth
            | AtomicKind::SetAlarm
            | AtomicKind::Sleep
            | AtomicKind::WarmUp
            | AtomicKind::TreatInjury => Self::SelfCareMaintenance,
            AtomicKind::WashGarment
            | AtomicKind::MakeCoffeeElectric
            | AtomicKind::MakeCoffeeMokaPot
            | AtomicKind::PrepareBreakfast
            | AtomicKind::Kitchen(_)
            | AtomicKind::PrepareBreakfastVariant(_) => Self::UnpaidDomestic,
            AtomicKind::CommuteTravel
            | AtomicKind::ClockIn
            | AtomicKind::WorkShift
            | AtomicKind::ClockOut => Self::Employment,
            AtomicKind::RecreationBreak | AtomicKind::WatchShow | AtomicKind::SitQuietly => {
                Self::CultureLeisureMediaSports
            }
            AtomicKind::LeisureActivity(act) => Self::from_leisure_activity(act),
        }
    }

    pub const fn from_leisure_activity(act: LeisureActivity) -> Self {
        match act {
            LeisureActivity::Gaming
            | LeisureActivity::Reading
            | LeisureActivity::Sports
            | LeisureActivity::Gyms
            | LeisureActivity::Karaoke => Self::CultureLeisureMediaSports,
            LeisureActivity::Partying => Self::SocializingCommunity,
            LeisureActivity::Shopping => Self::UnpaidDomestic,
            LeisureActivity::Restaurants => Self::SelfCareMaintenance,
        }
    }

    pub const fn from_media_channel(media: MediaChannel) -> Option<Self> {
        match media {
            MediaChannel::None => None,
            MediaChannel::Television(_)
            | MediaChannel::Radio(_)
            | MediaChannel::Reading(_)
            | MediaChannel::Headphones(_)
            | MediaChannel::HandheldGame(_) => Some(Self::CultureLeisureMediaSports),
        }
    }

    pub const fn from_action_verb(verb: &ActionVerb) -> Self {
        match verb {
            ActionVerb::MoveStep { .. }
            | ActionVerb::EatItem { .. }
            | ActionVerb::RestOnBed { .. }
            | ActionVerb::LeaveBed
            | ActionVerb::EquipWearable(_)
            | ActionVerb::EquipHand { .. } => Self::SelfCareMaintenance,
            ActionVerb::ToggleDoor { .. }
            | ActionVerb::ToggleDoorLock { .. }
            | ActionVerb::TakeItem { .. }
            | ActionVerb::PutItem { .. }
            | ActionVerb::ToggleCurtain { .. } => Self::UnpaidDomestic,
            ActionVerb::ControlTelevision { .. } | ActionVerb::ControlRadio { .. } => {
                Self::CultureLeisureMediaSports
            }
            ActionVerb::OperateHospitalLift { .. }
            | ActionVerb::OperateSubwayLift { .. }
            | ActionVerb::BoardHotelEscalator { .. }
            | ActionVerb::BoardBus { .. }
            | ActionVerb::AlightBus
            | ActionVerb::BoardTrain { .. }
            | ActionVerb::AlightTrain
            | ActionVerb::BoardSurfaceRail { .. }
            | ActionVerb::AlightSurfaceRail
            | ActionVerb::BoardFerry { .. }
            | ActionVerb::AlightFerry
            | ActionVerb::BoardAirportLink { .. }
            | ActionVerb::AlightAirportLink
            | ActionVerb::BoardAirportCoach { .. }
            | ActionVerb::AlightAirportCoach
            | ActionVerb::AirportTravel { .. }
            | ActionVerb::OperateLaundry { .. }
            | ActionVerb::OperatePostal { .. }
            | ActionVerb::OperateLibraryPrint { .. }
            | ActionVerb::OperateStretcher { .. }
            | ActionVerb::BoardVehicle { .. }
            | ActionVerb::AlightVehicle { .. } => Self::Employment,
        }
    }

    pub const fn from_player_activity(act: PlayerActivity) -> Self {
        match act {
            PlayerActivity::Free => Self::SelfCareMaintenance,
            PlayerActivity::BedRest(_) => Self::SelfCareMaintenance,
            PlayerActivity::HomeActivity(_) => Self::CultureLeisureMediaSports,
            PlayerActivity::CarryingStretcher(_) => Self::UnpaidCaregiving,
            PlayerActivity::HospitalLift(_)
            | PlayerActivity::SubwayLift(_)
            | PlayerActivity::Escalator(_)
            | PlayerActivity::Bus(_)
            | PlayerActivity::Train(_)
            | PlayerActivity::SurfaceRail(_)
            | PlayerActivity::Ferry(_)
            | PlayerActivity::AirportLink(_)
            | PlayerActivity::AirportCoach(_)
            | PlayerActivity::Flying
            | PlayerActivity::DrivingVehicle(_) => Self::Employment,
        }
    }

    pub const fn from_inhabitant_activity(act: InhabitantActivity) -> Self {
        match act {
            InhabitantActivity::Walking | InhabitantActivity::Waiting => Self::SelfCareMaintenance,
            InhabitantActivity::Working => Self::Employment,
            InhabitantActivity::Eating | InhabitantActivity::Resting => Self::SelfCareMaintenance,
            InhabitantActivity::Browsing => Self::CultureLeisureMediaSports,
        }
    }
}

/// Physical or transit object involved in an actor–object assemblage event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum AssemblageObject {
    Fixture(FixtureKind),
    Item(ItemKind),
    Vehicle(VehicleMode),
    /// A fitted service can have several physical designs. Preserve the
    /// advertised role when the event has no unique legacy fixture kind.
    Service(AffordanceKind),
}

/// Recorded actor–object assemblage interaction with UN ISIC/ICATUS tags and outcome metadata.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActorObjectAssemblage {
    pub tick: u64,
    pub actor: AgentId,
    pub object: AssemblageObject,
    pub icatus: IcatusDivision,
    pub isic: Option<IsicSection>,
    pub affordance: AffordanceKind,
    pub stock_delta: Option<(ItemKind, i32)>,
    pub cents_delta: i64,
    #[serde(default)]
    pub outcome_tag: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct OntologyState {
    #[serde(default)]
    pub assemblage_events: VecDeque<ActorObjectAssemblage>,
    #[serde(default)]
    pub icatus_minutes: BTreeMap<(AgentId, IcatusDivision), u64>,
    #[serde(default)]
    pub isic_value_cents: BTreeMap<IsicSection, i64>,
}

impl OntologyState {
    pub fn is_empty(&self) -> bool {
        self.assemblage_events.is_empty()
            && self.icatus_minutes.is_empty()
            && self.isic_value_cents.is_empty()
    }

    pub fn record_event(&mut self, event: ActorObjectAssemblage) {
        if self.assemblage_events.len() >= MAX_ASSEMBLAGE_LOG {
            self.assemblage_events.pop_front();
        }
        *self
            .icatus_minutes
            .entry((event.actor, event.icatus))
            .or_default() += 1;
        if let Some(section) = event.isic {
            let entry = self.isic_value_cents.entry(section).or_default();
            *entry = entry.saturating_add(event.cents_delta);
        }
        self.assemblage_events.push_back(event);
    }
}

impl Sandbox {
    /// Strictly observer-only recording of an actor–object assemblage event.
    /// Updates bounded `assemblage_log` (`<= MAX_ASSEMBLAGE_LOG = 512`), `icatus_minutes`,
    /// and `isic_value_cents` **without** mutating `Stock` or `AccountLedger` balances.
    pub fn record_assemblage_event(&mut self, event: ActorObjectAssemblage) {
        self.ontology.record_event(event);
    }

    pub fn icatus_time_budget(&self, agent: AgentId) -> BTreeMap<IcatusDivision, u64> {
        let mut out = BTreeMap::new();
        for (&(aid, div), &mins) in &self.ontology.icatus_minutes {
            if aid == agent {
                out.insert(div, mins);
            }
        }
        out
    }

    pub fn isic_output_summary(&self) -> &BTreeMap<IsicSection, i64> {
        &self.ontology.isic_value_cents
    }

    pub fn assemblage_log(&self) -> &VecDeque<ActorObjectAssemblage> {
        &self.ontology.assemblage_events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wave6_affordances_map_to_expected_isic_sections() {
        assert_eq!(
            IsicSection::from_affordance(AffordanceKind::ClinicBed),
            Some(IsicSection::Q)
        );
        assert_eq!(
            IsicSection::from_affordance(AffordanceKind::HeatSource),
            Some(IsicSection::D)
        );
        assert_eq!(
            IsicSection::from_affordance(AffordanceKind::UtilityPanel),
            Some(IsicSection::D)
        );
        assert_eq!(
            IsicSection::from_affordance(AffordanceKind::SanitationStation),
            Some(IsicSection::E)
        );
        assert_eq!(
            IsicSection::from_affordance(AffordanceKind::ApparelRack),
            Some(IsicSection::G)
        );
        assert_eq!(
            IsicSection::from_affordance(AffordanceKind::StockroomPallet),
            Some(IsicSection::G)
        );
        assert_eq!(
            IsicSection::from_affordance(AffordanceKind::LoadingDock),
            Some(IsicSection::H)
        );
        assert_eq!(
            IsicSection::from_affordance(AffordanceKind::LibraryDesk),
            Some(IsicSection::J)
        );
        assert_eq!(
            IsicSection::from_affordance(AffordanceKind::BankCounter),
            Some(IsicSection::K)
        );
        assert_eq!(
            IsicSection::from_affordance(AffordanceKind::SchoolDesk),
            Some(IsicSection::P)
        );
        assert_eq!(
            IsicSection::from_affordance(AffordanceKind::QuietLounge),
            Some(IsicSection::R)
        );
    }
}
