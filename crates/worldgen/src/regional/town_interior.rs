//! Fitted town interiors. One plan owns usable points, their physical fittings,
//! rooms, door openings and the paths between them. Built on demand by the
//! regional access cache, never as part of the all-town ownership raster.
use super::{
    NonGridBuilding, NonGridBuildingRole, NonGridFixtureAnchor, NonGridFixtureKind,
    NonGridInteriorFixtures,
};
use crate::{Point, RoomKind, geom::facing_between};
use serde::{Deserialize, Serialize};

mod circulation;
mod entrance;
pub use entrance::{Aperture, TownEntrance};
pub mod envelope;
mod furnishing;
mod geometry;
mod program;
mod rooms;
#[cfg(test)]
mod tests;

use circulation::{Circulation, Plate};
pub use geometry::FloorRect;
use geometry::{dist2, local_point, oriented_size, rotate};
use program::Program;

type Local = [i32; 2];
pub const WALK_CLEARANCE_MM: i32 = 240;
pub const OUTER_WALL_MM: i32 = 180;
const PARTITION_MM: i32 = 128;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TownRoom {
    pub kind: RoomKind,
    pub bounds: FloorRect,
    /// A small home can wrap around its separately enclosed washroom.
    pub cutout: Option<FloorRect>,
}

