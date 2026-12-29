//! Fitted town interiors. One plan owns usable points, their physical fittings,
//! rooms, door openings and the paths between them. Built on demand by the
//! regional access cache, never as part of the all-town ownership raster.
use super::{
    NonGridBuilding, NonGridBuildingRole, NonGridFixtureAnchor, NonGridFixtureKind,
    NonGridInteriorFixtures,
};
use crate::{Point, RoomKind, geom::facing_between};
use serde::{Deserialize, Serialize};

mod auditorium;
pub use auditorium::{Auditorium, Screen, SeatView};
mod circulation;
mod departments;
pub use departments::TownDepartment;
mod entrance;
pub use entrance::{Aperture, TownEntrance};
pub mod envelope;
mod fitting;
mod furnishing;
mod geometry;
mod guest;
pub use guest::TownSuite;
mod massing;
mod wings;
pub use massing::{BuildingBand, FloorPlate, TownStructure, WallRun};
mod program;
mod rooms;
mod working_side;
pub use working_side::WorkingSide;
mod workshop;
pub use workshop::BenchUse;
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
    /// Parts of the common room assigned to enclosed rooms.
    /// Each cut includes the partition and its doorway.
    #[serde(default)]
    cutouts: [Option<FloorRect>; 4],
}

impl TownRoom {
    pub fn cutouts(&self) -> impl Iterator<Item = FloorRect> + '_ {
        self.cutouts.iter().flatten().copied()
    }
    pub fn area_mm2(&self) -> i64 {
        self.bounds.area_mm2() - self.cutouts().map(|r| r.area_mm2()).sum::<i64>()
    }
    pub fn contains(&self, p: Local) -> bool {
        self.bounds.contains(p) && self.cutouts().all(|r| !r.contains(p))
    }
    pub fn encloses(&self, r: FloorRect) -> bool {
        self.bounds.encloses(r) && self.cutouts().all(|c| !c.intersects(r))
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
    /// First level using this exact outline, brief and set of fixtures.
    pub start_level: u8,
    pub plate: FloorPlate,
    pub rooms: Vec<TownRoom>,
    pub openings: Vec<RoomOpening>,
    pub partitions: Vec<FloorRect>,
    pub core: Option<StairCore>,
    pub fixtures: Vec<FixturePlacement>,
    /// Shared by every actual storey using this template. Reservations,
    /// tickets and power are live state, separate from the sightline plan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auditorium: Option<Box<Auditorium>>,
    /// Only industrial templates have a materials handling plan.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    benches: Vec<(Point, BenchUse)>,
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
    fn open(p: &Plate, hall: RoomKind, bounds: FloorRect, core: Option<StairCore>) -> Self {
        Self {
            start_level: p.level,
            plate: p.outline,
            rooms: vec![TownRoom {
                kind: hall,
                bounds,
                cutouts: [None; 4],
            }],
            openings: vec![],
            partitions: vec![],
            core,
            fixtures: vec![],
            auditorium: None,
            benches: vec![],
            exits: vec![],
        }
    }

    pub fn fitting_at(&self, p: Point) -> Option<&FixturePlacement> {
        self.fixtures.iter().find(|f| f.point == p)
    }

    pub fn screen_at(&self, seat: Point) -> Option<Screen> {
        self.auditorium.as_ref()?.screen_at(seat)
    }

    /// A chair without a clear view remains a resting place. It can
    /// neither sell admission nor count as a seat for a performance.
    pub fn fitting_department(
        &self,
        role: NonGridBuildingRole,
        fitting: &FixturePlacement,
    ) -> Option<TownDepartment> {
        let department = self.department(role, fitting.room)?;
        if department == TownDepartment::Workshop && fitting.kind == NonGridFixtureKind::Workstation
        {
            match self.bench_use(fitting.point) {
                Some(BenchUse::Intake) => return Some(TownDepartment::Receiving),
                Some(BenchUse::Packing) => return Some(TownDepartment::Dispatch),
                _ => {}
            }
        }
        if department == TownDepartment::Auditorium
            && fitting.kind == NonGridFixtureKind::StageSeat
            && self.screen_at(fitting.point).is_none()
        {
            return Some(TownDepartment::Foyer);
        }
        Some(department)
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
    /// Only identical upper storeys share a fitted template.
    pub fn floor(&self, level: i8) -> Option<&TownFloor> {
        if level < 0 || level as u8 >= self.storey_count {
            return None;
        }
        self.floors
            .iter()
            .rev()
            .find(|f| f.start_level <= level as u8)
    }

    fn exits_at(&self, floor: &TownFloor, p: Point) -> u8 {
        self.interior_tiles
            .binary_search_by_key(&(p.y, p.x), |q| (q.y, q.x))
            .ok()
            .and_then(|i| floor.exits.get(i))
            .copied()
            .unwrap_or(0)
    }

    /// Origin of the navigable component on this floor.
    pub fn landing(&self, level: i8) -> Point {
        if level == 0 {
            self.entry
        } else {
            self.stair_tile
        }
    }

    pub fn walkable(&self, level: i8, p: Point) -> bool {
        self.floor(level).is_some_and(|floor| {
            (level == 0 && p == self.door)
                || p == self.landing(level)
                || self.exits_at(floor, p) != 0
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
                .filter_map(move |(&p, &bits)| (bits != 0 || p == self.landing(level)).then_some(p))
        })
    }
}

pub(super) fn fit(b: NonGridBuilding, fx: &mut NonGridInteriorFixtures) {
    fitting::fit(b, fx);
}
