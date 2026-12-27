//! Unified `ActionVerb` executor, `(mass_g, volume_ml)` encumbrance, wearable containers,
//! 2-hand carry slots, `Bicycle`/`Car` boarding & alighting, and 7-actor / 13-subsystem parity.

#![warn(clippy::unwrap_used)]

use crate::agents::{
    AgentId, AgentKinematic, AgentWarm, FLAG_ALIVE, FLAG_IN_TRANSIT, FLAG_SEATED, FLAG_SLEEPING,
    WARM_FLAG_VEHICLE_BICYCLE, WARM_FLAG_VEHICLE_CAR, WARM_FLAG_VEHICLE_FERRY,
    WARM_FLAG_VEHICLE_RV, item_to_u16,
};
use crate::ai::affordances::AffordanceKind;
use crate::airport::{AirportAction, AirportTrip};
use crate::biomech_v12::{PhysicalImplementKind, PhysicalImplementSpec, ToolSwingStepReport};
use crate::ferry::{FerryAction, FerryRide};
use crate::home_activity::HomeActivityUse;
use crate::hospital_lift::LiftAction;
use crate::hotel_escalator::EscalatorRide;
use crate::interaction_fx::{InteractionVerb, SkuInteractionEvent};
use crate::laundry::{LaundryAction, LaundryLoad};
use crate::library_print::LibraryPrintAction;
use crate::nav::{ParkedVehicle, VehicleKind};
use crate::needs::ConditionFlags;
use crate::ontology::{ActorObjectAssemblage, AssemblageObject, IcatusDivision, IsicSection};
use crate::player_bed::BedRest;
use crate::postal::{PostalAction, PostalParcel};
use crate::radio::RadioControl;
use crate::rail::{TrainAction, TrainRide};
use crate::stock::{ItemKind, ItemStack};
use crate::stretcher::StretcherMove;
use crate::surface_rail::{SurfaceRailAction, SurfaceRailRide};
use crate::television::TelevisionControl;
use crate::transit::{BusAction, BusRide};
use crate::zeroclip_v14::{
    CapsuleSdf, ImplementContactKind, ImplementContactResolution, ImplementSwingCommand,
    PhysicalImplementRigState, PhysicalToolAndMeleeSolver, Vec3 as ZVec3,
};
use crate::{
    AirportCoachRide, AirportLinkRide, PlayerActivity, Sandbox, VehicleCutawayKind, VehicleId,
    WorldSource,
};
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use worldgen::{Point, Terrain, storeys::StoreyPosition};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VehicleMode {
    Walk,
    Bicycle,
    Car,
    Bus,
    Subway,
    SurfaceRail,
    AirportCoach,
    Airplane,
    Rv,
    Ferry,
}

impl VehicleMode {
    pub const CORE_COMMUTE_ALL: [Self; 7] = [
        Self::Walk,
        Self::Bicycle,
        Self::Car,
        Self::Bus,
        Self::Subway,
        Self::SurfaceRail,
        Self::AirportCoach,
    ];

    pub const ALL: [Self; 10] = [
        Self::Walk,
        Self::Bicycle,
        Self::Car,
        Self::Bus,
        Self::Subway,
        Self::SurfaceRail,
        Self::AirportCoach,
        Self::Airplane,
        Self::Rv,
        Self::Ferry,
    ];

