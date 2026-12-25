//! Fit domestic groups to signed room cells and retain the original residential fixtures.
mod accent;
mod bath;
mod bath_program;
mod bedroom;
mod bedroom_program;
mod landing;

pub use accent::{BedroomAccent, BedroomAccentRole, BedroomAccentUse, bedroom_accents};
pub use bedroom_program::subdivision::{
    ResidentialSubdivision, ResidentialSubroom, ResidentialSubroomKind, ResidentialSuiteDoor,
};
pub use bedroom_program::{
    BedroomContact, BedroomContactKind, BedroomDecor, BedroomDecorKind, BedroomDecorMount,
    BedroomFinishTier, BedroomLayout, BedroomSize, BedroomStorage, BedroomThreshold, BedroomZone,
    BedroomZoneKind, DomesticBedroomPlan,
};
pub use landing::{
    LandingArt, LandingDisplay, LandingLedge, LandingPropKind, LandingPropSocket, LandingSconce,
};
#[cfg(test)]
mod tests;

use std::collections::{BTreeSet, VecDeque};

pub use bath_program::{
    BathAccess, BathDecoration, BathDecorationKind, BathDecorationSupport, BathFinishTier,
    BathServiceWall, BathThreshold, BathZone, BathZoneKind, DomesticBathPlan,
};

use super::kitchen::room::{Reservations, aperture, backed_by_wall, reachable};
use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, RoomKind,
    regional::{
        DOMESTIC_BATH_PROGRAM_REGION_GENERATOR_VERSION, DOMESTIC_ROOM_REGION_GENERATOR_VERSION,
    },
    sample,
    storeys::{BuildingStoreys, FloorCellKind, FloorEdgeKind, FloorPlan},
};

const DIRECTIONS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
const ROOM: u64 = 0xad9b_278a_9575_638d;
const STYLE: u64 = 0x8157_2871_cddd_a745;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum DomesticRoomVariant {
    BathWash,
    BathShower,
    BathTub,
    BedroomCompact,
    BedroomFurnished,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum DomesticRole {
    Vanity,
    Toilet,
    Tub,
    Shower,
    ShowerScreen,
    Mirror,
    TowelRail,
    PaperHolder,
    Bed,
    Nightstand,
    BedroomPicture,
    BedroomMirror,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DomesticFixture {
    pub role: DomesticRole,
    pub point: Point,
    /// Clockwise quarter turns from north, oriented toward the working side.
    pub facing: u8,
    /// Blocking tiles. A tub stores its two cells in order along the fitted wall.
    pub footprint: Vec<Point>,
    pub working: Vec<Point>,
    pub variant: u8,
    pub reused: bool,
    /// Height above the floor for a wall-mounted fixture. Mounts have no footprint.
    pub mount_height_dm: Option<u8>,
    /// The edge carrying the fixed shower screen, if present.
    pub screen_edge: Option<[Point; 2]>,
}

#[derive(Clone, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DomesticRoom {
    pub anchor: Point,
    pub variant: DomesticRoomVariant,
    pub fixtures: Vec<DomesticFixture>,
    pub bath: Option<DomesticBathPlan>,
    pub bedroom: Option<DomesticBedroomPlan>,
}

impl std::fmt::Debug for DomesticRoom {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut result = f.debug_struct("DomesticRoom");
        result
            .field("anchor", &self.anchor)
            .field("variant", &self.variant)
            .field("fixtures", &self.fixtures);
        if let Some(bath) = &self.bath {
            result.field("bath", bath);
        }
        if let Some(bedroom) = &self.bedroom {
            result.field("bedroom", bedroom);
        }
        result.finish()
    }
}

pub(crate) fn fit(seed: u64, version: u32, building: &mut BuildingPlan) {
    if version < DOMESTIC_ROOM_REGION_GENERATOR_VERSION {
        return;
    }
    let Some(storeys) = building.resolved_storeys.as_deref() else {
        return;
    };
    let room_fits = storeys
        .floors
        .iter()
        .filter(|floor| floor.level >= 0)
        .filter_map(|floor| {
            let rooms = fit_floor(seed, version, building, storeys, floor);
            (!rooms.is_empty()).then_some((floor.level, rooms))
        })
        .collect();
    if let Some(storeys) = building.resolved_storeys.as_deref_mut() {
        storeys.domestic_rooms = room_fits;
    }
}

/// Augment the rest rooms of a completed plan after its structural and stock fits.
pub(crate) fn fit_bedrooms(seed: u64, version: u32, building: &mut BuildingPlan) {
    if version >= crate::regional::DOMESTIC_BEDROOM_PROGRAM_REGION_GENERATOR_VERSION {
        bedroom_program::furnish(seed, version, building);
    }
}

