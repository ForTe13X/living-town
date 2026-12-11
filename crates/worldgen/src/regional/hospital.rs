//! Community hospitals fitted inside real service plots. The entrance stays
//! on the parcel's existing walk; the floor plate follows its depth and width.
pub(super) mod alcove;
pub(super) mod campus;
mod lift;
mod observation;
mod program;

pub use lift::{HospitalLift, HospitalLiftLanding};
pub use observation::{
    WardHeadwall, WardObservation, WardObservationLayout, WardObservationStation,
    WardObservationZone, WardObservedBed, WardSupply,
};

use super::{RegionalWorld, TractParcel, TractParcelKind, tract::site::within};
use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    region::SettlementKind,
    sample,
    storeys::{
        BuildingStoreys, DwellingPlan, FloorCell, FloorCellKind, FloorPlan, StairFlight,
        StoreyPosition,
    },
};
use std::collections::{BTreeMap, BTreeSet};

const SERVICE_AREA: u64 = 0x6671_0db8_f2a9_7b5d;
const PLATE: u64 = 0xeaf3_b268_2497_8d15;

impl RegionalWorld {
    /// Planned use of a store square, including shelves added during furnishing.
    pub fn clinical_reserve(&self, at: StoreyPosition) -> Option<crate::furnishing::SupplyFamily> {
        self.clinical_reserves.get(&at).copied()
    }

    pub(super) fn fit_hospitals(&mut self) {
        // Admit a share of the serviced plots in each municipal tier. Keep
        // general civic offices alongside medical facilities in the same region.
        let mut tiers: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for (tier, parcels) in self
            .settlement_tracts()
            .iter()
            .map(|s| (s.tier, &s.parcels))
            .chain(self.urban_districts().iter().map(|s| (s.tier, &s.parcels)))
        {
            if tier == SettlementKind::Village {
                continue;
            }
            for p in parcels
                .iter()
                .filter(|p| p.kind == TractParcelKind::Service)
            {
                tiers
                    .entry(tier)
                    .or_default()
                    .push((sample(self.seed, SERVICE_AREA, p.id.x, p.id.y), p.id));
            }
        }
        let admitted: BTreeSet<_> = tiers
            .values_mut()
            .flat_map(|candidates| {
                candidates.sort_unstable();
                candidates
                    .iter()
                    .take(candidates.len().div_ceil(3))
                    .map(|&(_, id)| id)
            })
            .collect();
        if self.version() >= super::COMMERCIAL_BLOCK_REGION_GENERATOR_VERSION {
            program::fit(self, &admitted);
            return;
        }
        for p in self
            .tracts
            .service_parcels_mut()
            .chain(self.urban.service_parcels_mut())
        {
            if admitted.contains(&p.id)
                && let Some(frame) = Frame::fit(self.seed, p)
            {
                p.plan = Some(frame.build());
            }
        }
    }

    fn clinical_sites(&self) -> impl Iterator<Item = &BuildingPlan> {
        self.settlement_tracts()
            .iter()
            .flat_map(|s| &s.parcels)
            .chain(self.urban_districts().iter().flat_map(|s| &s.parcels))
            .filter_map(TractParcel::plan_ref)
            .filter(|b| b.kind == BuildingKind::Hospital)
    }

    pub fn hospitals(&self) -> impl Iterator<Item = &BuildingPlan> {
        self.medical_campuses
            .iter()
            .map(|s| s.building())
            .chain(self.clinical_sites().filter(|b| !b.is_outpatient_clinic()))
    }

    pub fn clinics(&self) -> impl Iterator<Item = &BuildingPlan> {
        self.clinical_sites().filter(|b| b.is_outpatient_clinic())
    }
}

#[derive(Clone, Copy)]
struct Frame {
    door: Point,
    forward: [i32; 2],
    mirror: i32,
    half: i32,
    depth: i32,
    split: i32,
}

