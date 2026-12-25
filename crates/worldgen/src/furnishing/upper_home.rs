//! Signed upper domestic rooms whose use follows the ground property and its stair.
pub(crate) mod frontage;
use crate::{
    BuildingKind, BuildingPlan, Point, RoomKind,
    regional::UPPER_HOME_REGION_GENERATOR_VERSION as SINCE,
    sample,
    storeys::{FloorCellKind as Cell, FloorEdgeKind as Edge, FloorPlan, StoreyPosition},
};
use std::collections::{BTreeSet, VecDeque};

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum UpperProgram {
    StairLanding,
    ShopSitting,
    ShopStudy,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WallShelf {
    /// Walkable interior square with a single high-mounted container.
    pub anchor: Point,
    pub wall: Point,
    /// From the supporting wall toward the room, N/E/S/W.
    pub facing: u8,
    pub approach: Point,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum WallRelation {
    /// Names describe orientation to the parcel's registered street entrance.
    StreetFacing,
    RearYard,
    SideYard,
    NeighboringProperty,
    OtherDwelling,
    SharedCirculation,
    OwnInterior,
    Shaft,
    InteriorPartition,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct UpperWall {
    pub inside: Point,
    pub outward: (i32, i32),
    pub relation: WallRelation,
}

#[derive(Clone, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct UpperRoom {
    pub program: UpperProgram,
    pub building: Point,
    pub level: i8,
    /// The private dwelling entrance. A row house has its own entrance at grade.
    pub entrance: StoreyPosition,
    pub landing: StoreyPosition,
    pub cells: Vec<Point>,
    pub shelves: Vec<WallShelf>,
    pub activities: Vec<super::activity::ActivityGroup>,
    pub pantry: Option<super::activity::KitchenCupboard>,
    /// Managed exterior openings. Archived plans use the original facade rules.
    pub frontage: Option<Vec<crate::windows::CurtainBay>>,
    /// Structural faces, recorded for managed upstairs rooms.
    pub walls: Vec<UpperWall>,
}

impl std::fmt::Debug for UpperRoom {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut out = f.debug_struct("UpperRoom");
        out.field("program", &self.program)
            .field("building", &self.building)
            .field("level", &self.level)
            .field("entrance", &self.entrance)
            .field("landing", &self.landing)
            .field("cells", &self.cells)
            .field("shelves", &self.shelves);
        if let Some(frontage) = &self.frontage {
            out.field("frontage", frontage).field("walls", &self.walls);
        }
        if !self.activities.is_empty() {
            out.field("activities", &self.activities);
        }
        if let Some(pantry) = &self.pantry {
            out.field("pantry", pantry);
        }
        out.finish()
    }
}

pub fn upper_rooms(_seed: u64, version: u32, b: &BuildingPlan, f: &FloorPlan) -> Vec<UpperRoom> {
    if version < SINCE || f.level <= 0 {
        return Vec::new();
    }
    let Some(storeys) = b.resolved_storeys.as_deref() else {
        return Vec::new();
    };
    if storeys
        .floor(f.level)
        .is_none_or(|own| !std::ptr::eq(own, f) && own.cells != f.cells)
    {
        return Vec::new();
    }
    storeys
        .upper_home
        .get(&f.level)
        .cloned()
        .unwrap_or_default()
}

/// Operating side of a managed, cell-based private entrance above a shop.
pub fn private_latch(b: &BuildingPlan, at: StoreyPosition) -> Option<Point> {
    let levels = b.resolved_storeys.as_ref()?;
    let floor = levels.floor(at.level)?;
    if floor.cell(at.point) != Some(Cell::Door)
        || !levels.upper_home.get(&at.level)?.iter().any(|r| {
            r.program == UpperProgram::ShopSitting && r.frontage.is_some() && r.entrance == at
        })
    {
        return None;
    }
    let unit = b.dwellings.iter().find(|u| u.entrance == at)?;
    (0..4).map(|s| step(at.point, s)).find(|&p| {
        unit.cells.binary_search(&p).is_ok()
            && floor.cell(p).is_some_and(Cell::walkable)
            && floor.edge_between(at.point, p).is_none()
            && !floor.props.iter().any(|s| s.point == p)
    })
}

pub(super) fn program(b: &BuildingPlan, level: i8, cell: Point) -> Option<UpperProgram> {
    b.resolved_storeys
        .as_ref()?
        .upper_home
        .get(&level)?
        .iter()
        .find(|r| r.cells.binary_search(&cell).is_ok())
        .map(|r| r.program)
}

const CARDINAL: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
fn step(p: Point, side: u8) -> Point {
    let (x, y) = CARDINAL[usize::from(side % 4)];
    Point::new(p.x + x, p.y + y)
}

fn shelf_candidates(
    seed: u64,
    b: &BuildingPlan,
    f: &FloorPlan,
    cells: &BTreeSet<Point>,
    protected: &BTreeSet<Point>,
) -> Vec<WallShelf> {
    let occupied: BTreeSet<_> = f
        .props
        .iter()
        .flat_map(|s| [s.point, step(s.point, s.facing)])
        .chain(protected.iter().copied())
        .collect();
    let mut bins = Vec::new();
    for &anchor in cells {
        if occupied.contains(&anchor) {
            continue;
        }
        for facing in 0..4 {
            let wall = step(anchor, facing + 2);
            let approach = step(anchor, facing);
            if !cells.contains(&approach)
                || occupied.contains(&approach)
                || f.edge_between(anchor, approach).is_some()
            {
                continue;
            }
            // Cell-based facades use actual curtain and centered glazing bays.
            let opaque = match f.edge_between(anchor, wall).map(|e| e.kind) {
                Some(Edge::Wall) => true,
                Some(_) => false,
                None => {
                    f.cell(wall) == Some(Cell::Wall)
                        && b.domestic_window_side(seed, f, wall).is_none()
                        && crate::windows::compact_window_bay(
                            f,
                            wall,
                            usize::from((facing + 2) % 4),
                        )
                        .is_none()
                }
            };
            let outward = CARDINAL[usize::from((facing + 2) % 4)];
            let opaque = crate::windows::upper_window_face(b, f.level, anchor, outward)
                .map_or(opaque, |bay| bay.is_none());
            if opaque {
                bins.push(WallShelf {
                    anchor,
                    wall,
                    facing,
                    approach,
                });
            }
        }
    }
    bins
}

pub(crate) fn fit_row(seed: u64, version: u32, b: &mut BuildingPlan) {
    if version < SINCE {
        return;
    }
    let Some(ref levels) = b.resolved_storeys else {
        return;
    };
    let Some(stair) = levels
        .stairs
        .iter()
        .find(|s| s.lower.level == 0 && s.upper.level == 1)
        .copied()
    else {
        return;
    };
    let Some(f) = levels.floor(1) else { return };
    if f.cell(stair.upper.point) != Some(Cell::Room(RoomKind::Circulation)) {
        return;
    }
    let hall = f.room_region(stair.upper.point, |_| true);
    // Grow from the true top tread. Keep the remainder of a long through-hall in circulation.
    let mut picked = BTreeSet::from([stair.upper.point]);
    let mut queue = VecDeque::from([stair.upper.point]);
    while let Some(p) = queue.pop_front() {
        for side in 0..4 {
            let q = step(p, side);
            if picked.len() < 22
                && hall.contains(&q)
                && f.edge_between(p, q).is_none()
                && picked.insert(q)
            {
                queue.push_back(q)
            }
        }
    }
    if picked.len() < 10 {
        return;
    }
    let mut protected = BTreeSet::from([stair.upper.point]);
    protected.extend(stair.treads);
    for c in &f.cells {
        if c.kind == Cell::Door {
            protected.extend((0..4).map(|side| step(c.point, side)));
        }
    }
    for edge in &f.edges {
        if matches!(edge.kind, Edge::Door { .. }) {
            protected.extend([edge.a, edge.b]);
        }
    }
    // The previous broad hall prop was a floor case at the rear wall.
    // Its v66 replacement is a high pair, or an intentionally clear wall.
    let mut no_case = f.clone();
    no_case
        .props
        .retain(|s| !(s.role == crate::PropRole::Shelf && picked.contains(&s.point)));
    let all = shelf_candidates(seed, b, &no_case, &picked, &protected);
    let pair = all
        .iter()
        .flat_map(|s| {
            all.iter().filter_map(move |t| {
                (t.facing == s.facing && t.anchor == step(s.anchor, s.facing + 1))
                    .then_some([*s, *t])
            })
        })
        .min_by_key(|[s, _]| {
            (
                s.anchor.x.abs_diff(stair.upper.point.x) + s.anchor.y.abs_diff(stair.upper.point.y),
                sample(seed, 0x661a_4a02, s.anchor.x, s.anchor.y),
            )
        });
    let shelves = if sample(seed, 0x660a_4d08, b.id.x, b.id.y) % 168 < 78 {
        pair.map_or_else(Vec::new, Vec::from)
    } else {
        Vec::new()
    };
    let room = UpperRoom {
        program: UpperProgram::StairLanding,
        building: b.id,
        level: 1,
        entrance: StoreyPosition {
            point: b.door,
            level: 0,
        },
        landing: stair.upper,
        cells: picked.iter().copied().collect(),
        shelves,
        activities: Vec::new(),
        pantry: None,
        frontage: None,
        walls: Vec::new(),
    };
    let Some(floors) = b.resolved_storeys.as_mut() else {
        return;
    };
    let Some(f) = floors.floors.iter_mut().find(|f| f.level == 1) else {
        return;
    };
    f.props = no_case.props;
    for c in &mut f.cells {
        if picked.contains(&c.point) {
            c.kind = Cell::Room(RoomKind::Living);
        }
    }
    floors.upper_home.insert(1, vec![room]);
}

pub(crate) fn fit_shop(version: u32, b: &mut BuildingPlan) {
    if version < SINCE
        || b.storeys > 3
        || b.dwellings.is_empty()
        || !(b.kind == BuildingKind::Shop || b.storefront.is_some())
    {
        return;
    }
    fit_private_rooms(b);
}

pub(crate) fn fit_private_rooms(b: &mut BuildingPlan) {
    let Some(levels) = b.resolved_storeys.as_mut() else {
        return;
    };
    if !levels.upper_home.is_empty() {
        return;
    }
    for f in levels.floors.iter().filter(|f| f.level > 0) {
        let Some(stair) = levels.stairs.iter().find(|s| s.upper.level == f.level) else {
            continue;
        };
        let mut seen = BTreeSet::<Point>::new();
        for c in &f.cells {
            if c.kind != Cell::Room(RoomKind::Living) || seen.contains(&c.point) {
                continue;
            }
            let cells = f.room_region(c.point, |_| true);
            seen.extend(&cells);
            if cells.len() < 10 || cells.contains(&stair.upper.point) {
                continue;
            }
            let Some(unit) = b.dwellings.iter().find(|u| {
                u.entrance.level == f.level
                    && cells.iter().all(|q| u.cells.binary_search(q).is_ok())
            }) else {
                continue;
            };
            levels
                .upper_home
                .entry(f.level)
                .or_default()
                .push(UpperRoom {
                    program: UpperProgram::ShopSitting,
                    building: b.id,
                    level: f.level,
                    entrance: unit.entrance,
                    landing: stair.upper,
                    cells: cells.into_iter().collect(),
                    shelves: Vec::new(),
                    activities: Vec::new(),
                    pantry: None,
                    frontage: None,
                    walls: Vec::new(),
                });
        }
    }
}

/// High shelves share the private room's finite wall space with its painting,
/// television, sofa, plants and doors. A second display belongs on the same
/// wall with a genuine gap; a sitting room never receives a landing shelf bank.
pub(super) fn finish_shop(seed: u64, version: u32, b: &mut BuildingPlan) {
    if version < SINCE {
        return;
    }
    let Some(levels) = b.resolved_storeys.as_deref() else {
        return;
    };
    let mut fitted = Vec::new();
    for (&z, rooms) in &levels.upper_home {
        let Some(f) = levels.floor(z) else { continue };
        let selected: Vec<_> = rooms
            .iter()
            .enumerate()
            .filter_map(|(index, r)| {
                if r.program != UpperProgram::ShopSitting {
                    return None;
                }
                let key = r.cells[0];
                let draw = sample(
                    sample(seed, 0x6606_5521, b.id.x, b.id.y),
                    z as u64,
                    key.x,
                    key.y,
                ) % 38;
                (draw < 8).then_some((index, r, draw < 3))
            })
            .collect();
        if selected.is_empty() {
            continue;
        }
        let mut reserved = BTreeSet::new();
        for m in super::dressing::room_dressings(seed, version, b, f) {
            reserved.insert(m.anchor);
        }
        for p in super::houseplants::houseplants(seed, version, b, f) {
            reserved.extend([p.anchor, p.approach]);
        }
        for c in &f.cells {
            if c.kind == Cell::Door {
                reserved.extend((0..4).map(|i| step(c.point, i)));
            }
        }
        for edge in &f.edges {
            if matches!(edge.kind, Edge::Door { .. }) {
                reserved.extend([edge.a, edge.b]);
            }
        }
        for flight in &levels.stairs {
            if flight.lower.level == z || flight.upper.level == z {
                reserved.extend(flight.treads);
                reserved.extend([flight.lower.point, flight.upper.point]);
            }
        }
        for (index, r, two) in selected {
            let cells = r.cells.iter().copied().collect();
            if let Some(bays) = &r.frontage {
                reserved.extend(bays.iter().map(|bay| bay.inside));
            }
            let mut options = shelf_candidates(seed, b, f, &cells, &reserved);
            options.sort_by_key(|s| sample(seed, 0x6611_cb27, s.anchor.x, s.anchor.y));
            let Some(&first) = options.first() else {
                continue;
            };
            let mut shelves = vec![first];
            if two
                && let Some((a, b)) = options.iter().find_map(|a| {
                    options
                        .iter()
                        .find(|b| {
                            b.facing == a.facing
                                && [2, 4].iter().any(|&n| {
                                    let mut p = a.anchor;
                                    for _ in 0..n {
                                        p = step(p, a.facing + 1);
                                    }
                                    p == b.anchor
                                })
                        })
                        .map(|b| (*a, *b))
                })
            {
                shelves = vec![a, b];
            }
            fitted.push((z, index, shelves));
        }
    }
    if let Some(s) = b.resolved_storeys.as_mut() {
        for (z, i, shelves) in fitted {
            if let Some(room) = s.upper_home.get_mut(&z).and_then(|rooms| rooms.get_mut(i)) {
                room.shelves = shelves;
            }
        }
    }
}
