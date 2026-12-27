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
    EntertainmentSeat,
    BarCounter,
    CafeTable,
    ParkBench,
    ToiletryShelf,
    BookshopShelf,
    StageSeat,
    ClinicBed,
    HeatSource,
    QuietLounge,
    ApparelRack,
    SchoolDesk,
    LibraryDesk,
    BankCounter,
    SanitationStation,
    UtilityPanel,
    StockroomPallet,
    LoadingDock,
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
            FixtureKind::BarCounter => Self::BarCounter,
            FixtureKind::ArcadeCabinet => Self::ArcadeCabinet,
            FixtureKind::BookshopShelf => Self::BookshopShelf,
            FixtureKind::StageSeat => Self::StageSeat,
            FixtureKind::SchoolDesk | FixtureKind::ChurchPew => Self::DeskChair,
            FixtureKind::FuelPump
            | FixtureKind::FireTruckBay
            | FixtureKind::Headstone
            | FixtureKind::TransformerBay => return None,
        })
    }

    pub const fn from_non_grid_fixture(kind: worldgen::NonGridFixtureKind) -> Self {
        match kind {
            worldgen::NonGridFixtureKind::Bed => Self::Bed,
            worldgen::NonGridFixtureKind::Toilet => Self::Toilet,
            worldgen::NonGridFixtureKind::Shower => Self::Shower,
            worldgen::NonGridFixtureKind::Vanity => Self::Vanity,
            worldgen::NonGridFixtureKind::Stove => Self::Stove,
            worldgen::NonGridFixtureKind::Fridge => Self::Fridge,
            worldgen::NonGridFixtureKind::DiningSeat => Self::DiningChair,
            worldgen::NonGridFixtureKind::Workstation => Self::Workstation,
            worldgen::NonGridFixtureKind::RetailShelf => Self::RetailShelf,
            worldgen::NonGridFixtureKind::EntertainmentSeat => Self::EntertainmentSeat,
            worldgen::NonGridFixtureKind::ArcadeCabinet => Self::ArcadeCabinet,
            worldgen::NonGridFixtureKind::BookshopShelf => Self::BookshopShelf,
            worldgen::NonGridFixtureKind::StageSeat => Self::StageSeat,
        }
    }

    /// One physical use point has one capacity and one service, determined
    /// by its actual tenant and room. Upper flats never inherit shop uses.
    pub(crate) fn town_service(
        fx: &worldgen::regional::NonGridInteriorFixtures,
        at: StoreyPosition,
    ) -> Option<Self> {
        use worldgen::{NonGridBuildingRole as Role, NonGridFixtureKind as F, RoomKind as R};
        let floor = fx.floor(at.level)?;
        let fitting = floor.fitting_at(at.point)?;
        let room = floor.rooms.get(fitting.room)?.kind;
        Some(match (fx.role.use_on_floor(at.level), fitting.kind) {
            (Role::ClinicApothecary, F::Bed) => Self::ClinicBed,
            (Role::ClinicApothecary, F::RetailShelf) => Self::ToiletryShelf,
            (Role::DinerCafe, F::DiningSeat) => Self::RestaurantTable,
            (Role::BarLounge, F::Workstation) => Self::BarCounter,
            (Role::BarLounge, F::DiningSeat) => Self::QuietLounge,
            (Role::CinemaEntertainment, F::StageSeat) => Self::CinemaSeat,
            (Role::WorkshopIndustrial | Role::WarehouseDepot, F::RetailShelf)
                if matches!(room, R::Storage | R::Workshop) =>
            {
                Self::StockroomPallet
            }
            _ => Self::from_non_grid_fixture(fitting.kind),
        })
    }

    pub const fn from_domestic_role(
        role: worldgen::furnishing::domestic::DomesticRole,
    ) -> Option<Self> {
        use worldgen::furnishing::domestic::DomesticRole;
        Some(match role {
            DomesticRole::Toilet => Self::Toilet,
            DomesticRole::Shower | DomesticRole::Tub => Self::Shower,
            DomesticRole::Vanity => Self::Vanity,
            DomesticRole::Bed => Self::Bed,
            DomesticRole::ShowerScreen
            | DomesticRole::Mirror
            | DomesticRole::TowelRail
            | DomesticRole::PaperHolder
            | DomesticRole::Nightstand
            | DomesticRole::BedroomPicture
            | DomesticRole::BedroomMirror => return None,
        })
    }

    pub const fn from_guest_bath_kind(kind: worldgen::furnishing::lodging::GuestBathKind) -> Self {
        use worldgen::furnishing::lodging::GuestBathKind;
        match kind {
            GuestBathKind::Toilet => Self::Toilet,
            GuestBathKind::Shower | GuestBathKind::Tub => Self::Shower,
            GuestBathKind::Sink => Self::Vanity,
        }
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub claim_until: Vec<(AgentId, u64)>,
}

impl AdvertisedAffordance {
    pub fn is_available(&self) -> bool {
        self.claimed_by.len() < usize::from(self.max_users.max(1))
    }