impl Frame {
    fn fit(seed: u64, p: &TractParcel) -> Option<Self> {
        let roll = sample(seed, PLATE, p.id.x, p.id.y);
        let mut frame = Self {
            door: p.id,
            forward: p.forward,
            mirror: if roll & 1 == 0 { 1 } else { -1 },
            half: 0,
            depth: 0,
            split: 0,
        };
        let inside = |pt| within(pt, p.min, p.max);
        frame.half = (6..=10)
            .take_while(|&n| inside(frame.at(n, 0)) && inside(frame.at(-n, 0)))
            .last()?;
        frame.depth = (9..=17)
            .take_while(|&n| inside(frame.at(frame.half, n)) && inside(frame.at(-frame.half, n)))
            .last()?;
        frame.split = (frame.depth / 2 + ((roll >> 7) % 3) as i32 - 1).clamp(4, frame.depth - 4);
        Some(frame)
    }
    fn at(self, x: i32, y: i32) -> Point {
        let [dx, dy] = self.forward;
        Point::new(
            self.door.x + dx * y + dy * x * self.mirror,
            self.door.y + dy * y - dx * x * self.mirror,
        )
    }
    fn position(self, x: i32, y: i32, level: i8) -> StoreyPosition {
        StoreyPosition {
            point: self.at(x, y),
            level,
        }
    }

    fn floor(self, level: i8) -> FloorPlan {
        use FloorCellKind::{Door, Opening, Room, Wall};
        use RoomKind::*;
        let middle = self.split;
        let front_door = (1 + middle) / 2;
        let rear_door = (middle + self.depth) / 2;
        let mut cells = Vec::new();
        for y in 0..=self.depth {
            for x in -self.half..=self.half {
                let kind = if level == 0 && x == 0 && (y == 0 || y == self.depth) {
                    Door
                } else if x.abs() == self.half || y == 0 || y == self.depth {
                    Wall
                } else if x.abs() == 2 {
                    if y == front_door || y == rear_door {
                        Door
                    } else {
                        Wall
                    }
                } else if x.abs() < 2 {
                    if level == 1 && x == 0 && (3..=5).contains(&y) {
                        Opening
                    } else {
                        Room(Circulation)
                    }
                } else if y == middle {
                    Wall
                } else {
                    Room(match (level, x < 0, y < middle) {
                        (0, true, true) => Reception,
                        (0, false, true) => Examination,
                        (0, true, false) => Storage,
                        (0, false, false) => Nursing,
                        (1, true, true) => Nursing,
                        (1, false, false) => Bath,
                        _ => Ward,
                    })
                };
                cells.push(FloorCell {
                    point: self.at(x, y),
                    kind,
                });
            }
        }
        cells.sort_unstable_by_key(|c| c.point);
        let mut props = Vec::new();
        let mut add = |x, y, role, dx, dy| {
            let p = self.at(x, y);
            let stand = self.at(x + dx, y + dy);
            let facing = match (stand.x - p.x, stand.y - p.y) {
                (0, -1) => 0,
                (1, 0) => 1,
                (0, 1) => 2,
                _ => 3,
            };
            props.push(PropSlot {
                point: p,
                role,
                facing,
            });
        };
        use PropRole::*;
        let edge = self.half - 1;
        if level == 0 {
            add(-edge, front_door, Counter, 1, 0);
            add(-edge, 1, Chair, 1, 0);
            add(-3, middle - 1, Chair, -1, 0);
            add(edge, 1, Cot, -1, 0);
            add(edge, front_door, Counter, -1, 0);
            add(edge, middle - 1, Lamp, -1, 0);
            add(-edge, rear_door, Shelf, 1, 0);
            add(-edge, self.depth - 1, Shelf, 1, 0);
            add(edge, rear_door, Counter, -1, 0);
            add(edge, self.depth - 1, Shelf, -1, 0);
        } else {
            add(-edge, front_door, Counter, 1, 0);
            add(-edge, middle - 1, Shelf, 1, 0);
            for (side, bed, seat) in [(1, 1, middle - 1), (-1, self.depth - 1, middle + 1)] {
                add(side * edge, bed, Cot, -side, 0);
                add(side * edge, seat, Chair, -side, 0);
                add(side * 3, bed, Shelf, side, 0);
            }
            add(edge, rear_door, Counter, -1, 0);
        }
        props.sort_unstable_by_key(|p| p.point);
        FloorPlan {
            level,
            cells,
            props,
            edges: vec![],
        }
    }
    fn build(self) -> BuildingPlan {
        let grade = self.floor(0);
        let flight = StairFlight {
            lower: self.position(0, 2, 0),
            upper: self.position(0, 6, 1),
            treads: [self.at(0, 3), self.at(0, 4), self.at(0, 5)],
        };
        let floors = vec![grade, self.floor(1)];
        self.assemble(floors, vec![flight])
    }

