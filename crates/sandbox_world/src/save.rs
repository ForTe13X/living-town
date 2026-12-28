use crate::{PlayerActivity, Sandbox, hall_discovery::SeenHallRooms};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, error::Error, fmt};
use worldgen::{
    Feature, GENERATOR_VERSION, Point, regional::RegionalWorld, storeys::StoreyPosition,
};

mod economy;
pub(crate) mod pairs;
mod town_layout;
pub(crate) use economy::BusinessSnapshot;
pub(crate) use town_layout::TownLayout;

pub const SAVE_SCHEMA_VERSION: u32 = 1;

#[derive(Debug)]
pub enum SaveError {
    Json(serde_json::Error),
    UnsupportedSchema(u32),
    UnsupportedGenerator(u32),
    RegionUnavailable(u64),
    OutOfBounds(Point),
    UnwalkablePlayer(Point),
    UnwalkableStorey(StoreyPosition),
    WrongFeature { point: Point, expected: Feature },
    DuplicateEdit(Point),
    InvalidStoreyDoor(StoreyPosition),
    DuplicateStoreyDoor(StoreyPosition),
    InvalidDoorLock(StoreyPosition),
    DuplicateDoorLock(StoreyPosition),
    OpenLockedDoor(StoreyPosition),
    InvalidCurtain(StoreyPosition),
    InvalidTelevision(StoreyPosition),
    InvalidRadio(StoreyPosition),
    InvalidBedRest(StoreyPosition),
    InvalidHotelStay(crate::hotel_reception::HotelStay),
    InvalidStretcher(Point),
    InvalidHospitalLift(Point),
    InvalidSubwayLift(Point),
    InvalidHotelEscalator(Point),
    InvalidBusService(Point),
    InvalidTrainService(Point),
    InvalidSurfaceRail(Point),
    InvalidFerry(Point),
    InvalidAirportTrip(Point),
    InvalidAirportLink(Point),
    InvalidAirportCoach(Point),
    InvalidPostal,
    InvalidLaundry,
    InvalidLibraryPrint,
    InvalidHomeActivity(StoreyPosition),
    InvalidPlant(StoreyPosition),
    InvalidHallRoomDiscovery { site: StoreyPosition, mask: u32 },
    DuplicateHallRoomDiscovery(StoreyPosition),
    RelayWithoutCollectedSupply,
    InvalidStock,
    InvalidLife(String),
    InvalidWeather,
    Io(String),
    Binary(String),
    CorruptChecksum,
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPlant(at) => write!(
                f,
                "invalid or duplicate household plant placement at {at:?}"
            ),
            Self::InvalidBedRest(at) => write!(f, "invalid occupied guest bed at {at:?}"),
            Self::InvalidHotelStay(stay) => write!(f, "invalid or duplicate hotel stay {stay:?}"),
            Self::InvalidStretcher(site) => {
                write!(f, "invalid stretcher edit at hospital {site:?}")
            }
            Self::InvalidHospitalLift(hospital) => {
                write!(f, "invalid lift state at hospital {hospital:?}")
            }
            Self::InvalidSubwayLift(station) => {
                write!(f, "invalid lift state at subway station {station:?}")
            }
            Self::InvalidHotelEscalator(hotel) => {
                write!(f, "invalid escalator ride at hotel {hotel:?}")
            }
            Self::InvalidBusService(line) => write!(f, "invalid bus service state for {line:?}"),
            Self::InvalidTrainService(line) => write!(f, "invalid train ride for {line:?}"),
            Self::InvalidSurfaceRail(line) => write!(f, "invalid surface rail ride for {line:?}"),
            Self::InvalidFerry(route) => write!(f, "invalid ferry ride for {route:?}"),
            Self::InvalidAirportTrip(origin) => {
                write!(f, "invalid passenger or bag record for airport {origin:?}")
            }
            Self::InvalidAirportLink(line) => {
                write!(f, "invalid airport shuttle state for {line:?}")
            }
            Self::InvalidAirportCoach(line) => {
                write!(f, "invalid airport coach state at ({}, {})", line.x, line.y)
            }
            Self::InvalidPostal => write!(f, "invalid postal parcel custody"),
            Self::InvalidLaundry => write!(f, "invalid hotel laundry load custody"),
            Self::InvalidLibraryPrint => write!(f, "invalid library print-job custody"),
            Self::InvalidHomeActivity(at) => {
                write!(f, "invalid household fixture or session at {at:?}")
            }
            Self::InvalidCurtain(at) => write!(f, "duplicate or unfitted curtain at {at:?}"),
            Self::InvalidTelevision(at) => write!(f, "invalid television edit at {at:?}"),
            Self::InvalidRadio(at) => write!(f, "invalid radio edit at {at:?}"),
            Self::Json(error) => write!(f, "invalid sandbox save JSON: {error}"),
            Self::UnsupportedSchema(version) => {
                write!(f, "unsupported sandbox save version {version}")
            }
            Self::UnsupportedGenerator(version) => {
                write!(f, "unsupported world generator version {version}")
            }
            Self::RegionUnavailable(seed) => write!(f, "region is unavailable for seed {seed}"),
            Self::OutOfBounds(point) => write!(
                f,
                "save coordinate {}, {} lies outside the world",
                point.x, point.y
            ),
            Self::UnwalkablePlayer(point) => write!(
                f,
                "saved player location {}, {} is blocked",
                point.x, point.y
            ),
            Self::UnwalkableStorey(position) => write!(
                f,
                "saved player location {}, {} on floor {} is blocked",
                position.point.x, position.point.y, position.level
            ),
            Self::WrongFeature { point, expected } => write!(
                f,
                "edit at {}, {} requires a generated {expected:?}",
                point.x, point.y
            ),
            Self::DuplicateEdit(point) => write!(f, "duplicate edit at {}, {}", point.x, point.y),
            Self::InvalidStoreyDoor(at) => write!(
                f,
                "no generated door at {}, {} on level {}",
                at.point.x, at.point.y, at.level
            ),
            Self::DuplicateStoreyDoor(at) => write!(
                f,
                "duplicate door edit at {}, {} on level {}",
                at.point.x, at.point.y, at.level
            ),
            Self::InvalidLife(reason) => write!(f, "invalid inhabitants: {reason}"),
            Self::InvalidWeather => write!(f, "invalid weather or seasonal day state"),
            Self::InvalidStock => write!(
                f,
                "stock edit disagrees with generated contents or transferred quantities"
            ),
            Self::RelayWithoutCollectedSupply => {
                write!(f, "an active relay requires a previously collected supply")
            }
            Self::InvalidDoorLock(at) => write!(f, "no private door latch at {at:?}"),
            Self::DuplicateDoorLock(at) => write!(f, "duplicate private door latch at {at:?}"),
            Self::OpenLockedDoor(at) => write!(f, "open private door is locked at {at:?}"),
            Self::InvalidHallRoomDiscovery { site, mask } => {
                write!(f, "invalid hotel room discovery mask {mask:#x} at {site:?}")
            }
            Self::DuplicateHallRoomDiscovery(site) => {
                write!(f, "duplicate hotel room discovery record at {site:?}")
            }
            Self::Io(msg) => write!(f, "save I/O error: {msg}"),
            Self::Binary(msg) => write!(f, "invalid binary save: {msg}"),
            Self::CorruptChecksum => write!(f, "binary save integrity checksum mismatch"),
        }
    }
}

