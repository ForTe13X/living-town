//! Generated inhabitants anchored to a dwelling or public workplace. Only the
//! occupied site does spatial work. On returning, its people have grown hungry
//! during the elapsed time, while stock and any parcel in transit persist.
mod attention;
mod bank;
pub mod bonds;
mod cinema;
mod clinical;
mod lodging;
mod paths;
mod plan;
mod pottery;
mod reception;
mod simulation;
mod social;
pub use attention::{Initiative, Neighbor, Reception};
pub(crate) const CONVERSATION_TICKS: u64 = 32;
mod vocational;
mod warehouse;
pub use social::Acquaintance;
pub use warehouse::{WarehouseAction, WarehouseContact, WarehouseEvent, WarehouseWork};
#[cfg(test)]
mod tests;

use super::{Sandbox, stock::ItemKind};
use crate::agents::spatial::TileOccupancyGrid;
use plan::{Plan, identity};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use worldgen::{
    Point,
    storeys::{StoreyPosition, plan_building},
};

/// Zero-alloc 2 m flat Spatial Hash Grid occupancy set replacing `BTreeSet<StoreyPosition>` on hot paths.
#[derive(Clone, Debug, Default)]
pub(super) struct OccupiedGrid(TileOccupancyGrid);

impl OccupiedGrid {
    pub(super) fn contains(&self, pos: &StoreyPosition) -> bool {
        self.0.contains(pos.point.x, pos.point.y, pos.level)
    }

    pub(super) fn insert(&mut self, pos: StoreyPosition) -> bool {
        self.0.insert(pos.point.x, pos.point.y, pos.level)
    }

    pub(super) fn remove(&mut self, pos: &StoreyPosition) -> bool {
        self.0.remove(pos.point.x, pos.point.y, pos.level)
    }

    pub(super) fn clear(&mut self) {
        self.0.clear();
    }
}

impl Extend<StoreyPosition> for OccupiedGrid {
    fn extend<T: IntoIterator<Item = StoreyPosition>>(&mut self, iter: T) {
        for pos in iter {
            self.insert(pos);
        }
    }
}

impl FromIterator<StoreyPosition> for OccupiedGrid {
    fn from_iter<T: IntoIterator<Item = StoreyPosition>>(iter: T) -> Self {
        let mut grid = Self(TileOccupancyGrid::new());
        grid.extend(iter);
        grid
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Activity {
    Walking,
    Working,
    Eating,
    Resting,
    Waiting,
    Browsing,
}

impl Activity {
    pub fn label(self) -> &'static str {
        match self {
            Self::Walking => "Walking",
            Self::Working => "Working",
            Self::Eating => "Eating",
            Self::Resting => "Resting",
            Self::Waiting => "Waiting",
            Self::Browsing => "Browsing the wall shelf",
        }
    }
}

/// Stable work and break preferences derived from each person's identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Temperament {
    Steady,
    Industrious,
    Easygoing,
}

impl Temperament {
    fn for_id(id: u64) -> Self {
        match (id >> 8) % 3 {
            0 => Self::Steady,
            1 => Self::Industrious,
            _ => Self::Easygoing,
        }
    }

    fn break_interval(self) -> u32 {
        match self {
            Self::Steady => 3,
            Self::Industrious => 5,
            Self::Easygoing => 2,
        }
    }
}

