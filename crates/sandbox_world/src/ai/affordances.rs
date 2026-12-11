//! Smart Object `AdvertisedAffordance` registry allowing mock or generated fixtures
//! to advertise capabilities without editing AI core code.

#![warn(clippy::unwrap_used)]

use crate::agents::AgentId;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use worldgen::{
    Point,
    config::{FixtureKind, R2VenueKind},
    storeys::StoreyPosition,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AffordanceKind {
    Bed,
    Toilet,
    Shower,
    Vanity,
    CoffeeMachine,
    Stove,
    Toaster,
    Fridge,
    DiningChair,
    Television,
    Radio,
    DeskChair,
    Bookcase,
    Piano,
    Workstation,
    Kiln,
    PotteryWheel,
    LaundryMachine,
    PostalCounter,
    LibraryPress,
    HospitalLift,
    SubwayLift,
    HotelEscalator,
    BusStop,
    SubwayStop,
    RailStop,
    AirportCoachStop,
    AirportTerminal,
    ParkingBay,
    GymEquipment,
    SportsCourt,
    KaraokeStage,
    RestaurantTable,
    PartyFloor,
    ArcadeCabinet,
    RetailShelf,
    CinemaSeat,
}

impl AffordanceKind {
    pub const fn from_fixture(kind: FixtureKind) -> Option<Self> {
        Some(match kind {
            FixtureKind::CoffeeMachine => Self::CoffeeMachine,
            FixtureKind::Stove => Self::Stove,
            FixtureKind::Toaster => Self::Toaster,
            FixtureKind::Fridge => Self::Fridge,
            FixtureKind::Radio => Self::Radio,
            FixtureKind::Vanity => Self::Vanity,
            FixtureKind::Toilet => Self::Toilet,
            FixtureKind::Shower => Self::Shower,
            FixtureKind::DiningTable => Self::DiningChair,
            FixtureKind::Bed => Self::Bed,
            FixtureKind::GymEquipment => Self::GymEquipment,
            FixtureKind::SportsGoal => Self::SportsCourt,
            FixtureKind::KaraokeStage => Self::KaraokeStage,
            FixtureKind::BarCounter => Self::PartyFloor,
            FixtureKind::SchoolDesk | FixtureKind::ChurchPew => Self::DeskChair,
            FixtureKind::FuelPump
            | FixtureKind::FireTruckBay
            | FixtureKind::Headstone
            | FixtureKind::TransformerBay => return None,
        })
    }

    pub const fn for_r2_venue(venue: R2VenueKind) -> Self {
        match venue {
            R2VenueKind::Gym => Self::GymEquipment,
            R2VenueKind::SportsCourt => Self::SportsCourt,
            R2VenueKind::KaraokeLounge => Self::KaraokeStage,
            R2VenueKind::Restaurant => Self::RestaurantTable,
            R2VenueKind::PartyHall => Self::PartyFloor,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdvertisedAffordance {
    pub id: u64,
    pub kind: AffordanceKind,
    pub at: StoreyPosition,
    pub building: Point,
    pub requires_power: bool,
    pub requires_water: bool,
    pub base_score: u16,
    pub max_users: u8,
    pub claimed_by: Vec<AgentId>,
}

impl AdvertisedAffordance {
    pub fn is_available(&self) -> bool {
        self.claimed_by.len() < usize::from(self.max_users.max(1))
    }

    pub fn claim(&mut self, agent: AgentId) -> bool {
        if self.claimed_by.contains(&agent) {
            return true;
        }
        if !self.is_available() {
            return false;
        }
        self.claimed_by.push(agent);
        true
    }

    pub fn release(&mut self, agent: AgentId) {
        self.claimed_by.retain(|&a| a != agent);
    }
}

/// Registry of Smart Object affordances indexed by ID, kind, and building.
#[derive(Clone, Debug, Default)]
pub struct AffordanceRegistry {
    next_id: u64,
    items: FxHashMap<u64, AdvertisedAffordance>,
    by_kind: FxHashMap<AffordanceKind, Vec<u64>>,
    by_building: FxHashMap<Point, Vec<u64>>,
}

impl AffordanceRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.next_id = 0;
        self.items.clear();
        self.by_kind.clear();
        self.by_building.clear();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn register(
        &mut self,
        kind: AffordanceKind,
        at: StoreyPosition,
        building: Point,
        requires_power: bool,
        requires_water: bool,
        base_score: u16,
        max_users: u8,
    ) -> u64 {
        if let Some(existing) = self
            .by_building
            .get(&building)
            .into_iter()
            .flatten()
            .find_map(|&id| {
                let a = self.items.get(&id)?;
                (a.kind == kind && a.at == at).then_some(id)
            })
        {
            return existing;
        }
        self.next_id = self.next_id.saturating_add(1);
        let id = self.next_id;
        let aff = AdvertisedAffordance {
            id,
            kind,
            at,
            building,
            requires_power,
            requires_water,
            base_score,
            max_users: max_users.max(1),
            claimed_by: Vec::new(),
        };
        self.items.insert(id, aff);
        self.by_kind.entry(kind).or_default().push(id);
        self.by_building.entry(building).or_default().push(id);
        id
    }

    pub fn get(&self, id: u64) -> Option<&AdvertisedAffordance> {
        self.items.get(&id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut AdvertisedAffordance> {
        self.items.get_mut(&id)
    }

    pub fn has_kind(&self, kind: AffordanceKind, building: Option<Point>) -> bool {
        self.find_nearest(
            kind,
            StoreyPosition {
                point: Point::new(0, 0),
                level: 0,
            },
            building,
        )
        .is_some()
    }

    pub fn find_nearest(
        &self,
        kind: AffordanceKind,
        from: StoreyPosition,
        building: Option<Point>,
    ) -> Option<&AdvertisedAffordance> {
        self.by_kind
            .get(&kind)?
            .iter()
            .filter_map(|id| self.items.get(id))
            .filter(|a| a.is_available() && building.is_none_or(|b| a.building == b))
            .min_by_key(|a| {
                let dist = u64::from(a.at.point.x.abs_diff(from.point.x))
                    + u64::from(a.at.point.y.abs_diff(from.point.y))
                    + u64::from(a.at.level.abs_diff(from.level)) * 10;
                (dist, a.id)
            })
    }

    pub fn claim(&mut self, id: u64, agent: AgentId) -> bool {
        self.items.get_mut(&id).is_some_and(|a| a.claim(agent))
    }

    pub fn release_all_for(&mut self, agent: AgentId) {
        for aff in self.items.values_mut() {
            aff.release(agent);
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub(crate) fn snapshot_parts(&self) -> (u64, Vec<AdvertisedAffordance>) {
        (self.next_id, self.items.values().cloned().collect())
    }

    pub(crate) fn restore_parts(&mut self, next_id: u64, list: Vec<AdvertisedAffordance>) {
        self.clear();
        self.next_id = next_id;
        for aff in list {
            let id = aff.id;
            self.by_kind.entry(aff.kind).or_default().push(id);
            self.by_building.entry(aff.building).or_default().push(id);
            self.items.insert(id, aff);
        }
    }
}