impl Error for SaveError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Json(error) => Some(error),
            _ => None,
        }
    }
}

impl From<serde_json::Error> for SaveError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SavedWorldFeatures {
    #[serde(default)]
    pub(crate) pcg_v2: bool,
    #[serde(default)]
    pub(crate) venues_v2: bool,
    #[serde(default)]
    pub(crate) non_grid_towns: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) megaprojects: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) nts_micro: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) urban_planning_v1: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) modular_variants_v1: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) macro_atlas_v2: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) geology_v3: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Snapshot {
    schema_version: u32,
    generator_version: u32,
    #[serde(default, skip_serializing_if = "TownLayout::is_unfitted")]
    pub(crate) town_layout: TownLayout,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    world_features: Option<SavedWorldFeatures>,
    seed: u64,
    player: Point,
    #[serde(default, skip_serializing_if = "is_ground_floor")]
    player_level: i8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bed_rest: Option<crate::BedRest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    home_activity: Option<crate::home_activity::HomeActivityUse>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    stretcher_edits: Vec<crate::stretcher::StretcherEdit>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    hospital_lifts: Vec<crate::hospital_lift::LiftEdit>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    subway_lifts: Vec<crate::subway_lift::SubwayLiftEdit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    escalator_ride: Option<crate::hotel_escalator::EscalatorRide>,
    #[serde(
        default,
        skip_serializing_if = "crate::transit::TransitSnapshot::is_empty"
    )]
    transit: crate::transit::TransitSnapshot,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    train_ride: Option<crate::rail::TrainRide>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    surface_rail_ride: Option<crate::surface_rail::SurfaceRailRide>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ferry_ride: Option<crate::ferry::FerryRide>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    airport_trip: Option<crate::AirportTrip>,
    #[serde(
        default,
        skip_serializing_if = "crate::airport_link::AirportLinkSnapshot::is_empty"
    )]
    airport_link: crate::airport_link::AirportLinkSnapshot,
    #[serde(
        default,
        skip_serializing_if = "crate::airport_coach_service::AirportCoachSnapshot::is_empty"
    )]
    airport_coach: crate::airport_coach_service::AirportCoachSnapshot,
    #[serde(
        default,
        skip_serializing_if = "crate::postal::PostalSnapshot::is_empty"
    )]
    postal: crate::postal::PostalSnapshot,
    #[serde(
        default,
        skip_serializing_if = "crate::laundry::LaundrySnapshot::is_empty"
    )]
    laundry: crate::laundry::LaundrySnapshot,
    #[serde(
        default,
        skip_serializing_if = "crate::library_print::LibraryPrintSnapshot::is_empty"
    )]
    library_print: crate::library_print::LibraryPrintSnapshot,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    desk_documents: Vec<(StoreyPosition, crate::home_activity::DeskDocument)>,
    opened_doors: Vec<Point>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    opened_storey_doors: Vec<StoreyPosition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    changed_door_locks: Vec<StoreyPosition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    hotel_stays: Vec<crate::hotel_reception::SavedStay>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    closed_curtains: Vec<StoreyPosition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    televisions: Vec<crate::television::TelevisionEdit>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    radios: Vec<crate::radio::RadioEdit>,
    #[serde(
        default,
        skip_serializing_if = "crate::clock::ClockSnapshot::is_default"
    )]
    clock: crate::clock::ClockSnapshot,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    plant_moves: Vec<crate::houseplants::PlantEdit>,
    emptied_caches: Vec<Point>,
    relay_active: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    seen_hall_rooms: Vec<SeenHallRooms>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stock: Option<crate::stock::StockSnapshot>,
    #[serde(
        default,
        skip_serializing_if = "crate::inhabitants::LifeState::is_empty"
    )]
    life: crate::inhabitants::LifeState,
    #[serde(default, skip_serializing_if = "crate::world_time::TickPhase::is_zero")]
    tick_phase: crate::world_time::TickPhase,
    #[serde(
        default,
        skip_serializing_if = "crate::weather::WeatherSnapshot::is_default"
    )]
    weather: crate::weather::WeatherSnapshot,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pinned_legacy_building: Option<Point>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    resident_dna: Vec<(u64, crate::resident_dna::ResidentDNA)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) parking: Option<crate::nav::ParkingLedger>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tiers: Option<crate::save_binary::TierSimSnapshot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    agents: Option<crate::save_binary::AgentStoreJsonSnapshot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    living_world: Option<crate::save_binary::LivingWorldBinarySnapshot>,
}