fn fit_floor(
    seed: u64,
    version: u32,
    building: &BuildingPlan,
    storeys: &BuildingStoreys,
    floor: &FloorPlan,
) -> Vec<DomesticRoom> {
    let is_house = building.kind == BuildingKind::House;
    let private_units: Vec<_> = building
        .dwellings
        .iter()
        .filter(|unit| unit.entrance.level == floor.level)
        .map(|unit| {
            (
                unit.entrance.point,
                unit.cells.iter().copied().collect::<BTreeSet<_>>(),
            )
        })
        .collect();
    if !is_house && private_units.is_empty() {
        return Vec::new();
    }
    let mut reservations = Reservations::new(building, storeys, floor);
    let starts = private_units
        .iter()
        .map(|(entrance, _)| *entrance)
        .chain((floor.level == 0).then_some(building.door))
        .chain(storeys.stairs.iter().flat_map(|flight| {
            [flight.lower, flight.upper]
                .into_iter()
                .filter(|at| at.level == floor.level)
                .map(|at| at.point)
        }))
        .collect::<BTreeSet<_>>();
    let public_reach: BTreeSet<_> = starts
        .into_iter()
        .flat_map(|start| reachable(floor, start, &reservations.occupied))
        .collect();
    let mut examined = BTreeSet::new();
    let mut fitted = Vec::new();
    for cell in &floor.cells {
        let FloorCellKind::Room(kind @ (RoomKind::Bath | RoomKind::Rest)) = cell.kind else {
            continue;
        };
        if examined.contains(&cell.point) {
            continue;
        }
        let cells = floor.room_region(cell.point, |_| true);
        examined.extend(cells.iter().copied());
        if !is_house && !private_units.iter().any(|(_, unit)| cells.is_subset(unit)) {
            continue;
        }
        let Some(anchor) = cells.first().copied() else {
            continue;
        };
        let free = cells
            .intersection(&public_reach)
            .filter(|p| !reservations.occupied.contains(p))
            .copied()
            .collect::<BTreeSet<_>>();
        let entries = free
            .iter()
            .copied()
            .filter(|&point| {
                neighbors(point).into_iter().any(|other| {
                    !cells.contains(&other)
                        && public_reach.contains(&other)
                        && floor
                            .edge_between(point, other)
                            .is_none_or(|edge| matches!(edge.kind, FloorEdgeKind::Door { .. }))
                })
            })
            .collect::<BTreeSet<_>>();
        if free.is_empty() {
            continue;
        }
        let room = Room {
            floor,
            building,
            reserved: &reservations,
            cells,
            free,
            entries,
            seed,
        };
        let result = match kind {
            RoomKind::Bath => bath::fit(&room),
            RoomKind::Rest => bedroom::fit(&room),
            _ => None,
        };
        if let Some((variant, fixtures)) = result {
            let bath = if kind == RoomKind::Bath
                && version >= DOMESTIC_BATH_PROGRAM_REGION_GENERATOR_VERSION
            {
                bath_program::fit(&room, anchor, &fixtures)
            } else {
                None
            };
            for fixture in &fixtures {
                reservations
                    .occupied
                    .extend(fixture.footprint.iter().copied());
                reservations
                    .approaches
                    .extend(fixture.working.iter().copied());
            }
            fitted.push(DomesticRoom {
                anchor,
                variant,
                fixtures,
                bath,
                bedroom: None,
            });
        }
    }
    fitted
}

type Group = (DomesticRoomVariant, Vec<DomesticFixture>);

struct Room<'a> {
    floor: &'a FloorPlan,
    building: &'a BuildingPlan,
    reserved: &'a Reservations,
    cells: BTreeSet<Point>,
    free: BTreeSet<Point>,
    entries: BTreeSet<Point>,
    seed: u64,
}