    pub const fn allows_transit_media(self) -> bool {
        // Bicycles and driving a car/RV require hands/eyes; walking/public transit/passenger/ferry/airplane allow media.
        matches!(
            self,
            Self::Walk
                | Self::Bus
                | Self::Subway
                | Self::SurfaceRail
                | Self::AirportCoach
                | Self::Airplane
                | Self::Ferry
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WearableKind {
    CoatPockets,
    Satchel,
    Backpack,
    ToolBelt,
}

impl WearableKind {
    pub const fn capacity_g_ml(self) -> (u32, u32) {
        match self {
            Self::CoatPockets => (2_000, 2_500),
            Self::Satchel => (6_000, 8_000),
            Self::Backpack => (18_000, 24_000),
            Self::ToolBelt => (5_000, 4_500),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WearableContainer {
    pub kind: WearableKind,
    pub max_mass_g: u32,
    pub max_volume_ml: u32,
    pub items: Vec<ItemStack>,
}

impl WearableContainer {
    pub fn new(kind: WearableKind) -> Self {
        let (max_mass_g, max_volume_ml) = kind.capacity_g_ml();
        Self {
            kind,
            max_mass_g,
            max_volume_ml,
            items: Vec::new(),
        }
    }

    pub fn used_mass_g(&self) -> u32 {
        self.items
            .iter()
            .map(|s| s.item.mass_g().saturating_mul(u32::from(s.quantity)))
            .sum()
    }

    pub fn used_volume_ml(&self) -> u32 {
        self.items
            .iter()
            .map(|s| s.item.volume_ml().saturating_mul(u32::from(s.quantity)))
            .sum()
    }

    pub fn can_fit(&self, item: ItemKind, qty: u16) -> bool {
        let add_m = item.mass_g().saturating_mul(u32::from(qty));
        let add_v = item.volume_ml().saturating_mul(u32::from(qty));
        self.used_mass_g().saturating_add(add_m) <= self.max_mass_g
            && self.used_volume_ml().saturating_add(add_v) <= self.max_volume_ml
    }

    pub fn insert(&mut self, item: ItemKind, qty: u16) -> bool {
        if qty == 0 || !self.can_fit(item, qty) {
            return false;
        }
        if let Some(s) = self.items.iter_mut().find(|s| s.item == item) {
            s.quantity = s.quantity.saturating_add(qty);
        } else {
            self.items.push(ItemStack {
                item,
                quantity: qty,
            });
        }
        true
    }

    pub fn remove(&mut self, item: ItemKind, qty: u16) -> u16 {
        let Some(pos) = self.items.iter().position(|s| s.item == item) else {
            return 0;
        };
        let taken = self.items[pos].quantity.min(qty);
        self.items[pos].quantity -= taken;
        if self.items[pos].quantity == 0 {
            self.items.swap_remove(pos);
        }
        taken
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarrySlots {
    pub left_hand: Option<ItemKind>,
    pub right_hand: Option<ItemKind>,
    pub two_handed: Option<ItemKind>,
}

impl CarrySlots {
    pub fn is_hands_free(self) -> bool {
        self.left_hand.is_none() && self.right_hand.is_none() && self.two_handed.is_none()
    }

    pub fn equip(&mut self, item: ItemKind, two_handed: bool) -> bool {
        if two_handed {
            if !self.is_hands_free() {
                return false;
            }
            self.two_handed = Some(item);
            true
        } else if self.two_handed.is_some() {
            false
        } else if self.right_hand.is_none() {
            self.right_hand = Some(item);
            true
        } else if self.left_hand.is_none() {
            self.left_hand = Some(item);
            true
        } else {
            false
        }
    }

    pub fn unequip(&mut self, item: ItemKind) -> bool {
        if self.two_handed == Some(item) {
            self.two_handed = None;
            true
        } else if self.right_hand == Some(item) {
            self.right_hand = None;
            true
        } else if self.left_hand == Some(item) {
            self.left_hand = None;
            true
        } else {
            false
        }
    }

    pub fn mass_g(self) -> u32 {
        self.left_hand.map_or(0, ItemKind::mass_g)
            + self.right_hand.map_or(0, ItemKind::mass_g)
            + self.two_handed.map_or(0, ItemKind::mass_g)
    }

    pub fn volume_ml(self) -> u32 {
        self.left_hand.map_or(0, ItemKind::volume_ml)
            + self.right_hand.map_or(0, ItemKind::volume_ml)
            + self.two_handed.map_or(0, ItemKind::volume_ml)
    }

    pub fn iter(self) -> impl Iterator<Item = ItemKind> {
        [self.left_hand, self.right_hand, self.two_handed]
            .into_iter()
            .flatten()
    }
}

/// Per-agent encumbrance profile combining 2-hand carry slots and wearable containers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentInventoryProfile {
    pub carry: CarrySlots,
    pub wearables: Vec<WearableContainer>,
    pub max_carry_mass_g: u32,
    pub max_carry_volume_ml: u32,
}

impl Default for AgentInventoryProfile {
    fn default() -> Self {
        Self {
            carry: CarrySlots::default(),
            wearables: vec![WearableContainer::new(WearableKind::CoatPockets)],
            max_carry_mass_g: 25_000,
            max_carry_volume_ml: 30_000,
        }
    }
}

impl AgentInventoryProfile {
    pub fn equip_wearable(&mut self, kind: WearableKind) -> bool {
        if self.wearables.iter().any(|w| w.kind == kind) {
            return false;
        }
        self.wearables.push(WearableContainer::new(kind));
        true
    }

    pub fn total_mass_g(&self) -> u32 {
        self.carry.mass_g().saturating_add(
            self.wearables
                .iter()
                .map(WearableContainer::used_mass_g)
                .sum::<u32>(),
        )
    }

    pub fn total_volume_ml(&self) -> u32 {
        self.carry.volume_ml().saturating_add(
            self.wearables
                .iter()
                .map(WearableContainer::used_volume_ml)
                .sum::<u32>(),
        )
    }

    pub fn is_overencumbered(&self) -> bool {
        self.total_mass_g() > self.max_carry_mass_g
            || self.total_volume_ml() > self.max_carry_volume_ml
    }

    pub fn encumbrance_pct(&self) -> u8 {
        let m = (self.total_mass_g() * 100) / self.max_carry_mass_g.max(1);
        let v = (self.total_volume_ml() * 100) / self.max_carry_volume_ml.max(1);
        m.max(v).min(200) as u8
    }

    pub fn store_item(&mut self, item: ItemKind, qty: u16) -> bool {
        let add_m = item.mass_g().saturating_mul(u32::from(qty));
        let add_v = item.volume_ml().saturating_mul(u32::from(qty));
        if self.total_mass_g().saturating_add(add_m) > self.max_carry_mass_g
            || self.total_volume_ml().saturating_add(add_v) > self.max_carry_volume_ml
        {
            return false;
        }
        for w in &mut self.wearables {
            if w.insert(item, qty) {
                return true;
            }
        }
        qty == 1 && self.carry.equip(item, item.mass_g() >= 2_500)
    }

    pub fn take_item(&mut self, item: ItemKind, qty: u16) -> u16 {
        let mut remaining = qty;
        for w in &mut self.wearables {
            if remaining == 0 {
                break;
            }
            let taken = w.remove(item, remaining);
            remaining -= taken;
        }
        while remaining > 0 && self.carry.unequip(item) {
            remaining -= 1;
        }
        qty - remaining
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AirportTravelVerb {
    CheckIn,
    Board,
    Arrive,
    Claim,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StretcherVerb {
    Take,
    DriveForward,
    DriveBackward,
    Release,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ActionVerb {
    MoveStep {
        dx: i32,
        dy: i32,
    },
    ToggleDoor {
        target: Point,
    },
    ToggleDoorLock {
        target: Point,
    },
    TakeItem {
        at: StoreyPosition,
        item: ItemKind,
    },
    PutItem {
        at: StoreyPosition,
        item: ItemKind,
    },
    EatItem {
        item: ItemKind,
    },
    RestOnBed {
        head: Point,
    },
    LeaveBed,
    ToggleCurtain {
        wall: StoreyPosition,
    },
    ControlTelevision {
        at: StoreyPosition,
        control: TelevisionControl,
    },
    ControlRadio {
        at: StoreyPosition,
        control: RadioControl,
    },
    OperateHospitalLift {
        hospital: Point,
        action: LiftAction,
    },
    OperateSubwayLift {
        station: Point,
        action: LiftAction,
    },
    BoardHotelEscalator {
        hotel: Point,
    },
    BoardBus {
        line: Point,
    },
    AlightBus,
    BoardTrain {
        line: Point,
    },
    AlightTrain,
    BoardSurfaceRail {
        line: Point,
    },
    AlightSurfaceRail,
    BoardFerry {
        route: Point,
    },
    AlightFerry,
    BoardAirportLink {
        line: Point,
    },
    AlightAirportLink,
    BoardAirportCoach {
        line: Point,
    },
    AlightAirportCoach,
    AirportTravel {
        terminal: Point,
        action: AirportTravelVerb,
    },
    OperateLaundry {
        site: Point,
        fixture: Point,
    },
    OperatePostal {
        branch: Point,
        fixture: Point,
    },
    OperateLibraryPrint {
        entrance: Point,
        fixture: Point,
    },
    OperateStretcher {
        site: Point,
        action: StretcherVerb,
    },
    BoardVehicle {
        vehicle_id: u32,
    },
    AlightVehicle {
        bay_id: Option<u32>,
    },
    EquipWearable(WearableKind),
    EquipHand {
        item: ItemKind,
        two_handed: bool,
    },
}

/// Extended unified actor action accepted by [`Sandbox::execute_actor_action`].
/// Wraps every [`ActionVerb`] while adding per-door, stair, and vehicle-step parity verbs
/// without breaking external exhaustive `match` sites on `ActionVerb`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ActorAction {
    Verb(ActionVerb),
    OperateDoor { at: Point, unlock_if_owner: bool },
    UseStairs { ascending: bool },
    DriveVehicleStep { dx: i32, dy: i32 },
}

impl From<ActionVerb> for ActorAction {
    fn from(verb: ActionVerb) -> Self {
        Self::Verb(verb)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionRejectReason {
    InvalidAgent,
    Occupied,
    OutOfReach,
    NotAllowed,
    OverEncumbered,
    OverlappingAction,
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionOutcome {
    Ok,
    Moved(Point),
    StateChanged,
    Rejected(ActionRejectReason),
}

impl ActionOutcome {
    pub const fn is_ok(self) -> bool {
        !matches!(self, Self::Rejected(_))
    }
}

/// Snapshot of the player's currently driven personal vehicle (`Bicycle`, `Car`, or `Rv`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrivenVehicleState {
    pub vehicle_id: VehicleId,
    pub kind: VehicleKind,
    pub position: Point,
    pub facing: u8,
    pub forward: [i32; 2],
    pub speed_tiles_per_tick: u8,
    pub bay_id: Option<u32>,
}

/// Outcome of one interactive driving step (`Sandbox::drive_vehicle_step` / `drive_vehicle_cruise`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveStepResult {
    Moved {
        to: Point,
        facing: u8,
        steps_taken: u8,
    },
    BlockedSurface,
    BlockedObstacle,
    NotDriving,
    InvalidDirection,
}

impl DriveStepResult {
    pub const fn moved(self) -> bool {
        matches!(self, Self::Moved { .. })
    }
}

/// Outcome of interactive personal-vehicle boarding or alighting (`[E]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VehicleBoardAction {
    Boarded {
        vehicle_id: VehicleId,
        kind: VehicleKind,
        at: Point,
    },
    Alighted {
        vehicle_id: VehicleId,
        kind: VehicleKind,
        parked_at: Point,
        player_at: Point,
    },
    NoVehicleNearby,
    NotDriving,
    AlreadyInVehicle,
    BlockedExit,
    Unavailable,
}

const fn facing_to_forward(facing: u8) -> [i32; 2] {
    match facing % 4 {
        0 => [0, -1],
        1 => [1, 0],
        2 => [0, 1],
        _ => [-1, 0],
    }
}

const fn step_to_facing(dx: i32, dy: i32) -> Option<u8> {
    match (dx, dy) {
        (0, -1) => Some(0),
        (1, 0) => Some(1),
        (0, 1) => Some(2),
        (-1, 0) => Some(3),
        _ => None,
    }
}

const fn vehicle_kind_to_cutaway(kind: VehicleKind) -> Option<VehicleCutawayKind> {
    match kind {
        VehicleKind::Car => Some(VehicleCutawayKind::Car),
        VehicleKind::Rv => Some(VehicleCutawayKind::Rv),
        VehicleKind::Ferry => Some(VehicleCutawayKind::Ferry),
        VehicleKind::Bicycle => None,
    }
}

/// Runtime custody state for autonomous NPCs executing across all 13 subsystems and vehicles.
#[derive(Clone, Debug, Default)]
pub struct NpcSubsystemCustody {
    pub hospital_lifts: BTreeMap<AgentId, Point>,
    pub subway_lifts: BTreeMap<AgentId, Point>,
    pub escalators: BTreeMap<AgentId, EscalatorRide>,
    pub trains: BTreeMap<AgentId, TrainRide>,
    pub surface_rails: BTreeMap<AgentId, SurfaceRailRide>,
    pub ferries: BTreeMap<AgentId, FerryRide>,
    pub buses: BTreeMap<AgentId, BusRide>,
    pub airport_links: BTreeMap<AgentId, AirportLinkRide>,
    pub airport_coaches: BTreeMap<AgentId, AirportCoachRide>,
    pub airport_trips: BTreeMap<AgentId, AirportTrip>,
    pub stretchers: BTreeMap<AgentId, Point>,
    pub laundry_carried: BTreeMap<AgentId, LaundryLoad>,
    pub postal_carried: BTreeMap<AgentId, PostalParcel>,
    pub boarded_vehicles: BTreeMap<AgentId, u32>,
    pub inventories: FxHashMap<AgentId, AgentInventoryProfile>,
    pub player_vehicle: Option<u32>,
}

/// Unified per-actor activity & domestic custody map paired with [`NpcSubsystemCustody`]
/// so any actor (protagonist or NPC) can hold identical [`PlayerActivity`] states and
/// transfer custody cleanly across [`Sandbox::set_active_protagonist`].
#[derive(Clone, Debug, Default)]
pub struct ActorCustody {
    pub activities: BTreeMap<AgentId, PlayerActivity>,
    pub beds: BTreeMap<AgentId, BedRest>,
    pub home_activities: BTreeMap<AgentId, HomeActivityUse>,
}

fn is_beverage_item(item: ItemKind) -> bool {
    matches!(
        item,
        ItemKind::Tea
            | ItemKind::BrewedCoffee
            | ItemKind::WaterMeasure
            | ItemKind::OrangeJuice
            | ItemKind::Milk
            | ItemKind::CraftSoda
    )
}

impl Sandbox {
    /// Query the unified [`PlayerActivity`] custody of any actor (protagonist or NPC).
    pub fn actor_activity_of(&self, agent: AgentId) -> PlayerActivity {
        if self.is_active_protagonist(agent) {
            return self.activity();
        }
        if let Some(&vid) = self.npc_custody.boarded_vehicles.get(&agent)
            && self.parking.vehicles.contains_key(&vid)
        {
            return PlayerActivity::DrivingVehicle(vid);
        }
        if let Some(&ride) = self.npc_custody.buses.get(&agent) {
            return PlayerActivity::Bus(ride);
        }
        if let Some(&ride) = self.npc_custody.trains.get(&agent) {
            return PlayerActivity::Train(ride);
        }
        if let Some(&ride) = self.npc_custody.surface_rails.get(&agent) {
            return PlayerActivity::SurfaceRail(ride);
        }
        if let Some(&ride) = self.npc_custody.ferries.get(&agent) {
            return PlayerActivity::Ferry(ride);
        }
        if let Some(&ride) = self.npc_custody.airport_links.get(&agent) {
            return PlayerActivity::AirportLink(ride);
        }
        if let Some(&ride) = self.npc_custody.airport_coaches.get(&agent) {
            return PlayerActivity::AirportCoach(ride);
        }
        if let Some(&h) = self.npc_custody.hospital_lifts.get(&agent) {
            return PlayerActivity::HospitalLift(h);
        }
        if let Some(&s) = self.npc_custody.subway_lifts.get(&agent) {
            return PlayerActivity::SubwayLift(s);
        }
        if let Some(&esc) = self.npc_custody.escalators.get(&agent) {
            return PlayerActivity::Escalator(esc);
        }
        if let Some(&st) = self.npc_custody.stretchers.get(&agent) {
            return PlayerActivity::CarryingStretcher(st);
        }
        if self
            .npc_custody
            .airport_trips
            .get(&agent)
            .is_some_and(|t| matches!(t.phase, crate::AirportTripPhase::Flying { .. }))
        {
            return PlayerActivity::Flying;
        }
        if let Some(&bed) = self.actor_custody.beds.get(&agent) {
            return PlayerActivity::BedRest(bed);
        }
        if let Some(&ha) = self.actor_custody.home_activities.get(&agent) {
            return PlayerActivity::HomeActivity(ha);
        }
        self.actor_custody
            .activities
            .get(&agent)
            .copied()
            .unwrap_or(PlayerActivity::Free)
    }

    /// Flush the outgoing protagonist's active subsystem custody into unified per-actor maps.
    pub(crate) fn store_protagonist_activity_into_custody(&mut self, old_id: AgentId) {
        let act = self.activity;
        self.activity = PlayerActivity::Free;
        if let Some(vid) = self.npc_custody.player_vehicle.take() {
            self.npc_custody.boarded_vehicles.insert(old_id, vid);
        }
        if let Some(trip) = self.airport_trip.take() {
            self.npc_custody.airport_trips.insert(old_id, trip);
        }
        if let Some(load) = self.laundry.carried.take() {
            self.npc_custody.laundry_carried.insert(old_id, load);
        }
        if let Some(parcel) = self.postal.carried.take() {
            self.npc_custody.postal_carried.insert(old_id, parcel);
        }
        match act {
            PlayerActivity::Free => {
                self.actor_custody.activities.remove(&old_id);
            }
            PlayerActivity::DrivingVehicle(vid) => {
                self.npc_custody.boarded_vehicles.insert(old_id, vid);
                self.actor_custody.activities.insert(old_id, act);
            }
            PlayerActivity::Bus(ride) => {
                self.npc_custody.buses.insert(old_id, ride);
                self.actor_custody.activities.insert(old_id, act);
            }
            PlayerActivity::Train(ride) => {
                self.npc_custody.trains.insert(old_id, ride);
                self.actor_custody.activities.insert(old_id, act);
            }
            PlayerActivity::SurfaceRail(ride) => {
                self.npc_custody.surface_rails.insert(old_id, ride);
                self.actor_custody.activities.insert(old_id, act);
            }
            PlayerActivity::Ferry(ride) => {
                self.npc_custody.ferries.insert(old_id, ride);
                self.actor_custody.activities.insert(old_id, act);
            }
            PlayerActivity::AirportLink(ride) => {
                self.npc_custody.airport_links.insert(old_id, ride);
                self.actor_custody.activities.insert(old_id, act);
            }
            PlayerActivity::AirportCoach(ride) => {
                self.npc_custody.airport_coaches.insert(old_id, ride);
                self.actor_custody.activities.insert(old_id, act);
            }
            PlayerActivity::HospitalLift(h) => {
                self.npc_custody.hospital_lifts.insert(old_id, h);
                self.actor_custody.activities.insert(old_id, act);
            }
            PlayerActivity::SubwayLift(s) => {
                self.npc_custody.subway_lifts.insert(old_id, s);
                self.actor_custody.activities.insert(old_id, act);
            }
            PlayerActivity::Escalator(esc) => {
                self.npc_custody.escalators.insert(old_id, esc);
                self.actor_custody.activities.insert(old_id, act);
            }
            PlayerActivity::CarryingStretcher(st) => {
                self.npc_custody.stretchers.insert(old_id, st);
                self.actor_custody.activities.insert(old_id, act);
            }
            PlayerActivity::BedRest(bed) => {
                self.actor_custody.beds.insert(old_id, bed);
                self.actor_custody.activities.insert(old_id, act);
            }
            PlayerActivity::HomeActivity(ha) => {
                self.actor_custody.home_activities.insert(old_id, ha);
                self.actor_custody.activities.insert(old_id, act);
            }
            PlayerActivity::Flying => {
                self.actor_custody.activities.insert(old_id, act);
            }
        }
    }

    /// Promote `new_id`'s unified per-actor custody onto the live protagonist projection.
    pub(crate) fn load_protagonist_activity_from_custody(&mut self, new_id: AgentId) {
        self.airport_trip = self.npc_custody.airport_trips.remove(&new_id);
        self.laundry.carried = self.npc_custody.laundry_carried.remove(&new_id);
        self.postal.carried = self.npc_custody.postal_carried.remove(&new_id);
        let stored_act = self.actor_custody.activities.remove(&new_id);
        if let Some(vid) = self.npc_custody.boarded_vehicles.remove(&new_id)
            && self.parking.vehicles.contains_key(&vid)
        {
            self.npc_custody.player_vehicle = Some(vid);
            self.activity = PlayerActivity::DrivingVehicle(vid);
            return;
        }
        if let Some(ride) = self.npc_custody.buses.remove(&new_id) {
            self.activity = PlayerActivity::Bus(ride);
            return;
        }
        if let Some(ride) = self.npc_custody.trains.remove(&new_id) {
            self.activity = PlayerActivity::Train(ride);
            return;
        }
        if let Some(ride) = self.npc_custody.surface_rails.remove(&new_id) {
            self.activity = PlayerActivity::SurfaceRail(ride);
            return;
        }
        if let Some(ride) = self.npc_custody.ferries.remove(&new_id) {
            self.activity = PlayerActivity::Ferry(ride);
            return;
        }
        if let Some(ride) = self.npc_custody.airport_links.remove(&new_id) {
            self.activity = PlayerActivity::AirportLink(ride);
            return;
        }
        if let Some(ride) = self.npc_custody.airport_coaches.remove(&new_id) {
            self.activity = PlayerActivity::AirportCoach(ride);
            return;
        }
        if let Some(h) = self.npc_custody.hospital_lifts.remove(&new_id) {
            self.activity = PlayerActivity::HospitalLift(h);
            return;
        }
        if let Some(s) = self.npc_custody.subway_lifts.remove(&new_id) {
            self.activity = PlayerActivity::SubwayLift(s);
            return;
        }
        if let Some(esc) = self.npc_custody.escalators.remove(&new_id) {
            self.activity = PlayerActivity::Escalator(esc);
            return;
        }
        if let Some(st) = self.npc_custody.stretchers.remove(&new_id) {
            self.activity = PlayerActivity::CarryingStretcher(st);
            return;
        }
        if self
            .airport_trip
            .is_some_and(|t| matches!(t.phase, crate::AirportTripPhase::Flying { .. }))
        {
            self.activity = PlayerActivity::Flying;
            return;
        }
        if let Some(bed) = self.actor_custody.beds.remove(&new_id) {
            self.activity = PlayerActivity::BedRest(bed);
            return;
        }
        if let Some(ha) = self.actor_custody.home_activities.remove(&new_id) {
            self.activity = PlayerActivity::HomeActivity(ha);
            return;
        }
        self.activity = stored_act.unwrap_or(PlayerActivity::Free);
    }

    /// Ensure the active protagonist is materialized inside `self.agents` as the unified
    /// `InputController` and synchronized with `self.player` / `self.player_level`.
    pub fn ensure_player_agent(&mut self) -> AgentId {
        let active = self.active_protagonist_id;
        if active != AgentId(0) && self.agents.is_alive(active) {
            let _ = self.agents.set_input_controller(active);
            self.sync_player_to_agent();
            return active;
        }
        let id =
            self.agents
                .ensure_player_slot_zero(self.player.x, self.player.y, self.player_level);
        self.active_protagonist_id = id;
        self.sync_player_to_agent();
        id
    }

    pub fn sync_player_to_agent(&mut self) {
        if self.activity.is_free()
            && let Some(vid) = self.npc_custody.player_vehicle
            && self.parking.vehicles.contains_key(&vid)
        {
            self.activity = PlayerActivity::DrivingVehicle(vid);
        }
        if self.agents.is_empty() {
            return;
        }
        let active = self.active_protagonist_id;
        let driving_vehicle = self
            .driving_vehicle()
            .and_then(|vid| self.parking.vehicles.get(&vid).copied());
        let active_activity = self.activity();
        let Some(k) = self.agents.get_kinematic_mut(active) else {
            return;
        };
        k.pos_x = self.player.x;
        k.pos_y = self.player.y;
        k.level = self.player_level;
        if let Some(v) = driving_vehicle {
            k.facing = v.facing % 4;
        }
        if driving_vehicle.is_some()
            || matches!(
                active_activity,
                PlayerActivity::HomeActivity(_)
                    | PlayerActivity::Bus(_)
                    | PlayerActivity::Train(_)
                    | PlayerActivity::SurfaceRail(_)
                    | PlayerActivity::Ferry(_)
                    | PlayerActivity::AirportLink(_)
                    | PlayerActivity::AirportCoach(_)
                    | PlayerActivity::Flying
                    | PlayerActivity::DrivingVehicle(_)
            )
        {
            k.flags |= FLAG_SEATED;
        } else {
            k.flags &= !FLAG_SEATED;
        }
        if driving_vehicle.is_some()
            || matches!(
                active_activity,
                PlayerActivity::Bus(_)
                    | PlayerActivity::Train(_)
                    | PlayerActivity::SurfaceRail(_)
                    | PlayerActivity::Ferry(_)
                    | PlayerActivity::AirportLink(_)
                    | PlayerActivity::AirportCoach(_)
                    | PlayerActivity::Flying
                    | PlayerActivity::DrivingVehicle(_)
            )
        {
            k.flags |= FLAG_IN_TRANSIT;
        } else {
            k.flags &= !FLAG_IN_TRANSIT;
        }
        let first_item = self
            .agents
            .bag_of(active)
            .first()
            .map(|s| s.item)
            .or_else(|| self.stock.pocket.keys().next().copied());
        if let Some(w) = self.agents.get_warm_mut(active) {
            w.set_carrying(first_item);
            w.meals = w.meals.max(self.stock.meals);
            w.flags &= !(WARM_FLAG_VEHICLE_BICYCLE
                | WARM_FLAG_VEHICLE_CAR
                | WARM_FLAG_VEHICLE_RV
                | WARM_FLAG_VEHICLE_FERRY);
            if let Some(v) = driving_vehicle {
                w.flags |= match v.kind {
                    VehicleKind::Bicycle => WARM_FLAG_VEHICLE_BICYCLE,
                    VehicleKind::Car => WARM_FLAG_VEHICLE_CAR,
                    VehicleKind::Rv => WARM_FLAG_VEHICLE_RV,
                    VehicleKind::Ferry => WARM_FLAG_VEHICLE_FERRY,
                };
            }
        }
    }

    pub fn agent_position(&self, agent: AgentId) -> StoreyPosition {
        if self.is_active_protagonist(agent) {
            StoreyPosition {
                point: self.player,
                level: self.player_level,
            }
        } else if let Some(k) = self.agents.get_kinematic(agent) {
            StoreyPosition {
                point: Point::new(k.pos_x, k.pos_y),
                level: k.level,
            }
        } else {
            StoreyPosition {
                point: Point::new(0, 0),
                level: 0,
            }
        }
    }

    pub fn agent_inventory_profile(&self, agent: AgentId) -> AgentInventoryProfile {
        self.npc_custody
            .inventories
            .get(&agent)
            .cloned()
            .unwrap_or_default()
    }

    pub fn equip_wearable_for(&mut self, agent: AgentId, kind: WearableKind) -> bool {
        if self.is_active_protagonist(agent) {
            self.ensure_player_agent();
        } else if !self.agents.is_alive(agent) {
            return false;
        }
        self.npc_custody
            .inventories
            .entry(agent)
            .or_default()
            .equip_wearable(kind)
    }

    pub fn agent_store_encumbrance_item(
        &mut self,
        agent: AgentId,
        item: ItemKind,
        qty: u16,
    ) -> bool {
        if self.is_active_protagonist(agent) {
            self.ensure_player_agent();
        } else if !self.agents.is_alive(agent) {
            return false;
        }
        self.npc_custody
            .inventories
            .entry(agent)
            .or_default()
            .store_item(item, qty)
    }

    pub fn agent_take_encumbrance_item(&mut self, agent: AgentId, item: ItemKind, qty: u16) -> u16 {
        self.npc_custody
            .inventories
            .entry(agent)
            .or_default()
            .take_item(item, qty)
    }

    /// Active personal vehicle ID driven by the player (`Bicycle`, `Car`, or `Rv`),
    /// reconciled across both `PlayerActivity::DrivingVehicle` and persisted `npc_custody`.
    pub fn driving_vehicle(&self) -> Option<VehicleId> {
        let vid = match self.activity {
            PlayerActivity::DrivingVehicle(id) => Some(id),
            _ => self.npc_custody.player_vehicle,
        }?;
        self.parking.vehicles.contains_key(&vid).then_some(vid)
    }

    /// Snapshot of the player's currently driven vehicle pose, heading, kind, and speed.
    pub fn driven_vehicle(&self) -> Option<DrivenVehicleState> {
        let vid = self.driving_vehicle()?;
        let v = self.parking.vehicles.get(&vid)?;
        let facing = v.facing % 4;
        Some(DrivenVehicleState {
            vehicle_id: vid,
            kind: v.kind,
            position: self.player,
            facing,
            forward: facing_to_forward(facing),
            speed_tiles_per_tick: v.kind.speed_tiles_per_tick(),
            bay_id: v.bay_id,
        })
    }

    /// Nominal driving speed in tiles per world tick (`VehicleKind::speed_tiles_per_tick()`).
    pub fn drive_speed_tiles_per_tick(&self) -> Option<u8> {
        self.driven_vehicle().map(|v| v.speed_tiles_per_tick)
    }

    /// Nearest unboarded player-drivable `ParkedVehicle` (`Bicycle`, `Car`, or `Rv`) within `max_manhattan` tiles.
    pub fn nearby_drivable_vehicle(&self, max_manhattan: u32) -> Option<ParkedVehicle> {
        if self.player_level != 0 || !self.activity().is_free() || self.driving_vehicle().is_some()
        {
            return None;
        }
        self.parking
            .nearest_available_vehicle(self.player, max_manhattan)
            .copied()
    }

    pub(crate) fn point_on_non_grid_road_surface(&self, point: Point) -> bool {
        self.point_on_non_grid_road(point)
    }

    fn point_on_non_grid_road(&self, point: Point) -> bool {
        let WorldSource::Region(region) = self.worldgen() else {
            return false;
        };
        if region.point_inside_non_grid_vehicle_lane(point) {
            return true;
        }
        self.is_citadel_graded_surface(point)
    }

    fn is_parking_or_driveway_surface(&self, point: Point, kind: VehicleKind) -> bool {
        let terrain = self.base_tile(point).terrain;
        if self.parking.bays.values().any(|b| {
            b.at == point
                || (terrain == Terrain::Pavement
                    && b.at.x.abs_diff(point.x) <= 1
                    && b.at.y.abs_diff(point.y) <= 1)
        }) {
            return true;
        }
        let WorldSource::Region(region) = self.worldgen() else {
            return false;
        };
        if region.parking_pavement_at(point) || region.residential_drive_at(point).is_some() {
            return true;
        }
        let c = point.chunk();
        if region.parking_bays_in_chunk(c).into_iter().any(|bay| {
            bay.center == point
                || (terrain == Terrain::Pavement
                    && bay.center.x.abs_diff(point.x) <= 2
                    && bay.center.y.abs_diff(point.y) <= 2)
        }) {
            return true;
        }
        kind == VehicleKind::Rv
            && region.rv_sites_in_chunk(c).into_iter().any(|site| {
                site.center.x.abs_diff(point.x) <= 3 && site.center.y.abs_diff(point.y) <= 4
            })
    }

    pub(crate) fn is_motor_drivable_surface_for_route(
        &self,
        point: Point,
        kind: VehicleKind,
    ) -> bool {
        self.is_motor_drivable_surface(point, kind)
    }

    /// True when `point` falls inside a restricted airport terminal/airfield zone OR a surface
    /// rail station concourse/platform or non-crossing rail track right-of-way (`D-L8`).
    /// Legitimate highway grade crossings (where an actual road intersects the track outside any
    /// station concourse) remain drivable.
    #[inline]
    fn is_restricted_transit_or_airport_zone(&self, point: Point) -> bool {
        let crate::WorldSource::Region(region) = self.worldgen() else {
            return false;
        };
        if region
            .airports()
            .iter()
            .any(|site| site.terminal_bounds().contains(point))
        {
            return true;
        }
        if matches!(
            region.airport_at(point),
            Some((
                _,
                worldgen::regional::AirportSurface::Terminal(_)
                    | worldgen::regional::AirportSurface::Runway
                    | worldgen::regional::AirportSurface::Apron
                    | worldgen::regional::AirportSurface::Taxiway
            ))
        ) {
            return true;
        }
        // Reject all surface rail station concourses, glass canopies, and raised platforms
        // (+1 m wall/fascia clearance) so vehicles never clip station walls or merge into trains.
        if region.surface_rail_stations().iter().any(|st| {
            point.x >= st.platform_min.x - 1
                && point.x <= st.platform_max.x
                && point.y >= st.platform_min.y - 1
                && point.y <= st.platform_max.y
        }) {
            return true;
        }
        // Reject railway track/ballast right-of-way unless an actual regional or non-grid road
        // crosses it at a true level grade crossing.
        if let Some(role) = region.surface_rail_role_at(point) {
            if role == worldgen::regional::RailTileKind::Platform {
                return true;
            }
            let on_true_road = region
                .atlas()
                .sample(point)
                .is_some_and(|s| s.road.is_some())
                || self.point_on_non_grid_road(point);
            if !on_true_road {
                return true;
            }
        }
        false
    }

    fn is_motor_drivable_surface(&self, point: Point, kind: VehicleKind) -> bool {
        if self.is_restricted_transit_or_airport_zone(point) {
            return false;
        }
        let tile = self.base_tile(point);
        if matches!(tile.terrain, Terrain::Road | Terrain::Bridge) || self.is_bridge_tile(point) {
            return true;
        }
        if self.point_on_non_grid_road(point) || self.is_parking_or_driveway_surface(point, kind) {
            return true;
        }
        // Allow curb pull-in / pull-out on pavement directly bordering a road, non-grid street, or bridge.
        if tile.terrain == Terrain::Pavement {
            return [(0, -1), (1, 0), (0, 1), (-1, 0)]
                .into_iter()
                .any(|(dx, dy)| {
                    let nb = Point::new(point.x + dx, point.y + dy);
                    nb.in_bounds()
                        && (matches!(self.base_tile(nb).terrain, Terrain::Road | Terrain::Bridge)
                            || self.is_bridge_tile(nb)
                            || self.point_on_non_grid_road(nb))
                });
        }
        false
    }

    fn can_drive_vehicle_between_kind(
        &self,
        from: Point,
        to: Point,
        kind: VehicleKind,
    ) -> Result<(), DriveStepResult> {
        if self.player_level != 0 {
            return Err(DriveStepResult::BlockedSurface);
        }
        self.can_drive_vehicle_between_kind_at_ground(from, to, kind)
    }

    pub(crate) fn can_drive_vehicle_between_kind_at_ground(
        &self,
        from: Point,
        to: Point,
        kind: VehicleKind,
    ) -> Result<(), DriveStepResult> {
        if !kind.is_player_drivable() {
            return Err(DriveStepResult::NotDriving);
        }
        if !crate::cardinal_neighbors(from, to) {
            return Err(DriveStepResult::InvalidDirection);
        }
        let to_tile = self.base_tile(to);
        if to_tile.terrain == Terrain::Floor
            || self.effective_building_id_at(to).is_some()
            || self.is_blocked_by_non_grid_building(to)
            || self.is_restricted_transit_or_airport_zone(to)
        {
            return Err(DriveStepResult::BlockedSurface);
        }
        match kind {
            VehicleKind::Car | VehicleKind::Rv => {
                if !self.is_motor_drivable_surface(to, kind) {
                    return Err(DriveStepResult::BlockedSurface);
                }
            }
            VehicleKind::Bicycle => {
                if !self.is_motor_drivable_surface(to, kind)
                    && !matches!(
                        to_tile.terrain,
                        Terrain::Pavement
                            | Terrain::Grass
                            | Terrain::Sand
                            | Terrain::Field
                            | Terrain::Forest
                    )
                {
                    return Err(DriveStepResult::BlockedSurface);
                }
            }
            VehicleKind::Ferry => return Err(DriveStepResult::NotDriving),
        }
        if !self.terrain_grade_allows_step(from, to) {
            return Err(DriveStepResult::BlockedSurface);
        }
        if self.is_raised_plaza_obstacle([to.x as f32, to.y as f32])
            || self.is_raised_plaza_obstacle([
                (from.x + to.x) as f32 * 0.5,
                (from.y + to.y) as f32 * 0.5,
            ])
        {
            return Err(DriveStepResult::BlockedSurface);
        }
        if self.floor_edge(from, to, 0).is_some() {
            return Err(DriveStepResult::BlockedSurface);
        }
        if !self.ground_is_walkable_without_stretcher(to) {
            return if self.parking.vehicle_at(to).is_some() || self.outdoor_fixture_blocks(to) {
                Err(DriveStepResult::BlockedObstacle)
            } else {
                Err(DriveStepResult::BlockedSurface)
            };
        }
        if self.bus_blocks_ground(to)
            || self.airport_link_blocks_ground(to)
            || self.airport_coach_blocks_ground(to)
            || self.stretcher_blocks_ground(to)
            || self.market_cart_blocks_ground(to)
            || self.grocery_handler_blocks_ground(to)
            || self.preserves_market_blocks_ground(to)
            || self.resident_at(StoreyPosition {
                point: to,
                level: 0,
            })
        {
            return Err(DriveStepResult::BlockedObstacle);
        }
        Ok(())
    }

    /// True if a drivable vehicle of `kind` (`Car`, `Rv`, or `Bicycle`) can drive 1 cardinal step
    /// from `from` to `to` (usable both while driving and when pre-flighting curb routes).
    pub fn can_drive_vehicle_kind_between(
        &self,
        from: Point,
        to: Point,
        kind: VehicleKind,
    ) -> bool {
        self.can_drive_vehicle_between_kind(from, to, kind).is_ok()
    }

    /// True if the player's currently driven vehicle can drive 1 cardinal step from `from` to `to`.
    pub fn can_drive_vehicle_between(&self, from: Point, to: Point) -> bool {
        let Some(vid) = self.driving_vehicle() else {
            return false;
        };
        let Some(v) = self.parking.vehicles.get(&vid) else {
            return false;
        };
        self.can_drive_vehicle_between_kind(from, to, v.kind)
            .is_ok()
    }

    /// Active personal vehicle ID driven by `agent` (protagonist or NPC).
    pub fn driving_vehicle_for(&self, agent: AgentId) -> Option<VehicleId> {
        if self.is_active_protagonist(agent) {
            return self.driving_vehicle();
        }
        let vid = *self.npc_custody.boarded_vehicles.get(&agent)?;
        self.parking.vehicles.contains_key(&vid).then_some(vid)
    }

    /// Drive an actor's active personal vehicle 1 cardinal tile in `(dx, dy)`, updating
    /// `ParkedVehicle.parked_at` and `facing` continuously, yielding to pedestrians on
    /// roadways/crosswalks, and blocking indoor/stairs/off-road entry. Identical for
    /// both protagonist and autonomous NPCs.
    pub fn drive_vehicle_step_for(&mut self, agent: AgentId, dx: i32, dy: i32) -> DriveStepResult {
        let Some(facing) = step_to_facing(dx, dy) else {
            return DriveStepResult::InvalidDirection;
        };
        let is_protag = self.is_active_protagonist(agent);
        let Some(vid) = self.driving_vehicle_for(agent) else {
            return DriveStepResult::NotDriving;
        };
        let Some(v) = self.parking.vehicles.get(&vid).copied() else {
            return DriveStepResult::NotDriving;
        };
        if is_protag && self.activity.is_free() {
            self.activity = PlayerActivity::DrivingVehicle(vid);
        }
        let pos = self.agent_position(agent);
        if pos.level != 0 {
            return DriveStepResult::BlockedSurface;
        }
        let from = pos.point;
        let to = Point::new(from.x + dx, from.y + dy);
        if let Err(reason) = self.can_drive_vehicle_between_kind_at_ground(from, to, v.kind) {
            return reason;
        }
        // Yield to any ground-level unseated pedestrian ahead on `to` (protagonist OR NPC).
        let ped_on_target = (!is_protag
            && self.player_level == 0
            && self.activity().can_step()
            && self.player == to)
            || self.agents.kinematics().iter().enumerate().any(|(idx, k)| {
                idx != agent.0 as usize
                    && (k.flags & FLAG_ALIVE) != 0
                    && (k.flags & (FLAG_SEATED | crate::agents::FLAG_SLEEPING)) == 0
                    && k.level == 0
                    && k.pos_x == to.x
                    && k.pos_y == to.y
            });
        if ped_on_target {
            return DriveStepResult::BlockedObstacle;
        }
        let _ = self.parking.update_vehicle_pose(vid, to, facing);
        if let Some(km) = self.agents.get_kinematic_mut(agent) {
            km.pos_x = to.x;
            km.pos_y = to.y;
            km.level = 0;
            km.facing = facing;
            km.sub_x = 0;
            km.sub_y = 0;
            km.vel_x = (dx as i16).saturating_mul(i16::from(v.kind.speed_tiles_per_tick()) * 100);
            km.vel_y = (dy as i16).saturating_mul(i16::from(v.kind.speed_tiles_per_tick()) * 100);
            km.blocked_ticks = 0;
        }
        if is_protag {
            self.end_conversation();
            self.player = to;
            self.player_level = 0;
            self.interior = None;
            self.active_non_grid = None;
            self.update_hall_sight(true);
            self.sync_player_to_agent();
        }
        DriveStepResult::Moved {
            to,
            facing,
            steps_taken: 1,
        }
    }

    /// Drive the active protagonist's personal vehicle 1 cardinal tile in `(dx, dy)`.
    pub fn drive_vehicle_step(&mut self, dx: i32, dy: i32) -> DriveStepResult {
        self.drive_vehicle_step_for(self.active_protagonist_id, dx, dy)
    }

    /// Advance the player's driven vehicle up to `max_steps` (clamped to `VehicleKind::speed_tiles_per_tick()`)
    /// along `(dx, dy)`, stopping cleanly before any surface boundary or obstacle.
    pub fn drive_vehicle_cruise(&mut self, dx: i32, dy: i32, max_steps: u8) -> DriveStepResult {
        let Some(vid) = self.driving_vehicle() else {
            return DriveStepResult::NotDriving;
        };
        let Some(v) = self.parking.vehicles.get(&vid) else {
            return DriveStepResult::NotDriving;
        };
        let limit = max_steps.clamp(1, v.kind.speed_tiles_per_tick().max(1));
        let mut taken = 0u8;
        let mut last_pos = self.player;
        let mut last_facing = v.facing % 4;
        for _ in 0..limit {
            match self.drive_vehicle_step(dx, dy) {
                DriveStepResult::Moved { to, facing, .. } => {
                    taken = taken.saturating_add(1);
                    last_pos = to;
                    last_facing = facing;
                }
                err => {
                    if taken == 0 {
                        return err;
                    }
                    break;
                }
            }
        }
        DriveStepResult::Moved {
            to: last_pos,
            facing: last_facing,
            steps_taken: taken,
        }
    }

    fn find_safe_alight_tile(&self, park_at: Point, facing: u8) -> Option<Point> {
        let fwd = facing_to_forward(facing);
        let left = [-fwd[1], fwd[0]];
        let right = [fwd[1], -fwd[0]];
        let ring1 = [
            Point::new(park_at.x + left[0], park_at.y + left[1]),
            Point::new(park_at.x + right[0], park_at.y + right[1]),
            Point::new(park_at.x - fwd[0], park_at.y - fwd[1]),
            Point::new(park_at.x + fwd[0], park_at.y + fwd[1]),
        ];
        let ring2 = [
            Point::new(park_at.x + left[0] + fwd[0], park_at.y + left[1] + fwd[1]),
            Point::new(park_at.x + right[0] + fwd[0], park_at.y + right[1] + fwd[1]),
            Point::new(park_at.x + left[0] - fwd[0], park_at.y + left[1] - fwd[1]),
            Point::new(park_at.x + right[0] - fwd[0], park_at.y + right[1] - fwd[1]),
            Point::new(park_at.x + left[0] * 2, park_at.y + left[1] * 2),
            Point::new(park_at.x + right[0] * 2, park_at.y + right[1] * 2),
        ];
        let is_safe_curb = |p: Point| -> bool {
            p != park_at
                && p.in_bounds()
                && self.ground_is_walkable(p)
                && self.effective_building_id_at(p).is_none()
                && self.base_tile(p).terrain != Terrain::Floor
                && !self.bus_blocks_ground(p)
                && !self.airport_link_blocks_ground(p)
                && !self.airport_coach_blocks_ground(p)
                && !self.resident_at(StoreyPosition { point: p, level: 0 })
        };
        if let Some(curb) = ring1
            .into_iter()
            .find(|&p| is_safe_curb(p) && self.base_tile(p).terrain == Terrain::Pavement)
        {
            return Some(curb);
        }
        if let Some(adj) = ring1.into_iter().find(|&p| is_safe_curb(p)) {
            return Some(adj);
        }
        ring2.into_iter().find(|&p| is_safe_curb(p))
    }

    /// Board the nearest unboarded personal vehicle (`Bicycle`, `Car`, or `Rv`) within `max_manhattan` tiles.
    pub fn board_nearest_vehicle(&mut self, max_manhattan: u32) -> VehicleBoardAction {
        if self.driving_vehicle().is_some() {
            return VehicleBoardAction::AlreadyInVehicle;
        }
        if self.player_level != 0 || !self.activity().is_free() {
            return VehicleBoardAction::Unavailable;
        }
        let Some(v) = self.nearby_drivable_vehicle(max_manhattan) else {
            return VehicleBoardAction::NoVehicleNearby;
        };
        let active = self.active_protagonist_id;
        if self.board_vehicle_for_within(active, v.id, max_manhattan) {
            VehicleBoardAction::Boarded {
                vehicle_id: v.id,
                kind: v.kind,
                at: v.parked_at,
            }
        } else {
            VehicleBoardAction::Unavailable
        }
    }

    /// Alight from the player's currently driven vehicle, parking it at the current tile (or
    /// matching bay) and stepping the player cleanly onto a safe adjacent walkable curb tile.
    pub fn alight_current_vehicle(&mut self) -> VehicleBoardAction {
        let Some(vid) = self.driving_vehicle() else {
            return VehicleBoardAction::NotDriving;
        };
        let Some(v) = self.parking.vehicles.get(&vid).copied() else {
            return VehicleBoardAction::NotDriving;
        };
        let park_at = self.player;
        let matching_bay = self
            .parking
            .bays
            .values()
            .find(|b| {
                b.kind == v.kind
                    && b.at == park_at
                    && !self.parking.vehicles.values().any(|other| {
                        other.id != vid && other.in_use_by.is_none() && other.bay_id == Some(b.id)
                    })
            })
            .map(|b| b.id);
        let Some(exit_tile) = self.find_safe_alight_tile(park_at, v.facing) else {
            return VehicleBoardAction::BlockedExit;
        };
        if !self.parking.alight_vehicle(vid, park_at, matching_bay) {
            return VehicleBoardAction::Unavailable;
        }
        self.npc_custody.player_vehicle = None;
        if matches!(self.activity, PlayerActivity::DrivingVehicle(_)) {
            self.activity = PlayerActivity::Free;
        }
        if self.inspect_vehicle_cutaway == vehicle_kind_to_cutaway(v.kind) {
            self.inspect_vehicle_cutaway = None;
        }
        self.player = exit_tile;
        self.player_level = 0;
        self.refresh_ground_interior();
        let active = self.active_protagonist_id;
        if let Some(k) = self.agents.get_kinematic_mut(active) {
            k.flags &= !(FLAG_IN_TRANSIT | FLAG_SEATED);
        }
        if let Some(w) = self.agents.get_warm_mut(active) {
            w.flags &= !(WARM_FLAG_VEHICLE_BICYCLE
                | WARM_FLAG_VEHICLE_CAR
                | WARM_FLAG_VEHICLE_RV
                | WARM_FLAG_VEHICLE_FERRY);
        }
        self.update_hall_sight(true);
        self.sync_player_to_agent();
        let parked_at = self
            .parking
            .vehicles
            .get(&vid)
            .map_or(park_at, |pv| pv.parked_at);
        VehicleBoardAction::Alighted {
            vehicle_id: vid,
            kind: v.kind,
            parked_at,
            player_at: exit_tile,
        }
    }

    /// Board a `ParkedVehicle` (`Bicycle`, `Car`, or `Rv`) for either active protagonist or an NPC.
    pub fn board_vehicle_for(&mut self, agent: AgentId, vehicle_id: u32) -> bool {
        self.board_vehicle_for_within(agent, vehicle_id, 2)
    }

    fn board_vehicle_for_within(
        &mut self,
        agent: AgentId,
        vehicle_id: u32,
        max_manhattan: u32,
    ) -> bool {
        let is_protag = self.is_active_protagonist(agent);
        let pos = if is_protag {
            self.ensure_player_agent();
            if !self.activity().is_free() || self.driving_vehicle().is_some() {
                return false;
            }
            StoreyPosition {
                point: self.player,
                level: self.player_level,
            }
        } else {
            let Some(k) = self.agents.get_kinematic(agent) else {
                return false;
            };
            if self.npc_custody.boarded_vehicles.contains_key(&agent) {
                return false;
            }
            StoreyPosition {
                point: Point::new(k.pos_x, k.pos_y),
                level: k.level,
            }
        };
        if pos.level != 0 {
            return false;
        }
        let Some(v) = self.parking.vehicles.get(&vehicle_id).copied() else {
            return false;
        };
        if v.in_use_by.is_some()
            || v.parked_at
                .x
                .abs_diff(pos.point.x)
                .saturating_add(v.parked_at.y.abs_diff(pos.point.y))
                > max_manhattan
        {
            return false;
        }
        if !self.parking.board_vehicle(vehicle_id, agent) {
            return false;
        }
        if is_protag {
            self.npc_custody.player_vehicle = Some(vehicle_id);
            self.activity = PlayerActivity::DrivingVehicle(vehicle_id);
            self.inspect_vehicle_cutaway = None;
            self.interior = None;
            self.active_non_grid = None;
            self.player_level = 0;
            self.player = v.parked_at;
        } else {
            self.npc_custody.boarded_vehicles.insert(agent, vehicle_id);
            self.actor_custody
                .activities
                .insert(agent, PlayerActivity::DrivingVehicle(vehicle_id));
        }
        if let Some(k) = self.agents.get_kinematic_mut(agent) {
            k.pos_x = v.parked_at.x;
            k.pos_y = v.parked_at.y;
            k.facing = v.facing % 4;
            k.sub_x = 0;
            k.sub_y = 0;
            k.flags |= FLAG_IN_TRANSIT | FLAG_SEATED;
        }
        if let Some(w) = self.agents.get_warm_mut(agent) {
            w.flags |= match v.kind {
                VehicleKind::Bicycle => WARM_FLAG_VEHICLE_BICYCLE,
                VehicleKind::Car => WARM_FLAG_VEHICLE_CAR,
                VehicleKind::Rv => WARM_FLAG_VEHICLE_RV,
                VehicleKind::Ferry => WARM_FLAG_VEHICLE_FERRY,
            };
        }
        if is_protag {
            self.update_hall_sight(true);
            self.sync_player_to_agent();
        }
        let mode = match v.kind {
            VehicleKind::Bicycle => VehicleMode::Bicycle,
            VehicleKind::Car => VehicleMode::Car,
            VehicleKind::Rv => VehicleMode::Rv,
            VehicleKind::Ferry => VehicleMode::Ferry,
        };
        self.record_assemblage_event(ActorObjectAssemblage {
            tick: self.inhabitant_tick(),
            actor: agent,
            object: AssemblageObject::Vehicle(mode),
            icatus: IcatusDivision::Employment,
            isic: Some(IsicSection::H),
            affordance: AffordanceKind::ParkingBay,
            stock_delta: None,
            cents_delta: 0,
            outcome_tag: "board_vehicle".to_string(),
        });
        true
    }

    /// Alight from a `Bicycle`, `Car`, `Rv`, or `Ferry`, parking it cleanly at `bay_id` (or current tile)
    /// and stepping BOTH protagonist AND NPCs onto a safe adjacent walkable curb tile when available.
    pub fn alight_vehicle_for(&mut self, agent: AgentId, bay_id: Option<u32>) -> bool {
        let is_protag = self.is_active_protagonist(agent);
        let (vehicle_id, at) = if is_protag {
            let Some(vid) = self.driving_vehicle() else {
                return false;
            };
            (vid, self.player)
        } else {
            let Some(&vid) = self.npc_custody.boarded_vehicles.get(&agent) else {
                return false;
            };
            let Some(k) = self.agents.get_kinematic(agent) else {
                return false;
            };
            (vid, Point::new(k.pos_x, k.pos_y))
        };
        let prev_vehicle = self.parking.vehicles.get(&vehicle_id).copied();
        let park_at = bay_id
            .and_then(|bid| self.parking.bays.get(&bid).map(|b| b.at))
            .unwrap_or(at);
        let facing = prev_vehicle.map_or(0, |v| v.facing);
        let exit_tile = self.find_safe_alight_tile(park_at, facing);
        if !self.parking.alight_vehicle(vehicle_id, at, bay_id) {
            return false;
        }
        if is_protag {
            self.npc_custody.player_vehicle = None;
            if matches!(self.activity, PlayerActivity::DrivingVehicle(_)) {
                self.activity = PlayerActivity::Free;
            }
            if let Some(v) = prev_vehicle
                && self.inspect_vehicle_cutaway == vehicle_kind_to_cutaway(v.kind)
            {
                self.inspect_vehicle_cutaway = None;
            }
            if let Some(tile) = exit_tile {
                self.player = tile;
                self.player_level = 0;
                self.refresh_ground_interior();
            }
        } else {
            self.npc_custody.boarded_vehicles.remove(&agent);
            self.actor_custody.activities.remove(&agent);
        }
        if let Some(k) = self.agents.get_kinematic_mut(agent) {
            if !is_protag && let Some(tile) = exit_tile {
                k.pos_x = tile.x;
                k.pos_y = tile.y;
                k.level = 0;
                k.sub_x = 0;
                k.sub_y = 0;
            }
            k.flags &= !(FLAG_IN_TRANSIT | FLAG_SEATED);
        }
        if let Some(w) = self.agents.get_warm_mut(agent) {
            w.flags &= !(WARM_FLAG_VEHICLE_BICYCLE
                | WARM_FLAG_VEHICLE_CAR
                | WARM_FLAG_VEHICLE_RV
                | WARM_FLAG_VEHICLE_FERRY);
        }
        if is_protag {
            self.update_hall_sight(true);
            self.sync_player_to_agent();
        }
        true
    }

    pub fn agent_vehicle_mode(&self, agent: AgentId) -> VehicleMode {
        if self.is_active_protagonist(agent) {
            if let Some(vid) = self.driving_vehicle()
                && let Some(v) = self.parking.vehicles.get(&vid)
            {
                return match v.kind {
                    VehicleKind::Bicycle => VehicleMode::Bicycle,
                    VehicleKind::Car => VehicleMode::Car,
                    VehicleKind::Rv => VehicleMode::Rv,
                    VehicleKind::Ferry => VehicleMode::Ferry,
                };
            }
            return match self.activity() {
                PlayerActivity::Bus(_) => VehicleMode::Bus,
                PlayerActivity::Train(_) => VehicleMode::Subway,
                PlayerActivity::SurfaceRail(_) => VehicleMode::SurfaceRail,
                PlayerActivity::Ferry(_) => VehicleMode::Ferry,
                PlayerActivity::Flying => VehicleMode::Airplane,
                PlayerActivity::AirportCoach(_) | PlayerActivity::AirportLink(_) => {
                    VehicleMode::AirportCoach
                }
                _ => VehicleMode::Walk,
            };
        }
        if let Some(&vid) = self.npc_custody.boarded_vehicles.get(&agent)
            && let Some(v) = self.parking.vehicles.get(&vid)
        {
            return match v.kind {
                VehicleKind::Bicycle => VehicleMode::Bicycle,
                VehicleKind::Car => VehicleMode::Car,
                VehicleKind::Rv => VehicleMode::Rv,
                VehicleKind::Ferry => VehicleMode::Ferry,
            };
        }
        if self.npc_custody.buses.contains_key(&agent) {
            VehicleMode::Bus
        } else if self.npc_custody.trains.contains_key(&agent) {
            VehicleMode::Subway
        } else if self.npc_custody.surface_rails.contains_key(&agent) {
            VehicleMode::SurfaceRail
        } else if self.npc_custody.ferries.contains_key(&agent) {
            VehicleMode::Ferry
        } else if self
            .npc_custody
            .airport_trips
            .get(&agent)
            .is_some_and(|t| matches!(t.phase, crate::AirportTripPhase::Flying { .. }))
        {
            VehicleMode::Airplane
        } else if self.npc_custody.airport_coaches.contains_key(&agent)
            || self.npc_custody.airport_links.contains_key(&agent)
        {
            VehicleMode::AirportCoach
        } else {
            VehicleMode::Walk
        }
    }

    /// Unified `ActionVerb` / `ActorAction` executor shared identically by the active
    /// protagonist and all autonomous NPCs.
    pub fn execute_actor_action(
        &mut self,
        agent: AgentId,
        action: impl Into<ActorAction>,
    ) -> ActionOutcome {
        let is_protag = self.is_active_protagonist(agent);
        if is_protag {
            self.ensure_player_agent();
        } else if !self.agents.is_alive(agent) {
            return ActionOutcome::Rejected(ActionRejectReason::InvalidAgent);
        }

        let verb = match action.into() {
            ActorAction::Verb(v) => v,
            ActorAction::OperateDoor {
                at,
                unlock_if_owner,
            } => {
                return match self.operate_door_for(agent, at, unlock_if_owner) {
                    crate::ActionResult::DoorOpened | crate::ActionResult::DoorClosed => {
                        ActionOutcome::StateChanged
                    }
                    crate::ActionResult::DoorLocked => {
                        ActionOutcome::Rejected(ActionRejectReason::NotAllowed)
                    }
                    crate::ActionResult::DoorOccupied => {
                        ActionOutcome::Rejected(ActionRejectReason::Occupied)
                    }
                    _ => ActionOutcome::Rejected(ActionRejectReason::OutOfReach),
                };
            }
            ActorAction::UseStairs { ascending } => {
                return if self.use_stairs_for(agent, ascending) {
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                };
            }
            ActorAction::DriveVehicleStep { dx, dy } => {
                return match self.drive_vehicle_step_for(agent, dx, dy) {
                    DriveStepResult::Moved { to, .. } => ActionOutcome::Moved(to),
                    DriveStepResult::InvalidDirection => {
                        ActionOutcome::Rejected(ActionRejectReason::NotAllowed)
                    }
                    DriveStepResult::NotDriving => {
                        ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                    }
                    _ => ActionOutcome::Rejected(ActionRejectReason::Occupied),
                };
            }
        };

        match verb {
            ActionVerb::MoveStep { dx, dy } => {
                if self.driving_vehicle_for(agent).is_some() {
                    match self.drive_vehicle_step_for(agent, dx, dy) {
                        DriveStepResult::Moved { to, .. } => ActionOutcome::Moved(to),
                        DriveStepResult::InvalidDirection => {
                            ActionOutcome::Rejected(ActionRejectReason::NotAllowed)
                        }
                        _ => ActionOutcome::Rejected(ActionRejectReason::Occupied),
                    }
                } else if is_protag {
                    if self.step(dx, dy) {
                        self.sync_player_to_agent();
                        ActionOutcome::Moved(self.player)
                    } else {
                        ActionOutcome::Rejected(ActionRejectReason::Occupied)
                    }
                } else {
                    if !matches!((dx, dy), (1, 0) | (-1, 0) | (0, 1) | (0, -1)) {
                        return ActionOutcome::Rejected(ActionRejectReason::NotAllowed);
                    }
                    let Some(k) = self.agents.get_kinematic(agent) else {
                        return ActionOutcome::Rejected(ActionRejectReason::InvalidAgent);
                    };
                    let target = Point::new(k.pos_x + dx, k.pos_y + dy);
                    if !target.in_bounds() {
                        return ActionOutcome::Rejected(ActionRejectReason::OutOfReach);
                    }
                    let saved_p = self.player;
                    let saved_l = self.player_level;
                    self.player = Point::new(k.pos_x, k.pos_y);
                    self.player_level = k.level;
                    let ok = self.terrain_step_between(self.player, target);
                    self.player = saved_p;
                    self.player_level = saved_l;
                    if !ok {
                        return ActionOutcome::Rejected(ActionRejectReason::Occupied);
                    }
                    if let Some(km) = self.agents.get_kinematic_mut(agent) {
                        km.pos_x = target.x;
                        km.pos_y = target.y;
                    }
                    ActionOutcome::Moved(target)
                }
            }
            ActionVerb::ToggleDoor { target } => {
                match self.operate_door_for(agent, target, false) {
                    crate::ActionResult::DoorOpened | crate::ActionResult::DoorClosed => {
                        ActionOutcome::StateChanged
                    }
                    crate::ActionResult::DoorOccupied => {
                        ActionOutcome::Rejected(ActionRejectReason::Occupied)
                    }
                    crate::ActionResult::DoorLocked => {
                        ActionOutcome::Rejected(ActionRejectReason::NotAllowed)
                    }
                    _ => ActionOutcome::Rejected(ActionRejectReason::OutOfReach),
                }
            }
            ActionVerb::ToggleDoorLock { target } => {
                if self.toggle_door_lock_for(agent, target).is_some() {
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::NotAllowed)
                }
            }
            ActionVerb::TakeItem { at, item } => {
                if is_protag {
                    if self.take_item(at, item) {
                        self.sync_player_to_agent();
                        self.push_interaction_fx(SkuInteractionEvent {
                            tick: self.inhabitant_tick(),
                            actor: agent,
                            target_actor: None,
                            pos: at,
                            verb: InteractionVerb::Pickup,
                            item: Some(item),
                            hs_family: None,
                            cents_delta: 0,
                        });
                        ActionOutcome::Ok
                    } else {
                        ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                    }
                } else {
                    let pos = self.agent_position(agent);
                    if pos.level != at.level
                        || pos.point.x.abs_diff(at.point.x) + pos.point.y.abs_diff(at.point.y) > 1
                    {
                        return ActionOutcome::Rejected(ActionRejectReason::OutOfReach);
                    }
                    let Some(building) = self
                        .outdoor_fixture_at(at)
                        .map(|c| c.owner())
                        .or_else(|| self.worldgen().building_id_at(at.point))
                    else {
                        return ActionOutcome::Rejected(ActionRejectReason::Unavailable);
                    };
                    if !self.agent_store_encumbrance_item(agent, item, 1) {
                        return ActionOutcome::Rejected(ActionRejectReason::OverEncumbered);
                    }
                    if !self.withdraw_stock(building, at, pos, item) {
                        self.agent_take_encumbrance_item(agent, item, 1);
                        return ActionOutcome::Rejected(ActionRejectReason::Unavailable);
                    }
                    let _ = self.add_agent_bag_item(agent, item, 1);
                    self.push_interaction_fx(SkuInteractionEvent {
                        tick: self.inhabitant_tick(),
                        actor: agent,
                        target_actor: None,
                        pos: at,
                        verb: InteractionVerb::Pickup,
                        item: Some(item),
                        hs_family: None,
                        cents_delta: 0,
                    });
                    self.record_assemblage_event(ActorObjectAssemblage {
                        tick: self.inhabitant_tick(),
                        actor: agent,
                        object: AssemblageObject::Item(item),
                        icatus: IcatusDivision::UnpaidDomestic,
                        isic: Some(IsicSection::G),
                        affordance: AffordanceKind::RetailShelf,
                        stock_delta: Some((item, -1)),
                        cents_delta: 0,
                        outcome_tag: "take_item".to_string(),
                    });
                    ActionOutcome::Ok
                }
            }
            ActionVerb::PutItem { at, item } => {
                if is_protag {
                    if self.put_item(at, item) {
                        self.sync_player_to_agent();
                        self.push_interaction_fx(SkuInteractionEvent {
                            tick: self.inhabitant_tick(),
                            actor: agent,
                            target_actor: None,
                            pos: at,
                            verb: InteractionVerb::Pickup,
                            item: Some(item),
                            hs_family: None,
                            cents_delta: 0,
                        });
                        ActionOutcome::Ok
                    } else {
                        ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                    }
                } else {
                    let pos = self.agent_position(agent);
                    if self.remove_agent_bag_item(agent, item, 1) == 0 {
                        return ActionOutcome::Rejected(ActionRejectReason::Unavailable);
                    }
                    let Some(building) = self
                        .outdoor_fixture_at(at)
                        .map(|c| c.owner())
                        .or_else(|| self.worldgen().building_id_at(at.point))
                    else {
                        let _ = self.add_agent_bag_item(agent, item, 1);
                        return ActionOutcome::Rejected(ActionRejectReason::Unavailable);
                    };
                    if !self.deposit_stock(building, at, pos, item) {
                        let _ = self.add_agent_bag_item(agent, item, 1);
                        return ActionOutcome::Rejected(ActionRejectReason::Unavailable);
                    }
                    self.agent_take_encumbrance_item(agent, item, 1);
                    self.push_interaction_fx(SkuInteractionEvent {
                        tick: self.inhabitant_tick(),
                        actor: agent,
                        target_actor: None,
                        pos: at,
                        verb: InteractionVerb::Pickup,
                        item: Some(item),
                        hs_family: None,
                        cents_delta: 0,
                    });
                    ActionOutcome::Ok
                }
            }
            ActionVerb::EatItem { item } => {
                let fx_verb = if is_beverage_item(item) {
                    InteractionVerb::ConsumeDrink
                } else {
                    InteractionVerb::ConsumeEat
                };
                if is_protag {
                    if self.eat_item(item) {
                        let mut n = self.agents.needs_of(agent);
                        n.hunger = n.hunger.saturating_sub(35);
                        if is_beverage_item(item) {
                            n.thirst = n.thirst.saturating_sub(28);
                        }
                        n.morale = n.morale.saturating_add(5).min(100);
                        self.agents.set_needs(agent, n);
                        self.sync_player_to_agent();
                        let pos = self.agent_position(agent);
                        self.push_interaction_fx(SkuInteractionEvent {
                            tick: self.inhabitant_tick(),
                            actor: agent,
                            target_actor: None,
                            pos,
                            verb: fx_verb,
                            item: Some(item),
                            hs_family: None,
                            cents_delta: 0,
                        });
                        self.record_assemblage_event(ActorObjectAssemblage {
                            tick: self.inhabitant_tick(),
                            actor: agent,
                            object: AssemblageObject::Item(item),
                            icatus: IcatusDivision::SelfCareMaintenance,
                            isic: Some(IsicSection::T),
                            affordance: AffordanceKind::DiningChair,
                            stock_delta: Some((item, -1)),
                            cents_delta: 0,
                            outcome_tag: "eat_item".to_string(),
                        });
                        ActionOutcome::Ok
                    } else {
                        ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                    }
                } else if item.is_food() && self.remove_agent_bag_item(agent, item, 1) == 1 {
                    self.agent_take_encumbrance_item(agent, item, 1);
                    let mut n = self.agents.needs_of(agent);
                    n.hunger = n.hunger.saturating_sub(35);
                    if is_beverage_item(item) {
                        n.thirst = n.thirst.saturating_sub(28);
                    }
                    n.morale = n.morale.saturating_add(5).min(100);
                    self.agents.set_needs(agent, n);
                    if let Some(w) = self.agents.get_warm_mut(agent) {
                        w.meals = w.meals.saturating_add(1);
                    }
                    let pos = self.agent_position(agent);
                    self.push_interaction_fx(SkuInteractionEvent {
                        tick: self.inhabitant_tick(),
                        actor: agent,
                        target_actor: None,
                        pos,
                        verb: fx_verb,
                        item: Some(item),
                        hs_family: None,
                        cents_delta: 0,
                    });
                    self.record_assemblage_event(ActorObjectAssemblage {
                        tick: self.inhabitant_tick(),
                        actor: agent,
                        object: AssemblageObject::Item(item),
                        icatus: IcatusDivision::SelfCareMaintenance,
                        isic: Some(IsicSection::T),
                        affordance: AffordanceKind::DiningChair,
                        stock_delta: Some((item, -1)),
                        cents_delta: 0,
                        outcome_tag: "eat_item".to_string(),
                    });
                    ActionOutcome::Ok
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                }
            }
            ActionVerb::RestOnBed { head } => {
                if self.rest_on_bed_for(agent, head) {
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                }
            }
            ActionVerb::LeaveBed => {
                if self.leave_bed_for(agent) {
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                }
            }
            ActionVerb::ToggleCurtain { wall } => {
                if self.toggle_curtain_for(agent, wall).is_some() {
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::OutOfReach)
                }
            }
            ActionVerb::ControlTelevision { at, control } => {
                if self.control_television_for(agent, at, control).is_some() {
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::OutOfReach)
                }
            }
            ActionVerb::ControlRadio { at, control } => {
                if is_protag && !self.activity.is_free() {
                    return ActionOutcome::Rejected(ActionRejectReason::Occupied);
                }
                if self.control_radio_at(agent, at, control).is_some() {
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::OutOfReach)
                }
            }
            ActionVerb::OperateHospitalLift { hospital, action } => {
                if self.operate_hospital_lift_for(agent, hospital, action) {
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                }
            }
            ActionVerb::OperateSubwayLift { station, action } => {
                if self.operate_subway_lift_for(agent, station, action) {
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                }
            }
            ActionVerb::BoardHotelEscalator { hotel } => {
                if self.board_hotel_escalator_for(agent, hotel) {
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                }
            }
            ActionVerb::BoardBus { line } => {
                if self.board_bus_for(agent, line) == BusAction::Boarded {
                    self.record_assemblage_event(ActorObjectAssemblage {
                        tick: self.inhabitant_tick(),
                        actor: agent,
                        object: AssemblageObject::Vehicle(VehicleMode::Bus),
                        icatus: IcatusDivision::Employment,
                        isic: Some(IsicSection::H),
                        affordance: AffordanceKind::BusStop,
                        stock_delta: None,
                        cents_delta: 0,
                        outcome_tag: "board_bus".to_string(),
                    });
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                }
            }
            ActionVerb::AlightBus => {
                if self.alight_bus_for(agent) == BusAction::Alighted {
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                }
            }
            ActionVerb::BoardTrain { line } => {
                if self.board_train_for(agent, line) == TrainAction::Boarded {
                    self.record_assemblage_event(ActorObjectAssemblage {
                        tick: self.inhabitant_tick(),
                        actor: agent,
                        object: AssemblageObject::Vehicle(VehicleMode::Subway),
                        icatus: IcatusDivision::Employment,
                        isic: Some(IsicSection::H),
                        affordance: AffordanceKind::SubwayStop,
                        stock_delta: None,
                        cents_delta: 0,
                        outcome_tag: "board_subway".to_string(),
                    });
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                }
            }
            ActionVerb::AlightTrain => {
                if self.alight_train_for(agent) == TrainAction::Alighted {
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                }
            }
            ActionVerb::BoardSurfaceRail { line } => {
                if self.board_surface_rail_for(agent, line) == SurfaceRailAction::Boarded {
                    self.record_assemblage_event(ActorObjectAssemblage {
                        tick: self.inhabitant_tick(),
                        actor: agent,
                        object: AssemblageObject::Vehicle(VehicleMode::SurfaceRail),
                        icatus: IcatusDivision::Employment,
                        isic: Some(IsicSection::H),
                        affordance: AffordanceKind::RailStop,
                        stock_delta: None,
                        cents_delta: 0,
                        outcome_tag: "board_surface_rail".to_string(),
                    });
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                }
            }
            ActionVerb::AlightSurfaceRail => {
                if self.alight_surface_rail_for(agent) == SurfaceRailAction::Alighted {
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                }
            }
            ActionVerb::BoardFerry { route } => {
                if self.board_ferry_for(agent, route) == FerryAction::Boarded {
                    self.record_assemblage_event(ActorObjectAssemblage {
                        tick: self.inhabitant_tick(),
                        actor: agent,
                        object: AssemblageObject::Vehicle(VehicleMode::Ferry),
                        icatus: IcatusDivision::Employment,
                        isic: Some(IsicSection::H),
                        affordance: AffordanceKind::BusStop,
                        stock_delta: None,
                        cents_delta: 0,
                        outcome_tag: "board_ferry".to_string(),
                    });
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                }
            }
            ActionVerb::AlightFerry => {
                if self.alight_ferry_for(agent) == FerryAction::Alighted {
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                }
            }
            ActionVerb::BoardAirportLink { line } => {
                if self.board_airport_link_for(agent, line) == BusAction::Boarded {
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                }
            }
            ActionVerb::AlightAirportLink => {
                if self.alight_airport_link_for(agent) == BusAction::Alighted {
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                }
            }
            ActionVerb::BoardAirportCoach { line } => {
                if self.board_airport_coach_for(agent, line) == BusAction::Boarded {
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                }
            }
            ActionVerb::AlightAirportCoach => {
                if self.alight_airport_coach_for(agent) == BusAction::Alighted {
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                }
            }
            ActionVerb::AirportTravel { terminal, action } => {
                let res = match action {
                    AirportTravelVerb::CheckIn => self.airport_check_in_for(agent, terminal),
                    AirportTravelVerb::Board => self.board_airport_flight_for(agent, terminal),
                    AirportTravelVerb::Arrive => self.arrive_airport_flight_for(agent),
                    AirportTravelVerb::Claim => self.claim_airport_bag_for(agent, terminal),
                };
                if matches!(
                    res,
                    AirportAction::CheckedIn
                        | AirportAction::Boarded
                        | AirportAction::Arrived
                        | AirportAction::Claimed
                ) {
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                }
            }
            ActionVerb::OperateLaundry { site, fixture } => {
                let res = self.operate_laundry_for(agent, site, fixture);
                if matches!(
                    res,
                    LaundryAction::SoiledCollected
                        | LaundryAction::WashStarted
                        | LaundryAction::WetCollected
                        | LaundryAction::DryStarted
                        | LaundryAction::DryCollected
                        | LaundryAction::Folded
                ) {
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                }
            }
            ActionVerb::OperatePostal { branch, fixture } => {
                let res = self.operate_postal_for(agent, branch, fixture);
                if matches!(
                    res,
                    PostalAction::IntakeCollected
                        | PostalAction::SortDeposited
                        | PostalAction::SortCollected
                        | PostalAction::Dispatched
                        | PostalAction::DispatchCollected
                        | PostalAction::DispatchReturned
                        | PostalAction::CollectionLoaded
                ) {
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                }
            }
            ActionVerb::OperateLibraryPrint { entrance, fixture } => {
                let res = self.operate_library_print_for(agent, entrance, fixture);
                if matches!(
                    res,
                    LibraryPrintAction::RequestQueued
                        | LibraryPrintAction::PressStarted
                        | LibraryPrintAction::PrintReady
                        | LibraryPrintAction::GuideDeposited
                ) {
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                }
            }
            ActionVerb::OperateStretcher { site, action } => match action {
                StretcherVerb::Take => {
                    if self.take_stretcher_for(agent, site) {
                        ActionOutcome::StateChanged
                    } else {
                        ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                    }
                }
                StretcherVerb::DriveForward => {
                    if matches!(
                        self.drive_stretcher_for(agent, true),
                        StretcherMove::Moved(_)
                    ) {
                        ActionOutcome::StateChanged
                    } else {
                        ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                    }
                }
                StretcherVerb::DriveBackward => {
                    if matches!(
                        self.drive_stretcher_for(agent, false),
                        StretcherMove::Moved(_)
                    ) {
                        ActionOutcome::StateChanged
                    } else {
                        ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                    }
                }
                StretcherVerb::Release => {
                    if self.release_stretcher_for(agent) {
                        ActionOutcome::StateChanged
                    } else {
                        ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                    }
                }
            },
            ActionVerb::BoardVehicle { vehicle_id } => {
                if self.board_vehicle_for(agent, vehicle_id) {
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                }
            }
            ActionVerb::AlightVehicle { bay_id } => {
                if self.alight_vehicle_for(agent, bay_id) {
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                }
            }
            ActionVerb::EquipWearable(kind) => {
                if self.equip_wearable_for(agent, kind) {
                    let pos = self.agent_position(agent);
                    self.push_interaction_fx(SkuInteractionEvent {
                        tick: self.inhabitant_tick(),
                        actor: agent,
                        target_actor: None,
                        pos,
                        verb: InteractionVerb::EquipUse,
                        item: None,
                        hs_family: None,
                        cents_delta: 0,
                    });
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::NotAllowed)
                }
            }
            ActionVerb::EquipHand { item, two_handed } => {
                let profile = self.npc_custody.inventories.entry(agent).or_default();
                if profile.carry.equip(item, two_handed) {
                    let pos = self.agent_position(agent);
                    self.push_interaction_fx(SkuInteractionEvent {
                        tick: self.inhabitant_tick(),
                        actor: agent,
                        target_actor: None,
                        pos,
                        verb: InteractionVerb::EquipUse,
                        item: Some(item),
                        hs_family: None,
                        cents_delta: 0,
                    });
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::OverEncumbered)
                }
            }
        }
    }

    /// Compatibility wrapper delegating directly to [`Self::execute_actor_action`].
    pub fn execute_action(&mut self, agent: AgentId, verb: ActionVerb) -> ActionOutcome {
        self.execute_actor_action(agent, verb)
    }

    /// Upsert one non-`Person` actor model into `AgentStore` by `stable_id`, keeping
    /// existing `AgentStore` slots consistent without changing public wrapper APIs.
    fn upsert_actor_agent(
        &mut self,
        stable_id: u64,
        pos: Point,
        facing: u8,
        activity: u8,
        carrying: Option<ItemKind>,
    ) -> Option<AgentId> {
        if stable_id == 0 || !pos.in_bounds() {
            return None;
        }
        if let Some(existing) = self.agents.slot_for_stable_id(stable_id) {
            if let Some(k) = self.agents.get_kinematic_mut(existing) {
                k.pos_x = pos.x;
                k.pos_y = pos.y;
                k.level = 0;
                k.facing = facing % 4;
                k.activity = activity;
            }
            if let Some(w) = self.agents.get_warm_mut(existing) {
                w.carrying = carrying.map_or(AgentWarm::CARRY_NONE, item_to_u16);
            }
            return Some(existing);
        }
        let mut warm = AgentWarm {
            stable_id,
            ..Default::default()
        };
        warm.set_carrying(carrying);
        self.agents
            .spawn(
                AgentKinematic {
                    pos_x: pos.x,
                    pos_y: pos.y,
                    goal_x: pos.x,
                    goal_y: pos.y,
                    level: 0,
                    facing: facing % 4,
                    tier: 0,
                    activity,
                    flags: FLAG_ALIVE,
                    ..Default::default()
                },
                warm,
            )
            .ok()
    }

    /// Unify all 7 non-`Person` actor models (`BusCommuter`, `AirportLinkTraveler`,
    /// grocery handlers, grocery unloaders, market porters, preserves carriers/unloaders,
    /// and yard porters) into `AgentStore`-backed records.
    pub fn sync_actor_models_to_agents(&mut self) -> usize {
        self.ensure_player_agent();
        let source = self.generator.clone();
        let WorldSource::Region(region) = source.as_ref() else {
            return 0;
        };
        let mut synced = 0usize;

        // 1. BusCommuter
        let bus_lines: Vec<Point> = region.bus_loops().map(|l| l.id).collect();
        for line in bus_lines {
            if let Some(c) = self.bus_commuter(line) {
                let pt = Point::new(c.position[0].round() as i32, c.position[1].round() as i32);
                let act = match c.activity {
                    crate::BusCommuterActivity::Walking => 0,
                    crate::BusCommuterActivity::Waiting => 4,
                    crate::BusCommuterActivity::Aboard => 3,
                    crate::BusCommuterActivity::Visiting => 5,
                };
                if self
                    .upsert_actor_agent(c.id, pt, facing_from_vec(c.forward), act, None)
                    .is_some()
                {
                    synced += 1;
                }
            }
        }

        // 2. AirportLinkTraveler
        let link_lines: Vec<Point> = region.airport_links().map(|l| l.id).collect();
        for line in link_lines {
            if let Some(t) = self.airport_link_traveler(line) {
                let pt = Point::new(t.position[0].round() as i32, t.position[1].round() as i32);
                let act = match t.activity {
                    crate::AirportLinkTravelerActivity::Walking
                    | crate::AirportLinkTravelerActivity::Boarding
                    | crate::AirportLinkTravelerActivity::Alighting => 0,
                    crate::AirportLinkTravelerActivity::Waiting => 4,
                    crate::AirportLinkTravelerActivity::Aboard => 3,
                    crate::AirportLinkTravelerActivity::Visiting => 5,
                };
                if self
                    .upsert_actor_agent(t.id, pt, facing_from_vec(t.forward), act, None)
                    .is_some()
                {
                    synced += 1;
                }
            }
        }

        // 3 & 4. CompoundGroceryHandlerPose & GroceryUnloaderPose
        let shops: Vec<Point> = self.stock.groceries.keys().copied().collect();
        for shop in shops {
            if let Some(handler) = self.compound_grocery_handler(shop) {
                let carry = (handler.cargo > 0).then_some(ItemKind::Apple);
                if self
                    .upsert_actor_agent(handler.id, handler.at, handler.facing, 1, carry)
                    .is_some()
                {
                    synced += 1;
                }
            }
            if let Some(van) = self.compound_grocery_van(shop)
                && let Some(unloader) = van.unloader
            {
                let carry = (unloader.cargo > 0).then_some(ItemKind::Apple);
                if self
                    .upsert_actor_agent(unloader.id, unloader.at, unloader.facing, 1, carry)
                    .is_some()
                {
                    synced += 1;
                }
            }
        }

        // 5. MarketPorterPose
        let markets: Vec<Point> = region.market_receivers().iter().map(|m| m.court).collect();
        for market in markets {
            if let Some(porter) = self.market_porter(market) {
                let carry = (porter.cart.cargo > 0).then_some(ItemKind::Apple);
                if self
                    .upsert_actor_agent(porter.id, porter.cart.at, porter.cart.facing, 1, carry)
                    .is_some()
                {
                    synced += 1;
                }
            }
        }

        // 6. PreservesMarketCarrier / Unloader
        let preserves_sites: Vec<Point> = region.preserves_markets().map(|m| m.converter).collect();
        for site in preserves_sites {
            if let Some(status) = self.preserves_market_status(site)
                && let Some(carrier) = status.carrier
            {
                let id = crate::stock::draw(self.seed() ^ 0x5052_4553, &[site.x, site.y]);
                let (pt, facing, carry) = if let Some(u) = carrier.unloader {
                    (u.at, u.facing, (u.cargo > 0).then_some(ItemKind::Preserves))
                } else {
                    (
                        carrier.at.point,
                        (carrier.at.heading / 16_384) as u8 % 4,
                        (carrier.cargo > 0).then_some(ItemKind::Preserves),
                    )
                };
                if self.upsert_actor_agent(id, pt, facing, 1, carry).is_some() {
                    synced += 1;
                }
            }
        }

        // 7. Yard porter (WorksFreightCart)
        for cart in self.works_freight_carts() {
            let carry = (cart.quantity > 0).then_some(ItemKind::Timber);
            let pt = Point::new(
                cart.position[0].round() as i32,
                cart.position[1].round() as i32,
            );
            let facing = match (cart.direction[0], cart.direction[1]) {
                (1, _) => 1,
                (-1, _) => 3,
                (_, 1) => 2,
                _ => 0,
            };
            if self
                .upsert_actor_agent(cart.porter_id, pt, facing, 1, carry)
                .is_some()
            {
                synced += 1;
            }
        }

        synced
    }
}

fn facing_from_vec(f: [f32; 2]) -> u8 {
    if f[0].abs() >= f[1].abs() {
        if f[0] >= 0.0 { 1 } else { 3 }
    } else if f[1] >= 0.0 {
        2
    } else {
        0
    }
}

// ============================================================================
// Wave 5A P10: Live Gameplay Action Wiring (`PhysicalToolAndMeleeSolver`, G3)
// ============================================================================

/// Map a carried [`ItemKind`] to its closest physical tool/implement specification.
#[inline]
pub const fn item_to_physical_implement(item: ItemKind) -> PhysicalImplementKind {
    match item {
        ItemKind::Wrench => PhysicalImplementKind::BlacksmithHammer,
        ItemKind::Timber => PhysicalImplementKind::FellingAxe,
        ItemKind::SteelStock => PhysicalImplementKind::MasonrySledge,
        ItemKind::SteelBlank | ItemKind::TurnedSleeve | ItemKind::BearingSleeve => {
            PhysicalImplementKind::LongswordBlade
        }
        ItemKind::RoughBoard | ItemKind::Board => PhysicalImplementKind::Quarterstaff,
        _ => PhysicalImplementKind::UtilityKnife,
    }
}

/// Representative [`ItemKind`] used for observer-only UN ISIC/ICATUS assemblage telemetry.
#[inline]
pub const fn physical_implement_to_assemblage_item(kind: PhysicalImplementKind) -> ItemKind {
    match kind {
        PhysicalImplementKind::FellingAxe => ItemKind::Timber,
        PhysicalImplementKind::MasonrySledge => ItemKind::SteelStock,
        PhysicalImplementKind::LongswordBlade => ItemKind::SteelBlank,
        PhysicalImplementKind::Quarterstaff => ItemKind::Board,
        PhysicalImplementKind::BlacksmithHammer => ItemKind::Wrench,
        PhysicalImplementKind::UtilityKnife => ItemKind::Igniter,
    }
}

/// Symmetric defense or counter-swing posture of an engaged `Tier0` opponent (`Player` or `NPC`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhysicalSwingOpponentInput {
    pub agent: AgentId,
    pub implement: Option<PhysicalImplementKind>,
    pub guard_start_dir: [f32; 3],
    pub guard_target_dir: [f32; 3],
    pub guard_edge_forward: [f32; 3],
    pub desired_grip_offset_m: Option<[f32; 3]>,
    /// When `true`, opponent actively presents/swings their implement for physical parry/bind/counter;
    /// when `false`, only opponent's body capsule is present.
    pub active_guard: bool,
}

/// Live gameplay request driving [`Sandbox::execute_physical_implement_swing`] identically for
/// `AgentId(0)` (Player) and any autonomous `Tier0` NPC (`AgentId(k)`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhysicalImplementSwingRequest {
    pub implement: Option<PhysicalImplementKind>,
    pub start_dir: [f32; 3],
    pub target_dir: [f32; 3],
    pub target_edge_forward: [f32; 3],
    pub desired_grip_offset_m: Option<[f32; 3]>,
    pub opponent: Option<PhysicalSwingOpponentInput>,
    pub workpiece_capsule: Option<CapsuleSdf>,
    pub dt_s: f32,
    pub steps: u16,
}

impl PhysicalImplementSwingRequest {
    /// Ergonomic builder for a single-target artisan or survival tool swing (`FellingAxe`, `MasonrySledge`, etc.).
    pub fn tool_work(
        implement: PhysicalImplementKind,
        start_dir: [f32; 3],
        target_dir: [f32; 3],
        target_edge_forward: [f32; 3],
        workpiece_capsule: Option<CapsuleSdf>,
    ) -> Self {
        Self {
            implement: Some(implement),
            start_dir,
            target_dir,
            target_edge_forward,
            desired_grip_offset_m: None,
            opponent: None,
            workpiece_capsule,
            dt_s: 1.0 / 60.0,
            steps: 14,
        }
    }
}

/// Telemetry & authoritative world-mutation summary emitted by [`Sandbox::execute_physical_implement_swing`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhysicalImplementSwingOutcome {
    pub actor: AgentId,
    pub implement: PhysicalImplementSpec,
    pub steps_executed: u16,
    pub peak_angular_speed_rad_s: f32,
    pub peak_tip_speed_mps: f32,
    pub final_swing: ToolSwingStepReport,
    pub primary_contact: ImplementContactResolution,
    pub opponent_contact: Option<ImplementContactResolution>,
    pub actor_initial_stamina_01: f32,
    pub actor_final_stamina_01: f32,
    pub opponent_final_stamina_01: Option<f32>,
}

impl Sandbox {
    /// Resolve an actor's active [`PhysicalImplementKind`] symmetrically across Player and NPCs.
    pub fn agent_physical_implement(&self, agent: AgentId) -> PhysicalImplementKind {
        let profile = self.agent_inventory_profile(agent);
        if let Some(two) = profile.carry.two_handed {
            return item_to_physical_implement(two);
        }
        if let Some(rh) = profile.carry.right_hand {
            return item_to_physical_implement(rh);
        }
        if let Some(lh) = profile.carry.left_hand {
            return item_to_physical_implement(lh);
        }
        if let Some(item) = self.agents.get_warm(agent).and_then(|w| w.carrying_item()) {
            return item_to_physical_implement(item);
        }
        PhysicalImplementKind::UtilityKnife
    }