    pub fn is_available_at(&self, now_tick: u64, agent: Option<AgentId>) -> bool {
        if let Some(a) = agent
            && self.claimed_by.contains(&a)
        {
            return true;
        }
        let active_users = self
            .claimed_by
            .iter()
            .filter(|&&holder| {
                self.claim_until
                    .iter()
                    .find(|&&(a, _)| a == holder)
                    .is_none_or(|&(_, until)| until > now_tick)
            })
            .count();
        active_users < usize::from(self.max_users.max(1))
    }

    pub fn expire(&mut self, now_tick: u64) {
        if self.claim_until.is_empty() {
            return;
        }
        let mut expired: Vec<AgentId> = Vec::new();
        self.claim_until.retain(|&(a, until)| {
            if until <= now_tick {
                expired.push(a);
                false
            } else {
                true
            }
        });
        if !expired.is_empty() {
            self.claimed_by.retain(|a| !expired.contains(a));
        }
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

    pub fn claim_until_tick(&mut self, agent: AgentId, now_tick: u64, until_tick: u64) -> bool {
        self.expire(now_tick);
        if self.claimed_by.contains(&agent) {
            if let Some(entry) = self.claim_until.iter_mut().find(|(a, _)| *a == agent) {
                entry.1 = until_tick;
            } else {
                self.claim_until.push((agent, until_tick));
            }
            return true;
        }
        if !self.is_available() {
            return false;
        }
        self.claimed_by.push(agent);
        self.claim_until.push((agent, until_tick));
        true
    }

    pub fn release(&mut self, agent: AgentId) {
        self.claimed_by.retain(|&a| a != agent);
        self.claim_until.retain(|&(a, _)| a != agent);
    }
}

/// Registry of Smart Object affordances indexed by ID, kind, and building.
#[derive(Clone, Debug, Default)]
pub struct AffordanceRegistry {
    next_id: u64,
    items: FxHashMap<u64, AdvertisedAffordance>,
    by_kind: FxHashMap<AffordanceKind, Vec<u64>>,
    by_building: FxHashMap<Point, Vec<u64>>,
    by_position: FxHashMap<StoreyPosition, smallvec::SmallVec<[u64; 1]>>,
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
        self.by_position.clear();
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
            .at_position(at)
            .find(|a| a.kind == kind && a.building == building)
            .map(|a| a.id)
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
            claim_until: Vec::new(),
        };
        self.insert(aff);
        id
    }

    fn insert(&mut self, aff: AdvertisedAffordance) {
        let id = aff.id;
        self.by_kind.entry(aff.kind).or_default().push(id);
        self.by_building.entry(aff.building).or_default().push(id);
        self.by_position.entry(aff.at).or_default().push(id);
        self.items.insert(id, aff);
    }

    pub fn at_position(&self, at: StoreyPosition) -> impl Iterator<Item = &AdvertisedAffordance> {
        self.by_position
            .get(&at)
            .into_iter()
            .flatten()
            .filter_map(|id| self.items.get(id))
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

    /// Claim affordance `key` for `agent_id` until `until_tick` (`max_users` strictly enforced).
    pub fn claim_affordance(&mut self, agent_id: AgentId, key: u64, until_tick: u64) -> bool {
        self.claim_affordance_at(agent_id, key, 0, until_tick)
    }

    /// Claim affordance `key` for `agent_id` at `now_tick` until `until_tick`, expiring stale holds first.
    pub fn claim_affordance_at(
        &mut self,
        agent_id: AgentId,
        key: u64,
        now_tick: u64,
        until_tick: u64,
    ) -> bool {
        self.items
            .get_mut(&key)
            .is_some_and(|a| a.claim_until_tick(agent_id, now_tick, until_tick))
    }

    /// Release `agent_id`'s occupancy claim on affordance `key`.
    pub fn release_affordance(&mut self, agent_id: AgentId, key: u64) {
        if let Some(aff) = self.items.get_mut(&key) {
            aff.release(agent_id);
        }
    }

    /// Expire all occupancy holds whose `until_tick <= now_tick`.
    pub fn expire_claims(&mut self, now_tick: u64) {
        for aff in self.items.values_mut() {
            aff.expire(now_tick);
        }
    }

    /// Nearest affordance of `kind` available at `now_tick` (optionally already held by `agent`).
    pub fn find_nearest_available(
        &self,
        kind: AffordanceKind,
        from: StoreyPosition,
        building: Option<Point>,
        now_tick: u64,
        agent: Option<AgentId>,
    ) -> Option<&AdvertisedAffordance> {
        self.by_kind
            .get(&kind)?
            .iter()
            .filter_map(|id| self.items.get(id))
            .filter(|a| {
                a.is_available_at(now_tick, agent) && building.is_none_or(|b| a.building == b)
            })
            .min_by_key(|a| {
                let dist = u64::from(a.at.point.x.abs_diff(from.point.x))
                    + u64::from(a.at.point.y.abs_diff(from.point.y))
                    + u64::from(a.at.level.abs_diff(from.level)) * 10;
                (dist, a.id)
            })
    }

    pub fn affordances_in_building(
        &self,
        building: Point,
    ) -> impl Iterator<Item = &AdvertisedAffordance> {
        self.by_building
            .get(&building)
            .into_iter()
            .flatten()
            .filter_map(|id| self.items.get(id))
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
            self.insert(aff);
        }
    }
}
