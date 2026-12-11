//! Unified `ActionVerb` executor, `(mass_g, volume_ml)` encumbrance, wearable containers,
//! 2-hand carry slots, `Bicycle`/`Car` boarding & alighting, and 7-actor / 13-subsystem parity.

#![warn(clippy::unwrap_used)]

use crate::agents::{
    AgentId, AgentKinematic, AgentWarm, FLAG_ALIVE, FLAG_IN_TRANSIT, FLAG_SEATED,
    WARM_FLAG_VEHICLE_BICYCLE, WARM_FLAG_VEHICLE_CAR, WARM_FLAG_VEHICLE_FERRY,
    WARM_FLAG_VEHICLE_RV, item_to_u16,
};
use crate::ai::affordances::AffordanceKind;
use crate::airport::{AirportAction, AirportTrip};
use crate::ferry::{FerryAction, FerryRide};
use crate::hospital_lift::LiftAction;
use crate::hotel_escalator::EscalatorRide;
use crate::laundry::{LaundryAction, LaundryLoad};
use crate::library_print::LibraryPrintAction;
use crate::nav::VehicleKind;
use crate::ontology::{ActorObjectAssemblage, AssemblageObject, IcatusDivision, IsicSection};
use crate::postal::{PostalAction, PostalParcel};
use crate::radio::RadioControl;
use crate::rail::{TrainAction, TrainRide};
use crate::stock::{ItemKind, ItemStack};
use crate::stretcher::StretcherMove;
use crate::surface_rail::{SurfaceRailAction, SurfaceRailRide};
use crate::television::TelevisionControl;
use crate::transit::{BusAction, BusRide};
use crate::{AirportCoachRide, AirportLinkRide, PlayerActivity, Sandbox, WorldSource};
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use worldgen::{Point, storeys::StoreyPosition};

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

impl Sandbox {
    /// Ensure `AgentId(0)` is materialized inside `self.agents` as the unified player
    /// (`InputController`) and synchronized with `self.player` / `self.player_level`.
    pub fn ensure_player_agent(&mut self) -> AgentId {
        let id =
            self.agents
                .ensure_player_slot_zero(self.player.x, self.player.y, self.player_level);
        self.sync_player_to_agent();
        id
    }

    pub fn sync_player_to_agent(&mut self) {
        if self.agents.is_empty() {
            return;
        }
        let Some(k) = self.agents.get_kinematic_mut(AgentId(0)) else {
            return;
        };
        k.pos_x = self.player.x;
        k.pos_y = self.player.y;
        k.level = self.player_level;
        if matches!(
            self.activity,
            PlayerActivity::HomeActivity(_)
                | PlayerActivity::Bus(_)
                | PlayerActivity::Train(_)
                | PlayerActivity::SurfaceRail(_)
                | PlayerActivity::Ferry(_)
                | PlayerActivity::AirportLink(_)
                | PlayerActivity::AirportCoach(_)
                | PlayerActivity::Flying
        ) {
            k.flags |= FLAG_SEATED;
        } else {
            k.flags &= !FLAG_SEATED;
        }
        if matches!(
            self.activity,
            PlayerActivity::Bus(_)
                | PlayerActivity::Train(_)
                | PlayerActivity::SurfaceRail(_)
                | PlayerActivity::Ferry(_)
                | PlayerActivity::AirportLink(_)
                | PlayerActivity::AirportCoach(_)
                | PlayerActivity::Flying
        ) {
            k.flags |= FLAG_IN_TRANSIT;
        } else {
            k.flags &= !FLAG_IN_TRANSIT;
        }
        let first_item = self
            .stock
            .pocket
            .keys()
            .next()
            .copied()
            .or_else(|| self.agents.bag_of(AgentId(0)).first().map(|s| s.item));
        if let Some(w) = self.agents.get_warm_mut(AgentId(0)) {
            w.set_carrying(first_item);
            w.meals = w.meals.max(self.stock.meals);
        }
    }

