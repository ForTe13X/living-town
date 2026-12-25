//! Mixed-use lodging. The grade lobby leads to a public transfer floor before
//! either enclosed stair can reach a guest hall. Guest identities are local to a
//! storey and do not contribute permanent households to the regional population.
mod escalator;
mod plate;
mod service;
pub use escalator::HotelEscalator;
pub use service::HotelServiceCorridor;

use crate::storeys::{BuildingStoreys, FloorCellKind, StairFlight, StoreyPosition};
use crate::{BuildingKind, BuildingPlan, Point, RoomKind, sample};
use plate::{DEPTH, Plate, WIDTH};

const SHAPE: u64 = 0xcd4a_87e3_236f_1250;
const LOCK: u64 = 0x5a1d_128c_f42b_295a;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HotelSite {
    /// Regional generator version that owns this building and its saved addresses.
    pub version: u32,
    /// Interior anchor of the principal lobby entrance, midway along the frontage.
    pub entrance: Point,
    /// Cardinal vector from the street into the lobby.
    pub inward: Point,
}

/// Width allocated to individual bays across an entire stack. All three
/// programs retain the mixed-use base and its two-stage circulation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HotelProgram {
    Grand,
    BroadSuites,
    CornerWings,
}
impl HotelProgram {
    fn from_draw(draw: u64) -> Self {
        match draw >> 62 {
            0 => Self::BroadSuites,
            1 => Self::CornerWings,
            _ => Self::Grand,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HotelSpace {
    Lobby,
    Bar,
    Dining,
    Kitchen,
    Staff,
    Storage,
    Transfer,
    Hall,
    Stairwell,
    Lounge,
    Guest {
        index: u8,
    },
    Bath {
        index: u8,
    },
    Terrace,
    /// Supported exterior component reached only from its own guest room.
    Balcony {
        index: u8,
    },
}

impl HotelSpace {
    pub fn room_kind(self) -> RoomKind {
        match self {
            Self::Lobby | Self::Dining | Self::Lounge => RoomKind::Meeting,
            Self::Bar => RoomKind::Retail,
            Self::Kitchen => RoomKind::Kitchen,
            Self::Staff => RoomKind::Staff,
            Self::Storage => RoomKind::Storage,
            Self::Transfer
            | Self::Hall
            | Self::Stairwell
            | Self::Terrace
            | Self::Balcony { .. } => RoomKind::Circulation,
            Self::Guest { .. } => RoomKind::Rest,
            Self::Bath { .. } => RoomKind::Bath,
        }
    }
}

/// Equipment occupying an actual counter slot in the restaurant kitchen.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HotelKitchenStation {
    Prep,
    Sink,
    Range,
    Fridge,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HotelGuest {
    pub level: i8,
    pub index: u8,
    pub entrance: Point,
    /// Hall-side square adjacent to the interior entrance anchor.
    pub outside: Point,
    pub bath_door: Point,
    pub bath_approach: Point,
    pub furnishing: u8,
    /// Additional door in the three-threshold program, inside square first.
    pub terrace_door: Option<(Point, Point)>,
}

#[derive(Debug)]
pub(crate) struct ResolvedHotel {
    pub plan: BuildingPlan,
    pub service_corridor: Option<HotelServiceCorridor>,
    pub escalator: Option<HotelEscalator>,
}

impl HotelSite {
    fn world(&self, p: Point) -> Point {
        let along = Point::new(self.inward.y.abs(), self.inward.x.abs());
        Point::new(
            self.entrance.x + (p.x - WIDTH / 2) * along.x + p.y * self.inward.x,
            self.entrance.y + (p.x - WIDTH / 2) * along.y + p.y * self.inward.y,
        )
    }
    fn local(&self, p: Point) -> Point {
        let x = p.x - self.entrance.x;
        let y = p.y - self.entrance.y;
        Point::new(
            WIDTH / 2 + x * self.inward.y.abs() + y * self.inward.x.abs(),
            x * self.inward.x + y * self.inward.y,
        )
    }
    fn draw(&self, seed: u64) -> u64 {
        sample(seed, SHAPE, self.entrance.x, self.entrance.y)
    }

    pub fn kitchen_station(&self, point: Point) -> Option<HotelKitchenStation> {
        if self.version < crate::regional::HOTEL_INTERIOR_REGION_GENERATOR_VERSION {
            return None;
        }
        let at = self.local(point);
        match (at.x, at.y) {
            (58 | 60 | 67, 22) => Some(HotelKitchenStation::Prep),
            (58..=60, 24) => Some(HotelKitchenStation::Fridge),
            (57 | 58, 20) => Some(HotelKitchenStation::Sink),
            (68 | 69, 20) => Some(HotelKitchenStation::Range),
            (59, 22) => Some(HotelKitchenStation::Sink),
            (65 | 66, 22) => Some(HotelKitchenStation::Range),
            _ => None,
        }
    }

    pub fn program(&self, seed: u64) -> HotelProgram {
        HotelProgram::from_draw(self.draw(seed))
    }

    /// Half-open rectangular siting reservation. Recesses and upper terraces
    /// have per-storey ownership; use space_at or the resolved floor for those.
    pub fn bounds(&self) -> (Point, Point) {
        let a = self.world(Point::new(0, 0));
        let b = self.world(Point::new(WIDTH - 1, DEPTH - 1));
        (
            Point::new(a.x.min(b.x), a.y.min(b.y)),
            Point::new(a.x.max(b.x) + 1, a.y.max(b.y) + 1),
        )
    }
    pub fn contains(&self, p: Point) -> bool {
        let (a, b) = self.bounds();
        (a.x..b.x).contains(&p.x) && (a.y..b.y).contains(&p.y)
    }
    pub fn space_at(&self, seed: u64, point: Point, level: i8) -> Option<HotelSpace> {
        if !self.contains(point) || !(0..=7).contains(&level) {
            return None;
        }
        let p = self.local(point);
        let plate = Plate::new(self.draw(seed), level, self.version);
        if plate.opening(p) {
            None
        } else {
            plate.space(p)
        }
    }
    /// Guest/bath pairs with a single public entry and a single bath door.
    /// The grand program has 97 of these across five guest floors.
    pub fn guest_rooms(&self, seed: u64, level: i8) -> Vec<HotelGuest> {
        self.rooms(seed, level, false)
    }
    /// Additional guest rooms with another door opening to a terrace.
    pub fn terrace_rooms(&self, seed: u64, level: i8) -> Vec<HotelGuest> {
        self.rooms(seed, level, true)
    }
    fn rooms(&self, seed: u64, level: i8, terrace: bool) -> Vec<HotelGuest> {
        if !(2..=6).contains(&level) {
            return Vec::new();
        }
        let plate = Plate::new(self.draw(seed), level, self.version);
        plate
            .bays()
            .filter(|b| b.active && b.terrace == terrace)
            .map(|b| b.guest(self, seed, level))
            .collect()
    }
    /// Each pair is ordered from the stair side to the public hall side.
    pub fn public_gates(&self, seed: u64, level: i8) -> Vec<(Point, Point)> {
        Plate::new(self.draw(seed), level, self.version)
            .gates()
            .into_iter()
            .map(|(a, b)| (self.world(a), self.world(b)))
            .collect()
    }
    /// Returns the private side and default latch for a guest entry or an
    /// attached bath or the guest-side anchor of a balcony door. Testing the
    /// address never constructs a whole BuildingPlan.
    pub fn private_latch(&self, seed: u64, at: StoreyPosition) -> Option<(Point, bool)> {
        if !(2..=6).contains(&at.level) || !self.contains(at.point) {
            return None;
        }
        let p = self.local(at.point);
        let plate = Plate::new(self.draw(seed), at.level, self.version);
        let bay = plate.bay_at(p)?;
        if !bay.active {
            return None;
        }
        let g = bay.guest(self, seed, at.level);
        if at.point != g.entrance
            && at.point != g.bath_door
            && !g.terrace_door.is_some_and(|(inside, _)| inside == at.point)
        {
            return None;
        }
        let draw = sample(seed, LOCK ^ (at.level as u64), at.point.x, at.point.y);
        Some((at.point, draw % 100 < 50))
    }

    pub fn plan(&self, seed: u64) -> BuildingPlan {
        self.plan_with_version(seed, self.version)
    }

    /// Resolve guest furniture in the same generation as the owning regional property.
    pub fn plan_with_version(&self, seed: u64, version: u32) -> BuildingPlan {
        self.resolve(seed, version).plan
    }

    pub(crate) fn resolve(&self, seed: u64, version: u32) -> ResolvedHotel {
        use crate::furnishing::lodging;
        let mut building = self.shell(seed);
        if version >= crate::regional::LODGING_FURNITURE_REGION_GENERATOR_VERSION {
            lodging::fit(
                seed,
                version,
                &mut building,
                lodging::Property::MixedHotel,
                |level| {
                    self.guest_rooms(seed, level)
                        .into_iter()
                        .chain(self.terrace_rooms(seed, level))
                        .collect()
                },
            );
        }
        let service_corridor = (version
            >= crate::regional::HOTEL_SERVICE_CORRIDOR_REGION_GENERATOR_VERSION)
            .then(|| service::fit(*self, &mut building))
            .flatten();
        if version >= crate::regional::HOTEL_PUBLIC_FIT_REGION_GENERATOR_VERSION {
            use lodging::LobbyZone::*;
            let plate = Plate::new(self.draw(seed), 0, self.version);
            lodging::fit_public_waiting(seed, &mut building, |point| {
                if service_corridor.as_ref().is_some_and(|c| c.contains(point)) {
                    return None;
                }
                match plate.space(self.local(point)) {
                    Some(HotelSpace::Lobby) => Some(Reception),
                    Some(HotelSpace::Lounge) => Some(Waiting),
                    Some(HotelSpace::Transfer | HotelSpace::Hall | HotelSpace::Stairwell) => {
                        Some(Passage)
                    }
                    _ => None,
                }
            });
        }
        let escalator = (version >= crate::regional::HOTEL_ESCALATOR_REGION_GENERATOR_VERSION)
            .then(|| escalator::fit(*self, seed, &mut building))
            .flatten();
        ResolvedHotel {
            plan: building,
            service_corridor,
            escalator,
        }
    }

    fn shell(&self, seed: u64) -> BuildingPlan {
        assert!(matches!(
            (self.inward.x, self.inward.y),
            (1, 0) | (-1, 0) | (0, 1) | (0, -1)
        ));
        let draw = self.draw(seed);
        let mut floors = Vec::with_capacity(8);
        let mut stairs = Vec::new();
        for level in 0..=7 {
            let plate = Plate::new(draw, level, self.version);
            for (start, step) in plate.departures() {
                let at = |n| self.world(Point::new(start.x, start.y + step * n));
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
            floors.push(plate.compile(self, seed));
        }
        let ground = &floors[0];
        BuildingPlan {
            id: self.entrance,
            door: self.entrance,
            kind: BuildingKind::Hotel,
            storeys: floors.len() as u8,
            supply: self.world(Point::new(10, 30)),
            tiles: ground.cells.iter().map(|c| c.point).collect(),
            room_tiles: ground
                .cells
                .iter()
                .filter_map(|c| match c.kind {
                    FloorCellKind::Room(kind) => Some((c.point, kind)),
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