/// Zero-clone borrowing view of `Snapshot` for `to_json(&self)` without cloning `self.life`.
#[derive(Serialize)]
struct SnapshotRef<'a> {
    schema_version: u32,
    generator_version: u32,
    #[serde(skip_serializing_if = "TownLayout::is_unfitted")]
    town_layout: TownLayout,
    #[serde(skip_serializing_if = "Option::is_none")]
    world_features: Option<SavedWorldFeatures>,
    seed: u64,
    player: Point,
    #[serde(skip_serializing_if = "is_ground_floor")]
    player_level: i8,
    #[serde(skip_serializing_if = "Option::is_none")]
    bed_rest: Option<crate::BedRest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    home_activity: Option<crate::home_activity::HomeActivityUse>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    stretcher_edits: Vec<crate::stretcher::StretcherEdit>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    hospital_lifts: Vec<crate::hospital_lift::LiftEdit>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    subway_lifts: Vec<crate::subway_lift::SubwayLiftEdit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    escalator_ride: Option<crate::hotel_escalator::EscalatorRide>,
    #[serde(skip_serializing_if = "crate::transit::TransitSnapshot::is_empty")]
    transit: crate::transit::TransitSnapshot,
    #[serde(skip_serializing_if = "Option::is_none")]
    train_ride: Option<crate::rail::TrainRide>,
    #[serde(skip_serializing_if = "Option::is_none")]
    surface_rail_ride: Option<crate::surface_rail::SurfaceRailRide>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ferry_ride: Option<crate::ferry::FerryRide>,
    #[serde(skip_serializing_if = "Option::is_none")]
    airport_trip: Option<crate::AirportTrip>,
    #[serde(skip_serializing_if = "crate::airport_link::AirportLinkSnapshot::is_empty")]
    airport_link: crate::airport_link::AirportLinkSnapshot,
    #[serde(skip_serializing_if = "crate::airport_coach_service::AirportCoachSnapshot::is_empty")]
    airport_coach: crate::airport_coach_service::AirportCoachSnapshot,
    #[serde(skip_serializing_if = "crate::postal::PostalSnapshot::is_empty")]
    postal: crate::postal::PostalSnapshot,
    #[serde(skip_serializing_if = "crate::laundry::LaundrySnapshot::is_empty")]
    laundry: crate::laundry::LaundrySnapshot,
    #[serde(skip_serializing_if = "crate::library_print::LibraryPrintSnapshot::is_empty")]
    library_print: crate::library_print::LibraryPrintSnapshot,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    desk_documents: Vec<(StoreyPosition, crate::home_activity::DeskDocument)>,
    opened_doors: Vec<Point>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    opened_storey_doors: Vec<StoreyPosition>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    changed_door_locks: Vec<StoreyPosition>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    hotel_stays: Vec<crate::hotel_reception::SavedStay>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    closed_curtains: Vec<StoreyPosition>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    televisions: Vec<crate::television::TelevisionEdit>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    radios: Vec<crate::radio::RadioEdit>,
    #[serde(skip_serializing_if = "crate::clock::ClockSnapshot::is_default")]
    clock: crate::clock::ClockSnapshot,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    plant_moves: Vec<crate::houseplants::PlantEdit>,
    emptied_caches: Vec<Point>,
    relay_active: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    seen_hall_rooms: Vec<SeenHallRooms>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stock: Option<crate::stock::StockSnapshot>,
    #[serde(skip_serializing_if = "crate::inhabitants::LifeState::is_empty")]
    life: &'a crate::inhabitants::LifeState,
    #[serde(skip_serializing_if = "crate::world_time::TickPhase::is_zero")]
    tick_phase: crate::world_time::TickPhase,
    #[serde(skip_serializing_if = "crate::weather::WeatherSnapshot::is_default")]
    weather: crate::weather::WeatherSnapshot,
    #[serde(skip_serializing_if = "Option::is_none")]
    pinned_legacy_building: Option<Point>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    resident_dna: Vec<(u64, crate::resident_dna::ResidentDNA)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    parking: Option<&'a crate::nav::ParkingLedger>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tiers: Option<crate::save_binary::TierSimSnapshot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    agents: Option<crate::save_binary::AgentStoreJsonSnapshot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    living_world: Option<crate::save_binary::LivingWorldBinarySnapshot>,
}