    /// Compute normalized `[0.0, 1.0]` physiological stamina identically for Player (`AgentId(0)`)
    /// and `Tier0` NPCs from [`crate::needs::NeedsPacked::fatigue`] and [`ConditionFlags`].
    pub fn agent_physical_stamina_01(&self, agent: AgentId) -> f32 {
        let needs = self.agents.needs_of(agent);
        let conds = self.agents.conditions_of(agent);
        let rest_frac = (100_u8.saturating_sub(needs.fatigue.min(100))) as f32 / 100.0;
        let penalty_frac = (conds.movement_penalty_pct().min(75) as f32) / 100.0;
        (rest_frac * (1.0 - 0.55 * penalty_frac)).clamp(0.0, 1.0)
    }

    fn write_back_stamina_delta(
        &mut self,
        agent: AgentId,
        initial_stamina_01: f32,
        final_stamina_01: f32,
    ) {
        let drop = (initial_stamina_01 - final_stamina_01).max(0.0);
        if drop <= 1.0e-5 {
            return;
        }
        let fatigue_add = ((drop * 100.0).round() as u8).max(1);
        let mut needs = self.agents.needs_of(agent);
        needs.fatigue = needs.fatigue.saturating_add(fatigue_add).min(100);
        self.agents.set_needs(agent, needs);
    }

