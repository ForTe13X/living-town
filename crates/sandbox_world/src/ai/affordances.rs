//! Smart Object `AdvertisedAffordance` registry allowing mock or generated fixtures
//! to advertise capabilities without editing AI core code.

#![warn(clippy::unwrap_used)]

use crate::agents::AgentId;
use rustc_hash::{FxHashMap, FxHashSet};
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
    HotelReception,
    ShopCounter,
}

impl AffordanceKind {
    pub(crate) const fn washroom(self) -> bool {
        matches!(self, Self::Toilet | Self::Shower | Self::Vanity)
    }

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
            FixtureKind::DiningTable | FixtureKind::TraySeat => Self::DiningChair,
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
        Some(crate::town_business::TownService::at(fx, at)?.kind)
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
    /// The aisle or approach the operator must occupy. A counter can
    /// carry several services, all sharing this working square.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub working: Option<Point>,
    /// Linked contact, such as the table served by a chair or the far
    /// end of a bath. A compact toilet uses its own cell, a wet floor
    /// uses the approach with the drain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub support: Option<Point>,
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
    pub fn standing(&self) -> Option<StoreyPosition> {
        self.working
            .map(|point| StoreyPosition { point, ..self.at })
    }

    /// Cell to route towards. Older walk-in fittings and town floor
    /// anchors already identify the user's side of the installation.
    pub fn destination(&self) -> StoreyPosition {
        self.standing().unwrap_or(self.at)
    }

    /// A fitted seat with a free front, distinct from the legacy loose chair.
    pub fn uses_lap_tray(&self) -> bool {
        self.kind == AffordanceKind::DiningChair
            && self.support.is_none()
            && self
                .working
                .is_some_and(|side| crate::cardinal_neighbors(self.at.point, side))
    }

    /// Recover the installation from the stable addresses in a save.
    /// The object may offer more than one control on the same footprint.
    pub fn wash_fitting(&self) -> Option<worldgen::furnishing::service::WashFitting> {
        use AffordanceKind::{Shower, Toilet, Vanity};
        use worldgen::furnishing::service::WashFitting;
        let p = self.at.point;
        let q = self.working?;
        if !crate::cardinal_neighbors(p, q) {
            return None;
        }
        Some(match (self.kind, self.support) {
            (Toilet | Vanity, Some(s)) if s == p => WashFitting::Combined,
            (Toilet, None) => WashFitting::Toilet,
            (Vanity, None) => WashFitting::Basin,
            (Shower, None) => WashFitting::Shower,
            (Shower, Some(drain)) if drain == q => WashFitting::RinseRail,
            (Shower, Some(other))
                if crate::cardinal_neighbors(p, other) && (p.x == other.x) != (p.x == q.x) =>
            {
                WashFitting::Tub { other }
            }
            _ => return None,
        })
    }

    pub fn is_available(&self) -> bool {
        self.claimed_by.len() < usize::from(self.max_users.max(1))
    }

    pub fn is_available_at(&self, now_tick: u64, agent: Option<AgentId>) -> bool {
        if let Some(a) = agent
            && self.claimed_by.contains(&a)
        {
            return true;
        }
        self.users_at(now_tick) < usize::from(self.max_users.max(1))
    }
    fn deadline_active(&self, actor: AgentId, now: u64) -> bool {
        self.claim_until
            .iter()
            .find(|&&(a, _)| a == actor)
            .is_none_or(|&(_, until)| until > now)
    }

    pub(crate) fn held_at(&self, actor: AgentId, now: u64) -> bool {
        self.claimed_by.contains(&actor) && self.deadline_active(actor, now)
    }

    pub(crate) fn users_at(&self, now_tick: u64) -> usize {
        self.claimed_by
            .iter()
            .filter(|&&actor| self.deadline_active(actor, now_tick))
            .count()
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
const BIN: i32 = 48;

#[derive(Clone, Debug, Default)]
pub struct AffordanceRegistry {
    next_id: u64,
    items: FxHashMap<u64, AdvertisedAffordance>,
    by_kind: FxHashMap<AffordanceKind, Vec<u64>>,
    by_area: FxHashMap<(AffordanceKind, i32, i32), Vec<u64>>,
    // A mutable handle can create a lease directly. Recheck touched handles
    // on the next expiry pass and retain only those with live reservations.
    claimed: FxHashSet<u64>,
    by_building: FxHashMap<Point, Vec<u64>>,
    by_position: FxHashMap<StoreyPosition, smallvec::SmallVec<[u64; 1]>>,
    by_standing: FxHashMap<StoreyPosition, smallvec::SmallVec<[u64; 4]>>,
}

impl AffordanceRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.next_id = 0;
        self.items.clear();
        self.by_kind.clear();
        self.by_area.clear();
        self.claimed.clear();
        self.by_building.clear();
        self.by_position.clear();
        self.by_standing.clear();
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
        self.declare(
            kind,
            at,
            building,
            (None, None),
            (requires_power, requires_water, max_users),
            base_score,
        )
    }