fn is_ground_floor(level: &i8) -> bool {
    *level == 0
}

impl Snapshot {
    pub(crate) fn matches_header(&self, seed: u64, version: u32, clock: u64) -> bool {
        self.seed == seed && self.generator_version == version && self.life.clock() == clock
    }

    pub(crate) fn same_source(&self, world: &Sandbox) -> bool {
        self.seed == world.seed()
            && self.generator_version == world.generation_version()
            && self.world_features == world.saved_world_features()
    }
}

impl Sandbox {
    /// Validate a legacy slot against the current source before a quick load or replacement.
    pub fn restore_matching_json(&self, json: &str) -> Result<Self, SaveError> {
        let snapshot: Snapshot = serde_json::from_str(json)?;
        if !snapshot.same_source(self) {
            return Err(SaveError::Io(
                "This save belongs to another world. Use a different slot.".into(),
            ));
        }
        Self::decode_complete_snapshot(snapshot, Some(self), None)
    }

    /// Encode the seed and durable edits. The stream cache is rebuilt after load.
    pub fn to_json(&self) -> Result<String, SaveError> {
        // JSON has no deferred records. Materialize a private copy so export
        // validates all blocks without changing the running world's active set.
        if !self.lazy_chunks.is_empty() {
            let mut full = self.restore_matching_binary(&self.to_binary()?)?;
            full.materialize_all_lazy_chunks()?;
            return full.to_json();
        }
        let stock = self.stock_snapshot();
        let default_recipe = crate::stock::RecipeVersion::for_version(self.generation_version());
        let parking = (!(self.parking.bays.is_empty() && self.parking.vehicles.is_empty()))
            .then_some(&self.parking);
        let tiers = crate::save_binary::TierSimSnapshot::from_tiers(&self.tiers);
        let agents = crate::save_binary::AgentStoreJsonSnapshot::from_agents(&self.agents)?;
        let living_world =
            crate::save_binary::LivingWorldBinarySnapshot::from_sandbox(self, false)?;
        Ok(serde_json::to_string_pretty(&SnapshotRef {
            schema_version: SAVE_SCHEMA_VERSION,
            generator_version: self.generation_version(),
            town_layout: self.town_layout(),
            world_features: self.saved_world_features(),
            seed: self.seed(),
            stock: (!stock.is_empty(default_recipe)).then_some(stock),
            plant_moves: self.plants.snapshot(),
            life: &self.life,
            tick_phase: self.tick_phase,
            weather: self.weather.snapshot(),
            pinned_legacy_building: self.pinned_legacy_building,
            resident_dna: self.agents.saved_dnas(),
            parking,
            tiers,
            agents,
            living_world,
            player: self.player,
            player_level: self.player_level(),
            bed_rest: self.player_bed_rest(),
            home_activity: self.player_home_activity(),
            stretcher_edits: self.stretcher_edits(),
            hospital_lifts: self.hospital_lift_edits(),
            subway_lifts: self.subway_lift_edits(),
            escalator_ride: match self.activity {
                PlayerActivity::Escalator(ride) => Some(ride),
                _ => None,
            },
            transit: self.transit.snapshot(match self.activity {
                PlayerActivity::Bus(ride) => Some(ride),
                _ => None,
            }),
            train_ride: match self.activity {
                PlayerActivity::Train(ride) => Some(ride),
                _ => None,
            },
            surface_rail_ride: match self.activity {
                PlayerActivity::SurfaceRail(ride) => Some(ride),
                _ => None,
            },
            ferry_ride: match self.activity {
                PlayerActivity::Ferry(ride) => Some(ride),
                _ => None,
            },
            airport_trip: self.airport_trip,
            airport_link: self.airport_link.snapshot(match self.activity {
                PlayerActivity::AirportLink(ride) => Some(ride),
                _ => None,
            }),
            airport_coach: self.airport_coach_service.snapshot(match self.activity {
                PlayerActivity::AirportCoach(ride) => Some(ride),
                _ => None,
            }),
            postal: self.postal.snapshot(),
            laundry: self.laundry.snapshot(),
            library_print: self.library_print.snapshot(),
            desk_documents: self
                .desk_documents
                .iter()
                .map(|(&a, d)| (a, d.clone()))
                .collect(),
            opened_doors: self.opened_doors.iter().copied().collect(),
            opened_storey_doors: self.opened_storey_doors.iter().copied().collect(),
            changed_door_locks: self.changed_door_locks.iter().copied().collect(),
            hotel_stays: self.saved_stays().collect(),
            emptied_caches: self.emptied_caches.iter().copied().collect(),
            relay_active: self.relay_active,
            closed_curtains: self.closed_curtains.iter().copied().collect(),
            televisions: self
                .televisions
                .iter()
                .map(|(&at, &state)| crate::television::TelevisionEdit { at, state })
                .collect(),
            radios: self.radio_edits(),
            clock: self.clock_snapshot(),
            seen_hall_rooms: self
                .seen_hall_rooms
                .iter()
                .map(|(at, &mask)| SeenHallRooms {
                    entrance: at.point,
                    level: at.level,
                    mask,
                })
                .collect(),
        })?)
    }