    /// Construct identical `Z`-up world shoulder anchor, torso body [`CapsuleSdf`], and `rig_scale`
    /// for Player (`AgentId(0)`) and any `Tier0` NPC (`AgentId(k)`).
    fn agent_embodied_melee_frame(&self, agent: AgentId) -> (ZVec3, CapsuleSdf, f32) {
        let pos = self.agent_position(agent);
        let rig_scale = self.agents.dnas.get(&agent).map_or(1.0_f32, |dna| {
            (1.0 + (dna.somatotype[0] as f32 / 127.0) * 0.08).clamp(0.88, 1.12)
        });
        let base_z = (pos.level as f32) * 3.2;
        let cx = pos.point.x as f32;
        let cy = pos.point.y as f32;
        let shoulder = ZVec3::new(cx, cy, base_z + 1.38 * rig_scale);
        let body_cap = CapsuleSdf {
            a: ZVec3::new(cx, cy, base_z + 0.56 * rig_scale),
            b: ZVec3::new(cx, cy, base_z + 1.54 * rig_scale),
            radius: 0.18 * rig_scale,
        };
        (shoulder, body_cap, rig_scale)
    }

    fn validate_tier0_swing_actor(&mut self, actor: AgentId) -> Result<(), ActionRejectReason> {
        if self.is_active_protagonist(actor) {
            self.ensure_player_agent();
            if !self.activity().can_interact_with_world() || self.driving_vehicle().is_some() {
                return Err(ActionRejectReason::Occupied);
            }
            return Ok(());
        }
        let Some(k) = self.agents.get_kinematic(actor) else {
            return Err(ActionRejectReason::InvalidAgent);
        };
        if (k.flags & FLAG_ALIVE) == 0 {
            return Err(ActionRejectReason::InvalidAgent);
        }
        if (k.flags & (FLAG_IN_TRANSIT | FLAG_SLEEPING)) != 0
            || self.npc_custody.boarded_vehicles.contains_key(&actor)
        {
            return Err(ActionRejectReason::Occupied);
        }
        if k.tier != 0 {
            return Err(ActionRejectReason::OutOfReach);
        }
        Ok(())
    }