/// A reply to an offer within reach. A blocked interaction has no reply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MealReply {
    Accepted,
    Full,
    AlreadyServed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Resident {
    pub id: u64,
    pub name: String,
    pub occupation: &'static str,
    pub interior_use: worldgen::furnishing::InteriorUse,
    pub temperament: Temperament,
    pub appearance: u64,
    pub age_years: u8,
    pub social: Option<Acquaintance>,
    pub at: StoreyPosition,
    /// The physical chair occupied while at rest.
    pub seated_at: Option<StoreyPosition>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home_activity: Option<worldgen::furnishing::activity::ActivityKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home_activity_fixture: Option<StoreyPosition>,
    /// Station visible from this occupied cushion at the current simulation tick.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub watching: Option<crate::television::TelevisionChannel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assigned_seat: Option<StoreyPosition>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assigned_projector: Option<StoreyPosition>,
    /// The assigned cot, including a private room when its generator models individual beds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patient_bed: Option<StoreyPosition>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guest_bed: Option<StoreyPosition>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resting_at: Option<StoreyPosition>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub linen_for: Option<StoreyPosition>,
    /// A twin-room linen parcel is assigned to an individual mattress.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub linen_bed: Option<StoreyPosition>,
    /// Receiver assigned to this medical supply aide, even between trips.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clinical_counter: Option<StoreyPosition>,
    /// Reserve shelf debited for the medical item currently in the aide's custody.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clinical_source: Option<StoreyPosition>,
    /// This branch's staffed service window, for its teller and assigned customer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bank_counter: Option<StoreyPosition>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warehouse_work: Option<WarehouseWork>,
    /// Clockwise from north, in quarter turns.
    pub facing: u8,
    pub activity: Activity,
    pub hunger: u8,
    pub meals: u32,
    pub jobs: u32,
    pub deliveries: u32,
    pub carrying: Option<ItemKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dna: Option<crate::resident_dna::ResidentDNA>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct Address {
    building: Point,
    level: i8,
    home: Option<Point>,
}

/// A separate, stable shift at the mill's loading dock.
pub(crate) fn yard_porter(seed: u64, mill: Point) -> (u64, String) {
    let address = Address {
        building: mill,
        level: 0,
        home: None,
    };
    let id = plan::identity(seed, address, 65_535);
    (id, plan::name(id))
}

pub(crate) fn market_porter_identity(seed: u64, court: Point) -> u64 {
    plan::identity(
        seed,
        Address {
            building: court,
            level: 0,
            home: None,
        },
        65_534,
    )
}

pub(crate) fn grocery_handler_identity(seed: u64, shop: Point) -> u64 {
    plan::identity(
        seed,
        Address {
            building: shop,
            level: 0,
            home: None,
        },
        65_533,
    )
}

pub(crate) fn grocery_unloader_identity(seed: u64, shop: Point) -> u64 {
    plan::identity(
        seed,
        Address {
            building: shop,
            level: 0,
            home: None,
        },
        65_532,
    )
}

/// The outdoor resident assigned to a signed home-to-amenity transit trip.
pub(crate) fn bus_commuter_identity(seed: u64, home: Point) -> u64 {
    plan::identity(
        seed,
        Address {
            building: home,
            level: 0,
            home: None,
        },
        65_531,
    )
}

pub(crate) fn potter_id(seed: u64, shop: &worldgen::regional::PotteryShop) -> u64 {
    plan::identity(
        seed,
        Address {
            building: shop.building,
            level: shop.level,
            home: None,
        },
        0,
    )
}

impl Address {
    /// The room entrance identifies a private unit even when its
    /// household's pantry and every bed are elsewhere in the room.
    pub(crate) fn dwelling(building: Point, level: i8, entrance: Option<Point>) -> Self {
        Self {
            building,
            level,
            home: entrance,
        }
    }

    fn leased(self, world: &Sandbox) -> bool {
        let Some(plan) = world
            .active_building_plan()
            .filter(|p| p.id == self.building)
        else {
            return false;
        };
        // A pantry can be downstairs from the room we just entered.
        // Use the same private-floor survey that keeps an existing local
        // household off the rental market. Shared stairs confer no rights.
        if self.home.is_none()
            && self.level != 0
            && world.households().iter().any(|hh| {
                hh.building == self.building
                    && world
                        .leased_home(hh.building, hh.home)
                        .is_some_and(|lease| {
                            lease
                                .additional_sites(self.building)
                                .any(|site| site == self)
                        })
            })
        {
            return true;
        }
        let unit = match self.home {
            Some(entrance) => {
                let Some(u) = plan
                    .dwellings
                    .iter()
                    .find(|u| u.entrance.level == self.level && u.entrance.point == entrance)
                else {
                    // A patient room has its own occupants.
                    return false;
                };
                Some(u)
            }
            None if plan.dwellings.is_empty()
                && crate::households::is_residential_kind(plan.kind) =>
            {
                None
            }
            // The shop, reception or shared landing may have its own staff.
            None => return false,
        };
        world.households().iter().any(|hh| {
            hh.building == self.building
                && hh.home.level == self.level
                && unit.is_none_or(|u| u.cells.binary_search(&hh.home.point).is_ok())
        })
    }

    fn current(world: &Sandbox) -> Option<Self> {
        if world.active_subway_station().is_some() {
            return None;
        }
        Some(Self {
            building: world
                .active_building_plan()
                .map(|b| b.id)
                .or_else(|| world.lodging_court_address())?,
            level: world.player_level(),
            home: world
                .occupied_dwelling()
                .or_else(|| world.occupied_patient_room())
                .map(|d| d.entrance.point),
        })
    }

    fn visitor_here(self, world: &Sandbox, p: Point) -> bool {
        self.level == world.player_level() && p == world.player()
    }

    fn at(self, point: Point) -> StoreyPosition {
        StoreyPosition {
            point,
            level: self.level,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Person {
    point: Point,
    /// Present only while a travelling worker is on another storey of this property.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    away_level: Option<i8>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    lounge_seated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    home_activity: Option<crate::home_activity::HomeActivityUse>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    portion: Option<ItemKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    linen_for: Option<Point>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    linen_bed: Option<Point>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    clinical_source: Option<Point>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pottery_water: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pottery_racked: bool,
    /// The last overnight stay on gallery properties that assign individual linen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lodging_night: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    warehouse: Option<warehouse::State>,
    facing: u8,
    activity: Activity,
    hunger: u8,
    hold: u8,
    meals: u32,
    jobs: u32,
    deliveries: u32,
    parcel: Option<ItemKind>,
}

impl Person {
    fn wants_meal(&self) -> bool {
        self.portion.is_none() && self.hunger >= 10
    }

    fn at(&self, key: Address) -> StoreyPosition {
        StoreyPosition {
            point: self.point,
            level: self.away_level.unwrap_or(key.level),
        }
    }

    // Site life owns the position, task and appetite. Project all three
    // together for dialogue, movement and the binary save's packed needs.
    fn project(
        &self,
        address: Address,
        k: &mut crate::agents::AgentKinematic,
        w: &mut crate::agents::AgentWarm,
        needs: &mut crate::needs::NeedsPacked,
    ) {
        let at = self.at(address);
        k.pos_x = at.point.x;
        k.pos_y = at.point.y;
        k.level = at.level;
        k.goal_x = k.pos_x;
        k.goal_y = k.pos_y;
        k.blocked_ticks = 0;
        k.sub_x = 0;
        k.sub_y = 0;
        k.vel_x = 0;
        k.vel_y = 0;
        k.facing = self.facing;
        k.activity = self.activity as u8;
        k.hold = self.hold;
        w.hunger = self.hunger;
        needs.hunger = self.hunger;
        w.meals = self.meals;
        w.jobs = self.jobs;
        w.set_carrying(self.parcel.or(self.portion));
    }

    fn sync_agent(
        &self,
        address: Address,
        id: crate::agents::AgentId,
        agents: &mut crate::agents::AgentStore,
    ) {
        let slot = id.0 as usize;
        if let (Some(k), Some(w), Some(needs)) = (
            agents.kinematics.get_mut(slot),
            agents.warm.get_mut(slot),
            agents.needs.get_mut(slot),
        ) {
            self.project(address, k, w, needs);
        }
    }

    fn meal(&mut self) {
        self.meals = self.meals.saturating_add(1);
        self.hunger = 0;
        self.activity = Activity::Eating;
        self.hold = 3;
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Site {
    address: Address,
    last_tick: u64,
    people: Vec<Person>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    used_beds: BTreeSet<Point>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bank_customer: Option<crate::bank::BankCustomer>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    meetings: Vec<social::Meeting>,
    #[serde(default, skip_serializing_if = "is_original_roster")]
    roster: u8,
    #[serde(skip)]
    duties: Vec<plan::Duties>,
}

fn is_original_roster(value: &u8) -> bool {
    *value == 0
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LifeState {
    version: u8,
    clock: u64,
    sites: Vec<Site>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    bonds: std::collections::BTreeMap<u64, bonds::Bond>,
    #[serde(skip)]
    attention: Option<attention::Attention>,
    #[serde(skip)]
    occupied: OccupiedGrid,
    #[serde(skip)]
    plan: Option<std::sync::Arc<Plan>>,
    #[serde(skip)]
    mill_floor_plan: Option<std::sync::Arc<Plan>>,
    #[serde(skip)]
    lodging_floors: std::collections::BTreeMap<Address, std::sync::Arc<Plan>>,
}

impl Default for LifeState {
    fn default() -> Self {
        Self {
            version: 1,
            clock: 0,
            sites: vec![],
            bonds: Default::default(),
            attention: None,
            occupied: OccupiedGrid(TileOccupancyGrid::new()),
            plan: None,
            mill_floor_plan: None,
            lodging_floors: Default::default(),
        }
    }
}

impl LifeState {
    pub(crate) fn clock(&self) -> u64 {
        self.clock
    }
    pub(super) fn elapse_outdoors(&mut self, ticks: u64) {
        self.clock = self.clock.saturating_add(ticks);
        self.attention = None;
        self.plan = None;
        self.mill_floor_plan = None;
        self.lodging_floors.clear();
    }

    /// A resident on a local roster has already taken a step in `run_shift`.
    /// The crowd can see that occupant but cannot exchange places with them.
    /// Use the stable identity, since promotion, loading and possession change slots.
    pub(super) fn hold_site_positions(
        &self,
        seed: u64,
        agents: &mut crate::agents::AgentStore,
        tiers: &mut crate::tiers::TierSim,
    ) {
        for site in &self.sites {
            for (slot, person) in site.people.iter().enumerate() {
                let Some(id) = agents.slot_for_stable_id(identity(seed, site.address, slot)) else {
                    continue;
                };
                if Some(id) == tiers.controlled_actor {
                    continue;
                }
                let Some(k) = agents.get_kinematic_mut(id) else {
                    continue;
                };
                if k.flags & crate::agents::FLAG_IN_TRANSIT != 0 {
                    continue;
                }
                let at = person.at(site.address);
                // Old saves can still contain the goal recorded when the slot spawned.
                k.goal_x = at.point.x;
                k.goal_y = at.point.y;
                tiers.hold_position(id, at);
            }
        }
    }

    // An old slot-zero resident may have inherited the player's location,
    // inventory indicator and meal count before the save was written.
    pub(super) fn recover_site_resident(
        &self,
        seed: u64,
        k: &mut crate::agents::AgentKinematic,
        w: &mut crate::agents::AgentWarm,
        needs: &mut crate::needs::NeedsPacked,
    ) -> bool {
        for site in &self.sites {
            for (slot, person) in site.people.iter().enumerate() {
                if identity(seed, site.address, slot) == w.stable_id {
                    person.project(site.address, k, w, needs);
                    k.flags &= !(crate::agents::FLAG_SEATED | crate::agents::FLAG_IN_TRANSIT);
                    return true;
                }
            }
        }
        false
    }

    pub(crate) fn oldest_roster(&self) -> Option<u8> {
        self.sites.iter().map(|s| s.roster).min()
    }

    pub(crate) fn stock_claims(&self) -> (Vec<ItemKind>, u64) {
        let mut parcels = Vec::new();
        let mut meals = 0;
        for person in self.sites.iter().flat_map(|s| &s.people) {
            parcels.extend(person.parcel);
            parcels.extend(person.portion);
            if person.pottery_water {
                parcels.push(ItemKind::WaterMeasure);
            }
            meals += u64::from(person.meals);
        }
        (parcels, meals)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.clock == 0 && self.sites.is_empty()
    }

    pub(crate) fn has_occupants(&self, key: Address) -> bool {
        self.index(key)
            .is_ok_and(|i| !self.sites[i].people.is_empty())
    }

    fn index(&self, at: Address) -> Result<usize, usize> {
        self.sites.binary_search_by_key(&at, |s| s.address)
    }
}

impl Sandbox {
    pub(crate) fn resident_at(&self, at: StoreyPosition) -> bool {
        self.life.occupied.contains(&at)
    }

    #[cfg(test)]
    pub(super) fn set_resident_presence(&mut self, at: StoreyPosition, present: bool) {
        if present {
            self.life.occupied.insert(at);
        } else {
            self.life.occupied.remove(&at);
        }
    }

    pub fn inhabitant_tick(&self) -> u64 {
        self.life.clock
    }

    /// Signed starting and waiting places of the fitted crew on this pottery floor,
    /// including people whose shift has not started yet.
    pub fn pottery_crew_stands(&self) -> Vec<StoreyPosition> {
        let Some(shop) = self
            .active_building_plan()
            .and_then(|b| crate::pottery::shop(self.worldgen(), b.id))
        else {
            return Vec::new();
        };
        let key = Address {
            building: shop.building,
            level: self.player_level(),
            home: None,
        };
        let Some(plan) = self.address_plan(&mut None, key) else {
            return Vec::new();
        };
        plan.starts
            .iter()
            .copied()
            .chain(plan.pottery_idle.into_iter().flatten())
            .map(|p| key.at(p))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    pub(crate) fn resident_pianos(
        &self,
    ) -> impl Iterator<Item = (StoreyPosition, StoreyPosition, u64)> + '_ {
        let building = self.active_building_plan().map(|b| b.id);
        self.life
            .sites
            .iter()
            .filter(move |s| {
                Some(s.address.building) == building && s.address.level == self.player_level()
            })
            .filter(|s| s.last_tick == self.life.clock)
            .flat_map(|s| s.people.iter())
            .filter_map(|p| p.home_activity)
            .filter(|a| a.kind == worldgen::furnishing::activity::ActivityKind::Music)
            .map(|a| (a.fixture, a.position, a.started_tick))
    }

    pub(crate) fn hotel_clerk(&self, building: Point, staff: Point) -> Option<u64> {
        let key = Address {
            building,
            level: 0,
            home: None,
        };
        let site = &self.life.sites[self.life.index(key).ok()?];
        if site.last_tick != self.life.clock {
            return None;
        }
        site.duties
            .iter()
            .zip(&site.people)
            .enumerate()
            .find_map(|(slot, (duty, person))| {
                let post = duty.reception?;
                (post.staff == staff
                    && person.at(key) == key.at(staff)
                    && person.activity == Activity::Working
                    && person.facing == post.facing)
                    .then(|| identity(self.seed(), key, slot))
            })
    }

    /// Zero-allocation UI name lookup by stable resident/agent ID.
    pub fn resident_name_parts(&self, id: u64) -> (&'static str, &'static str) {
        crate::agents::AgentStore::name_parts(id)
    }

    /// Lazy UI name formatting by stable resident/agent ID (no full `Vec<Resident>` clone).
    pub fn resident_name(&self, id: u64) -> String {
        crate::agents::AgentStore::name_for_stable_id(id)
    }

    /// Zero-allocation count of residents at the player's current address.
    pub fn resident_count_here(&self) -> usize {
        let Some(key) = Address::current(self) else {
            return 0;
        };
        let Ok(index) = self.life.index(key) else {
            return 0;
        };
        self.life.sites[index].people.len()
    }

    /// Only the occupied address reports live site positions. Do not update schedules,
    /// synthesize a crowd, or build avatars just because the player opened the map.
    pub fn observed_site_positions(&self) -> impl Iterator<Item = (u64, Point)> + '_ {
        let current = Address::current(self).and_then(|key| {
            self.life
                .index(key)
                .ok()
                .map(|i| (key, &self.life.sites[i]))
        });
        current.into_iter().flat_map(move |(key, site)| {
            site.people
                .iter()
                .enumerate()
                .map(move |(slot, person)| (identity(self.seed(), key, slot), person.at(key).point))
        })
    }

    pub fn inhabitants(&self) -> Vec<Resident> {
        let Some(key) = Address::current(self) else {
            return vec![];
        };
        let mut people = self.people_at_address(key);
        if self.is_gallery_motel(key.building) {
            people.retain(|p| p.at.level == key.level);
            if key.level == 0
                && let Some(attendant) = self.gallery_linen_attendant()
                && attendant.at.level == 0
            {
                people.push(attendant);
            }
        }
        for resident in &mut people {
            crate::urban_demographics::hydrate_resident_from_agent(
                resident,
                &self.agents,
                &self.households,
            );
            resident.dna = Some(
                self.agents
                    .dna_for_stable_id(resident.id)
                    .unwrap_or_else(|| {
                        let culture = (plan::mix(resident.id ^ 0x4355_4c54) % 12) as u8;
                        let birth_year = crate::resident_dna::DNA_REFERENCE_YEAR
                            .saturating_sub(u16::from(resident.age_years));
                        crate::resident_dna::ResidentDNA::from_resident(
                            resident.id,
                            birth_year,
                            culture,
                            resident.occupation,
                            resident.interior_use,
                            resident.temperament,
                            resident.appearance,
                        )
                    }),
            );
        }
        people
    }

    /// The linen attendant assigned to upper gallery rooms, including a trip to grade stores.
    pub fn gallery_linen_attendant(&self) -> Option<Resident> {
        let key = Address::current(self)?;
        if !self.is_gallery_motel(key.building) {
            return None;
        }
        self.people_at_address(Address {
            level: 1,
            home: None,
            ..key
        })
        .into_iter()
        .find(|p| p.occupation == "Linen attendant")
    }

    /// The actual production-floor roster, with its signed positions and carried
    /// stock. Looking down from either gallery never moves a worker upstairs.
    pub fn mill_floor_workers(&self) -> Vec<Resident> {
        let Some(site) = self.active_mill_gallery_site() else {
            return vec![];
        };
        self.people_at_address(Address {
            building: site.id,
            level: 0,
            home: None,
        })
    }

    fn people_at_address(&self, key: Address) -> Vec<Resident> {
        let Ok(index) = self.life.index(key) else {
            return vec![];
        };
        let duties = &self.life.sites[index].duties;
        self.life.sites[index]
            .people
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let id = identity(self.seed(), key, i);
                let seat = p
                    .lounge_seated
                    .then_some((p.point, p.facing))
                    .or_else(|| {
                        p.home_activity
                            .filter(|a| {
                                a.kind != worldgen::furnishing::activity::ActivityKind::Music
                            })
                            .map(|a| (a.position.point, a.facing))
                    })
                    .or_else(|| duties[i].occupied_seat(p));
                let age_years = 18 + (plan::mix(id.rotate_right(17)) % 59) as u8;
                let occupation = duties[i].occupation();
                let interior_use = duties[i].interior_use();
                let temperament = Temperament::for_id(id);
                let appearance = plan::mix(id.rotate_left(29));
                let dna = self.agents.dna_for_stable_id(id).unwrap_or_else(|| {
                    let culture = (plan::mix(id ^ 0x4355_4c54) % 12) as u8;
                    let birth_year = crate::resident_dna::DNA_REFERENCE_YEAR
                        .saturating_sub(u16::from(age_years));
                    crate::resident_dna::ResidentDNA::from_resident(
                        id,
                        birth_year,
                        culture,
                        occupation,
                        interior_use,
                        temperament,
                        appearance,
                    )
                });
                Resident {
                    id,
                    name: plan::name(id),
                    occupation,
                    interior_use,
                    temperament,
                    appearance,
                    age_years,
                    social: social::closest(&self.life.sites[index], self.seed(), i),
                    at: p.at(key),
                    patient_bed: duties[i].patient_bed.map(|bed| key.at(bed)),
                    guest_bed: duties[i]
                        .lodging
                        .and_then(lodging::Post::bed)
                        .map(|b| key.at(b.head)),
                    resting_at: duties[i]
                        .lodging
                        .and_then(lodging::Post::bed)
                        .filter(|b| b.head == p.point && p.activity == Activity::Resting)
                        .map(|b| key.at(b.head)),
                    bank_counter: duties[i].bank.map(|p| key.at(p.counter())),
                    clinical_counter: duties[i].clinical.map(|p| key.at(p)),
                    clinical_source: p.clinical_source.map(|p| key.at(p)),
                    warehouse_work: warehouse::observe(p, id, self.life.clock),
                    linen_for: p.parcel.and(p.linen_for).map(|p| key.at(p)),
                    linen_bed: p.parcel.and(p.linen_bed).map(|p| key.at(p)),
                    seated_at: seat.map(|(s, _)| key.at(s)),
                    home_activity: p.home_activity.map(|s| s.kind),
                    home_activity_fixture: p.home_activity.map(|s| s.fixture),
                    watching: p
                        .lounge_seated
                        .then(|| {
                            self.station_from_cushion(
                                key.at(p.point),
                                p.facing,
                                self.inhabitant_tick(),
                            )
                        })
                        .flatten(),
                    assigned_seat: duties[i].row.map(|row| key.at(row.seat)),
                    assigned_projector: duties[i].projector.map(|(p, _)| key.at(p)),
                    facing: seat.map_or(p.facing, |(_, facing)| facing),
                    activity: p.activity,
                    hunger: p.hunger,
                    meals: p.meals,
                    jobs: p.jobs,
                    deliveries: p.deliveries,
                    carrying: p.parcel.or(p.portion),
                    dna: Some(dna),
                }
            })
            .collect()
    }

    pub fn offer_meal(&mut self, id: u64, item: ItemKind) -> bool {
        self.try_offer_meal(id, item) == Some(MealReply::Accepted)
    }

    /// Resolve intent, physical access and custody in one place. An unreachable
    /// resident cannot reply. Only a real transfer advances either meal counter.
    pub(super) fn try_offer_meal(&mut self, id: u64, item: ItemKind) -> Option<MealReply> {
        if !self.activity.is_free() {
            return None;
        }
        let key = Address::current(self)?;
        let gallery = self.is_gallery_motel(key.building);
        let (i, slot) = self
            .life
            .sites
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                s.address == key
                    || (gallery
                        && s.address.building == key.building
                        && s.address.level == 1
                        && s.address.home.is_none())
            })
            .find_map(|(i, s)| {
                s.people
                    .iter()
                    .enumerate()
                    .find(|(slot, p)| {
                        p.at(s.address).level == key.level
                            && identity(self.seed(), s.address, *slot) == id
                    })
                    .map(|(slot, _)| (i, slot))
            })?;
        let person = &self.life.sites[i].people[slot];
        if !person.within_reach(self)
            || !self.permits_offer(id, person.activity == Activity::Working)
        {
            return None;
        }
        if item == ItemKind::Bread
            && self.active_building_kind() == Some(worldgen::BuildingKind::Shop)
            && !self.shop_shortcut_valid(
                Neighbor {
                    id,
                    at: person.at(key),
                    noticed: false,
                },
                bonds::SocialAction::Bread,
            )
        {
            return None;
        }
        if person.portion.is_some() {
            return Some(MealReply::AlreadyServed);
        }
        if !person.wants_meal() {
            return Some(MealReply::Full);
        }
        if !self.take_carried_food(item) {
            return None;
        }
        self.sync_player_to_agent();
        self.life.sites[i].people[slot].meal();
        if let Some(agent_id) = self.agents.slot_for_stable_id(id) {
            let site = &self.life.sites[i];
            site.people[slot].sync_agent(site.address, agent_id, &mut self.agents);
        }
        Some(MealReply::Accepted)
    }

    pub fn advance_inhabitants(&mut self) {
        let mut guard = LifeGuard::new(self);
        let previous = guard.life.as_ref().expect("taken life").clock;
        let court = guard
            .world
            .active_building_plan()
            .is_none()
            .then(|| guard.world.lodging_court_address())
            .flatten();
        if let Some(entrance) = court {
            guard.world.interior = guard.world.interior_at(StoreyPosition {
                point: entrance,
                level: 0,
            });
        }
        guard
            .world
            .run_life_tick(guard.life.as_mut().expect("taken life"));
        if court.is_some() {
            guard.world.interior = None;
        }
        let clock = guard.life.as_ref().expect("taken life").clock;
        guard.world.receive_freight(clock);
        let placed = guard.world.generation_version()
            >= worldgen::regional::GROCERY_HANDLING_REGION_GENERATOR_VERSION;
        if placed {
            guard.restore();
        }
        if previous < clock {
            guard.world.sync_weather_clock(previous, clock);
            guard.world.advance_agriculture_since(clock, clock);
        }
        drop(guard);
        self.advance_transport_since(previous);
    }

    fn run_life_tick(&mut self, life: &mut LifeState) {
        life.clock = life.clock.saturating_add(1);
        life.check_attention(self);
        self.advance_pottery_clock(1);
        let Some(key) = Address::current(self) else {
            life.plan = None;
            life.mill_floor_plan = None;
            return;
        };
        // A gallery and the shop floor share one building, clock and stock ledger.
        // Always give the production shift its turn before the visited upper floor.
        if key.level > 0 && self.active_mill_gallery_site().is_some() {
            let grade = Address {
                level: 0,
                home: None,
                ..key
            };
            if let Some(plan) = self.address_plan(&mut life.mill_floor_plan, grade) {
                self.run_shift(life, &plan);
            }
        } else {
            life.mill_floor_plan = None;
        }
        let neighborhood_upper = matches!(self.worldgen(), crate::WorldSource::Region(region)
            if region.neighborhood_hall(key.building).is_some())
            && self
                .active_storeys()
                .is_some_and(|plan| plan.floor(1).is_some());
        if neighborhood_upper
            || self.is_gallery_motel(key.building)
            || crate::pottery::shop(self.worldgen(), key.building).is_some_and(|s| s.level == 1)
            || self
                .active_building_plan()
                .is_some_and(worldgen::regional::venue::neighborhood::is_neighborhood)
        {
            // Paired floors in one property share supplies and one simulation clock.
            life.lodging_floors
                .retain(|a, _| a.building == key.building);
            for level in 0..=1 {
                let address = Address {
                    level,
                    home: None,
                    ..key
                };
                let plan = life
                    .lodging_floors
                    .get(&address)
                    .cloned()
                    .or_else(|| self.address_plan(&mut None, address));
                if let Some(plan) = plan {
                    life.lodging_floors.insert(address, plan.clone());
                    self.run_shift(life, &plan);
                }
            }
            return;
        }
        if let Some(plan) = self.address_plan(&mut life.plan, key) {
            if plan.lodging.is_some()
                || !plan.clinical.is_empty()
                || plan.posts.iter().any(|d| d.reception.is_some())
            {
                life.lodging_floors.insert(key, plan.clone());
            }
            self.run_shift(life, &plan);
        }
        // Keep only this property's floor plans in memory as the player travels.
        life.lodging_floors
            .retain(|a, _| a.building == key.building);
        let clinics = clinical::alcoves(self.worldgen(), key.building);
        if clinics.is_empty()
            && !self
                .active_building_plan()
                .and_then(|b| b.resolved_storeys.as_deref())
                .is_some_and(|s| !s.lodging.is_empty())
        {
            return;
        }
        // A registered lodging or reception shift continues across a storey change.
        let other: Vec<_> = life
            .sites
            .iter()
            .filter(|s| {
                let a = s.address;
                a.building == key.building
                    && a.home.is_none()
                    && ((a != key && clinics.iter().any(|clinic| clinic.level == a.level))
                        || (a.level != key.level
                            && (s.duties.iter().any(|d| d.reception.is_some())
                                || self.active_building_plan().is_some_and(|b| {
                                    !worldgen::furnishing::lodging::guest_rooms(b, a.level)
                                        .is_empty()
                                }))))
            })
            .map(|s| s.address)
            .collect();
        for address in other {
            let plan = life
                .lodging_floors
                .get(&address)
                .cloned()
                .or_else(|| self.address_plan(&mut None, address));
            if let Some(plan) = plan {
                life.lodging_floors.insert(address, plan.clone());
                self.run_shift(life, &plan);
            }
        }
    }

    fn address_plan(
        &self,
        cache: &mut Option<std::sync::Arc<Plan>>,
        key: Address,
    ) -> Option<std::sync::Arc<Plan>> {
        if cache.as_ref().is_none_or(|p| p.key != key) {
            let building = self.active_building_plan()?;
            let floor = self.active_interior()?.floor(key.level)?;
            *cache = Some(std::sync::Arc::new(Plan::build(
                building,
                floor,
                key,
                self,
                self.active_patient_rooms(),
            )));
        }
        cache.clone()
    }

    fn run_shift(&mut self, life: &mut LifeState, plan: &Plan) {
        let key = plan.key;
        if key.level == 0 && life.clock % 24 == 1 {
            self.order_produce(key.building, life.clock);
        }
        if plan.starts.is_empty() {
            return;
        }
        let site_idx = match life.sites.binary_search_by_key(&key, |s| s.address) {
            Ok(i) => i,
            Err(i) => {
                // Keep existing rosters and histories. A leased address
                // already has residents, and a standalone washroom has
                // no sales or work posts to staff.
                if key.leased(self)
                    || self.active_building_plan().is_some_and(|building| {
                        building.id == key.building && building.standalone_washroom()
                    })
                {
                    return;
                }
                let Some(people) = plan.spawn(self, &life.occupied) else {
                    return;
                };
                life.occupied.extend(people.iter().map(|p| key.at(p.point)));
                life.sites.insert(
                    i,
                    Site {
                        address: key,
                        last_tick: life.clock,
                        people,
                        bank_customer: None,
                        used_beds: BTreeSet::new(),
                        roster: if plan.staff_count == plan.posts.len() {
                            2
                        } else {
                            3
                        },
                        meetings: vec![],
                        duties: plan.posts.clone(),
                    },
                );
                i
            }
        };
        let listener = life.attention.and_then(|_| life.listener(self, key));
        let site = &mut life.sites[site_idx];
        let elapsed = life.clock.saturating_sub(site.last_tick).clamp(1, 100) as u8;
        site.last_tick = life.clock;
        // Rotate first choice of aisles and service counters on successive ticks.
        let count = site.people.len();
        for n in 0..count {
            let i = (n + (life.clock % count as u64) as usize) % count;
            let person = &mut site.people[i];
            person.hunger = person.hunger.saturating_add(elapsed).min(100);
            // A conversation reserves this person's actual square. Needs,
            // deliveries, other residents and the rest of the clock continue.
            if listener == Some(i) {
                // Keep the visitor's place, but let an accepted meal finish.
                // Otherwise repeated calls freeze the eating pose and lock
                // the resident's hands for the entire conversation.
                if person.activity == Activity::Eating
                    && person.portion.is_none()
                    && !person.lounge_seated
                    && person.home_activity.is_none()
                {
                    person.hold = person.hold.saturating_sub(1);
                    if person.hold == 0 {
                        person.activity = Activity::Waiting;
                    }
                }
                continue;
            }
            life.occupied.remove(&person.at(key));
            let specialized_post = site.duties[i].pottery.is_some()
                || site.duties[i].vocational.is_some()
                || site.duties[i].bank.is_some()
                || plan.clinic_for(site.duties[i]).is_some()
                || site.duties[i].reception.is_some()
                || (plan.lodging.is_some() && site.duties[i].lodging.is_some());
            if let Some((role, s)) = site.duties[i].pottery.zip(plan.pottery.as_ref()) {
                pottery::advance(self, plan, role, s, person, &life.occupied);
            } else if let Some(post) = site.duties[i].vocational {
                post.advance(self, plan, person, &life.occupied, life.clock);
            } else if let Some(post) = site.duties[i].bank {
                bank::move_staff(
                    self,
                    plan,
                    post,
                    person,
                    &life.occupied,
                    life.clock,
                    site.bank_customer,
                );
            } else if let Some(clinic) = plan.clinic_for(site.duties[i]) {
                clinical::advance(self, plan, clinic, person, &life.occupied);
            } else if let Some(post) = site.duties[i].reception {
                let id = identity(self.seed(), key, i);
                post.advance(self, plan, id, life.clock, person, &life.occupied);
            } else if let (Some(hotel), Some(post)) = (&plan.lodging, site.duties[i].lodging) {
                hotel.advance(
                    self,
                    post,
                    person,
                    &life.occupied,
                    &mut site.used_beds,
                    life.clock,
                );
            } else {
                simulation::step(
                    self,
                    plan,
                    simulation::Shift {
                        slot: i,
                        tick: life.clock,
                    },
                    site.duties[i],
                    plan.transfers && (site.duties[i].support || count == 1),
                    person,
                    &life.occupied,
                );
            }
            if specialized_post && person.hunger >= 65 {
                let reduction = if person.hunger >= 85 { 75 } else { 55 };
                person.hunger = person.hunger.saturating_sub(reduction);
            } else if person.hunger >= 88 {
                person.hunger = person.hunger.saturating_sub(70);
            }
            life.occupied.insert(person.at(key));
        }
        if plan.branch.is_some() {
            bank::serve(self, plan, site);
        }
        if self.generation_version() >= 43 {
            social::meet(self, site, plan, life.clock, listener);
        }
        // A local site can be the first producer of agents, before any input
        // or crowd tick. Slot zero belongs to the player in every HUD query.
        // Reserved slots in a partly loaded save may belong to deferred blocks.
        if !site.people.is_empty() && self.agents.slot_len() == 0 {
            self.ensure_player_agent();
        }
        let address = site.address;
        let seed = self.seed();
        for (slot, person) in site.people.iter().enumerate() {
            let stable_id = identity(seed, address, slot);
            let pos = person.at(address);
            if let Some(agent_id) = self.agents.slot_for_stable_id(stable_id) {
                person.sync_agent(address, agent_id, &mut self.agents);
                if self.agents.dna_of(agent_id).is_none() {
                    let age_years = 18 + (plan::mix(stable_id.rotate_right(17)) % 59) as u8;
                    let birth_year = crate::resident_dna::DNA_REFERENCE_YEAR
                        .saturating_sub(u16::from(age_years));
                    let culture = (plan::mix(stable_id ^ 0x4355_4c54) % 12) as u8;
                    let dna = crate::resident_dna::ResidentDNA::from_resident(
                        stable_id,
                        birth_year,
                        culture,
                        site.duties[slot].occupation(),
                        site.duties[slot].interior_use(),
                        Temperament::for_id(stable_id),
                        plan::mix(stable_id.rotate_left(29)),
                    );
                    self.agents.set_dna(agent_id, dna);
                }
            } else {
                let age_years = 18 + (plan::mix(stable_id.rotate_right(17)) % 59) as u8;
                let temperament = Temperament::for_id(stable_id);
                let mut warm = crate::agents::AgentWarm {
                    stable_id,
                    hunger: person.hunger,
                    fatigue: 0,
                    temperament: temperament as u8,
                    age_years,
                    carrying: crate::agents::AgentWarm::CARRY_NONE,
                    flags: 0,
                    meals: person.meals,
                    jobs: person.jobs,
                };
                warm.set_carrying(person.parcel.or(person.portion));
                if let Ok(agent_id) = self.agents.spawn(
                    crate::agents::AgentKinematic {
                        pos_x: pos.point.x,
                        pos_y: pos.point.y,
                        goal_x: pos.point.x,
                        goal_y: pos.point.y,
                        level: pos.level,
                        facing: person.facing,
                        tier: 0,
                        activity: person.activity as u8,
                        blocked_ticks: 0,
                        hold: person.hold,
                        flags: crate::agents::FLAG_ALIVE,
                        ..Default::default()
                    },
                    warm,
                ) {
                    let birth_year = crate::resident_dna::DNA_REFERENCE_YEAR
                        .saturating_sub(u16::from(age_years));
                    let culture = (plan::mix(stable_id ^ 0x4355_4c54) % 12) as u8;
                    let dna = crate::resident_dna::ResidentDNA::from_resident(
                        stable_id,
                        birth_year,
                        culture,
                        site.duties[slot].occupation(),
                        site.duties[slot].interior_use(),
                        temperament,
                        plan::mix(stable_id.rotate_left(29)),
                    );
                    self.agents.set_dna(agent_id, dna);
                }
            }
        }
    }

    pub(crate) fn restore_life(&mut self, mut life: LifeState) -> Result<(), String> {
        if life.version != 1 || !life.sites.windows(2).all(|w| w[0].address < w[1].address) {
            return Err("unsupported version or unordered inhabitant sites".into());
        }
        life.validate_bonds(self.seed())?;
        let mut occupied_pianos: BTreeSet<_> = self
            .player_home_activity()
            .filter(|s| s.kind == worldgen::furnishing::activity::ActivityKind::Music)
            .map(|s| s.fixture)
            .into_iter()
            .collect();
        life.occupied.clear();
        life.attention = None;
        life.plan = None;
        life.mill_floor_plan = None;
        let player = StoreyPosition {
            point: self.player(),
            level: self.player_level(),
        };
        for sites in life
            .sites
            .chunk_by_mut(|a, b| a.address.building == b.address.building)
        {
            let id = sites[0].address.building;
            if !id.in_bounds() {
                return Err("invalid inhabitant address or tick".into());
            }
            let building = self
                .buildings_in_chunk(id.chunk())
                .into_iter()
                .find(|b| b.id == id)
                .ok_or("missing inhabited building")?;
            let generated;
            let storeys = if let Some(fitted) = building.resolved_storeys.as_deref() {
                fitted
            } else {
                generated = plan_building(&building);
                &generated
            };
            let patient_rooms = building.patient_rooms();
            for site in sites {
                social::validate(site)?;
                let key = site.address;
                if site.last_tick == 0 || site.last_tick > life.clock {
                    return Err("invalid inhabitant address or tick".into());
                }
                let floor = storeys.floor(key.level).ok_or("missing inhabited floor")?;
                let plan = Plan::build(&building, floor, key, self, &patient_rooms);
                let expected = match site.roster {
                    0 => plan.legacy_count,
                    1 => plan.compact_count,
                    2 => plan.staff_count,
                    3 if plan.staff_count < plan.starts.len() => plan.starts.len(),
                    _ => return Err("unsupported site roster".into()),
                };
                site.duties = plan.saved_duties(site.roster, expected);
                if site.people.is_empty() || site.people.len() != expected {
                    return Err("invalid site population".into());
                }
                if !bank::valid(self.seed(), &plan, site) {
                    return Err("invalid teller or customer custody".into());
                }
                if !site.used_beds.iter().all(|head| {
                    site.duties.iter().any(|d| {
                        d.lodging
                            .and_then(lodging::Post::bed)
                            .is_some_and(|b| b.head == *head)
                    })
                }) {
                    return Err("unassigned lodging bed history".into());
                }
                for (slot, p) in site.people.iter().enumerate() {
                    if let Some(post) = site.duties[slot].reception
                        && !post.valid(p, identity(self.seed(), key, slot), site.last_tick)
                    {
                        return Err("invalid hotel receptionist duty".into());
                    }
                    let post = site.duties[slot].lodging;
                    if p.lodging_night
                        .is_some_and(|night| night > site.last_tick / 128)
                        || (p.lodging_night.is_some()
                            && post.and_then(lodging::Post::bed).is_none())
                    {
                        return Err("invalid guest overnight stay".into());
                    }
                    let lawful_lodging = plan
                        .lodging
                        .as_ref()
                        .zip(post)
                        .is_some_and(|(h, post)| h.valid_person(post, p, &site.used_beds));
                    if (post.is_some() && !lawful_lodging)
                        || (post.is_none()
                            && (p.linen_for.is_some()
                                || p.linen_bed.is_some()
                                || p.away_level.is_some()))
                    {
                        return Err("invalid lodging guest or linen assignment".into());
                    }
                    let factory_worker = self.generation_version()
                        >= worldgen::regional::ROOM_FITOUT_REGION_GENERATOR_VERSION
                        && key.level == 0
                        && self
                            .industrial_site_at(key.building)
                            .is_some_and(|s| s.factory.is_some());
                    let clinic = plan.clinic_for(site.duties[slot]);
                    if !clinical::valid_parcel(clinic, p) {
                        return Err("invalid medical supply custody".into());
                    }
                    if !pottery::valid(
                        site.duties[slot].pottery,
                        p,
                        plan.pottery
                            .as_ref()
                            .is_some_and(|s| s.fitted_sales_displays),
                    ) {
                        return Err("invalid pottery operator custody".into());
                    }
                    let warehouse = warehouse::worker(&plan, site.duties[slot]);
                    if !warehouse::valid(warehouse, p, site.last_tick) {
                        return Err("invalid warehouse commitment or fixture receipt".into());
                    }
                    let hauler = warehouse.is_some()
                        || site.duties[slot].pottery.is_some()
                        || site.duties[slot].bank.is_some()
                        || clinic.is_some()
                        || matches!(post, Some(lodging::Post::Attendant))
                        || factory_worker
                        || (plan.transfers && (site.duties[slot].support || expected == 1))
                        || (site.roster == 0
                            && slot == 1
                            && key.level == 0
                            && key.home.is_none()
                            && matches!(
                                building.kind,
                                worldgen::BuildingKind::Shop | worldgen::BuildingKind::Workshop
                            ));
                    let on_lounge = p.lounge_seated
                        && site.duties[slot].household
                        && p.parcel.is_none()
                        && plan.lounge_seats.get(&p.point) == Some(&p.facing)
                        && matches!(p.activity, Activity::Resting | Activity::Eating);
                    use worldgen::furnishing::activity::ActivityKind;
                    let at_home_activity = p.home_activity.is_some_and(|a| {
                        site.duties[slot].household
                            && a.position == p.at(key)
                            && a.facing == p.facing
                            && p.portion.is_none()
                            && p.parcel.is_none()
                            && !p.lounge_seated
                            && a.started_tick <= site.last_tick
                            && plan.home_stands.iter().any(|s| {
                                crate::home_activity::HomeActivityUse {
                                    started_tick: a.started_tick,
                                    ..s.session
                                } == a
                            })
                            && p.activity
                                == match a.kind {
                                    ActivityKind::Study => Activity::Working,
                                    ActivityKind::Dining => Activity::Eating,
                                    ActivityKind::Music => Activity::Resting,
                                }
                    });
                    if p.home_activity.is_some() != at_home_activity
                        || p.portion.is_some_and(|food| {
                            !food.is_food()
                                || !site.duties[slot].household
                                || p.parcel.is_some()
                                || !plan
                                    .home_stands
                                    .iter()
                                    .any(|s| s.session.kind == ActivityKind::Dining)
                        })
                    {
                        return Err("invalid household activity or meal custody".into());
                    }
                    if let Some(a) = p.home_activity
                        && a.kind == ActivityKind::Music
                        && !occupied_pianos.insert(a.fixture)
                    {
                        return Err("several players at one household piano".into());
                    }
                    let seated = at_home_activity
                        || on_lounge
                        || site.duties[slot].occupied_seat(p).is_some();
                    let max_hold = if seated || lawful_lodging {
                        plan::PATRON_REST_TICKS
                    } else {
                        4
                    };
                    let in_row = site.duties[slot].row.is_some_and(|r| r.contains(p.point));
                    let at_shelf = p.activity != Activity::Browsing
                        || plan
                            .wall_shelves
                            .iter()
                            .any(|s| s.stand == p.point && s.facing == p.facing);
                    if !at_shelf
                        || (p.lounge_seated && !on_lounge)
                        || (!plan.cells.contains(&p.point)
                            && !in_row
                            && !on_lounge
                            && !at_home_activity
                            && !lawful_lodging)
                        || (p.at(key).level == 0
                            && (self.stretcher_blocks_ground(p.point)
                                || self.grocery_handler_blocks_at(key.building, p.point)))
                        || !life.occupied.insert(p.at(key))
                        || p.facing > 3
                        || p.hold > max_hold
                        || p.hunger > 100
                        || p.deliveries > p.jobs
                        || (!hauler && (p.parcel.is_some() || p.deliveries > 0))
                        || (p.activity == Activity::Eating && p.meals == 0)
                    {
                        return Err("invalid inhabitant position or needs".into());
                    }
                }
                // Saves from the first actor implementation allowed walking onto
                // a resident. Keep that resident's identity, needs and parcel.
                if let Some(person) = site.people.iter_mut().find(|p| p.at(key) == player) {
                    if self.player_home_activity().is_some() || person.home_activity.is_some() {
                        return Err("resident overlaps an occupied household activity".into());
                    }
                    if self.player_bed_rest().is_some() {
                        return Err("resident overlaps the player's occupied mattress".into());
                    }
                    if person.away_level.is_some() {
                        return Err("travelling attendant overlaps the player".into());
                    }
                    let side = plan
                        .free_neighbor(self, person.point, &life.occupied, &[])
                        .ok_or("no room beside an overlapping inhabitant")?;
                    life.occupied.remove(&player);
                    person.point = side;
                    person.lounge_seated = false;
                    person.activity = Activity::Waiting;
                    person.hold = 0;
                    life.occupied.insert(key.at(side));
                }
            }
        }
        self.life = life;
        Ok(())
    }

    pub(crate) fn resident_occupation_by_stable_id(&self, stable_id: u64) -> Option<&'static str> {
        let seed = self.seed();
        for site in &self.life.sites {
            let Some(plan) = self.life.plan.as_deref().filter(|p| p.key == site.address) else {
                continue;
            };
            let duties = plan.saved_duties(site.roster, site.people.len());
            for (slot, _) in site.people.iter().enumerate() {
                if identity(seed, site.address, slot) == stable_id {
                    return Some(duties[slot].occupation());
                }
            }
        }
        for r in self.inhabitants() {
            if r.id == stable_id {
                return Some(r.occupation);
            }
        }
        None
    }

    pub(crate) fn face_resident_by_stable_id(
        &mut self,
        stable_id: u64,
        toward: Point,
        min_hold: u8,
    ) {
        if self
            .listening_to_player()
            .is_some_and(|a| a.id == stable_id)
        {
            return;
        }
        let seed = self.seed();
        for site in &mut self.life.sites {
            for (slot, person) in site.people.iter_mut().enumerate() {
                if identity(seed, site.address, slot) != stable_id {
                    continue;
                }
                // Browsing must keep the shelf-facing pose for a valid save.
                // Conversation orientation is layered on the live actor.
                if person.lounge_seated
                    || person.home_activity.is_some()
                    || person.activity == Activity::Browsing
                {
                    return;
                }
                let dx = toward.x - person.point.x;
                let dy = toward.y - person.point.y;
                if dx != 0 || dy != 0 {
                    let facing = if dx.abs() >= dy.abs() {
                        if dx > 0 { 1 } else { 3 }
                    } else if dy > 0 {
                        2
                    } else {
                        0
                    };
                    person.facing = facing;
                    // Standing duties persist at most four ticks. Longer attention
                    // belongs to the transient conversation.
                    person.hold = person.hold.max(min_hold.min(4));
                    if let Some(agent_id) = self.agents.slot_for_stable_id(stable_id)
                        && let Some(k) = self.agents.get_kinematic_mut(agent_id)
                    {
                        k.facing = facing;
                        k.hold = person.hold;
                    }
                }
                return;
            }
        }
    }
}

pub(crate) struct LifeGuard<'a> {
    world: &'a mut Sandbox,
    life: Option<LifeState>,
}

impl<'a> LifeGuard<'a> {
    pub(crate) fn new(world: &'a mut Sandbox) -> Self {
        let life = std::mem::take(&mut world.life);
        Self {
            world,
            life: Some(life),
        }
    }

    pub(crate) fn restore(&mut self) {
        if let Some(life) = self.life.take() {
            self.world.life = life;
        }
    }
}

impl Drop for LifeGuard<'_> {
    fn drop(&mut self) {
        self.restore();
    }
}