    pub(super) fn register_installed(
        &mut self,
        kind: AffordanceKind,
        side: worldgen::furnishing::service::WorkingSide,
        support: Option<Point>,
        building: Point,
        power: bool,
        water: bool,
    ) -> u64 {
        self.declare(
            kind,
            side.at,
            building,
            (Some(side.approach), support),
            (power, water, 1),
            100,
        )
    }

    /// Import only the permanent bindings. The live catalogue owns IDs
    /// and custody, including any controls a prior survey already found.
    pub(crate) fn install_catalogue(&mut self, site: Point, surveyed: &Self) {
        for a in surveyed.affordances_in_building(site) {
            self.declare(
                a.kind,
                a.at,
                site,
                (a.working, a.support),
                (a.requires_power, a.requires_water, a.max_users),
                a.base_score,
            );
        }
    }

    pub(super) fn declare(
        &mut self,
        kind: AffordanceKind,
        at: StoreyPosition,
        building: Point,
        (working, support): (Option<Point>, Option<Point>),
        requirements: (bool, bool, u8),
        base_score: u16,
    ) -> u64 {
        let (requires_power, requires_water, max_users) = requirements;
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
            working,
            support,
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
        let bin = (
            aff.kind,
            aff.at.point.x.div_euclid(BIN),
            aff.at.point.y.div_euclid(BIN),
        );
        self.by_area.entry(bin).or_default().push(id);
        if !aff.claimed_by.is_empty() {
            self.claimed.insert(id);
        }
        self.by_building.entry(aff.building).or_default().push(id);
        self.by_position.entry(aff.at).or_default().push(id);
        if let Some(standing) = aff.standing() {
            self.by_standing.entry(standing).or_default().push(id);
        }
        self.items.insert(id, aff);
    }

    pub fn at_position(&self, at: StoreyPosition) -> impl Iterator<Item = &AdvertisedAffordance> {
        self.by_position
            .get(&at)
            .into_iter()
            .flatten()
            .filter_map(|id| self.items.get(id))
    }

    /// Follow a route back to its controls. A fitted solid is indexed
    /// here by its working square. Unmounted stops keep their own cell.
    pub(crate) fn at_destination(
        &self,
        at: StoreyPosition,
    ) -> impl Iterator<Item = &AdvertisedAffordance> {
        self.operated_from(at)
            .chain(self.at_position(at).filter(|ad| ad.working.is_none()))
    }

    pub(crate) fn operated_from(
        &self,
        at: StoreyPosition,
    ) -> impl Iterator<Item = &AdvertisedAffordance> {
        self.by_standing
            .get(&at)
            .into_iter()
            .flatten()
            .filter_map(|id| self.items.get(id))
    }