    fn discover_front_workpiece_capsule(
        &self,
        actor_pos: StoreyPosition,
        swing_dir_xy: [f32; 2],
    ) -> Option<CapsuleSdf> {
        let len_xy = swing_dir_xy[0].hypot(swing_dir_xy[1]);
        let (dx, dy) = if len_xy > 1.0e-4 {
            (
                (swing_dir_xy[0] / len_xy).round() as i32,
                (swing_dir_xy[1] / len_xy).round() as i32,
            )
        } else {
            (0, 1)
        };
        let front = Point::new(actor_pos.point.x + dx, actor_pos.point.y + dy);
        if !front.in_bounds() {
            return None;
        }
        let front_sp = StoreyPosition {
            point: front,
            level: actor_pos.level,
        };
        let base_tile = self.base_tile(front);
        let has_world_workpiece = base_tile.feature.is_some()
            || self.outdoor_fixture_at(front_sp).is_some()
            || self
                .floor_edge(actor_pos.point, front, actor_pos.level)
                .is_some()
            || (actor_pos.level == 0 && !self.ground_is_walkable_without_stretcher(front));
        if !has_world_workpiece {
            return None;
        }
        let base_z = (actor_pos.level as f32) * 3.2;
        Some(CapsuleSdf {
            a: ZVec3::new(front.x as f32, front.y as f32, base_z + 0.10),
            b: ZVec3::new(front.x as f32, front.y as f32, base_z + 1.45),
            radius: 0.24,
        })
    }