    fn assemble(self, floors: Vec<FloorPlan>, stairs: Vec<StairFlight>) -> BuildingPlan {
        let grade = &floors[0];
        let tiles = grade.cells.iter().map(|c| c.point).collect();
        let room_tiles = grade
            .cells
            .iter()
            .filter_map(|c| match c.kind {
                FloorCellKind::Room(k) => Some((c.point, k)),
                FloorCellKind::Door if c.point == self.door => {
                    Some((c.point, RoomKind::Circulation))
                }
                _ => None,
            })
            .collect();
        let props = grade.props.clone();
        BuildingPlan {
            id: self.door,
            door: self.door,
            kind: BuildingKind::Hospital,
            storeys: floors.len() as u8,
            supply: self.at(1, 1),
            tiles,
            room_tiles,
            props,
            resolved_storeys: Some(Box::new(BuildingStoreys {
                upper_home: Default::default(),
                lodging: Default::default(),
                kitchen_runs: Default::default(),
                domestic_rooms: Default::default(),
                seating: Default::default(),
                id: self.door,
                floors,
                stairs,
            })),
            dwellings: vec![],
            detached_family: None,
            storefront: None,
        }
    }
}

impl BuildingPlan {
    /// Outpatient facilities contain examination couches but no inpatient wards.
    pub fn is_outpatient_clinic(&self) -> bool {
        self.kind == BuildingKind::Hospital
            && self.resolved_storeys.as_ref().is_some_and(|storeys| {
                !storeys.floors.iter().any(|floor| {
                    floor
                        .cells
                        .iter()
                        .any(|cell| cell.kind == FloorCellKind::Room(RoomKind::Ward))
                })
            })
    }

    /// Independently entered inpatient rooms. These temporary bed spaces stay
    /// separate from the region's residential dwelling census.
    pub fn patient_rooms(&self) -> Vec<DwellingPlan> {
        let Some(floors) = self
            .resolved_storeys
            .as_deref()
            .filter(|_| self.kind == BuildingKind::Hospital)
        else {
            return vec![];
        };
        let mut result = Vec::new();
        for floor in &floors.floors {
            let mut assigned = BTreeSet::new();
            for prop in &floor.props {
                if prop.role != PropRole::Cot
                    || assigned.contains(&prop.point)
                    || floor.cell(prop.point) != Some(FloorCellKind::Room(RoomKind::Ward))
                {
                    continue;
                }
                let cells = floor.room_region(prop.point, |_| true);
                assigned.extend(cells.iter().copied());
                let door = cells
                    .iter()
                    .flat_map(|p| {
                        [
                            Point::new(p.x + 1, p.y),
                            Point::new(p.x - 1, p.y),
                            Point::new(p.x, p.y + 1),
                            Point::new(p.x, p.y - 1),
                        ]
                    })
                    .find(|&p| floor.cell(p) == Some(FloorCellKind::Door));
                if let Some(point) = door {
                    result.push(DwellingPlan {
                        entrance: StoreyPosition {
                            point,
                            level: floor.level,
                        },
                        cells: cells.into_iter().collect(),
                    });
                }
            }
        }
        result.sort_unstable_by_key(|p| (p.entrance.level, p.entrance.point));
        result
    }
}

impl FloorPlan {
    /// The second occupied cell of a full-length clinical cot. Archived
    /// one-cell cots have no such fixture. Both ends use ordinary collision.
    pub fn clinical_bed_foot(&self, anchor: Point) -> Option<Point> {
        let directions = [(0, -1), (1, 0), (0, 1), (-1, 0)];
        directions
            .into_iter()
            .enumerate()
            .find_map(|(index, (dx, dy))| {
                let point = Point::new(anchor.x + dx, anchor.y + dy);
                let slot = self
                    .props
                    .binary_search_by_key(&point, |slot| slot.point)
                    .ok()
                    .map(|i| self.props[i])?;
                (slot.role == PropRole::BedFoot && usize::from(slot.facing) == (index + 2) % 4)
                    .then_some(point)
            })
    }

    /// Beds in the independently entered ward containing this square, ordered
    /// by anchor. Paired placements share an exterior wall and parallel axes.
    pub fn ward_beds(&self, point: Point) -> Vec<PropSlot> {
        if self.cell(point) != Some(FloorCellKind::Room(RoomKind::Ward)) {
            return vec![];
        }
        let room = self.room_region(point, |_| true);
        self.props
            .iter()
            .filter(|p| p.role == PropRole::Cot && room.contains(&p.point))
            .copied()
            .collect()
    }
}
