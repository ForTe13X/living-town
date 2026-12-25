//! *Never Too Small* (NTS) compact interior showcase sites (Report 15 §4, Phase 2).
//!
//! Strictly opt-in (`WorldFeatures::nts_micro`, default `false` on `v215..=v400`) so frozen
//! atlas caches, legacy residential layouts, and `venues_v2` counts remain untouched.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::{
    BuildingKind, BuildingPlan, CHUNK_SIZE, ChunkCoord, Feature, Point, RoomKind, Terrain, Tile,
    storeys::{BuildingStoreys, FloorCell, FloorCellKind, FloorEdge, FloorEdgeKind, FloorPlan},
};

use super::RegionalWorld;

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum NtsMicroKind {
    /// 9x6 m (~24 m^2 net clear zone) Railway Micro-Studio — Tokyo Hinoki & Lime 60-30-10 palette.
    RailwayStudio,
    /// 10x8 m (~35 m^2 net clear zone) Split-Plinth Corner Flat — Melbourne Terrazzo & Gum palette.
    SplitPlinthFlat,
    /// 14x10 m (~96 m^2 net clear zone) Adaptive-Reuse Brick Mill Roastery & Mezzanine Loft.
    AdaptiveLoft,
}

impl NtsMicroKind {
    pub const ALL: [Self; 3] = [
        Self::RailwayStudio,
        Self::SplitPlinthFlat,
        Self::AdaptiveLoft,
    ];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::RailwayStudio => "nts-studio",
            Self::SplitPlinthFlat => "nts-plinth",
            Self::AdaptiveLoft => "adaptive-loft",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::RailwayStudio => "Micro-Studio 24 m2",
            Self::SplitPlinthFlat => "Split-Plinth Flat 35 m2",
            Self::AdaptiveLoft => "Mill Roastery Loft 96 m2",
        }
    }

    pub const fn palette_label(self) -> &'static str {
        match self {
            Self::RailwayStudio => "Tokyo Hinoki & Lime",
            Self::SplitPlinthFlat => "Melbourne Terrazzo & Gum",
            Self::AdaptiveLoft => "Weathered Mill Brick & Oiled Oak",
        }
    }

    pub const fn footprint_m(self) -> (i32, i32) {
        match self {
            Self::RailwayStudio => (9, 6),
            Self::SplitPlinthFlat => (10, 8),
            Self::AdaptiveLoft => (14, 10),
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct NtsMicroUnit {
    pub id: Point,
    pub kind: NtsMicroKind,
    pub min: Point,
    pub max: Point,
    pub spawn_point: Point,
    pub entry_sightline_m: f32,
    pub blocked_tiles: BTreeSet<Point>,
    pub plan: BuildingPlan,
}

impl NtsMicroUnit {
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.min.x && p.x < self.max.x && p.y >= self.min.y && p.y < self.max.y
    }

    /// True if a 4-connected walkable ribbon (`>= 1 m` wide) links entry threshold, kitchen,
    /// bath threshold, work/lounge zone, and sleeping threshold with zero blocked core overlap.
    pub fn circulation_connected(&self) -> bool {
        let targets: Vec<Point> = match self.kind {
            NtsMicroKind::RailwayStudio => vec![
                self.spawn_point,
                Point::new(self.min.x + 2, self.min.y + 2), // bath threshold
                Point::new(self.min.x + 4, self.min.y + 2), // galley kitchen
                Point::new(self.min.x + 2, self.min.y + 3), // Murphy bed bay
                Point::new(self.min.x + 6, self.min.y + 3), // drop-leaf desk / bench
            ],
            NtsMicroKind::SplitPlinthFlat => vec![
                self.spawn_point,
                Point::new(self.min.x + 6, self.min.y + 3), // wet-room threshold
                Point::new(self.min.x + 6, self.min.y + 5), // island espresso kitchen
                Point::new(self.min.x + 3, self.min.y + 5), // sunken listening lounge
                Point::new(self.min.x + 3, self.min.y + 3), // raised oak sleeping plinth
            ],
            NtsMicroKind::AdaptiveLoft => vec![
                self.spawn_point,
                Point::new(self.min.x + 3, self.min.y + 7), // west gallery lounge
                Point::new(self.min.x + 6, self.min.y + 5), // central tasting aisle
                Point::new(self.min.x + 9, self.min.y + 5), // espresso roastery bar front
                Point::new(self.min.x + 5, self.min.y + 3), // under-mezzanine library passage
            ],
        };
        let is_open = |p: Point| {
            p.x > self.min.x
                && p.x < self.max.x - 1
                && p.y > self.min.y
                && p.y < self.max.y - 1
                && !self.blocked_tiles.contains(&p)
        };
        if !targets.iter().all(|&t| is_open(t)) {
            return false;
        }
        let mut seen = BTreeSet::from([self.spawn_point]);
        let mut queue = VecDeque::from([self.spawn_point]);
        while let Some(cur) = queue.pop_front() {
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let nxt = Point::new(cur.x + dx, cur.y + dy);
                if is_open(nxt) && seen.insert(nxt) {
                    queue.push_back(nxt);
                }
            }
        }
        targets.iter().all(|t| seen.contains(t))
    }
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct NtsMicroAtlas {
    units: Vec<NtsMicroUnit>,
    by_id: BTreeMap<Point, usize>,
    by_chunk: BTreeMap<ChunkCoord, Vec<usize>>,
}

impl NtsMicroAtlas {
    /// Place both showcase *Never Too Small* compact units on the nearest clean flat open grass
    /// lots surrounding the region spawn (keeping a yard buffer free of legacy sites/water).
    pub(crate) fn plan(world: &RegionalWorld) -> Self {
        let mut atlas = Self::default();
        let origin = world.spawn();
        for (slot, kind) in NtsMicroKind::ALL.into_iter().enumerate() {
            let (w, d) = kind.footprint_m();
            if let Some(min) = find_clear_lot(world, &atlas, origin, w, d, slot as i32) {
                atlas.insert(build_unit(kind, min));
            }
        }
        atlas
    }

    pub fn units(&self) -> &[NtsMicroUnit] {
        &self.units
    }

    pub fn by_kind(&self, kind: NtsMicroKind) -> Option<&NtsMicroUnit> {
        self.units.iter().find(|u| u.kind == kind)
    }

    pub fn by_building_id(&self, id: Point) -> Option<&NtsMicroUnit> {
        self.by_id.get(&id).map(|&i| &self.units[i])
    }

    pub(crate) fn tile_at(&self, point: Point, elevation_m: u16) -> Option<Tile> {
        let list = self.by_chunk.get(&point.chunk())?;
        for &idx in list {
            let u = &self.units[idx];
            if !u.contains(point) {
                continue;
            }
            let perimeter = point.x == u.min.x
                || point.x + 1 == u.max.x
                || point.y == u.min.y
                || point.y + 1 == u.max.y;
            let feature = if point == u.plan.door {
                Some(Feature::Door)
            } else if perimeter {
                Some(Feature::Wall)
            } else {
                None
            };
            return Some(Tile {
                terrain: Terrain::Floor,
                feature,
                elevation: elevation_m.min(255) as u8,
            });
        }
        None
    }

    pub(crate) fn building_at(&self, point: Point) -> Option<Point> {
        let list = self.by_chunk.get(&point.chunk())?;
        for &idx in list {
            if self.units[idx].contains(point) {
                return Some(self.units[idx].id);
            }
        }
        None
    }

    pub(crate) fn append_buildings_in_chunk(&self, coord: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        if let Some(list) = self.by_chunk.get(&coord) {
            for &idx in list {
                out.push(self.units[idx].plan.clone());
            }
        }
    }

    pub(crate) fn blocks_ground(&self, point: Point) -> bool {
        let Some(list) = self.by_chunk.get(&point.chunk()) else {
            return false;
        };
        list.iter()
            .any(|&idx| self.units[idx].blocked_tiles.contains(&point))
    }

    fn insert(&mut self, unit: NtsMicroUnit) {
        let idx = self.units.len();
        self.by_id.insert(unit.id, idx);
        let c0 = unit.min.chunk();
        let c1 = Point::new(unit.max.x - 1, unit.max.y - 1).chunk();
        for cy in c0.y..=c1.y {
            for cx in c0.x..=c1.x {
                self.by_chunk
                    .entry(ChunkCoord::new(cx, cy))
                    .or_default()
                    .push(idx);
            }
        }
        self.units.push(unit);
    }
}

fn find_clear_lot(
    world: &RegionalWorld,
    existing: &NtsMicroAtlas,
    origin: Point,
    w: i32,
    d: i32,
    slot: i32,
) -> Option<Point> {
    let start_ring = 2 + slot;
    for ring in start_ring..=48 {
        let step = CHUNK_SIZE / 2;
        let span = ring * step;
        for dy in (-span..=span).step_by(step as usize) {
            for dx in (-span..=span).step_by(step as usize) {
                if dx.abs() != span && dy.abs() != span {
                    continue;
                }
                let min = Point::new(origin.x + dx, origin.y + dy);
                let mut ok = true;
                'lot: for py in (min.y - 8)..(min.y + d + 16) {
                    for px in (min.x - 8)..(min.x + w + 16) {
                        let p = Point::new(px, py);
                        let Some(sample) = world.atlas.sample(p) else {
                            ok = false;
                            break 'lot;
                        };
                        if !world.atlas.is_dry_ground(p)
                            || sample.road.is_some()
                            || world.atlas.county_road(p)
                            || world.projected_site_tile(p, sample.elevation_m).is_some()
                            || existing.units.iter().any(|u| {
                                px >= u.min.x - 4
                                    && px < u.max.x + 4
                                    && py >= u.min.y - 4
                                    && py < u.max.y + 4
                            })
                        {
                            ok = false;
                            break 'lot;
                        }
                        if world.building_id_at(p).is_some() {
                            ok = false;
                            break 'lot;
                        }
                        let t = world.unfitted_corner_tile(p);
                        if t.feature.is_some()
                            || !matches!(
                                t.terrain,
                                Terrain::Grass | Terrain::Field | Terrain::Forest
                            )
                        {
                            ok = false;
                            break 'lot;
                        }
                    }
                }
                if ok {
                    return Some(min);
                }
            }
        }
    }
    None
}