    /// Live non-test gameplay entry point executing an inertia-bounded physical tool or melee/defense
    /// swing through [`PhysicalToolAndMeleeSolver`] with **100% Player <-> `Tier0` NPC symmetry** (`G3`).
    pub fn execute_physical_implement_swing(
        &mut self,
        actor: AgentId,
        request: PhysicalImplementSwingRequest,
    ) -> Result<PhysicalImplementSwingOutcome, ActionRejectReason> {
        self.validate_tier0_swing_actor(actor)?;
        if let Some(opp) = request.opponent {
            if opp.agent == actor {
                return Err(ActionRejectReason::NotAllowed);
            }
            self.validate_tier0_swing_actor(opp.agent)?;
            let pos_a = self.agent_position(actor);
            let pos_b = self.agent_position(opp.agent);
            if pos_a.level != pos_b.level
                || pos_a.point.x.abs_diff(pos_b.point.x) + pos_a.point.y.abs_diff(pos_b.point.y) > 4
            {
                return Err(ActionRejectReason::OutOfReach);
            }
        }

        let solver = PhysicalToolAndMeleeSolver::DEFAULT;
        let actor_kind = request
            .implement
            .unwrap_or_else(|| self.agent_physical_implement(actor));
        let actor_init_stamina = self.agent_physical_stamina_01(actor);
        let (shoulder_a, body_a, scale_a) = self.agent_embodied_melee_frame(actor);

        let start_dir_a = ZVec3::from_array(request.start_dir).norm_or(ZVec3::Y);
        let target_dir_a = ZVec3::from_array(request.target_dir).norm_or(start_dir_a);
        let edge_a = ZVec3::from_array(request.target_edge_forward).norm_or(ZVec3::Y);
        let default_grip_off_a = target_dir_a.scale(0.38 * scale_a);
        let desired_grip_a = shoulder_a.add(
            request
                .desired_grip_offset_m
                .map_or(default_grip_off_a, ZVec3::from_array),
        );

        let mut rig_a = PhysicalImplementRigState::new(
            actor_kind,
            shoulder_a,
            desired_grip_a,
            start_dir_a,
            edge_a,
            actor_init_stamina,
            scale_a,
        );
        let cmd_a = ImplementSwingCommand {
            desired_grip_pos: desired_grip_a,
            target_dir: target_dir_a,
            target_edge_forward: edge_a,
        };

        let dt = if request.dt_s.is_finite() && request.dt_s > 1.0e-5 {
            request.dt_s.clamp(1.0 / 240.0, 0.05)
        } else {
            1.0 / 60.0
        };
        let steps = request.steps.clamp(1, 120);

        // Update actor facing to match physical swing heading.
        if (target_dir_a.x.abs() + target_dir_a.y.abs()) > 1.0e-3 {
            let new_facing = facing_from_vec([target_dir_a.x, target_dir_a.y]);
            if let Some(km) = self.agents.get_kinematic_mut(actor) {
                km.facing = new_facing;
            }
        }

        let mut peak_omega = 0.0_f32;
        let mut peak_tip = 0.0_f32;
        let mut best_primary_contact = ImplementContactResolution::default();
        let mut best_opp_contact: Option<ImplementContactResolution> = None;
        let mut last_swing = ToolSwingStepReport {
            prev_dir: rig_a.swing.current_dir,
            curr_dir: rig_a.swing.current_dir,
            edge_forward: rig_a.swing.edge_forward,
            angular_speed_rad_s: 0.0,
            tip_linear_speed_mps: 0.0,
            applied_torque_nm: 0.0,
            tau_max_nm: rig_a.swing.spec.max_joint_torque_nm(actor_init_stamina),
            remaining_angle_err_rad: 0.0,
            substep_dirs: [rig_a.swing.current_dir; 4],
            substep_edge_forwards: [rig_a.swing.edge_forward; 4],
            stamina_01: actor_init_stamina,
            substeps: 4,
        };
        let mut steps_executed = 0_u16;
        let mut opp_final_stamina: Option<f32> = None;

        if let Some(opp) = request.opponent {
            let opp_kind = opp
                .implement
                .unwrap_or_else(|| self.agent_physical_implement(opp.agent));
            let opp_init_stamina = self.agent_physical_stamina_01(opp.agent);
            let (shoulder_b, body_b, scale_b) = self.agent_embodied_melee_frame(opp.agent);

            if opp.active_guard {
                let start_dir_b = ZVec3::from_array(opp.guard_start_dir).norm_or(ZVec3::Z);
                let target_dir_b = ZVec3::from_array(opp.guard_target_dir).norm_or(start_dir_b);
                let edge_b = ZVec3::from_array(opp.guard_edge_forward).norm_or(ZVec3::X);
                let default_grip_off_b = shoulder_a
                    .sub(shoulder_b)
                    .norm_or(ZVec3::new(0.0, -1.0, 0.0))
                    .scale(0.38 * scale_b);
                let desired_grip_b = shoulder_b.add(
                    opp.desired_grip_offset_m
                        .map_or(default_grip_off_b, ZVec3::from_array),
                );
                let mut rig_b = PhysicalImplementRigState::new(
                    opp_kind,
                    shoulder_b,
                    desired_grip_b,
                    start_dir_b,
                    edge_b,
                    opp_init_stamina,
                    scale_b,
                );
                let cmd_b = ImplementSwingCommand {
                    desired_grip_pos: desired_grip_b,
                    target_dir: target_dir_b,
                    target_edge_forward: edge_b,
                };

                for _ in 0..steps {
                    steps_executed += 1;
                    let ex = solver.step_symmetric_exchange(
                        &mut rig_a,
                        cmd_a,
                        &[body_a],
                        &mut rig_b,
                        cmd_b,
                        &[body_b],
                        dt,
                    );
                    peak_omega = peak_omega.max(ex.swing_a.angular_speed_rad_s);
                    peak_tip = peak_tip.max(ex.swing_a.tip_linear_speed_mps);
                    last_swing = ex.swing_a;
                    if ex.contact_a.has_contact() || ex.contact_b.has_contact() {
                        best_primary_contact = ex.contact_a;
                        best_opp_contact = Some(ex.contact_b);
                        break;
                    }
                }
                opp_final_stamina = Some(rig_b.swing.stamina_01);
                self.write_back_stamina_delta(opp.agent, opp_init_stamina, rig_b.swing.stamina_01);
            } else {
                let inv_body_mass = 1.0 / solver.actor_body_mass_kg.max(20.0);
                for _ in 0..steps {
                    steps_executed += 1;
                    let (sw, ct) = solver.step_single_implement(
                        &mut rig_a,
                        cmd_a,
                        &[body_b],
                        inv_body_mass,
                        dt,
                    );
                    peak_omega = peak_omega.max(sw.angular_speed_rad_s);
                    peak_tip = peak_tip.max(sw.tip_linear_speed_mps);
                    last_swing = sw;
                    if ct.has_contact() {
                        best_primary_contact = ct;
                        break;
                    }
                }
                opp_final_stamina = Some(opp_init_stamina);
            }

            // Symmetric physical impact consequences on unparried strike against either participant.
            self.apply_unparried_strike_effects(opp.agent, rig_a.swing.spec, &best_primary_contact);
            if let Some(opp_ct) = best_opp_contact {
                self.apply_unparried_strike_effects(actor, opp_kind.spec(), &opp_ct);
            }
        } else {
            let actor_pos = self.agent_position(actor);
            let workpiece = request.workpiece_capsule.or_else(|| {
                self.discover_front_workpiece_capsule(actor_pos, [target_dir_a.x, target_dir_a.y])
            });
            let obs_slice = workpiece.as_slice();
            for _ in 0..steps {
                steps_executed += 1;
                let (sw, ct) = solver.step_single_implement(&mut rig_a, cmd_a, obs_slice, 0.0, dt);
                peak_omega = peak_omega.max(sw.angular_speed_rad_s);
                peak_tip = peak_tip.max(sw.tip_linear_speed_mps);
                last_swing = sw;
                if ct.has_contact() {
                    best_primary_contact = ct;
                    break;
                }
            }
        }

        let actor_final_stamina = rig_a.swing.stamina_01;
        self.write_back_stamina_delta(actor, actor_init_stamina, actor_final_stamina);

        let (icatus, isic, affordance, outcome_tag) = if request.opponent.is_some() {
            let tag = match best_primary_contact.contact_kind {
                ImplementContactKind::ParryBind => "melee_parry_bind",
                ImplementContactKind::ParrySlide => "melee_parry_slide",
                ImplementContactKind::CleanStrike => "melee_clean_strike",
                ImplementContactKind::FlatGrazingSlap => "melee_flat_slap",
                ImplementContactKind::NoContact => "melee_free_swing",
            };
            (
                IcatusDivision::CultureLeisureMediaSports,
                Some(IsicSection::R),
                AffordanceKind::SportsCourt,
                tag,
            )
        } else {
            let tag = match best_primary_contact.contact_kind {
                ImplementContactKind::CleanStrike => "tool_clean_strike",
                ImplementContactKind::FlatGrazingSlap => "tool_flat_slap",
                _ => "tool_free_swing",
            };
            (
                IcatusDivision::OwnUseProduction,
                Some(IsicSection::C),
                AffordanceKind::Workstation,
                tag,
            )
        };

        self.record_assemblage_event(ActorObjectAssemblage {
            tick: self.inhabitant_tick(),
            actor,
            object: AssemblageObject::Item(physical_implement_to_assemblage_item(actor_kind)),
            icatus,
            isic,
            affordance,
            stock_delta: None,
            cents_delta: 0,
            outcome_tag: outcome_tag.to_string(),
        });

        Ok(PhysicalImplementSwingOutcome {
            actor,
            implement: rig_a.swing.spec,
            steps_executed,
            peak_angular_speed_rad_s: peak_omega,
            peak_tip_speed_mps: peak_tip,
            final_swing: last_swing,
            primary_contact: best_primary_contact,
            opponent_contact: best_opp_contact,
            actor_initial_stamina_01: actor_init_stamina,
            actor_final_stamina_01: actor_final_stamina,
            opponent_final_stamina_01: opp_final_stamina,
        })
    }

