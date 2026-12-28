//! The parking ledger is the sole writer of vehicle and bay records.
//! Its chunk index is derived on demand and is never persisted.
use crate::agents::AgentId;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::OnceLock};
use worldgen::{
    Point,
    regional::{ParkedBody, streets::PlannedCar},
};

mod geometry;
mod index;
pub use index::ParkingIndex;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum VehicleKind {
    Bicycle,
    Car,
    Rv,
    Ferry,
}

impl VehicleKind {
    /// Length and width from the centre of the body, in metres.
    pub(crate) const fn road_half_extents(self) -> [f64; 2] {
        match self {
            Self::Car => [2.30, 1.00],
            Self::Rv => [3.70, 1.20],
            Self::Bicycle => [0.96, 0.40],
            Self::Ferry => [0., 0.],
        }
    }

    pub const fn speed_tiles_per_tick(self) -> u8 {
        match self {
            Self::Bicycle => 3,
            Self::Car => 9,
            Self::Rv => 7,
            Self::Ferry => 4,
        }
    }

    pub const fn is_player_drivable(self) -> bool {
        matches!(self, Self::Bicycle | Self::Car | Self::Rv)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Bicycle => "Bicycle",
            Self::Car => "Sedan",
            Self::Rv => "Camper RV",
            Self::Ferry => "Ferry",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParkingBay {
    pub id: u32,
    pub at: Point,
    pub facing: u8,
    pub kind: VehicleKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarAppearance {
    pub body: ParkedBody,
    pub paint: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParkedVehicle {
    pub id: u32,
    pub kind: VehicleKind,
    pub owner_household: Option<u64>,
    pub parked_at: Point,
    pub bay_id: Option<u32>,
    pub in_use_by: Option<AgentId>,
    /// Cardinal heading (`0 = North/-Y, 1 = East/+X, 2 = South/+Y, 3 = West/-X`).
    #[serde(default)]
    pub facing: u8,
    /// A generated car keeps its original body and paint when it changes bays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appearance: Option<CarAppearance>,
}

impl ParkedVehicle {
    pub fn car_appearance(&self) -> CarAppearance {
        self.appearance.unwrap_or(CarAppearance {
            body: ParkedBody::Sedan,
            paint: (self.id % 6) as u8,
        })
    }
}

impl From<PlannedCar> for CarAppearance {
    fn from(car: PlannedCar) -> Self {
        Self {
            body: car.body,
            paint: car.paint,
        }
    }
}

/// Read-only view of the stable save format.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ParkingRecords {
    pub bays: BTreeMap<u32, ParkingBay>,
    pub vehicles: BTreeMap<u32, ParkedVehicle>,
    next_bay_id: u32,
    next_vehicle_id: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ParkingLedger {
    records: ParkingRecords,
    #[serde(skip)]
    index: OnceLock<ParkingIndex>,
    /// Previous crowd sample, never durable vehicle state.
    #[serde(skip)]
    sampled_at: BTreeMap<u32, Point>,
}

// Retain field access for readers. All mutations go through ledger methods
// so a saved vehicle and its spatial index cannot diverge.
impl std::ops::Deref for ParkingLedger {
    type Target = ParkingRecords;
    fn deref(&self) -> &Self::Target {
        &self.records
    }
}

impl ParkingLedger {
    /// Shared snapshot of known bays and unoccupied vehicles. A driven car
    /// is dynamic and therefore absent from this stationary projection.
    pub fn index(&self) -> &ParkingIndex {
        self.index.get_or_init(|| ParkingIndex::from_records(self))
    }

    /// Live poses in stable ID order, independent of the number of parked
    /// vehicles encountered over the lifetime of the save.
    pub fn active_vehicles(&self) -> impl Iterator<Item = &ParkedVehicle> {
        self.index().active_ids().map(|id| &self.vehicles[&id])
    }

    /// Derive velocity from the motion accepted since the last pedestrian
    /// update. A vehicle waiting for a pedestrian casts no oncoming hazard.
    pub(crate) fn sample_motion(&mut self) -> impl Iterator<Item = (ParkedVehicle, [f32; 2])> + '_ {
        let index = self.index.get_or_init(|| ParkingIndex::from_records(self));
        let records = &self.records;
        let sampled = &mut self.sampled_at;
        index.active_ids().map(move |id| {
            let v = records.vehicles[&id];
            let p = v.parked_at;
            let old = sampled.insert(id, p).unwrap_or(p);
            let dx = (p.x - old.x) as f32;
            let dy = (p.y - old.y) as f32;
            let maximum = f32::from(v.kind.speed_tiles_per_tick());
            let scale = maximum / maximum.max(dx.hypot(dy)).max(1.0);
            (v, [dx * scale, dy * scale])
        })
    }

    pub fn register_bay(&mut self, at: Point, facing: u8, kind: VehicleKind) -> u32 {
        let id = self.records.next_bay_id;
        self.records.next_bay_id = id.saturating_add(1);
        let bay = ParkingBay {
            id,
            at,
            facing: facing % 4,
            kind,
        };
        self.records.bays.insert(id, bay);
        if let Some(index) = self.index.get_mut() {
            index.insert_bay(bay);
        }
        id
    }

    pub fn spawn_vehicle(
        &mut self,
        kind: VehicleKind,
        owner_household: Option<u64>,
        bay_id: Option<u32>,
        fallback_at: Point,
    ) -> u32 {
        self.spawn_vehicle_with_facing(kind, owner_household, bay_id, fallback_at, 0)
    }

    pub fn spawn_vehicle_with_facing(
        &mut self,
        kind: VehicleKind,
        owner_household: Option<u64>,
        bay_id: Option<u32>,
        fallback_at: Point,
        facing: u8,
    ) -> u32 {
        let id = self.next_vehicle_id;
        self.records.next_vehicle_id = id.saturating_add(1);
        let (parked_at, facing) = bay_id
            .and_then(|bid| self.bays.get(&bid).map(|b| (b.at, b.facing)))
            .unwrap_or((fallback_at, facing));
        self.write_vehicle(ParkedVehicle {
            id,
            kind,
            owner_household,
            parked_at,
            bay_id,
            in_use_by: None,
            facing: facing % 4,
            appearance: None,
        });
        id
    }

    fn write_vehicle(&mut self, new: ParkedVehicle) {
        let previous = self.records.vehicles.insert(new.id, new);
        if let Some(index) = self.index.get_mut() {
            if let Some(old) = previous {
                index.remove(old);
            }
            index.insert(new);
        }
    }

    pub(crate) fn set_car_appearance(&mut self, id: u32, appearance: CarAppearance) {
        if let Some(mut car) = self.vehicles.get(&id).copied()
            && car.kind == VehicleKind::Car
        {
            car.appearance = Some(appearance);
            self.write_vehicle(car);
        }
    }

    pub fn board_vehicle(&mut self, vehicle_id: u32, agent: AgentId) -> bool {
        let Some(mut car) = self.vehicles.get(&vehicle_id).copied() else {
            return false;
        };
        if car.in_use_by.is_some() {
            return false;
        }
        self.sampled_at.insert(vehicle_id, car.parked_at);
        car.in_use_by = Some(agent);
        self.write_vehicle(car);
        true
    }

    pub fn update_vehicle_pose(&mut self, vehicle_id: u32, at: Point, facing: u8) -> bool {
        let Some(car) = self.records.vehicles.get_mut(&vehicle_id) else {
            return false;
        };
        if car.in_use_by.is_some() {
            // A movement tick must not invalidate the stationary spatial index.
            car.parked_at = at;
            car.facing = facing % 4;
        } else if car.parked_at != at || car.facing != facing % 4 {
            let next = ParkedVehicle {
                parked_at: at,
                facing: facing % 4,
                ..*car
            };
            self.write_vehicle(next);
        }
        true
    }

    pub fn alight_vehicle(&mut self, vehicle_id: u32, at: Point, bay_id: Option<u32>) -> bool {
        let Some(mut car) = self.vehicles.get(&vehicle_id).copied() else {
            return false;
        };
        self.sampled_at.remove(&vehicle_id);
        car.in_use_by = None;
        if let Some(bay) = bay_id.and_then(|bid| self.bays.get(&bid)) {
            car.parked_at = bay.at;
            car.facing = bay.facing % 4;
        } else {
            car.parked_at = at;
        }
        car.bay_id = bay_id;
        self.write_vehicle(car);
        true
    }

    pub fn available_bay_near(&self, near: Point, kind: VehicleKind) -> Option<&ParkingBay> {
        let index = self.index();
        self.bays
            .values()
            .filter(|b| b.kind == kind && index.parked_at(b.at).next().is_none())
            .min_by_key(|b| {
                (
                    b.at.x
                        .abs_diff(near.x)
                        .saturating_add(b.at.y.abs_diff(near.y)),
                    b.id,
                )
            })
    }

    pub fn nearest_available_vehicle(
        &self,
        near: Point,
        max_manhattan: u32,
    ) -> Option<&ParkedVehicle> {
        self.nearest_matching_vehicle(near, max_manhattan, |_| true)
    }

    pub(crate) fn nearest_matching_vehicle(
        &self,
        near: Point,
        max_manhattan: u32,
        accessible: impl Fn(&ParkedVehicle) -> bool,
    ) -> Option<&ParkedVehicle> {
        let distance = |v: &ParkedVehicle| {
            v.parked_at
                .x
                .abs_diff(near.x)
                .saturating_add(v.parked_at.y.abs_diff(near.y))
        };
        let eligible = |v: &&ParkedVehicle| {
            v.in_use_by.is_none()
                && v.kind.is_player_drivable()
                && distance(v) <= max_manhattan
                && accessible(v)
        };
        let key = |v: &&ParkedVehicle| (distance(v), v.id);
        if max_manhattan > 256 {
            return self.vehicles.values().filter(eligible).min_by_key(key);
        }
        self.index()
            .parked_near(near, max_manhattan)
            .filter(eligible)
            .min_by_key(key)
    }

    /// A known empty bay is a durable record of a departure, including on reload.
    pub fn discover_curb(
        &mut self,
        at: Point,
        facing: u8,
        kind: VehicleKind,
        appearance: Option<CarAppearance>,
    ) {
        if self.index().bay_at(at, kind).is_some() {
            return;
        }
        let existing = self.index().parked_at(at).next().copied();
        let bay = self.register_bay(at, facing, kind);
        if let Some(mut car) = existing {
            if car.kind == kind {
                car.bay_id = Some(bay);
                self.write_vehicle(car);
            }
            return;
        }
        let id = self.spawn_vehicle_with_facing(kind, None, Some(bay), at, facing);
        if let Some(appearance) = appearance {
            self.set_car_appearance(id, appearance);
        }
    }

    /// Explicit provisioning for a new expedition. Streaming uses `discover_curb`.
    pub fn ensure_curb_vehicle(&mut self, at: Point, facing: u8, kind: VehicleKind) -> u32 {
        if let Some(existing) = self.vehicles.values().find(|v| {
            v.kind == kind
                && v.parked_at
                    .x
                    .abs_diff(at.x)
                    .saturating_add(v.parked_at.y.abs_diff(at.y))
                    <= 1
        }) {
            return existing.id;
        }
        let bay = if let Some(bid) = self.index().bay_at(at, kind) {
            if let Some(v) = self.vehicles.values().find(|v| v.bay_id == Some(bid)) {
                return v.id;
            }
            bid
        } else {
            self.register_bay(at, facing, kind)
        };
        self.spawn_vehicle_with_facing(kind, None, Some(bay), at, facing)
    }

    pub fn vehicle_at(&self, point: Point) -> Option<&ParkedVehicle> {
        self.index().parked_at(point).next()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_stopped_driver_has_no_lingering_approach_velocity() {
        let mut fleet = ParkingLedger::default();
        let start = Point::new(-164, 850);
        let car = fleet.spawn_vehicle(VehicleKind::Car, None, None, start);
        assert!(fleet.board_vehicle(car, AgentId(1)));
        let speed = |cars: &mut ParkingLedger| cars.sample_motion().next().expect("active car").1;
        assert_eq!(speed(&mut fleet), [0., 0.]);
        assert!(fleet.update_vehicle_pose(car, Point::new(-165, 850), 3));
        assert!(fleet.update_vehicle_pose(car, Point::new(-166, 850), 3));
        assert_eq!(speed(&mut fleet), [-2., 0.]);
        assert_eq!(speed(&mut fleet), [0., 0.]);
        assert!(fleet.alight_vehicle(car, start, None));
        assert!(fleet.sample_motion().next().is_none());
        assert!(fleet.board_vehicle(car, AgentId(2)));
        assert_eq!(speed(&mut fleet), [0., 0.]);
    }
    use super::*;

    #[test]
    fn discovered_curbs_stay_empty_after_departure_and_reload() {
        let from = Point::new(-123, 456);
        let to = Point::new(-108, 459);
        let car = CarAppearance {
            body: ParkedBody::Wagon,
            paint: 4,
        };
        let mut ledger = ParkingLedger::default();
        let discover =
            |p: &mut ParkingLedger| p.discover_curb(from, 1, VehicleKind::Car, Some(car));
        discover(&mut ledger);
        let id = ledger.vehicle_at(from).expect("stocked on first visit").id;
        assert!(ledger.board_vehicle(id, AgentId(0)));
        assert!(ledger.update_vehicle_pose(id, to, 2));
        discover(&mut ledger);
        assert!(ledger.alight_vehicle(id, to, None));
        let bytes = serde_json::to_vec(&ledger).expect("write ledger");
        let mut saved: ParkingLedger = serde_json::from_slice(&bytes).expect("restore ledger");
        discover(&mut saved);
        assert!(saved.vehicle_at(from).is_none());
        assert_eq!(saved.vehicles.len(), 1);
        assert_eq!(saved.bays.len(), 1);
        assert_eq!(
            saved
                .vehicle_at(to)
                .expect("found at destination")
                .car_appearance(),
            car
        );
        // Discovering a bay beneath a previously parked vehicle adopts the
        // vehicle without replacing its identity, paint or direction.
        saved.discover_curb(to, 3, VehicleKind::Car, None);
        let same = saved.vehicle_at(to).expect("still parked");
        assert_eq!((same.id, same.facing, same.car_appearance()), (id, 2, car));
        assert!(same.bay_id.is_some());
        assert_eq!(saved.vehicles.len(), 1);
        assert!(saved.board_vehicle(id, AgentId(0)));
    }

    #[test]
    fn old_vehicles_keep_a_stable_fallback_paint_when_parked() {
        let mut ledger = ParkingLedger::default();
        let p = Point::new(1, 3);
        ledger.register_bay(Point::new(6, 7), 1, VehicleKind::Car);
        let id = ledger.ensure_curb_vehicle(p, 1, VehicleKind::Car);
        let bytes = serde_json::to_string(&ledger).expect("old save layout");
        assert!(!bytes.contains("appearance"));
        let mut saved: ParkingLedger = serde_json::from_str(&bytes).expect("legacy layout");
        let before = saved.vehicles[&id].car_appearance();
        assert!(saved.alight_vehicle(id, p, None));
        assert_eq!(saved.vehicles[&id].car_appearance(), before);
    }
}