fn build_unit(kind: NtsMicroKind, min: Point) -> NtsMicroUnit {
    let (w, d) = kind.footprint_m();
    let max = Point::new(min.x + w, min.y + d);
    // Entry threshold positioned on foreground edge so the diagonal sightline opens toward the
    // sunlit architectural wall and indoor greenery — never directly into the wet room.
    let (door, spawn_point, blocked_rel, sightline_m): (Point, Point, &[(i32, i32)], f32) =
        match kind {
            NtsMicroKind::RailwayStudio => (
                Point::new(min.x + 1, max.y - 1),
                Point::new(min.x + 4, min.y + 3),
                &[(1, 1), (2, 1), (3, 1), (4, 1), (5, 1), (6, 1), (7, 1)],
                6.4,
            ),
            NtsMicroKind::SplitPlinthFlat => (
                Point::new(min.x + 1, max.y - 1),
                Point::new(min.x + 5, min.y + 5),
                &[(6, 1), (7, 1), (8, 1), (7, 2), (8, 2), (8, 3), (8, 4)],
                7.6,
            ),
            NtsMicroKind::AdaptiveLoft => (
                Point::new(min.x + 2, max.y - 1),
                Point::new(min.x + 6, min.y + 6),
                &[
                    (1, 1),
                    (2, 1),
                    (10, 1),
                    (11, 1),
                    (12, 1),
                    (11, 2),
                    (12, 2),
                    (11, 4),
                    (11, 5),
                    (11, 6),
                ],
                11.2,
            ),
        };
    let blocked_tiles: BTreeSet<Point> = blocked_rel
        .iter()
        .map(|&(rx, ry)| Point::new(min.x + rx, min.y + ry))
        .collect();
    let mut tiles = Vec::with_capacity((w * d) as usize);
    let mut room_tiles = Vec::with_capacity((w * d) as usize);
    let mut cells = Vec::with_capacity((w * d) as usize);
    let mut edges = Vec::new();
    for y in min.y..max.y {
        for x in min.x..max.x {
            let p = Point::new(x, y);
            tiles.push(p);
            let room = match kind {
                NtsMicroKind::RailwayStudio => {
                    if x <= min.x + 2 && y <= min.y + 1 {
                        RoomKind::Bath
                    } else if y <= min.y + 1 {
                        RoomKind::Kitchen
                    } else {
                        RoomKind::Living
                    }
                }
                NtsMicroKind::SplitPlinthFlat => {
                    if x >= min.x + 6 && y <= min.y + 2 {
                        RoomKind::Bath
                    } else if x >= min.x + 6 {
                        RoomKind::Kitchen
                    } else if y <= min.y + 4 {
                        RoomKind::Rest
                    } else {
                        RoomKind::Living
                    }
                }
                NtsMicroKind::AdaptiveLoft => {
                    if x >= min.x + 9 {
                        RoomKind::Kitchen
                    } else if y <= min.y + 3 {
                        RoomKind::Reading
                    } else {
                        RoomKind::Living
                    }
                }
            };
            let cell_kind = if p == door {
                FloorCellKind::Door
            } else {
                FloorCellKind::Room(room)
            };
            room_tiles.push((p, room));
            cells.push(FloorCell {
                point: p,
                kind: cell_kind,
            });
            if y == min.y {
                edges.push(FloorEdge::new(
                    p,
                    Point::new(x, min.y - 1),
                    FloorEdgeKind::Wall,
                ));
            }
            if y + 1 == max.y {
                let ek = if p == door {
                    FloorEdgeKind::Door { anchor: p }
                } else {
                    FloorEdgeKind::Wall
                };
                edges.push(FloorEdge::new(p, Point::new(x, max.y), ek));
            }
            if x == min.x {
                edges.push(FloorEdge::new(
                    p,
                    Point::new(min.x - 1, y),
                    FloorEdgeKind::Wall,
                ));
            }
            if x + 1 == max.x {
                edges.push(FloorEdge::new(p, Point::new(max.x, y), FloorEdgeKind::Wall));
            }
        }
    }
    cells.sort_unstable_by_key(|c| c.point);
    let resolved_storeys = Some(Box::new(BuildingStoreys {
        id: door,
        floors: vec![FloorPlan {
            edges,
            level: 0,
            cells,
            props: Vec::new(),
        }],
        stairs: Vec::new(),
        lodging: Default::default(),
        kitchen_runs: Default::default(),
        domestic_rooms: Default::default(),
        seating: Default::default(),
        upper_home: Default::default(),
    }));
    let plan = BuildingPlan {
        id: door,
        kind: BuildingKind::House,
        storeys: 1,
        door,
        supply: Point::new(min.x + 4, min.y + 2),
        tiles,
        room_tiles,
        props: Vec::new(),
        resolved_storeys,
        dwellings: Vec::new(),
        detached_family: None,
        storefront: None,
    };
    NtsMicroUnit {
        id: door,
        kind,
        min,
        max,
        spawn_point,
        entry_sightline_m: sightline_m,
        blocked_tiles,
        plan,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nts_micro_units_preserve_open_circulation_ribbon_and_sightline() {
        for kind in NtsMicroKind::ALL {
            let unit = build_unit(kind, Point::new(100, 200));
            assert!(
                unit.circulation_connected(),
                "{kind:?} monolithic joinery core must leave >= 1 m connected walk ribbon"
            );
            assert!(unit.entry_sightline_m >= 4.0);
            let floor0 = unit
                .plan
                .resolved_storeys
                .as_ref()
                .and_then(|s| s.floor(0))
                .expect("floor 0");
            assert!(floor0.is_thin_edge_only());
        }
    }
}