impl TownRoom {
    pub fn contains(self, p: Local) -> bool {
        self.bounds.contains(p) && self.cutout.is_none_or(|r| !r.contains(p))
    }
    pub fn encloses(self, r: FloorRect) -> bool {
        self.bounds.encloses(r) && self.cutout.is_none_or(|c| !c.intersects(r))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RoomOpening {
    /// Index of the room served from the common hall (room 0).
    pub room: usize,
    pub gap: FloorRect,
    pub inside: Point,
    pub outside: Point,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StairCore {
    pub bounds: FloorRect,
    pub quarter_turns: u8,
    pub spiral: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FixturePlacement {
    pub kind: NonGridFixtureKind,
    pub point: Point,
    pub bounds: FloorRect,
    pub room: usize,
    /// Positive rotations about Y from the local model (+Z faces its user).
    pub quarter_turns: u8,
    pub compact: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TownFloor {
    pub rooms: Vec<TownRoom>,
    pub openings: Vec<RoomOpening>,
    pub partitions: Vec<FloorRect>,
    pub core: Option<StairCore>,
    pub fixtures: Vec<FixturePlacement>,
    /// Cardinal edge bits in the shell's sorted interior_tiles order. Zero
    /// means occupied, too tight, or disconnected from the landing.
    exits: Vec<u8>,
}

impl NonGridBuildingRole {
    /// The street business occupies the ground floor. Its opening hours,
    /// service prompts and lighting do not govern the apartments upstairs.
    pub const fn use_on_floor(self, level: i8) -> Self {
        match self {
            Self::GroceryShop | Self::DinerCafe | Self::BarLounge if level > 0 => {
                Self::ApartmentBlock
            }
            _ => self,
        }
    }
}

impl NonGridBuilding {
    /// Rotate before rounding, even far from the world origin.
    pub fn interior_point_mm(&self, point: Point) -> [i32; 2] {
        local_point(self, point)
    }
}

impl TownFloor {
    pub fn room_at(&self, local_mm: [i32; 2]) -> Option<&TownRoom> {
        self.rooms.iter().find(|room| room.contains(local_mm))
    }
    fn open(hall: RoomKind, bounds: FloorRect, core: Option<StairCore>) -> Self {
        Self {
            rooms: vec![TownRoom {
                kind: hall,
                bounds,
                cutout: None,
            }],
            openings: vec![],
            partitions: vec![],
            core,
            fixtures: vec![],
            exits: vec![],
        }
    }

    pub fn fitting_at(&self, p: Point) -> Option<&FixturePlacement> {
        self.fixtures.iter().find(|f| f.point == p)
    }

    pub fn obstacles(&self) -> impl Iterator<Item = FloorRect> + '_ {
        self.partitions
            .iter()
            .copied()
            .chain(self.core.map(|s| s.bounds))
            .chain(self.fixtures.iter().map(|f| f.bounds))
    }
}

impl NonGridInteriorFixtures {
    /// The repeated upper plate has its own layout, uses and access graph.
    pub fn floor(&self, level: i8) -> Option<&TownFloor> {
        if level < 0 || level as u8 >= self.storey_count {
            return None;
        }
        self.floors.get(usize::from(level > 0))
    }

    fn exits_at(&self, floor: &TownFloor, p: Point) -> u8 {
        self.interior_tiles
            .binary_search_by_key(&(p.y, p.x), |q| (q.y, q.x))
            .ok()
            .and_then(|i| floor.exits.get(i))
            .copied()
            .unwrap_or(0)
    }

    pub fn walkable(&self, level: i8, p: Point) -> bool {
        self.floor(level).is_some_and(|floor| {
            (level == 0 && p == self.door) || p == self.entry || self.exits_at(floor, p) != 0
        })
    }

    pub fn allows_step(&self, level: i8, from: Point, to: Point) -> bool {
        let Some(floor) = self.floor(level) else {
            return false;
        };
        let Some(dir) = facing_between(from, to) else {
            return false;
        };
        if from == self.door || to == self.door {
            return level == 0 && (from == self.entry || to == self.entry);
        }
        self.exits_at(floor, from) & (1 << dir) != 0
    }

    pub fn reachable_tiles(&self, level: i8) -> impl Iterator<Item = Point> + '_ {
        self.floor(level).into_iter().flat_map(move |floor| {
            self.interior_tiles
                .iter()
                .zip(&floor.exits)
                .filter_map(|(&p, &bits)| (bits != 0 || p == self.entry).then_some(p))
        })
    }
}

pub(super) fn fit(b: NonGridBuilding, fx: &mut NonGridInteriorFixtures) {
    let plate = Plate::survey(&b, &fx.interior_tiles, fx.entry, fx.stair_tile);
    let programs = (0..fx.storey_count.min(2))
        .map(|t| Program::new(&b, t > 0, plate.shell))
        .collect::<Vec<_>>();
    // A single shaft must serve every floor. Try alternative orientations
    // only when the preferred core compromises a room or a requested use.
    let mut stairs = rooms::stair_options(&plate);
    let mut core = plate.stair.and_then(|_| stairs.next());
    let mut best = i32::MAX;
    for attempt in 0..12 {
        let mut cost = 0;
        let plans = programs
            .iter()
            .map(|program| {
                let (floor, penalty) = furnishing::fit(&plate, core, fx.role, program);
                cost += penalty;
                floor
            })
            .collect();
        if cost < best {
            best = cost;
            fx.floors = plans;
        }
        if core.is_none() || best < 50 || (attempt >= 2 && best < 320) {
            break;
        }
        core = stairs.next();
        if core.is_none() {
            break;
        }
    }
    for level in 0..fx.storey_count {
        let floor = &fx.floors[usize::from(level > 0)];
        for f in &floor.fixtures {
            let [x, z] = f.bounds.center();
            let [px, pz] = local_point(&b, f.point);
            let (s, c) = b.obb.angle_rad.sin_cos();
            let (dx, dz) = (f64::from(x - px), f64::from(z - pz));
            let (u, v) = (dx * c - dz * s, dx * s + dz * c);
            let facing = if u.abs() > v.abs() {
                if u > 0. { 1 } else { 3 }
            } else if v > 0. {
                2
            } else {
                0
            };
            let a = NonGridFixtureAnchor {
                kind: f.kind,
                point: f.point,
                level: level as i8,
                facing,
            };
            fx.anchors.push(a);
            use NonGridFixtureKind::*;
            match f.kind {
                Bed => &mut fx.beds,
                Toilet => &mut fx.toilets,
                Vanity => &mut fx.vanities,
                Shower => &mut fx.showers,
                Stove | Fridge => &mut fx.kitchens,
                DiningSeat => &mut fx.dining_seats,
                Workstation => &mut fx.workstations,
                RetailShelf => &mut fx.retail_shelves,
                EntertainmentSeat | ArcadeCabinet | BookshopShelf | StageSeat => {
                    &mut fx.entertainment_seats
                }
            }
            .push(a);
        }
    }
}