impl Room<'_> {
    fn rank(&self, role: DomesticRole, point: Point, facing: u8) -> u64 {
        sample(
            self.seed ^ u64::from(self.floor.level as u8),
            ROOM ^ (role as u64).rotate_left(21) ^ u64::from(facing),
            point.x,
            point.y,
        )
    }

    fn solid_wall(&self, point: Point, facing: u8) -> bool {
        let wall = step(point, facing + 2);
        if let Some(edge) = self.floor.edge_between(point, wall) {
            return edge.kind == FloorEdgeKind::Wall;
        }
        let direction = DIRECTIONS[usize::from((facing + 2) % 4)];
        backed_by_wall(self.floor, point, direction)
            && !aperture(self.floor, self.seed, self.building, point, direction)
    }

    fn clear_body(&self, point: Point) -> bool {
        self.free.contains(&point)
            && !self.reserved.protects_body(point)
            && !self.entries.contains(&point)
    }

    fn contact(&self, at: Point, point: Point) -> bool {
        self.free.contains(&point) && self.floor.edge_between(at, point).is_none()
    }

    fn fixture(&self, role: DomesticRole, point: Point, facing: u8) -> DomesticFixture {
        let variant = sample(
            self.seed ^ u64::from(self.floor.level as u8),
            STYLE ^ (role as u64).rotate_left(27),
            point.x,
            point.y,
        ) as u8;
        DomesticFixture {
            role,
            point,
            facing,
            footprint: Vec::new(),
            working: Vec::new(),
            variant,
            reused: false,
            mount_height_dm: None,
            screen_edge: None,
        }
    }

    fn one_cell(&self, role: DomesticRole, point: Point, facing: u8) -> Option<DomesticFixture> {
        let working = step(point, facing);
        let reused = role == DomesticRole::Vanity
            && self.floor.props.iter().any(|slot| {
                slot.point == point && slot.role == PropRole::Counter && slot.facing == facing
            });
        if (!reused && !self.clear_body(point))
            || !self.solid_wall(point, facing)
            || !self.contact(point, working)
        {
            return None;
        }
        let mut fixture = self.fixture(role, point, facing);
        fixture.footprint.push(point);
        fixture.working.push(working);
        fixture.reused = reused;
        Some(fixture)
    }

    fn one_cell_candidates(&self, role: DomesticRole) -> Vec<DomesticFixture> {
        let mut candidates: Vec<_> = self
            .cells
            .iter()
            .flat_map(|&p| (0..4).filter_map(move |facing| self.one_cell(role, p, facing)))
            .collect();
        candidates.sort_unstable_by_key(|f| {
            (
                !f.reused,
                self.rank(f.role, f.point, f.facing),
                f.point,
                f.facing,
            )
        });
        candidates
    }

    fn mounted(&self, role: DomesticRole, point: Point, facing: u8, height: u8) -> DomesticFixture {
        let mut fixture = self.fixture(role, point, facing);
        fixture.mount_height_dm = Some(height);
        fixture
    }

    fn spare_mount(
        &self,
        fitting: &[DomesticFixture],
        role: DomesticRole,
        near: Point,
        height: u8,
    ) -> Option<DomesticFixture> {
        self.cells
            .iter()
            .flat_map(|&point| (0..4).map(move |facing| (point, facing)))
            .filter(|&(point, facing)| {
                self.solid_wall(point, facing)
                    && !self.reserved.protects_opening(point)
                    && !fitting
                        .iter()
                        .any(|fixture| fixture.point == point && fixture.facing == facing)
            })
            .min_by_key(|&(point, facing)| {
                (
                    point.x.abs_diff(near.x) + point.y.abs_diff(near.y),
                    self.rank(role, point, facing),
                    point,
                    facing,
                )
            })
            .map(|(point, facing)| self.mounted(role, point, facing, height))
    }

    fn accepts(&self, fixtures: &[&DomesticFixture]) -> bool {
        let mut footprint = BTreeSet::new();
        let mut added = BTreeSet::new();
        for fixture in fixtures {
            for &point in &fixture.footprint {
                if !footprint.insert(point) || !fixture.reused && !self.clear_body(point) {
                    return false;
                }
                if !fixture.reused {
                    added.insert(point);
                }
            }
        }
        if fixtures
            .iter()
            .flat_map(|fixture| &fixture.working)
            .any(|point| !self.free.contains(point) || footprint.contains(point))
        {
            return false;
        }
        let Some(&start) = self
            .entries
            .first()
            .or_else(|| self.free.iter().find(|p| !added.contains(p)))
        else {
            return false;
        };
        let mut found = BTreeSet::from([start]);
        let mut queue = VecDeque::from([start]);
        while let Some(current) = queue.pop_front() {
            for next in neighbors(current) {
                if self.free.contains(&next)
                    && !added.contains(&next)
                    && self.floor.edge_between(current, next).is_none()
                    && found.insert(next)
                {
                    queue.push_back(next);
                }
            }
        }
        found.len() + added.len() == self.free.len()
    }
}

fn step(point: Point, facing: u8) -> Point {
    let (dx, dy) = DIRECTIONS[usize::from(facing % 4)];
    Point::new(point.x + dx, point.y + dy)
}

fn neighbors(at: Point) -> [Point; 4] {
    [0, 1, 2, 3].map(|facing| step(at, facing))
}
