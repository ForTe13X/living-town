//! Three-storey hotels with guestrooms opening directly onto an uninterrupted
//! public hall. The compact building folds its hall around two short cross
//! galleries. The restaurant building uses a long gallery with a stair at either end.
mod laundry;
mod plate;

pub use laundry::{LaundryFixture, LaundryFixtureKind, LaundryPlan};

use crate::hotel::{HotelGuest, HotelKitchenStation};
use crate::storeys::{BuildingStoreys, FloorCellKind, StairFlight, StoreyPosition};
use crate::{BuildingKind, BuildingPlan, Point, RoomKind, sample};
use plate::Plate;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum HallHotelProgram {
    Compact32,
    Dining34,
}

impl HallHotelProgram {
    /// Frontage and depth of the rectangular site reservation.
    pub const fn dimensions(self) -> (i32, i32) {
        match self {
            Self::Compact32 => (30, 28),
            Self::Dining34 => (48, 20),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HallHotelSpace {
    Hall,
    Guest { index: u8 },
    Bath { index: u8 },
    Dining,
    Kitchen,
    Office,
    Laundry,
    Storage,
    StaffLiving,
    StaffRest,
    StaffBath,
}

impl HallHotelSpace {
    pub const fn room_kind(self) -> RoomKind {
        match self {
            Self::Hall => RoomKind::Circulation,
            Self::Guest { .. } | Self::StaffRest => RoomKind::Rest,
            Self::Bath { .. } | Self::StaffBath => RoomKind::Bath,
            Self::Dining => RoomKind::Meeting,
            Self::Kitchen => RoomKind::Kitchen,
            Self::Office => RoomKind::Staff,
            Self::Laundry => RoomKind::Service,
            Self::Storage => RoomKind::Storage,
            Self::StaffLiving => RoomKind::Living,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HallHotelSite {
    pub entrance: Point,
    /// Unit cardinal pointing from the street into the building.
    pub inward: Point,
    pub program: HallHotelProgram,
}

const fn p(x: i32, y: i32) -> Point {
    Point::new(x, y)
}
fn add(a: Point, b: Point, distance: i32) -> Point {
    p(a.x + b.x * distance, a.y + b.y * distance)
}

impl HallHotelSite {
    fn world(&self, q: Point) -> Point {
        let along = p(self.inward.y.abs(), self.inward.x.abs());
        add(
            add(self.entrance, along, q.x - self.program.dimensions().0 / 2),
            self.inward,
            q.y,
        )
    }
    fn local(&self, world: Point) -> Point {
        let x = world.x - self.entrance.x;
        let y = world.y - self.entrance.y;
        p(
            self.program.dimensions().0 / 2 + x * self.inward.y.abs() + y * self.inward.x.abs(),
            x * self.inward.x + y * self.inward.y,
        )
    }
    fn rectangle(&self, first: Point, last: Point) -> (Point, Point) {
        let a = self.world(first);
        let b = self.world(last);
        (
            p(a.x.min(b.x), a.y.min(b.y)),
            p(a.x.max(b.x) + 1, a.y.max(b.y) + 1),
        )
    }
    pub fn bounds(&self) -> (Point, Point) {
        let (width, depth) = self.program.dimensions();
        self.rectangle(p(0, 0), p(width - 1, depth - 1))
    }
    pub fn contains(&self, point: Point) -> bool {
        let a = self.local(point);
        let (width, depth) = self.program.dimensions();
        (0..width).contains(&a.x) && (0..depth).contains(&a.y)
    }
    /// Non-playable roof mass over the service rooms. No flight reaches it.
    pub fn service_roof_bounds(&self) -> Option<(Point, Point)> {
        (self.program == HallHotelProgram::Dining34).then(|| self.rectangle(p(21, 12), p(26, 17)))
    }
    fn draw(&self, seed: u64) -> u64 {
        sample(
            seed,
            0x4832_5a91_2db8_a8cb,
            self.entrance.x,
            self.entrance.y,
        )
    }
    fn plate(&self, seed: u64, level: i8) -> Plate {
        Plate::new(self.program, self.draw(seed), level)
    }
    pub fn space_at(&self, seed: u64, point: Point, level: i8) -> Option<HallHotelSpace> {
        if !(0..=2).contains(&level) || !self.contains(point) {
            return None;
        }
        let plate = self.plate(seed, level);
        let q = self.local(point);
        if plate.opening(q) {
            None
        } else {
            plate.role(q)
        }
    }
    /// Each pair is ordered inside, outside. The primary street entrance comes first.
    pub fn exterior_doors(&self, _seed: u64) -> Vec<(Point, Point)> {
        let pairs: &[(Point, Point)] = match self.program {
            HallHotelProgram::Compact32 => &[
                (p(15, 0), p(15, -1)),
                (p(14, 27), p(14, 28)),
                (p(0, 6), p(-1, 6)),
                (p(29, 20), p(30, 20)),
            ],
            HallHotelProgram::Dining34 => &[
                (p(24, 0), p(24, -1)),
                (p(25, 0), p(25, -1)),
                (p(24, 19), p(24, 20)),
                (p(0, 9), p(-1, 9)),
                (p(47, 9), p(48, 9)),
            ],
        };
        pairs
            .iter()
            .map(|&(a, b)| (self.world(a), self.world(b)))
            .collect()
    }
    pub fn guest_rooms(&self, seed: u64, level: i8) -> Vec<HotelGuest> {
        if !(0..=2).contains(&level) {
            return Vec::new();
        }
        self.plate(seed, level)
            .bays
            .into_iter()
            .map(|b| b.guest(self, seed, level))
            .collect()
    }
    /// Guest and bathroom anchors carry separate address-based default latches.
    pub fn private_latch(&self, seed: u64, at: StoreyPosition) -> Option<(Point, bool)> {
        if !self.contains(at.point) || !(0..=2).contains(&at.level) {
            return None;
        }
        let q = self.local(at.point);
        let plate = self.plate(seed, at.level);
        plate
            .bays
            .iter()
            .find(|b| q == b.entry() || q == b.bath_door())?;
        let draw = sample(
            seed,
            0xa6a2_eb91_87db_d95c ^ at.level as u64,
            at.point.x,
            at.point.y,
        );
        Some((at.point, draw % 100 < 50))
    }
    /// Physical equipment slots of the grade restaurant kitchen.
    pub fn kitchen_station(&self, point: Point) -> Option<HotelKitchenStation> {
        if self.program != HallHotelProgram::Dining34 {
            return None;
        }
        plate::station(self.local(point))
    }
    pub fn plan(&self, seed: u64) -> BuildingPlan {
        self.plan_with_version(seed, crate::regional::HALL_HOTEL_REGION_GENERATOR_VERSION)
    }

    /// Resolve guest furniture in the same generation as the owning regional property.
    pub fn plan_with_version(&self, seed: u64, version: u32) -> BuildingPlan {
        self.plan_and_laundry(seed, version).0
    }

    pub(crate) fn plan_and_laundry(
        &self,
        seed: u64,
        version: u32,
    ) -> (BuildingPlan, Option<LaundryPlan>) {
        use crate::furnishing::lodging;
        let mut building = self.shell(seed);
        if version >= crate::regional::LODGING_FURNITURE_REGION_GENERATOR_VERSION {
            lodging::fit(
                seed,
                version,
                &mut building,
                match self.program {
                    HallHotelProgram::Dining34 => lodging::Property::DiningHotel,
                    HallHotelProgram::Compact32 => lodging::Property::CompactRoadside,
                },
                |level| self.guest_rooms(seed, level),
            );
        }
        if version >= crate::regional::HOTEL_PUBLIC_FIT_REGION_GENERATOR_VERSION
            && self.program == HallHotelProgram::Dining34
        {
            use lodging::LobbyZone::*;
            let plate = self.plate(seed, 0);
            lodging::fit_public_waiting(seed, &mut building, |point| {
                let q = self.local(point);
                (plate.role(q) == Some(HallHotelSpace::Hall)).then_some(if q.y < 8 {
                    Reception
                } else {
                    Passage
                })
            });
        }
        let laundry = if version >= crate::regional::HOTEL_LAUNDRY_REGION_GENERATOR_VERSION {
            laundry::fit(self, seed, &mut building)
        } else {
            None
        };
        (building, laundry)
    }

    fn shell(&self, seed: u64) -> BuildingPlan {
        assert_eq!(self.inward.x.abs() + self.inward.y.abs(), 1);
        let mut floors = Vec::with_capacity(3);
        let mut stairs = Vec::with_capacity(4);
        for level in 0..3 {
            let plate = self.plate(seed, level);
            if level < 2 {
                for (origin, direction) in plate.lanes() {
                    let at = |n| self.world(add(origin, direction, n));
                    stairs.push(StairFlight {
                        lower: StoreyPosition {
                            level,
                            point: at(0),
                        },
                        upper: StoreyPosition {
                            level: level + 1,
                            point: at(4),
                        },
                        treads: [at(1), at(2), at(3)],
                    });
                }
            }
            floors.push(plate.compile(self, seed));
        }
        let ground = &floors[0];
        BuildingPlan {
            id: self.entrance,
            door: self.entrance,
            kind: BuildingKind::Hotel,
            storeys: 3,
            supply: self.world(match self.program {
                HallHotelProgram::Compact32 => p(3, 25),
                HallHotelProgram::Dining34 => p(11, 17),
            }),
            tiles: ground.cells.iter().map(|c| c.point).collect(),
            room_tiles: ground
                .cells
                .iter()
                .filter_map(|c| match c.kind {
                    FloorCellKind::Room(k) => Some((c.point, k)),
                    _ => None,
                })
                .collect(),
            props: ground.props.clone(),
            dwellings: Vec::new(),
            detached_family: None,
            storefront: None,
            resolved_storeys: Some(Box::new(BuildingStoreys {
                upper_home: Default::default(),
                lodging: Default::default(),
                kitchen_runs: Default::default(),
                domestic_rooms: Default::default(),
                seating: Default::default(),
                id: self.entrance,
                floors,
                stairs,
            })),
        }
    }
}