    pub fn get(&self, id: u64) -> Option<&AdvertisedAffordance> {
        self.items.get(&id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut AdvertisedAffordance> {
        let item = self.items.get_mut(&id)?;
        self.claimed.insert(id);
        Some(item)
    }

    /// Installation is structural. A current lease can make an installed
    /// service unavailable to a second actor without removing the service.
    pub fn has_kind(&self, kind: AffordanceKind, building: Option<Point>) -> bool {
        let Some(county) = self.by_kind.get(&kind) else {
            return false;
        };
        let Some(site) = building else {
            return !county.is_empty();
        };
        let Some(address) = self.by_building.get(&site) else {
            return false;
        };
        let ids = if address.len() < county.len() {
            address
        } else {
            county
        };
        ids.iter().any(|id| {
            self.items
                .get(id)
                .is_some_and(|a| a.kind == kind && a.building == site)
        })
    }

    /// Query nearby services without scanning the county. Use signed floor
    /// distance at ranking time so stacked venues remain separate.
    pub(crate) fn nearby(
        &self,
        kind: AffordanceKind,
        from: Point,
        radius: u16,
    ) -> impl Iterator<Item = &AdvertisedAffordance> {
        let r = i32::from(radius);
        let xs =
            from.x.saturating_sub(r).div_euclid(BIN)..=from.x.saturating_add(r).div_euclid(BIN);
        let ys =
            from.y.saturating_sub(r).div_euclid(BIN)..=from.y.saturating_add(r).div_euclid(BIN);
        ys.flat_map(move |y| xs.clone().map(move |x| (kind, x, y)))
            .filter_map(|key| self.by_area.get(&key))
            .flatten()
            .filter_map(|id| self.items.get(id))
            .filter(move |a| {
                from.x
                    .abs_diff(a.at.point.x)
                    .saturating_add(from.y.abs_diff(a.at.point.y))
                    <= u32::from(radius)
            })
    }

    fn nearest_matching(
        &self,
        kind: AffordanceKind,
        from: StoreyPosition,
        building: Option<Point>,
        accepts: impl Fn(&AdvertisedAffordance) -> bool,
    ) -> Option<&AdvertisedAffordance> {
        let rank = |a: &&AdvertisedAffordance| {
            let dist = u64::from(a.at.point.x.abs_diff(from.point.x))
                + u64::from(a.at.point.y.abs_diff(from.point.y))
                + u64::from(a.at.level.abs_diff(from.level)) * 10;
            (dist, a.id)
        };
        let county = self.by_kind.get(&kind)?;
        if let Some(site) = building {
            let address = self.by_building.get(&site)?;
            if address.len() < county.len() {
                return address
                    .iter()
                    .filter_map(|id| self.items.get(id))
                    .filter(|a| a.kind == kind && accepts(a))
                    .min_by_key(rank);
            }
        } else if county.len() > 64 {
            const LOCAL: u16 = 36;
            if let Some(hit) = self
                .nearby(kind, from.point, LOCAL)
                .filter(|a| accepts(a))
                .min_by_key(rank)
                && rank(&hit).0 <= u64::from(LOCAL)
            {
                return Some(hit);
            }
        }
        county
            .iter()
            .filter_map(|id| self.items.get(id))
            .filter(|a| building.is_none_or(|site| site == a.building) && accepts(a))
            .min_by_key(rank)
    }

    pub fn find_nearest(
        &self,
        kind: AffordanceKind,
        from: StoreyPosition,
        building: Option<Point>,
    ) -> Option<&AdvertisedAffordance> {
        self.nearest_matching(kind, from, building, |ad| self.available(ad, 0, None))
    }

    /// Check the service's lease and every control sharing its work space.
    /// Expired leases stop blocking even before the registry's next sweep.
    pub fn available(&self, ad: &AdvertisedAffordance, tick: u64, actor: Option<AgentId>) -> bool {
        if !ad.is_available_at(tick, actor) {
            return false;
        }
        let Some(standing) = ad.standing() else {
            return true;
        };
        self.operated_from(standing)
            .filter(|other| other.id != ad.id)
            .all(|other| {
                other
                    .claimed_by
                    .iter()
                    .all(|&id| Some(id) == actor || !other.held_at(id, tick))
            })
    }

    pub fn claim(&mut self, id: u64, agent: AgentId) -> bool {
        self.get(id)
            .is_some_and(|ad| self.available(ad, 0, Some(agent)))
            && self.get_mut(id).is_some_and(|a| a.claim(agent))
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
        self.get(key)
            .is_some_and(|ad| self.available(ad, now_tick, Some(agent_id)))
            && self
                .get_mut(key)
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
        self.claimed.retain(|id| {
            self.items.get_mut(id).is_some_and(|item| {
                item.expire(now_tick);
                !item.claimed_by.is_empty()
            })
        });
    }

    pub fn find_nearest_available(
        &self,
        kind: AffordanceKind,
        from: StoreyPosition,
        building: Option<Point>,
        now_tick: u64,
        agent: Option<AgentId>,
    ) -> Option<&AdvertisedAffordance> {
        self.nearest_matching(kind, from, building, |item| {
            self.available(item, now_tick, agent)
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
        self.claimed.retain(|id| {
            self.items.get_mut(id).is_some_and(|item| {
                item.release(agent);
                !item.claimed_by.is_empty()
            })
        });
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_working_square_is_exclusive_across_controls_and_survives_reload() {
        use worldgen::furnishing::service::WorkingSide;
        let mut registry = AffordanceRegistry::default();
        let site = Point::new(9, 19);
        let side = WorkingSide {
            at: StoreyPosition {
                point: Point::new(11, 22),
                level: 3,
            },
            approach: Point::new(12, 22),
            facing: 1,
        };
        let fridge =
            registry.register_installed(AffordanceKind::Fridge, side, None, site, true, false);
        let stove =
            registry.register_installed(AffordanceKind::Stove, side, None, site, true, false);
        let opposite = WorkingSide {
            at: StoreyPosition {
                point: Point::new(13, 22),
                ..side.at
            },
            facing: 3,
            ..side
        };
        let toaster =
            registry.register_installed(AffordanceKind::Toaster, opposite, None, site, true, false);
        let upstairs = registry.register_installed(
            AffordanceKind::Toaster,
            WorkingSide {
                at: StoreyPosition {
                    level: 4,
                    ..side.at
                },
                ..side
            },
            None,
            site,
            true,
            false,
        );
        let first = AgentId(3);
        let second = AgentId(8);
        assert!(registry.claim_affordance_at(first, fridge, 9, 13));
        let (next, records) = registry.snapshot_parts();
        let json = serde_json::to_string(&records).expect("serialize controls");
        registry.restore_parts(next, serde_json::from_str(&json).expect("read controls"));
        assert!(!registry.claim_affordance_at(second, stove, 12, 24));
        assert!(!registry.claim_affordance_at(second, toaster, 12, 24));
        assert!(registry.claim_affordance_at(second, upstairs, 12, 24));
        assert_eq!(
            registry
                .find_nearest_available(AffordanceKind::Toaster, side.at, None, 12, Some(first))
                .expect("restored control")
                .id,
            toaster
        );
        assert!(
            registry
                .find_nearest_available(AffordanceKind::Stove, side.at, None, 12, Some(second))
                .is_none()
        );
        assert!(registry.claim_affordance_at(second, stove, 13, 19));
        assert!(!registry.claim_affordance_at(first, fridge, 13, 23));
        registry.release_affordance(second, stove);
        assert!(registry.claim_affordance_at(first, fridge, 14, 23));
    }

    #[test]
    fn a_busy_counter_is_still_installed_and_keeps_its_original_role() {
        let mut r = AffordanceRegistry::new();
        let site = Point::new(34, 51);
        let at = StoreyPosition {
            point: Point::new(31, 56),
            level: 0,
        };
        let kind = AffordanceKind::ShopCounter;
        let id = r.register(kind, at, site, true, false, 70, 1);
        assert!(r.claim_affordance_at(AgentId(4), id, 2, 11));
        let (seq, rows) = r.snapshot_parts();
        r.restore_parts(seq, rows);
        for place in [None, Some(site)] {
            assert!(r.has_kind(kind, place));
            assert!(r.find_nearest(kind, at, place).is_none());
            assert!(
                r.find_nearest_available(kind, at, place, 5, Some(AgentId(4)))
                    .is_some()
            );
            assert!(
                r.find_nearest_available(kind, at, place, 5, Some(AgentId(5)))
                    .is_none()
            );
        }
        assert!(!r.has_kind(kind, Some(at.point)));
    }

    #[test]
    fn spatial_search_matches_full_ranking_and_expires_restored_claims() {
        let mut registry = AffordanceRegistry::new();
        let toilet = AffordanceKind::Toilet;
        let mut ids = Vec::new();
        for x in -90i32..=90 {
            let point = Point::new(x * 3, (x * 7).rem_euclid(53) - 26);
            let at = StoreyPosition {
                point,
                level: (x.rem_euclid(9) - 2) as i8,
            };
            let building = Point::new(x.div_euclid(7), 0);
            ids.push(registry.register(toilet, at, building, false, true, 80, 1));
        }
        for &key in ids.iter().step_by(4) {
            assert!(registry.claim_affordance_at(AgentId(2), key, 0, 20));
        }
        let (next, mut frozen) = registry.snapshot_parts();
        frozen.reverse();
        registry.restore_parts(next, frozen);
        for x in -110..=110 {
            let from = StoreyPosition {
                point: Point::new(3 * x, -15),
                level: -1,
            };
            for building in [None, Some(Point::new(x.div_euclid(7), 0))] {
                let expected = registry
                    .items
                    .values()
                    .filter(|a| a.is_available() && building.is_none_or(|b| a.building == b))
                    .min_by_key(|a| {
                        (
                            from.point.x.abs_diff(a.at.point.x)
                                + from.point.y.abs_diff(a.at.point.y)
                                + u32::from(from.level.abs_diff(a.at.level)) * 10,
                            a.id,
                        )
                    })
                    .map(|a| a.id);
                assert_eq!(
                    registry.find_nearest(toilet, from, building).map(|a| a.id),
                    expected
                );
                assert_eq!(
                    registry
                        .find_nearest_available(toilet, from, building, 19, None)
                        .map(|a| a.id),
                    expected
                );
            }
        }
        registry.expire_claims(20);
        assert!(registry.claimed.is_empty());
        assert!(registry.get_mut(ids[2]).expect("item").claim(AgentId(3)));
        registry.expire_claims(21);
        assert!(!registry.get(ids[2]).expect("item").is_available());
        registry.release_all_for(AgentId(3));
        assert!(registry.claimed.is_empty());
        registry.clear();
        assert_eq!(registry.nearby(toilet, Point::new(0, 0), 24).count(), 0);
    }
}