    pub fn agent_position(&self, agent: AgentId) -> StoreyPosition {
        if agent == AgentId(0) {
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
        if agent == AgentId(0) {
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
        if agent == AgentId(0) {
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

    /// Board a `ParkedVehicle` (`Bicycle` or `Car`) for either player (`AgentId(0)`) or an NPC.
    pub fn board_vehicle_for(&mut self, agent: AgentId, vehicle_id: u32) -> bool {
        let pos = if agent == AgentId(0) {
            self.ensure_player_agent();
            if !self.activity.is_free() || self.npc_custody.player_vehicle.is_some() {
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
            || v.parked_at.x.abs_diff(pos.point.x) + v.parked_at.y.abs_diff(pos.point.y) > 2
        {
            return false;
        }
        if !self.parking.board_vehicle(vehicle_id, agent) {
            return false;
        }
        if agent == AgentId(0) {
            self.npc_custody.player_vehicle = Some(vehicle_id);
            self.player = v.parked_at;
        } else {
            self.npc_custody.boarded_vehicles.insert(agent, vehicle_id);
        }
        if let Some(k) = self.agents.get_kinematic_mut(agent) {
            k.pos_x = v.parked_at.x;
            k.pos_y = v.parked_at.y;
            k.flags |= FLAG_IN_TRANSIT;
        }
        if let Some(w) = self.agents.get_warm_mut(agent) {
            w.flags |= match v.kind {
                VehicleKind::Bicycle => WARM_FLAG_VEHICLE_BICYCLE,
                VehicleKind::Car => WARM_FLAG_VEHICLE_CAR,
                VehicleKind::Rv => WARM_FLAG_VEHICLE_RV,
                VehicleKind::Ferry => WARM_FLAG_VEHICLE_FERRY,
            };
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

    /// Alight from a `Bicycle`, `Car`, `Rv`, or `Ferry`, parking it cleanly at `bay_id` (or nearest current tile).
    pub fn alight_vehicle_for(&mut self, agent: AgentId, bay_id: Option<u32>) -> bool {
        let (vehicle_id, at) = if agent == AgentId(0) {
            let Some(vid) = self.npc_custody.player_vehicle else {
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
        if !self.parking.alight_vehicle(vehicle_id, at, bay_id) {
            return false;
        }
        if agent == AgentId(0) {
            self.npc_custody.player_vehicle = None;
        } else {
            self.npc_custody.boarded_vehicles.remove(&agent);
        }
        if let Some(k) = self.agents.get_kinematic_mut(agent) {
            k.flags &= !FLAG_IN_TRANSIT;
        }
        if let Some(w) = self.agents.get_warm_mut(agent) {
            w.flags &= !(WARM_FLAG_VEHICLE_BICYCLE
                | WARM_FLAG_VEHICLE_CAR
                | WARM_FLAG_VEHICLE_RV
                | WARM_FLAG_VEHICLE_FERRY);
        }
        true
    }

    pub fn agent_vehicle_mode(&self, agent: AgentId) -> VehicleMode {
        if agent == AgentId(0) {
            if let Some(vid) = self.npc_custody.player_vehicle
                && let Some(v) = self.parking.vehicles.get(&vid)
            {
                return match v.kind {
                    VehicleKind::Bicycle => VehicleMode::Bicycle,
                    VehicleKind::Car => VehicleMode::Car,
                    VehicleKind::Rv => VehicleMode::Rv,
                    VehicleKind::Ferry => VehicleMode::Ferry,
                };
            }
            return match self.activity {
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

    /// Unified `ActionVerb` executor shared by `AgentId(0)` (player) and all autonomous NPCs.
    pub fn execute_action(&mut self, agent: AgentId, verb: ActionVerb) -> ActionOutcome {
        if agent == AgentId(0) {
            self.ensure_player_agent();
        } else if !self.agents.is_alive(agent) {
            return ActionOutcome::Rejected(ActionRejectReason::InvalidAgent);
        }

        match verb {
            ActionVerb::MoveStep { dx, dy } => {
                if agent == AgentId(0) {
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
                if agent == AgentId(0) {
                    match self.interact(target) {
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
                } else {
                    let pos = self.agent_position(agent);
                    if pos.point.x.abs_diff(target.x) + pos.point.y.abs_diff(target.y) > 1 {
                        return ActionOutcome::Rejected(ActionRejectReason::OutOfReach);
                    }
                    match self.toggle_door_at(
                        StoreyPosition {
                            point: target,
                            level: pos.level,
                        },
                        false,
                    ) {
                        crate::ActionResult::DoorOpened | crate::ActionResult::DoorClosed => {
                            ActionOutcome::StateChanged
                        }
                        crate::ActionResult::DoorLocked => {
                            ActionOutcome::Rejected(ActionRejectReason::NotAllowed)
                        }
                        _ => ActionOutcome::Rejected(ActionRejectReason::Occupied),
                    }
                }
            }
            ActionVerb::ToggleDoorLock { target } => {
                if agent == AgentId(0) && self.toggle_door_lock(target).is_some() {
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::NotAllowed)
                }
            }
            ActionVerb::TakeItem { at, item } => {
                if agent == AgentId(0) {
                    if self.take_item(at, item) {
                        self.sync_player_to_agent();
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
                    self.agents.add_bag_item(agent, item, 1);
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
                if agent == AgentId(0) {
                    if self.put_item(at, item) {
                        self.sync_player_to_agent();
                        ActionOutcome::Ok
                    } else {
                        ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                    }
                } else {
                    let pos = self.agent_position(agent);
                    if self.agents.remove_bag_item(agent, item, 1) == 0 {
                        return ActionOutcome::Rejected(ActionRejectReason::Unavailable);
                    }
                    let Some(building) = self
                        .outdoor_fixture_at(at)
                        .map(|c| c.owner())
                        .or_else(|| self.worldgen().building_id_at(at.point))
                    else {
                        self.agents.add_bag_item(agent, item, 1);
                        return ActionOutcome::Rejected(ActionRejectReason::Unavailable);
                    };
                    if !self.deposit_stock(building, at, pos, item) {
                        self.agents.add_bag_item(agent, item, 1);
                        return ActionOutcome::Rejected(ActionRejectReason::Unavailable);
                    }
                    self.agent_take_encumbrance_item(agent, item, 1);
                    ActionOutcome::Ok
                }
            }
            ActionVerb::EatItem { item } => {
                if agent == AgentId(0) {
                    if self.eat_item(item) {
                        let mut n = self.agents.needs_of(AgentId(0));
                        n.hunger = n.hunger.saturating_sub(35);
                        n.morale = n.morale.saturating_add(5).min(100);
                        self.agents.set_needs(AgentId(0), n);
                        self.sync_player_to_agent();
                        self.record_assemblage_event(ActorObjectAssemblage {
                            tick: self.inhabitant_tick(),
                            actor: AgentId(0),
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
                } else if item.is_food() && self.agents.remove_bag_item(agent, item, 1) == 1 {
                    self.agent_take_encumbrance_item(agent, item, 1);
                    let mut n = self.agents.needs_of(agent);
                    n.hunger = n.hunger.saturating_sub(35);
                    n.morale = n.morale.saturating_add(5).min(100);
                    self.agents.set_needs(agent, n);
                    if let Some(w) = self.agents.get_warm_mut(agent) {
                        w.meals = w.meals.saturating_add(1);
                    }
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
                if agent == AgentId(0) {
                    if self.rest_on_bed(head) {
                        ActionOutcome::StateChanged
                    } else {
                        ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                    }
                } else {
                    if let Some(k) = self.agents.get_kinematic_mut(agent) {
                        k.pos_x = head.x;
                        k.pos_y = head.y;
                        k.flags |= FLAG_SEATED | crate::agents::FLAG_SLEEPING;
                    }
                    ActionOutcome::StateChanged
                }
            }
            ActionVerb::LeaveBed => {
                if agent == AgentId(0) {
                    if self.leave_bed() {
                        ActionOutcome::StateChanged
                    } else {
                        ActionOutcome::Rejected(ActionRejectReason::Unavailable)
                    }
                } else {
                    if let Some(k) = self.agents.get_kinematic_mut(agent) {
                        k.flags &= !(FLAG_SEATED | crate::agents::FLAG_SLEEPING);
                    }
                    ActionOutcome::StateChanged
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
                if agent == AgentId(0) && !self.activity.is_free() {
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
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::NotAllowed)
                }
            }
            ActionVerb::EquipHand { item, two_handed } => {
                let profile = self.npc_custody.inventories.entry(agent).or_default();
                if profile.carry.equip(item, two_handed) {
                    ActionOutcome::StateChanged
                } else {
                    ActionOutcome::Rejected(ActionRejectReason::OverEncumbered)
                }
            }
        }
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