    fn apply_unparried_strike_effects(
        &mut self,
        recipient: AgentId,
        spec: PhysicalImplementSpec,
        contact: &ImplementContactResolution,
    ) {
        if !matches!(
            contact.contact_kind,
            ImplementContactKind::CleanStrike | ImplementContactKind::FlatGrazingSlap
        ) || contact.effective_impulse_ns < 1.25
        {
            return;
        }
        let hp_loss = ((contact.effective_impulse_ns * 1.65).round() as u8).clamp(1, 35);
        let mut needs = self.agents.needs_of(recipient);
        needs.health = needs.health.saturating_sub(hp_loss);
        needs.stress = needs.stress.saturating_add((hp_loss / 2).max(2)).min(100);
        self.agents.set_needs(recipient, needs);

        let mut conds = self.agents.conditions_of(recipient);
        if spec.edge_sharpness_01 >= 0.50 && contact.edge_alignment_cos >= 0.45 {
            conds.set(ConditionFlags::CUT, true);
        } else if contact.effective_impulse_ns >= 7.5 {
            conds.set(ConditionFlags::SPRAIN, true);
        }
        self.agents.set_conditions(recipient, conds);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn p10_live_sandbox_physical_implement_swing_player_npc_symmetry_parry_and_strike() {
        let mut world = Sandbox::new(42);
        let player = world.ensure_player_agent();
        let p_pos = world.agent_position(player);

        // Spawn an autonomous Tier0 NPC directly adjacent (+Y) on the same storey level.
        let npc_pt = Point::new(p_pos.point.x, p_pos.point.y + 1);
        let npc = world
            .agents
            .spawn(
                AgentKinematic {
                    pos_x: npc_pt.x,
                    pos_y: npc_pt.y,
                    goal_x: npc_pt.x,
                    goal_y: npc_pt.y,
                    level: p_pos.level,
                    facing: 0,
                    tier: 0,
                    flags: FLAG_ALIVE,
                    ..Default::default()
                },
                AgentWarm {
                    stable_id: 900_010,
                    ..Default::default()
                },
            )
            .expect("spawn Tier0 NPC");

        // Synchronize identical baseline needs for exact Player <-> Tier0 NPC symmetry audit.
        let base_needs = world.agents.needs_of(player);
        world.agents.set_needs(npc, base_needs);

        // 1. Exact Player <-> Tier0 NPC artisan tool-work symmetry (FellingAxe timber cleave).
        let player_timber = CapsuleSdf {
            a: ZVec3::new(p_pos.point.x as f32, p_pos.point.y as f32 + 0.95, 0.10),
            b: ZVec3::new(p_pos.point.x as f32, p_pos.point.y as f32 + 0.95, 1.45),
            radius: 0.18,
        };
        let npc_timber = CapsuleSdf {
            a: ZVec3::new(npc_pt.x as f32, npc_pt.y as f32 + 0.95, 0.10),
            b: ZVec3::new(npc_pt.x as f32, npc_pt.y as f32 + 0.95, 1.45),
            radius: 0.18,
        };
        let axe_req_player = PhysicalImplementSwingRequest::tool_work(
            PhysicalImplementKind::FellingAxe,
            [0.0, 0.15, 0.98],
            [0.0, 0.98, -0.20],
            [0.0, 0.20, -0.98],
            Some(player_timber),
        );
        let axe_req_npc = PhysicalImplementSwingRequest::tool_work(
            PhysicalImplementKind::FellingAxe,
            [0.0, 0.15, 0.98],
            [0.0, 0.98, -0.20],
            [0.0, 0.20, -0.98],
            Some(npc_timber),
        );

        let out_player = world
            .execute_physical_implement_swing(player, axe_req_player)
            .expect("player axe swing");
        let out_npc = world
            .execute_physical_implement_swing(npc, axe_req_npc)
            .expect("npc axe swing");

        assert_eq!(
            out_player.primary_contact.contact_kind,
            ImplementContactKind::CleanStrike
        );
        assert_eq!(out_player.steps_executed, out_npc.steps_executed);
        assert!(
            (out_player.peak_angular_speed_rad_s - out_npc.peak_angular_speed_rad_s).abs() < 1.0e-5
        );
        assert!(
            (out_player.primary_contact.effective_impulse_ns
                - out_npc.primary_contact.effective_impulse_ns)
                .abs()
                < 1.0e-4
        );
        assert!(
            (out_player.actor_final_stamina_01 - out_npc.actor_final_stamina_01).abs() < 1.0e-5
        );

        // 2. Physical blade-on-blade parry/bind between NPC attacker (descending oberhau cut)
        //    and Player defender (angled hanging forte guard across the 3D attack line — zero QTE!).
        let pre_parry_player_hp = world.agents.needs_of(player).health;
        let parry_exchange = world
            .execute_physical_implement_swing(
                npc,
                PhysicalImplementSwingRequest {
                    implement: Some(PhysicalImplementKind::LongswordBlade),
                    start_dir: [-0.62, -0.55, 0.56],
                    target_dir: [0.55, -0.68, -0.48],
                    target_edge_forward: [0.68, -0.25, -0.69],
                    desired_grip_offset_m: Some([0.0, -0.36, -0.08]),
                    opponent: Some(PhysicalSwingOpponentInput {
                        agent: player,
                        implement: Some(PhysicalImplementKind::LongswordBlade),
                        guard_start_dir: [0.35, 0.18, 0.92],
                        guard_target_dir: [0.35, 0.18, 0.92],
                        guard_edge_forward: [-0.25, 0.95, -0.18],
                        desired_grip_offset_m: Some([-0.22, 0.32, -0.18]),
                        active_guard: true,
                    }),
                    workpiece_capsule: None,
                    dt_s: 1.0 / 60.0,
                    steps: 14,
                },
            )
            .expect("npc vs player parried exchange");
        assert!(
            matches!(
                parry_exchange.primary_contact.contact_kind,
                ImplementContactKind::ParryBind | ImplementContactKind::ParrySlide
            ),
            "expected physical parry/bind, got {:?}",
            parry_exchange.primary_contact.contact_kind
        );
        assert_eq!(
            world.agents.needs_of(player).health,
            pre_parry_player_hp,
            "successful physical parry must prevent body strike health loss"
        );

        // 3. Unguarded edge-aligned strike lands `CleanStrike`, mutates fatigue/health/CUT, and logs assemblage telemetry.
        let log_before = world.assemblage_log().len();
        let unguarded_strike = world
            .execute_physical_implement_swing(
                player,
                PhysicalImplementSwingRequest {
                    implement: Some(PhysicalImplementKind::LongswordBlade),
                    start_dir: [-0.75, 0.60, 0.25],
                    target_dir: [0.75, 0.60, 0.15],
                    target_edge_forward: [1.0, 0.0, 0.0],
                    desired_grip_offset_m: Some([0.0, 0.40, -0.12]),
                    opponent: Some(PhysicalSwingOpponentInput {
                        agent: npc,
                        implement: None,
                        guard_start_dir: [0.0, 0.0, 1.0],
                        guard_target_dir: [0.0, 0.0, 1.0],
                        guard_edge_forward: [1.0, 0.0, 0.0],
                        desired_grip_offset_m: None,
                        active_guard: false,
                    }),
                    workpiece_capsule: None,
                    dt_s: 1.0 / 60.0,
                    steps: 14,
                },
            )
            .expect("player unguarded strike on Tier0 NPC");
        assert_eq!(
            unguarded_strike.primary_contact.contact_kind,
            ImplementContactKind::CleanStrike
        );
        assert!(world.agents.needs_of(npc).health < 100);
        assert!(world.agents.conditions_of(npc).has(ConditionFlags::CUT));
        assert!(world.assemblage_log().len() > log_before);
        assert_eq!(
            world
                .assemblage_log()
                .back()
                .map(|e| e.outcome_tag.as_str()),
            Some("melee_clean_strike")
        );

        // 4. Demoted Tier1/Tier2 NPCs cleanly reject embodied Tier0 swing execution.
        world
            .agents
            .get_kinematic_mut(npc)
            .expect("npc kinematic")
            .tier = 1;
        assert_eq!(
            world.execute_physical_implement_swing(npc, axe_req_npc),
            Err(ActionRejectReason::OutOfReach)
        );
    }

    #[test]
    fn motor_vehicles_cannot_route_or_drive_into_rail_stations_or_airport_terminals() {
        let mut features = worldgen::regional::WorldFeatures::for_version(
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
        );
        features.non_grid_towns = true;
        let world = Sandbox::new_region_with_features(
            42,
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
            features,
        )
        .expect("v400 regional world");
        let crate::WorldSource::Region(region) = world.worldgen() else {
            panic!("expected regional world");
        };
        let station = region
            .surface_rail_stations()
            .first()
            .expect("seed 42 regional world must include surface rail stations");
        let platform_center = Point::new(
            (station.platform_min.x + station.platform_max.x) / 2,
            (station.platform_min.y + station.platform_max.y) / 2,
        );
        assert!(
            !world.is_motor_drivable_surface_for_route(platform_center, VehicleKind::Car),
            "surface rail station platform/concourse must never be motor-drivable"
        );
        let neighbor = Point::new(platform_center.x - 1, platform_center.y);
        assert_eq!(
            world.can_drive_vehicle_between_kind_at_ground(
                neighbor,
                platform_center,
                VehicleKind::Car,
            ),
            Err(DriveStepResult::BlockedSurface)
        );

        // Also guard airport terminal & runway footprints whenever present in a region.
        if let Some(airport) = region.airports().first() {
            let tb = airport.terminal_bounds();
            let term_center = Point::new((tb.min.x + tb.max.x) / 2, (tb.min.y + tb.max.y) / 2);
            let runway_center = Point::new(
                (airport.runway.bounds.min.x + airport.runway.bounds.max.x) / 2,
                (airport.runway.bounds.min.y + airport.runway.bounds.max.y) / 2,
            );
            assert!(!world.is_motor_drivable_surface_for_route(term_center, VehicleKind::Car));
            assert!(!world.is_motor_drivable_surface_for_route(runway_center, VehicleKind::Car));
        }
    }
}
