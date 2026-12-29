//! Interior floor and stair plans derived from individual building footprints.

pub mod roof_service;
mod topology;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind};
use topology::{cardinal, flood_fill};

pub use topology::{
    RoomConnection, RoomConnectionKind, RoomNode, RoomNodeKind, RoomTopology, SpatialEdge,
    SpatialEdgeKind, SpatialGraph, SpatialZone,
};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct StoreyPosition {
    pub point: Point,
    pub level: i8,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DwellingPlan {
    pub entrance: StoreyPosition,
    /// Sorted private room cells on the entrance level, excluding the threshold.
    pub cells: Vec<Point>,
}

/// Fine-grained vertical sub-deck datum mapping cleanly onto `FloorPlan.level: i8`.
/// Enables vertically overlapping split-plinths, box-in-box roofs, sunken cooling courts,
/// and subterranean cellars over identical `(x, y)` coordinates without colliding.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[repr(i8)]
pub enum SubDeckLayer {
    /// `-2.20 m` subterranean root cellar / cold larder / rainwater vault.
    Cellar = -2,
    /// `-0.55 m` sunken courtyard / cooling cistern / listening pit.
    Sunken = -1,
    /// `0.00 m` step-free main entry datum.
    Ground = 0,
    /// `+1.05 m` split-plinth raised deck (under-plinth storage or pull-out bay underneath).
    Plinth = 1,
    /// `+2.15 m` sleeping loft atop acoustic booth, masonry oven flue, or workshop gantry.
    Mezzanine = 2,
    /// `+3.20 m` full second architectural storey.
    Upper = 4,
}

pub const MIN_STANDING_HEADROOM_M: f32 = 2.05;
pub const MIN_LOFT_SLEEP_HEADROOM_M: f32 = 1.15;
pub const MIN_UNDERPLINTH_STORAGE_M: f32 = 0.90;

impl SubDeckLayer {
    pub const fn level(self) -> i8 {
        self as i8
    }

    pub const fn elevation_m(self) -> f32 {
        match self {
            Self::Cellar => -2.20,
            Self::Sunken => -0.55,
            Self::Ground => 0.00,
            Self::Plinth => 1.05,
            Self::Mezzanine => 2.15,
            Self::Upper => 3.20,
        }
    }

    pub const fn from_level(level: i8) -> Option<Self> {
        match level {
            -2 => Some(Self::Cellar),
            -1 => Some(Self::Sunken),
            0 => Some(Self::Ground),
            1 => Some(Self::Plinth),
            2 => Some(Self::Mezzanine),
            4 => Some(Self::Upper),
            _ => None,
        }
    }
}

/// Non-stair vertical access portal connecting sub-deck layers (`Ladder`, `TrapdoorHatch`, `PlinthStep`).
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub enum VerticalPortalKind {
    Ladder,
    TrapdoorHatch,
    PlinthStep,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub struct VerticalPortal {
    pub from: StoreyPosition,
    pub to: StoreyPosition,
    pub kind: VerticalPortalKind,
    pub bidirectional: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct StairFlight {
    pub lower: StoreyPosition,
    pub upper: StoreyPosition,
    /// Treads ordered from the lower landing toward the upper landing.
    pub treads: [Point; 3],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum FloorCellKind {
    Room(RoomKind),
    Wall,
    Door,
    Opening,
}

impl FloorCellKind {
    /// Structural walkability. The simulation applies door state separately.
    pub const fn walkable(self) -> bool {
        matches!(self, Self::Room(_) | Self::Door)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FloorCell {
    pub point: Point,
    pub kind: FloorCellKind,
}

/// An architectural boundary on the common edge of two cardinal neighbors.
#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum FloorEdgeKind {
    Wall,
    Window,
    Door { anchor: Point },
}

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub struct FloorEdge {
    pub a: Point,
    pub b: Point,
    pub kind: FloorEdgeKind,
}

impl FloorEdge {
    pub(crate) fn new(from: Point, to: Point, kind: FloorEdgeKind) -> Self {
        debug_assert_eq!(from.x.abs_diff(to.x) + from.y.abs_diff(to.y), 1);
        Self {
            a: from.min(to),
            b: from.max(to),
            kind,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StructuralGrid {
    pub origin: Point,
    pub bay_x: i32,
    pub bay_y: i32,
    pub columns: Vec<Point>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum RiserKind {
    PlumbingWetWall,
    HvacShaft,
    ElectricalChase,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RiserCore {
    pub point: Point,
    pub kind: RiserKind,
    pub min_level: i8,
    pub max_level: i8,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FloorPlan {
    /// Sorted by canonical endpoints. Legacy plans represent partitions using cells.
    pub edges: Vec<FloorEdge>,
    pub level: i8,
    /// One cell per horizontal footprint coordinate, ordered by `Point`.
    pub cells: Vec<FloorCell>,
    pub props: Vec<PropSlot>,
}

impl FloorPlan {
    pub fn edge_between(&self, from: Point, to: Point) -> Option<&FloorEdge> {
        let key = (from.min(to), from.max(to));
        self.edges
            .binary_search_by_key(&key, |e| (e.a, e.b))
            .ok()
            .map(|i| &self.edges[i])
    }
    pub fn cell(&self, point: Point) -> Option<FloorCellKind> {
        self.cells
            .binary_search_by_key(&point, |cell| cell.point)
            .ok()
            .map(|index| self.cells[index].kind)
    }

    /// True when the floor uses thin `FloorEdge` partitions with zero legacy `FloorCellKind::Wall` cells.
    pub fn is_thin_edge_only(&self) -> bool {
        !self.cells.iter().any(|c| c.kind == FloorCellKind::Wall)
    }

    /// Convert any legacy `FloorCellKind::Wall` cells into thin `FloorEdgeKind::Wall` boundaries.
    pub fn to_thin_edges(&self) -> Self {
        if self.is_thin_edge_only() {
            return self.clone();
        }
        let mut edges = self.edges.clone();
        let mut edge_set: BTreeSet<(Point, Point)> = edges.iter().map(|e| (e.a, e.b)).collect();

        let mut new_cells = Vec::with_capacity(self.cells.len());
        for &cell in &self.cells {
            if cell.kind != FloorCellKind::Wall {
                new_cells.push(cell);
                continue;
            }
            let mut neighbor_room = None;
            for next in cardinal(cell.point) {
                if let Some(nk) = self.cell(next)
                    && nk != FloorCellKind::Wall
                {
                    let key = (cell.point.min(next), cell.point.max(next));
                    if edge_set.insert(key) {
                        edges.push(FloorEdge::new(cell.point, next, FloorEdgeKind::Wall));
                    }
                    if neighbor_room.is_none()
                        && let FloorCellKind::Room(r) = nk
                    {
                        neighbor_room = Some(r);
                    }
                }
            }
            new_cells.push(FloorCell {
                point: cell.point,
                kind: FloorCellKind::Room(neighbor_room.unwrap_or(RoomKind::Circulation)),
            });
        }
        edges.sort_unstable();
        new_cells.sort_unstable_by_key(|c| c.point);
        Self {
            edges,
            level: self.level,
            cells: new_cells,
            props: self.props.clone(),
        }
    }

    /// Exact structural signature under translation, quarter turns, and reflection.
    /// Room use and furnishings are excluded. Edge-based partitions use doubled
    /// coordinates: cells lie on centers and each boundary on its midpoint.
    /// Codes 0-3 are room, wall cell, door cell, and opening; codes 4-6 are
    /// wall edge, window edge, and door edge. Cell-only signatures retain their scale.
    pub fn canonical_cells(&self, include_partitions: bool) -> Vec<(u32, u32, u8)> {
        if self.cells.is_empty() {
            return Vec::new();
        }
        let with_edges = include_partitions && !self.edges.is_empty();
        let scale = if with_edges { 2 } else { 1 };
        let mut elements: Vec<_> = self
            .cells
            .iter()
            .map(|cell| {
                let role = match cell.kind {
                    FloorCellKind::Room(_) => 0,
                    FloorCellKind::Wall => 1,
                    FloorCellKind::Door => 2,
                    FloorCellKind::Opening => 3,
                };
                (
                    i64::from(cell.point.x) * scale,
                    i64::from(cell.point.y) * scale,
                    if include_partitions { role } else { 0 },
                )
            })
            .collect();
        if with_edges {
            elements.extend(self.edges.iter().map(|edge| {
                let role = match edge.kind {
                    FloorEdgeKind::Wall => 4,
                    FloorEdgeKind::Window => 5,
                    FloorEdgeKind::Door { .. } => 6,
                };
                (
                    i64::from(edge.a.x) + i64::from(edge.b.x),
                    i64::from(edge.a.y) + i64::from(edge.b.y),
                    role,
                )
            }));
        }
        (0..8)
            .map(|transform| {
                let mut min = (i64::MAX, i64::MAX);
                let transformed: Vec<_> = elements
                    .iter()
                    .map(|&(mut x, mut y, role)| {
                        if transform & 1 != 0 {
                            std::mem::swap(&mut x, &mut y);
                        }
                        if transform & 2 != 0 {
                            x = -x;
                        }
                        if transform & 4 != 0 {
                            y = -y;
                        }
                        min = (min.0.min(x), min.1.min(y));
                        (x, y, role)
                    })
                    .collect();
                let mut normalized: Vec<_> = transformed
                    .into_iter()
                    .map(|(x, y, role)| ((x - min.0) as u32, (y - min.1) as u32, role))
                    .collect();
                normalized.sort_unstable();
                normalized
            })
            .min()
            .unwrap_or_default()
    }
}

#[derive(Clone, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BuildingStoreys {
    pub upper_home: BTreeMap<i8, Vec<crate::furnishing::upper_home::UpperRoom>>,
    pub lodging: BTreeMap<i8, Vec<crate::furnishing::lodging::GuestRoom>>,
    pub kitchen_runs: BTreeMap<i8, Vec<crate::furnishing::kitchen::KitchenRun>>,
    pub domestic_rooms: BTreeMap<i8, Vec<crate::furnishing::domestic::DomesticRoom>>,
    /// Fitted domestic groups by storey, indexed independently of cabinet presence.
    pub seating: std::collections::BTreeMap<i8, Vec<crate::furnishing::seating::SeatingGroup>>,
    pub id: Point,
    pub floors: Vec<FloorPlan>,
    pub stairs: Vec<StairFlight>,
}

impl std::fmt::Debug for BuildingStoreys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Archived structural fingerprints include this representation.
        let mut result = f.debug_struct("BuildingStoreys");
        result
            .field("id", &self.id)
            .field("floors", &self.floors)
            .field("stairs", &self.stairs);
        if !self.upper_home.is_empty() {
            result.field("upper_home", &self.upper_home);
        }
        if !self.seating.is_empty() {
            result.field("seating", &self.seating);
        }
        if !self.lodging.is_empty() {
            result.field("lodging", &self.lodging);
        }
        if !self.kitchen_runs.is_empty() {
            result.field("kitchen_runs", &self.kitchen_runs);
        }
        if !self.domestic_rooms.is_empty() {
            result.field("domestic_rooms", &self.domestic_rooms);
        }
        result.finish()
    }
}

/// Structural access shared by floor fitting and movement. Furniture
/// may change between candidates, so callers supply occupied cells.
#[derive(Clone, Copy)]
pub(crate) struct Passages<'a> {
    pub floor: &'a FloorPlan,
    stairs: &'a [StairFlight],
}

impl FloorPlan {
    pub(crate) fn passages<'a>(&'a self, stairs: &'a [StairFlight]) -> Passages<'a> {
        Passages {
            floor: self,
            stairs,
        }
    }
}

impl Passages<'_> {
    fn guarded(self, from: Point, to: Point) -> bool {
        let dx = to.x - from.x;
        let dy = to.y - from.y;
        self.stairs.iter().any(|flight| {
            if flight.lower.level != self.floor.level
                || !(flight.treads.contains(&from) || flight.treads.contains(&to))
            {
                return false;
            }
            let ax = (flight.treads[0].x - flight.lower.point.x).signum();
            let ay = (flight.treads[0].y - flight.lower.point.y).signum();
            dx * ay - dy * ax != 0
        })
    }

    pub(crate) fn connected(self, from: Point, to: Point) -> bool {
        from.x.abs_diff(to.x).saturating_add(from.y.abs_diff(to.y)) == 1
            && match self.floor.edge_between(from, to) {
                Some(e) => matches!(e.kind, FloorEdgeKind::Door { .. }),
                None => !self.guarded(from, to),
            }
    }
}

impl BuildingStoreys {
    /// A tread can be crossed along the flight. Its sides are guarded,
    /// except for a real door cut through the boundary.
    pub fn stair_side_blocks(&self, from: Point, to: Point, level: i8) -> bool {
        self.floor(level).is_some_and(|floor| {
            !floor
                .edge_between(from, to)
                .is_some_and(|e| matches!(e.kind, FloorEdgeKind::Door { .. }))
                && floor.passages(&self.stairs).guarded(from, to)
        })
    }

    /// Permanent circulation, before door state or other occupants.
    /// The caller checks that both cells actually belong to this floor.
    pub fn connected_on(&self, floor: &FloorPlan, from: Point, to: Point) -> bool {
        floor.passages(&self.stairs).connected(from, to)
    }

    pub fn kitchen_runs(&self, level: i8) -> &[crate::furnishing::kitchen::KitchenRun] {
        self.kitchen_runs.get(&level).map_or(&[], Vec::as_slice)
    }

    pub fn domestic_rooms(&self, level: i8) -> &[crate::furnishing::domestic::DomesticRoom] {
        self.domestic_rooms.get(&level).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn domestic_footprint(&self, level: i8) -> impl Iterator<Item = Point> + '_ {
        self.domestic_rooms(level).iter().flat_map(|room| {
            let fixtures = room
                .fixtures
                .iter()
                .flat_map(|fixture| fixture.footprint.iter().copied());
            let storage = room
                .bedroom
                .iter()
                .flat_map(|b| b.storage.iter().map(|bay| bay.slot.point));
            fixtures.chain(storage)
        })
    }

    pub fn domestic_blocks_at(&self, level: i8, point: Point) -> bool {
        self.domestic_footprint(level).any(|p| p == point)
    }

    pub fn floor(&self, level: i8) -> Option<&FloorPlan> {
        self.floors.iter().find(|floor| floor.level == level)
    }

    pub fn floor_mut(&mut self, level: i8) -> Option<&mut FloorPlan> {
        self.floors.iter_mut().find(|floor| floor.level == level)
    }

    /// Accessible plates starting at grade, including signed open roof decks.
    pub fn above_ground_floors(&self) -> usize {
        self.floors.iter().filter(|floor| floor.level >= 0).count()
    }

    pub fn stair_at(&self, position: StoreyPosition, ascending: bool) -> Option<StoreyPosition> {
        self.stairs.iter().find_map(|flight| {
            let (from, to) = if ascending {
                (flight.lower, flight.upper)
            } else {
                (flight.upper, flight.lower)
            };
            (from == position).then_some(to)
        })
    }

    /// Convert all storeys to thin `FloorEdge`-only topology (zero `FloorCellKind::Wall` cells).
    pub fn to_thin_edge_topology(&self) -> Self {
        let mut copy = self.clone();
        copy.floors = self.floors.iter().map(FloorPlan::to_thin_edges).collect();
        copy
    }

    /// Deterministic structural column grid aligned vertically across all storeys.
    pub fn structural_grid(&self) -> StructuralGrid {
        const BAY_X: i32 = 4;
        const BAY_Y: i32 = 4;
        let Some(ground) = self.floor(0).or_else(|| self.floors.first()) else {
            return StructuralGrid {
                origin: self.id,
                bay_x: BAY_X,
                bay_y: BAY_Y,
                columns: Vec::new(),
            };
        };
        let mut columns = Vec::new();
        for cell in &ground.cells {
            if (cell.point.x - self.id.x).rem_euclid(BAY_X) == 0
                && (cell.point.y - self.id.y).rem_euclid(BAY_Y) == 0
                && self.floors.iter().all(|f| f.cell(cell.point).is_some())
            {
                columns.push(cell.point);
            }
        }
        columns.sort_unstable();
        StructuralGrid {
            origin: self.id,
            bay_x: BAY_X,
            bay_y: BAY_Y,
            columns,
        }
    }

    /// Vertical MEP riser shafts (plumbing wet wall, HVAC, electrical) aligned from lowest
    /// floor/cellar to top floor/roof across multi-storey buildings.
    pub fn riser_cores(&self) -> Vec<RiserCore> {
        if self.floors.is_empty() {
            return Vec::new();
        }
        let min_level = self.floors.iter().map(|f| f.level).min().unwrap_or(0);
        let max_level = self.floors.iter().map(|f| f.level).max().unwrap_or(0);
        let Some(base_floor) = self.floor(0).or_else(|| self.floors.first()) else {
            return Vec::new();
        };
        let mut shared_points: Vec<Point> = base_floor
            .cells
            .iter()
            .filter(|c| c.kind != FloorCellKind::Opening)
            .map(|c| c.point)
            .filter(|&p| {
                self.floors.iter().all(|f| {
                    f.cell(p)
                        .is_some_and(|k| !matches!(k, FloorCellKind::Opening | FloorCellKind::Door))
                })
            })
            .collect();
        shared_points.sort_unstable();
        if shared_points.is_empty() {
            return Vec::new();
        }

        let pick_for = |prefer_rooms: &[RoomKind], fallback_idx: usize| -> Point {
            shared_points
                .iter()
                .copied()
                .find(|&p| {
                    self.floors.iter().any(|f| {
                        matches!(
                            f.cell(p),
                            Some(FloorCellKind::Room(r)) if prefer_rooms.contains(&r)
                        )
                    })
                })
                .unwrap_or(shared_points[fallback_idx.min(shared_points.len() - 1)])
        };

        let wet = pick_for(&[RoomKind::Bath, RoomKind::Kitchen, RoomKind::Service], 0);
        let hvac = pick_for(
            &[RoomKind::Circulation, RoomKind::Storage, RoomKind::Staff],
            shared_points.len() / 2,
        );
        let elec = pick_for(
            &[RoomKind::Storage, RoomKind::Workshop, RoomKind::Living],
            shared_points.len().saturating_sub(1),
        );

        vec![
            RiserCore {
                point: wet,
                kind: RiserKind::PlumbingWetWall,
                min_level,
                max_level,
            },
            RiserCore {
                point: hvac,
                kind: RiserKind::HvacShaft,
                min_level,
                max_level,
            },
            RiserCore {
                point: elec,
                kind: RiserKind::ElectricalChase,
                min_level,
                max_level,
            },
        ]
    }
}

/// Expands one complete building on demand. Each upper floor keeps a passage
/// between both landings alongside its stair opening. Footprints with no
/// reachable opening retain their ground floor.
pub fn plan_building(building: &BuildingPlan) -> BuildingStoreys {
    if let Some(plan) = &building.resolved_storeys {
        return plan.as_ref().clone();
    }
    let rooms: BTreeMap<_, _> = building.room_tiles.iter().copied().collect();
    let mut ground = FloorPlan {
        edges: Vec::new(),
        level: 0,
        cells: building
            .tiles
            .iter()
            .map(|&point| {
                let kind = if point == building.door {
                    FloorCellKind::Door
                } else if let Some(&kind) = rooms.get(&point) {
                    FloorCellKind::Room(kind)
                } else {
                    FloorCellKind::Wall
                };
                FloorCell { point, kind }
            })
            .collect(),
        props: building.props.clone(),
    };
    ground.cells.sort_unstable_by_key(|cell| cell.point);
    let stairs = (building.storeys > 1)
        .then(|| locate_stairs(building, &ground, &rooms))
        .flatten();
    let mut result = BuildingStoreys {
        upper_home: Default::default(),
        lodging: Default::default(),
        kitchen_runs: Default::default(),
        domestic_rooms: Default::default(),
        seating: Default::default(),
        id: building.id,
        floors: vec![ground],
        stairs: Vec::new(),
    };
    if let Some((run, upper)) = stairs {
        let [lower, first, middle, last, landing] = run;
        let props = upstairs_props(&upper, lower, run);
        let floor_count = i8::try_from(building.storeys).unwrap_or(i8::MAX);
        for level in 1..floor_count {
            result.stairs.push(StairFlight {
                lower: StoreyPosition {
                    point: lower,
                    level: level - 1,
                },
                upper: StoreyPosition {
                    point: landing,
                    level,
                },
                treads: [first, middle, last],
            });
            result.floors.push(FloorPlan {
                edges: Vec::new(),
                level,
                cells: upper.clone(),
                props: props.clone(),
            });
        }
    }
    result
}

const DIRECTIONS: [(i32, i32); 4] = [(0, 1), (0, -1), (1, 0), (-1, 0)];

fn locate_stairs(
    building: &BuildingPlan,
    ground: &FloorPlan,
    rooms: &BTreeMap<Point, RoomKind>,
) -> Option<([Point; 5], Vec<FloorCell>)> {
    let occupied: BTreeSet<_> = building
        .props
        .iter()
        .map(|prop| prop.point)
        .chain([building.door, building.supply])
        .collect();
    let mut candidates: Vec<_> = rooms
        .iter()
        .filter_map(|(&point, &room)| {
            (room == RoomKind::Circulation && !occupied.contains(&point)).then_some(point)
        })
        .collect();
    candidates.sort_unstable_by_key(|&point| (distance(point, building.door), point));
    let mut directions = DIRECTIONS;
    if building.supply.y < building.door.y {
        directions.swap(0, 1);
    }

    for lower in candidates {
        for (dx, dy) in directions {
            let Some(run) = straight_run(lower, dx, dy) else {
                continue;
            };
            if run
                .iter()
                .any(|point| !rooms.contains_key(point) || occupied.contains(point))
            {
                continue;
            }
            let upper = upper_cells(building.kind, &ground.cells, run);
            if connected(&upper, lower, &[]) {
                return Some((run, upper));
            }
        }
    }
    None
}

fn straight_run(lower: Point, dx: i32, dy: i32) -> Option<[Point; 5]> {
    let endpoint = Point::new(lower.x.checked_add(dx * 4)?, lower.y.checked_add(dy * 4)?);
    Some([
        lower,
        Point::new(lower.x + dx, lower.y + dy),
        Point::new(lower.x + dx * 2, lower.y + dy * 2),
        Point::new(lower.x + dx * 3, lower.y + dy * 3),
        endpoint,
    ])
}

fn upper_cells(
    building_kind: BuildingKind,
    ground: &[FloorCell],
    run: [Point; 5],
) -> Vec<FloorCell> {
    let [lower, first, middle, last, upper] = run;
    ground
        .iter()
        .map(|&FloorCell { point, kind: cell }| {
            let kind = if [lower, upper].contains(&point) {
                FloorCellKind::Room(RoomKind::Circulation)
            } else if [first, middle, last].contains(&point) {
                FloorCellKind::Opening
            } else {
                match cell {
                    FloorCellKind::Room(room) => {
                        FloorCellKind::Room(upper_room(building_kind, room))
                    }
                    FloorCellKind::Door => FloorCellKind::Wall,
                    other => other,
                }
            };
            FloorCell { point, kind }
        })
        .collect()
}

fn upper_room(building: BuildingKind, ground: RoomKind) -> RoomKind {
    match (building, ground) {
        (BuildingKind::House | BuildingKind::Apartment, RoomKind::Workshop) => RoomKind::Rest,
        (BuildingKind::Shop | BuildingKind::Workshop, RoomKind::Rest) => RoomKind::Storage,
        _ => ground,
    }
}

fn upstairs_props(cells: &[FloorCell], lower: Point, run: [Point; 5]) -> Vec<PropSlot> {
    let mut props = Vec::new();
    let mut occupied = Vec::new();
    for (room, role) in [
        (RoomKind::Rest, PropRole::Cot),
        (RoomKind::Storage, PropRole::Shelf),
        (RoomKind::Workshop, PropRole::Table),
    ] {
        let mut candidates: Vec<_> = cells
            .iter()
            .map(|cell| (cell.point, cell.kind))
            .filter_map(|(point, kind)| {
                (kind == FloorCellKind::Room(room)
                    && !occupied.contains(&point)
                    && run.iter().all(|&tread| distance(point, tread) > 1))
                .then_some(point)
            })
            .collect();
        candidates.sort_unstable_by_key(|&point| (distance(point, lower), point));
        for point in candidates {
            occupied.push(point);
            if connected(cells, lower, &occupied) {
                props.push(PropSlot {
                    point,
                    role,
                    facing: 0,
                });
                break;
            }
            occupied.pop();
        }
    }
    props
}

fn connected(cells: &[FloorCell], start: Point, occupied: &[Point]) -> bool {
    let free: BTreeSet<_> = cells
        .iter()
        .filter_map(|cell| {
            (cell.kind.walkable() && !occupied.contains(&cell.point)).then_some(cell.point)
        })
        .collect();
    let reached = flood_fill(start, cardinal, |point| free.contains(&point));
    !reached.is_empty() && reached.len() == free.len()
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x).saturating_add(a.y.abs_diff(b.y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floor_mut_and_riser_cores_locate_grade_even_with_cellar_first() {
        let pt = Point::new(4, 4);
        let cellar = FloorPlan {
            level: -1,
            cells: vec![FloorCell {
                point: pt,
                kind: FloorCellKind::Room(RoomKind::Storage),
            }],
            edges: Vec::new(),
            props: Vec::new(),
        };
        let grade = FloorPlan {
            level: 0,
            cells: vec![FloorCell {
                point: pt,
                kind: FloorCellKind::Room(RoomKind::Bath),
            }],
            edges: Vec::new(),
            props: Vec::new(),
        };
        let mut storeys = BuildingStoreys {
            upper_home: Default::default(),
            lodging: Default::default(),
            kitchen_runs: Default::default(),
            domestic_rooms: Default::default(),
            seating: Default::default(),
            id: pt,
            floors: vec![cellar, grade],
            stairs: Vec::new(),
        };
        assert_eq!(storeys.floor(0).map(|f| f.level), Some(0));
        assert_eq!(storeys.floor_mut(0).map(|f| f.level), Some(0));
        assert!(storeys.floor_mut(2).is_none());
        let risers = storeys.riser_cores();
        assert_eq!(risers.len(), 3);
        assert!(
            risers
                .iter()
                .all(|r| r.point == pt && r.min_level == -1 && r.max_level == 0)
        );

        let empty_floor = FloorPlan {
            level: 0,
            cells: Vec::new(),
            edges: Vec::new(),
            props: Vec::new(),
        };
        assert!(empty_floor.canonical_cells(true).is_empty());
    }
}