    /// Validate the whole snapshot against its generator before returning a playable world.
    pub fn from_json(json: &str) -> Result<Self, SaveError> {
        Self::decode_complete_snapshot(serde_json::from_str(json)?, None, None)
    }

    /// An interactive cold load may use the same versioned atlas cache as a new game.
    pub fn from_json_cached(json: &str, cache: &std::path::Path) -> Result<Self, SaveError> {
        Self::decode_complete_snapshot(serde_json::from_str(json)?, None, Some(cache))
    }

    /// Restore all mutable state from the snapshot. A matching seed and version
    /// can share the immutable generator with this session.
    pub fn restore_json(&self, json: &str) -> Result<Self, SaveError> {
        Self::decode_complete_snapshot(serde_json::from_str(json)?, Some(self), None)
    }

    fn decode_complete_snapshot(
        snapshot: Snapshot,
        existing: Option<&Self>,
        cache: Option<&std::path::Path>,
    ) -> Result<Self, SaveError> {
        let world = Self::decode_snapshot(snapshot, existing, cache)?;
        world.validate_lodging()?;
        Ok(world)
    }

    pub(crate) fn decode_snapshot(
        snapshot: Snapshot,
        existing: Option<&Self>,
        cache: Option<&std::path::Path>,
    ) -> Result<Self, SaveError> {
        if snapshot.schema_version != SAVE_SCHEMA_VERSION {
            return Err(SaveError::UnsupportedSchema(snapshot.schema_version));
        }
        if !snapshot.player.in_bounds() {
            return Err(SaveError::OutOfBounds(snapshot.player));
        }
        let mut sandbox = if let Some(world) = existing.filter(|w| snapshot.same_source(w)) {
            Self::from_shared_source(world.generator.clone())
        } else {
            match snapshot.generator_version {
                GENERATOR_VERSION => Self::new(snapshot.seed),
                version if RegionalWorld::supports_version(version) => {
                    let mut features = worldgen::regional::WorldFeatures::for_version(version);
                    if let Some(overrides) = snapshot.world_features {
                        features.pcg_v2 = overrides.pcg_v2;
                        features.venues_v2 = overrides.venues_v2;
                        features.non_grid_towns = overrides.non_grid_towns;
                        features.megaprojects = overrides.megaprojects;
                        features.nts_micro = overrides.nts_micro;
                        features.urban_planning_v1 = overrides.urban_planning_v1;
                        features.modular_variants_v1 = overrides.modular_variants_v1;
                        features.macro_atlas_v2 = overrides.macro_atlas_v2;
                        features.geology_v3 = overrides.geology_v3;
                    }
                    if let Some(cache) = cache {
                        RegionalWorld::load_or_build_cached_with_features(
                            snapshot.seed,
                            version,
                            features,
                            cache,
                        )
                        .map(|region| {
                            Self::from_source(crate::WorldSource::Region(Box::new(region)))
                        })
                    } else if snapshot.world_features.is_some() {
                        Self::new_region_with_features(snapshot.seed, version, features)
                    } else {
                        Self::new_region_version(snapshot.seed, version)
                    }
                    .ok_or(SaveError::RegionUnavailable(snapshot.seed))?
                }
                version => return Err(SaveError::UnsupportedGenerator(version)),
            }
        };
        if snapshot.relay_active && snapshot.emptied_caches.is_empty() {
            return Err(SaveError::RelayWithoutCollectedSupply);
        }

        sandbox.pinned_legacy_building = snapshot.pinned_legacy_building;
        // Reconcile static parking before validating a position. The player
        // may now be standing in a bay that was occupied at generation.
        if let Some(parking) = snapshot.parking {
            sandbox.parking = parking;
        }
        sandbox.opened_doors = sandbox.validate_edits(snapshot.opened_doors, Feature::Door)?;
        for door in snapshot.opened_storey_doors {
            if !sandbox.valid_storey_door(door) {
                return Err(SaveError::InvalidStoreyDoor(door));
            }
            if !sandbox.opened_storey_doors.insert(door) {
                return Err(SaveError::DuplicateStoreyDoor(door));
            }
        }
        for wall in snapshot.closed_curtains {
            if !sandbox.valid_curtain(wall) || !sandbox.closed_curtains.insert(wall) {
                return Err(SaveError::InvalidCurtain(wall));
            }
        }
        for door in snapshot.changed_door_locks {
            if sandbox.generated_private_lock(door).is_none() {
                return Err(SaveError::InvalidDoorLock(door));
            }
            if !sandbox.changed_door_locks.insert(door) {
                return Err(SaveError::DuplicateDoorLock(door));
            }
        }
        for stay in snapshot.hotel_stays {
            if !sandbox.restore_hotel_stay(stay) {
                return Err(SaveError::InvalidHotelStay(stay.stay()));
            }
        }
        let open_ground = sandbox
            .opened_doors
            .iter()
            .map(|&point| StoreyPosition { point, level: 0 });
        for door in open_ground.chain(sandbox.opened_storey_doors.iter().copied()) {
            if sandbox.door_locked_at(door) {
                return Err(SaveError::OpenLockedDoor(door));
            }
        }
        sandbox.emptied_caches =
            sandbox.validate_edits(snapshot.emptied_caches, Feature::Supply)?;
        sandbox.relay_active = snapshot.relay_active;
        sandbox.tick_phase = snapshot.tick_phase;
        sandbox.restore_weather(snapshot.weather)?;
        sandbox.restore_clock(snapshot.clock)?;
        sandbox.restore_plant_moves(snapshot.plant_moves)?;
        for edit in snapshot.televisions {
            sandbox.restore_television(edit)?;
        }
        for edit in snapshot.radios {
            sandbox.restore_radio(edit)?;
        }
        for record in snapshot.seen_hall_rooms {
            sandbox.restore_hall_rooms(record)?;
        }
        let source_layout = snapshot.town_layout;
        let refit = source_layout.needs_refit(&sandbox);
        let position = StoreyPosition {
            point: snapshot.player,
            level: snapshot.player_level,
        };
        sandbox.restore_stretcher_edits(
            snapshot.stretcher_edits,
            position,
            snapshot.bed_rest.is_some() || snapshot.home_activity.is_some(),
        )?;
        let occupied = snapshot.bed_rest.is_some()
            || snapshot.home_activity.is_some()
            || sandbox.held_stretcher().is_some();
        let riding_hospital = sandbox.restore_hospital_lifts(
            snapshot.hospital_lifts,
            position,
            snapshot.life.clock(),
            occupied,
        )?;
        let riding_subway = sandbox.restore_subway_lifts(
            snapshot.subway_lifts,
            position,
            snapshot.life.clock(),
            occupied || riding_hospital,
        )?;
        let riding_lift = riding_hospital || riding_subway;
        if let Some(ride) = snapshot.train_ride
            && (occupied
                || riding_lift
                || snapshot.escalator_ride.is_some()
                || snapshot.transit.rider().is_some()
                || snapshot.surface_rail_ride.is_some()
                || snapshot.ferry_ride.is_some()
                || !sandbox.restore_train_rider(ride, position, snapshot.life.clock()))
        {
            return Err(SaveError::InvalidTrainService(ride.line));
        }
        if let Some(ride) = snapshot.surface_rail_ride
            && (occupied
                || riding_lift
                || snapshot.escalator_ride.is_some()
                || snapshot.transit.rider().is_some()
                || snapshot.train_ride.is_some()
                || snapshot.ferry_ride.is_some()
                || !sandbox.restore_surface_rail_rider(ride, position, snapshot.life.clock()))
        {
            return Err(SaveError::InvalidSurfaceRail(ride.line));
        }
        if let Some(ride) = snapshot.ferry_ride
            && (occupied
                || riding_lift
                || snapshot.escalator_ride.is_some()
                || snapshot.transit.rider().is_some()
                || snapshot.train_ride.is_some()
                || snapshot.surface_rail_ride.is_some()
                || !sandbox.restore_ferry_rider(ride, position, snapshot.life.clock()))
        {
            return Err(SaveError::InvalidFerry(ride.route));
        }
        let flying = snapshot
            .airport_trip
            .is_some_and(|trip| matches!(trip.phase, crate::AirportTripPhase::Flying { .. }));
        if let Some(trip) = snapshot.airport_trip
            && ((flying
                && (occupied
                    || riding_lift
                    || snapshot.train_ride.is_some()
                    || snapshot.surface_rail_ride.is_some()
                    || snapshot.ferry_ride.is_some()
                    || snapshot.escalator_ride.is_some()
                    || snapshot.transit.rider().is_some()))
                || !sandbox.restore_airport_trip(trip, position, snapshot.life.clock()))
        {
            return Err(SaveError::InvalidAirportTrip(trip.origin));
        }
        let riding = riding_lift
            || snapshot.train_ride.is_some()
            || snapshot.surface_rail_ride.is_some()
            || snapshot.ferry_ride.is_some()
            || flying;
        if let Some(ride) = snapshot.airport_link.rider
            && (riding
                || occupied
                || snapshot.escalator_ride.is_some()
                || snapshot.transit.rider().is_some())
        {
            return Err(SaveError::InvalidAirportLink(ride.line));
        }
        if let Some(ride) = snapshot.airport_coach.rider()
            && (riding
                || occupied
                || snapshot.escalator_ride.is_some()
                || snapshot.transit.rider().is_some()
                || snapshot.airport_link.rider.is_some())
        {
            return Err(SaveError::InvalidAirportCoach(ride.line));
        }
        for (at, document) in snapshot.desk_documents {
            if !sandbox.restore_home_document(at, document) {
                return Err(SaveError::InvalidHomeActivity(at));
            }
        }
        if let Some(s) = snapshot.home_activity {
            if snapshot.bed_rest.is_some()
                || !sandbox.restore_home_activity(position, s, snapshot.life.clock())
            {
                return Err(SaveError::InvalidHomeActivity(s.fixture));
            }
        } else if let Some(rest) = snapshot.bed_rest {
            if !sandbox.restore_bed_position(position, rest) {
                return Err(SaveError::InvalidBedRest(rest.head));
            }
        } else if !riding
            && snapshot.airport_link.rider.is_none()
            && snapshot.airport_coach.rider().is_none()
            && !sandbox.restore_saved_position(if refit {
                // A previous room can now be walkable outdoor ground.
                // Resolve the saved indoor address before accepting that tile.
                StoreyPosition {
                    point: sandbox
                        .refit_point(position.point, position.level, source_layout)
                        .unwrap_or(position.point),
                    ..position
                }
            } else {
                position
            })
        {
            return Err(if position.level == 0 {
                SaveError::UnwalkablePlayer(position.point)
            } else {
                SaveError::UnwalkableStorey(position)
            });
        }
        let (parcels, resident_meals) = snapshot.life.stock_claims();
        if let Some(ride) = snapshot.escalator_ride
            && (riding
                || snapshot.bed_rest.is_some()
                || snapshot.home_activity.is_some()
                || sandbox.held_stretcher().is_some()
                || !sandbox.restore_escalator_ride(ride, position, snapshot.life.clock()))
        {
            return Err(SaveError::InvalidHotelEscalator(ride.hotel));
        }
        if let Some(ride) = snapshot.transit.rider()
            && (riding
                || snapshot.escalator_ride.is_some()
                || snapshot.bed_rest.is_some()
                || snapshot.home_activity.is_some()
                || sandbox.held_stretcher().is_some())
        {
            return Err(SaveError::InvalidBusService(ride.line));
        }
        sandbox
            .restore_bus_service(snapshot.transit, position, snapshot.life.clock())
            .map_err(SaveError::InvalidBusService)?;
        sandbox
            .restore_airport_link_service(snapshot.airport_link, position, snapshot.life.clock())
            .map_err(SaveError::InvalidAirportLink)?;
        sandbox
            .restore_airport_coach_service(snapshot.airport_coach, position, snapshot.life.clock())
            .map_err(SaveError::InvalidAirportCoach)?;
        let default_recipe = crate::stock::RecipeVersion::for_version(sandbox.generation_version());
        let stock = snapshot.stock.unwrap_or_else(|| {
            crate::stock::StockSnapshot::unmodified(default_recipe, snapshot.life.oldest_roster())
        });
        if !sandbox.restore_laundry(snapshot.laundry, snapshot.life.clock()) {
            return Err(SaveError::InvalidLaundry);
        }
        if !sandbox.restore_library_print(snapshot.library_print, snapshot.life.clock()) {
            return Err(SaveError::InvalidLibraryPrint);
        }
        sandbox.restore_stock(stock, parcels, resident_meals, snapshot.life.clock())?;
        sandbox
            .restore_life(snapshot.life)
            .map_err(SaveError::InvalidLife)?;
        sandbox.agents.restore_stable_dnas(snapshot.resident_dna);
        if let Some(tiers) = snapshot.tiers {
            sandbox.tiers = tiers.into_tiers();
        }
        if let Some(mut agents) = snapshot.agents {
            if refit {
                for rec in &mut agents.records {
                    if sandbox.refit_resident(&mut rec.kinematic, source_layout) {
                        rec.cold_path = None;
                    }
                }
            }
            agents.apply_to_sandbox(&mut sandbox)?;
        }
        if let Some(living_world) = snapshot.living_world {
            living_world.apply_to_sandbox(&mut sandbox, source_layout)?;
            sandbox.restore_rail_passengers()?;
        }
        sandbox.align_controlled_position();
        sandbox.agents.rebuild_spatial();
        if !sandbox.restore_postal(snapshot.postal) {
            return Err(SaveError::InvalidPostal);
        }
        if let Some(rest) = sandbox.player_bed_rest()
            && sandbox.bed_has_resident(rest.head)
        {
            return Err(SaveError::InvalidBedRest(rest.head));
        }
        // Rebuild current visibility without adding a new observation to an old slot.
        sandbox.update_hall_sight(false);
        Ok(sandbox)
    }

    pub(crate) fn validate_edits(
        &self,
        points: Vec<Point>,
        expected: Feature,
    ) -> Result<BTreeSet<Point>, SaveError> {
        let mut edits = BTreeSet::new();
        for point in points {
            if !point.in_bounds() {
                return Err(SaveError::OutOfBounds(point));
            }
            let key = if expected == Feature::Door {
                self.ground_door_anchor(point)
            } else {
                point
            };
            if !edits.insert(key) {
                return Err(SaveError::DuplicateEdit(key));
            }
            if self.generator.tile(point).feature != Some(expected)
                && !(expected == Feature::Door
                    && self.valid_edge_anchor(StoreyPosition { point, level: 0 }))
            {
                return Err(SaveError::WrongFeature { point, expected });
            }
        }
        Ok(edits)
    }
}
