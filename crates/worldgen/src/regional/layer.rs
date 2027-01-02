//! Unified `SiteLayer` trait registry and `StageSpec` dependency DAG for regional siting & projection.

use std::collections::{BTreeMap, VecDeque};
use std::fmt;

use crate::{
    BuildingPlan, ChunkCoord, Point, Terrain, Tile, geom::distance_squared, region::Settlement,
};

use super::{
    PARK_FIELDHOUSE_REGION_GENERATOR_VERSION, RegionalWorld, airport::AirportSurface,
    construction::ConstructionTile, feed_mills::FeedTile, fringe::FringeTile,
    grain_elevators::GrainTile, livestock_farms::LivestockTile, oilseed_presses::OilseedTile,
};
use crate::storeys::StoreyPosition;

/// Unified spatial layer contract replacing manual per-module `if let` dispatch ladders.
pub trait SiteLayer: Send + Sync {
    fn id(&self) -> &'static str;
    fn halo_tiles(&self) -> i32;
    fn tile_at(&self, world: &RegionalWorld, point: Point, elevation_m: u16) -> Option<Tile>;
    fn building_at(&self, world: &RegionalWorld, point: Point) -> Option<Point>;
    fn buildings_in_chunk(
        &self,
        world: &RegionalWorld,
        coord: ChunkCoord,
        out: &mut Vec<BuildingPlan>,
    );
    fn blocks_ground(&self, world: &RegionalWorld, point: Point) -> bool;
    fn reserves_habitat(&self, _world: &RegionalWorld, _point: Point) -> bool {
        false
    }
}

/// Declarative build stage dependency specification for the regional siting DAG.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StageSpec {
    pub name: &'static str,
    pub depends_on: &'static [&'static str],
    pub input_halo_m: i32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StageDagError {
    DuplicateStage(&'static str),
    UnknownDependency {
        stage: &'static str,
        dependency: &'static str,
    },
    CycleDetected,
}

impl fmt::Display for StageDagError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateStage(name) => write!(f, "duplicate stage '{name}'"),
            Self::UnknownDependency { stage, dependency } => {
                write!(f, "stage '{stage}' depends on unknown stage '{dependency}'")
            }
            Self::CycleDetected => write!(f, "cycle detected in regional stage DAG"),
        }
    }
}

impl std::error::Error for StageDagError {}

/// Validated topological execution schedule over `StageSpec` nodes.
#[derive(Clone, Debug)]
pub struct StageDag {
    ordered: Vec<StageSpec>,
}

impl StageDag {
    pub fn build(specs: &[StageSpec]) -> Result<Self, StageDagError> {
        let mut by_name: BTreeMap<&'static str, usize> = BTreeMap::new();
        for (idx, spec) in specs.iter().enumerate() {
            if by_name.insert(spec.name, idx).is_some() {
                return Err(StageDagError::DuplicateStage(spec.name));
            }
        }
        let mut indegree = vec![0usize; specs.len()];
        let mut dependents: Vec<Vec<usize>> = vec![Vec::new(); specs.len()];
        for (idx, spec) in specs.iter().enumerate() {
            for &dep in spec.depends_on {
                let Some(&dep_idx) = by_name.get(dep) else {
                    return Err(StageDagError::UnknownDependency {
                        stage: spec.name,
                        dependency: dep,
                    });
                };
                indegree[idx] += 1;
                dependents[dep_idx].push(idx);
            }
        }
        let mut queue: VecDeque<usize> = indegree
            .iter()
            .enumerate()
            .filter_map(|(idx, &deg)| (deg == 0).then_some(idx))
            .collect();
        let mut ordered = Vec::with_capacity(specs.len());
        while let Some(idx) = queue.pop_front() {
            ordered.push(specs[idx]);
            for &next in &dependents[idx] {
                indegree[next] -= 1;
                if indegree[next] == 0 {
                    queue.push_back(next);
                }
            }
        }
        if ordered.len() != specs.len() {
            return Err(StageDagError::CycleDetected);
        }
        Ok(Self { ordered })
    }

    pub fn ordered(&self) -> &[StageSpec] {
        &self.ordered
    }

    pub fn names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.ordered.iter().map(|s| s.name)
    }

    pub fn max_input_halo_m(&self) -> i32 {
        self.ordered
            .iter()
            .map(|s| s.input_halo_m)
            .max()
            .unwrap_or(0)
    }

    /// Groups DAG stages into earliest-execution parallel topological waves (`level 0..depth`).
    ///
    /// Every stage in wave `w > 0` has all of its dependencies in waves `< w` (and at least one
    /// dependency in wave `w - 1`), and no two stages in the same wave depend on one another.
    pub fn parallel_waves(&self) -> Vec<Vec<StageSpec>> {
        if self.ordered.is_empty() {
            return Vec::new();
        }
        let mut levels: BTreeMap<&'static str, usize> = BTreeMap::new();
        let mut waves: Vec<Vec<StageSpec>> = Vec::new();
        for &spec in &self.ordered {
            let level = spec
                .depends_on
                .iter()
                .filter_map(|dep| levels.get(dep).copied())
                .max()
                .map_or(0, |max_dep| max_dep + 1);
            levels.insert(spec.name, level);
            if waves.len() <= level {
                waves.resize_with(level + 1, Vec::new);
            }
            waves[level].push(spec);
        }
        waves
    }

    /// Returns the zero-based parallel execution wave index for `stage_name`, if present.
    pub fn stage_wave(&self, stage_name: &str) -> Option<usize> {
        self.parallel_waves()
            .iter()
            .position(|wave| wave.iter().any(|spec| spec.name == stage_name))
    }

    /// Computes Voronoi settlement ownership for `bin`, padded by `self.max_input_halo_m()` (`240 m`).
    pub fn macro_bin_voronoi_owners(
        &self,
        settlements: &[Settlement],
        bin: Point,
    ) -> Option<SettlementMacroBinOwnership> {
        voronoi_macro_bin_settlement_owners(settlements, bin, self.max_input_halo_m())
    }

    /// Canonical regional siting DAG encoding every dependency edge from roads & base districts
    /// through venues, transit, rail, rural parcels, street utilities, and canopy.
    pub fn regional_siting() -> Result<Self, StageDagError> {
        Self::build(REGIONAL_STAGE_SPECS)
    }
}

/// Canonical regional macro-bin width/height in metres (matches `RegionAtlas` 6 km spatial index).
pub const SETTLEMENT_MACRO_BIN_METRES: i32 = 6_000;

/// Voronoi settlement ownership descriptor for a `6 km` macro-bin padded by `halo_m` (`240 m`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SettlementMacroBinOwnership {
    pub bin: Point,
    pub min: Point,
    pub max: Point,
    pub halo_m: i32,
    pub padded_min: Point,
    pub padded_max: Point,
    /// Settlement ID owning the macro-bin center under Euclidean Voronoi partitioning.
    pub primary_owner_id: u32,
    /// Sorted unique IDs of all settlements whose Voronoi cell intersects `[padded_min, padded_max]`.
    pub halo_owner_ids: Vec<u32>,
}

/// Maps a world-space `Point` (metres) to its `6 km` settlement macro-bin coordinate.
#[inline]
pub fn settlement_macro_bin_at(point: Point) -> Point {
    Point::new(
        point.x.div_euclid(SETTLEMENT_MACRO_BIN_METRES),
        point.y.div_euclid(SETTLEMENT_MACRO_BIN_METRES),
    )
}

/// Nearest settlement Voronoi owner for `point`, breaking equidistant ties deterministically by `id`.
pub fn voronoi_nearest_settlement_owner(
    settlements: &[Settlement],
    point: Point,
) -> Option<Settlement> {
    settlements
        .iter()
        .copied()
        .min_by_key(|s| (distance_squared(s.center, point), s.id))
}

/// Computes exact Voronoi settlement ownership across a `6 km` macro-bin padded by `halo_m`
/// (typically `StageDag::max_input_halo_m()` = `240 m`).
pub fn voronoi_macro_bin_settlement_owners(
    settlements: &[Settlement],
    bin: Point,
    halo_m: i32,
) -> Option<SettlementMacroBinOwnership> {
    if settlements.is_empty() {
        return None;
    }
    let halo = halo_m.max(0);
    let min = Point::new(
        bin.x.saturating_mul(SETTLEMENT_MACRO_BIN_METRES),
        bin.y.saturating_mul(SETTLEMENT_MACRO_BIN_METRES),
    );
    let max = Point::new(
        min.x.saturating_add(SETTLEMENT_MACRO_BIN_METRES),
        min.y.saturating_add(SETTLEMENT_MACRO_BIN_METRES),
    );
    let padded_min = Point::new(min.x.saturating_sub(halo), min.y.saturating_sub(halo));
    let padded_max = Point::new(max.x.saturating_add(halo), max.y.saturating_add(halo));
    let center = Point::new(
        min.x + SETTLEMENT_MACRO_BIN_METRES / 2,
        min.y + SETTLEMENT_MACRO_BIN_METRES / 2,
    );
    let primary = voronoi_nearest_settlement_owner(settlements, center)?;

    let x0 = f64::from(padded_min.x);
    let y0 = f64::from(padded_min.y);
    let x1 = f64::from(padded_max.x);
    let y1 = f64::from(padded_max.y);
    let rect_poly = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];

    let mut halo_owner_ids = Vec::new();
    let mut poly = Vec::with_capacity(12);
    let mut next_poly = Vec::with_capacity(12);

    for s in settlements {
        poly.clear();
        poly.extend_from_slice(&rect_poly);
        let sx = f64::from(s.center.x);
        let sy = f64::from(s.center.y);
        let s_norm2 = sx * sx + sy * sy;

        for t in settlements {
            if t.id == s.id {
                continue;
            }
            if t.center == s.center {
                if t.id < s.id {
                    poly.clear();
                    break;
                }
                continue;
            }
            let tx = f64::from(t.center.x);
            let ty = f64::from(t.center.y);
            let nx = tx - sx;
            let ny = ty - sy;
            // Conservative tie-preserving epsilon so bisector boundary ties are never missed.
            let rhs = 0.5 * ((tx * tx + ty * ty) - s_norm2) + 1.0e-5;

            // Fast AABB reject/accept before clipping polygon vertices.
            let min_x = if nx >= 0.0 { x0 } else { x1 };
            let max_x = if nx >= 0.0 { x1 } else { x0 };
            let min_y = if ny >= 0.0 { y0 } else { y1 };
            let max_y = if ny >= 0.0 { y1 } else { y0 };
            if nx * min_x + ny * min_y > rhs {
                poly.clear();
                break;
            }
            if nx * max_x + ny * max_y <= rhs {
                continue;
            }

            clip_convex_polygon_halfplane(&poly, nx, ny, rhs, &mut next_poly);
            std::mem::swap(&mut poly, &mut next_poly);
            if poly.is_empty() {
                break;
            }
        }

        if !poly.is_empty() {
            halo_owner_ids.push(s.id);
        }
    }

    if !halo_owner_ids.contains(&primary.id) {
        halo_owner_ids.push(primary.id);
    }
    halo_owner_ids.sort_unstable();
    halo_owner_ids.dedup();

    Some(SettlementMacroBinOwnership {
        bin,
        min,
        max,
        halo_m: halo,
        padded_min,
        padded_max,
        primary_owner_id: primary.id,
        halo_owner_ids,
    })
}

fn clip_convex_polygon_halfplane(
    poly: &[[f64; 2]],
    nx: f64,
    ny: f64,
    rhs: f64,
    out: &mut Vec<[f64; 2]>,
) {
    out.clear();
    if poly.is_empty() {
        return;
    }
    let mut prev = poly[poly.len() - 1];
    let mut prev_val = nx * prev[0] + ny * prev[1] - rhs;
    let mut prev_in = prev_val <= 0.0;

    for &curr in poly {
        let curr_val = nx * curr[0] + ny * curr[1] - rhs;
        let curr_in = curr_val <= 0.0;
        if curr_in != prev_in {
            let denom = prev_val - curr_val;
            if denom.abs() > 1.0e-15 {
                let t = (prev_val / denom).clamp(0.0, 1.0);
                out.push([
                    prev[0] + (curr[0] - prev[0]) * t,
                    prev[1] + (curr[1] - prev[1]) * t,
                ]);
            }
        }
        if curr_in {
            out.push(curr);
        }
        prev = curr;
        prev_val = curr_val;
        prev_in = curr_in;
    }
}

pub const REGIONAL_STAGE_SPECS: &[StageSpec] = &[
    StageSpec {
        name: "stitched_roads",
        depends_on: &[],
        input_halo_m: 48,
    },
    StageSpec {
        name: "county_joins",
        depends_on: &["stitched_roads"],
        input_halo_m: 240,
    },
    StageSpec {
        name: "farmsteads",
        depends_on: &["stitched_roads", "county_joins"],
        input_halo_m: 64,
    },
    StageSpec {
        name: "downtown_landmarks",
        depends_on: &["stitched_roads"],
        input_halo_m: 64,
    },
    StageSpec {
        name: "public_courts",
        depends_on: &["stitched_roads", "downtown_landmarks"],
        input_halo_m: 48,
    },
    StageSpec {
        name: "industry",
        depends_on: &["stitched_roads", "public_courts"],
        input_halo_m: 48,
    },
    StageSpec {
        name: "civic",
        depends_on: &["stitched_roads", "industry"],
        input_halo_m: 48,
    },
    StageSpec {
        name: "fringe",
        depends_on: &["civic"],
        input_halo_m: 32,
    },
    StageSpec {
        name: "estates",
        depends_on: &["fringe"],
        input_halo_m: 48,
    },
    StageSpec {
        name: "medical_district",
        depends_on: &["estates"],
        input_halo_m: 48,
    },
    StageSpec {
        name: "tracts",
        depends_on: &["medical_district"],
        input_halo_m: 48,
    },
    StageSpec {
        name: "urban_link",
        depends_on: &["tracts"],
        input_halo_m: 48,
    },
    StageSpec {
        name: "lodging",
        depends_on: &["urban_link"],
        input_halo_m: 48,
    },
    StageSpec {
        name: "zoning_and_parking",
        depends_on: &["lodging"],
        input_halo_m: 32,
    },
    StageSpec {
        name: "works_district",
        depends_on: &["zoning_and_parking"],
        input_halo_m: 48,
    },
    StageSpec {
        name: "highstreet",
        depends_on: &["works_district"],
        input_halo_m: 32,
    },
    StageSpec {
        name: "rural_industry",
        depends_on: &["farmsteads", "highstreet"],
        input_halo_m: 64,
    },
    StageSpec {
        name: "transit_and_airports",
        depends_on: &["rural_industry"],
        input_halo_m: 96,
    },
    StageSpec {
        name: "surface_rail",
        depends_on: &["rural_industry", "transit_and_airports"],
        input_halo_m: 64,
    },
    StageSpec {
        name: "venues_v2",
        depends_on: &["highstreet", "transit_and_airports"],
        input_halo_m: 32,
    },
    StageSpec {
        name: "rural_parcels",
        depends_on: &["farmsteads", "surface_rail"],
        input_halo_m: 48,
    },
    StageSpec {
        name: "utilities",
        depends_on: &["zoning_and_parking", "surface_rail", "venues_v2"],
        input_halo_m: 16,
    },
    StageSpec {
        name: "district_canopy",
        depends_on: &["utilities", "rural_parcels"],
        input_halo_m: 16,
    },
];

// Registration, ownership, collision and the surface survey share one
// order. Expand it statically on the hot path. The rail survey must
// stop before the layers that consume its own result.
macro_rules! built_sites {
    ($visit:ident) => {
        $visit!(
            PreservesMarketLayer,
            AirportLinkLayer,
            AirportLayer,
            SubwayLayer,
            SubwayTransferLayer,
            AirportCoachLayer,
            BusLayer,
            CivicCrossingMarkerLayer,
            PostalLayer,
            LivestockFarmLayer,
            FeedMillLayer,
            OilseedPressLayer,
            ConstructionLayer,
            GrainElevatorLayer,
            WorksDistrictLayer,
            ParkingLayer,
            HighStreetLayer,
            HallHotelLayer,
            HotelLayer,
            MotelLayer,
            MedicalCampusLayer,
            MarketReceivingLayer,
            PublicCourtsLayer,
            IndustryLayer,
            CivicLayer,
            FringeLayer,
            EstateLayer,
            TractLayer,
            UrbanLayer,
            VenuesV2Layer,
            NtsMicroLayer,
        );
    };
}

macro_rules! remaining_layers {
    ($visit:ident) => {
        built_sites!($visit);
        $visit!(SurfaceRailLayer, RuralParcelsLayer, UtilitiesLayer);
    };
}

/// Ordered registry of `SiteLayer` implementations evaluated uniformly by `resolve_tile`,
/// `building_id_at`, `buildings_in_chunk`, and `ground_detail_blocks_at`.
pub struct LayerRegistry {
    layers: Vec<Box<dyn SiteLayer>>,
}

impl Default for LayerRegistry {
    fn default() -> Self {
        Self::standard()
    }
}

impl LayerRegistry {
    pub fn standard() -> Self {
        let mut layers: Vec<Box<dyn SiteLayer>> = vec![
            Box::new(UrbanThirdPlacesLayer),
            Box::new(ModularVariantsLayer),
        ];
        macro_rules! register {
            ($($layer:ident),* $(,)?) => {
                $(layers.push(Box::new($layer));)*
            };
        }
        remaining_layers!(register);
        Self { layers }
    }

    pub fn layers(&self) -> &[Box<dyn SiteLayer>] {
        &self.layers
    }

    pub fn tile_at(&self, world: &RegionalWorld, point: Point, elevation_m: u16) -> Option<Tile> {
        world
            .venue_ground(point)
            .map(|ground| ground.tile(point, elevation_m))
            .or_else(|| self.remaining_tile(world, point, elevation_m))
    }

    pub(super) fn remaining_tile(
        &self,
        world: &RegionalWorld,
        point: Point,
        elevation_m: u16,
    ) -> Option<Tile> {
        self.remaining_before_rail(world, point, elevation_m)
            .or_else(|| SurfaceRailLayer.tile_at(world, point, elevation_m))
            .or_else(|| RuralParcelsLayer.tile_at(world, point, elevation_m))
            .or_else(|| UtilitiesLayer.tile_at(world, point, elevation_m))
    }

    /// Streets within a fitted site can replace the old district grid.
    /// The rail survey needs the same ordered projection without recursing
    /// through its own tile layer.
    pub(super) fn before_rail(
        &self,
        world: &RegionalWorld,
        point: Point,
        elevation_m: u16,
    ) -> Option<Tile> {
        world
            .venue_ground(point)
            .map(|ground| ground.tile(point, elevation_m))
            .or_else(|| self.remaining_before_rail(world, point, elevation_m))
    }

    fn remaining_before_rail(
        &self,
        world: &RegionalWorld,
        point: Point,
        elevation_m: u16,
    ) -> Option<Tile> {
        macro_rules! try_tile {
            ($($layer:ident),* $(,)?) => {
                $(
                    if let Some(tile) = $layer.tile_at(world, point, elevation_m) {
                        return Some(tile);
                    }
                )*
            };
        }
        built_sites!(try_tile);
        None
    }

    pub fn building_at(&self, world: &RegionalWorld, point: Point) -> Option<Point> {
        if let Some(ground) = world.venue_ground(point) {
            return ground.owner();
        }
        self.remaining_building(world, point)
    }

    pub(super) fn remaining_building(&self, world: &RegionalWorld, point: Point) -> Option<Point> {
        macro_rules! try_bldg {
            ($($layer:ident),* $(,)?) => {
                $(
                    if let Some(id) = $layer.building_at(world, point) {
                        return Some(id);
                    }
                )*
            };
        }
        remaining_layers!(try_bldg);
        None
    }

    pub fn blocks_ground(&self, world: &RegionalWorld, point: Point) -> bool {
        if let Some(ground) = world.venue_ground(point) {
            return ground.blocks(point);
        }
        self.remaining_blocks(world, point)
    }

    pub(super) fn remaining_blocks(&self, world: &RegionalWorld, point: Point) -> bool {
        macro_rules! try_block {
            ($($layer:ident),* $(,)?) => {
                $(
                    if $layer.blocks_ground(world, point) {
                        return true;
                    }
                )*
            };
        }
        remaining_layers!(try_block);
        false
    }

    pub fn append_buildings(
        &self,
        world: &RegionalWorld,
        coord: ChunkCoord,
        out: &mut Vec<BuildingPlan>,
    ) {
        for layer in &self.layers {
            layer.buildings_in_chunk(world, coord, out);
        }
    }

    pub fn reserves_habitat(&self, world: &RegionalWorld, point: Point) -> bool {
        self.layers.iter().any(|l| l.reserves_habitat(world, point))
    }
}

struct PreservesMarketLayer;
impl SiteLayer for PreservesMarketLayer {
    fn id(&self) -> &'static str {
        "preserves_market"
    }
    fn halo_tiles(&self) -> i32 {
        4
    }
    fn tile_at(&self, _w: &RegionalWorld, _p: Point, _e: u16) -> Option<Tile> {
        None
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.preserves_markets.blocks(p)
    }
}

struct AirportLinkLayer;
impl SiteLayer for AirportLinkLayer {
    fn id(&self) -> &'static str {
        "airport_link"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.airport_links.tile(p, e)
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.airport_links.blocks(p)
    }
}

struct AirportLayer;
impl SiteLayer for AirportLayer {
    fn id(&self) -> &'static str {
        "airport"
    }
    fn halo_tiles(&self) -> i32 {
        16
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.airports.tile(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        match w.airport_at(p) {
            Some((site, AirportSurface::Terminal(_))) => Some(site.id),
            _ => None,
        }
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        w.airports.append_buildings(c, out);
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.airports.blocks(p) || w.airport_passenger_halls.blocks(p)
    }
}

struct SubwayLayer;
impl SiteLayer for SubwayLayer {
    fn id(&self) -> &'static str {
        "subway"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.subway.ground_tile(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.subway_station_on(StoreyPosition { point: p, level: 0 })
            .map(|s| s.id)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        w.subway.append_buildings(c, out);
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.subway.ground_blocks(p)
    }
}

struct SubwayTransferLayer;
impl SiteLayer for SubwayTransferLayer {
    fn id(&self) -> &'static str {
        "subway_transfer"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.subway_transfers.tile(p, e)
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.subway_transfers.blocks(p)
    }
}

struct AirportCoachLayer;
impl SiteLayer for AirportCoachLayer {
    fn id(&self) -> &'static str {
        "airport_coach"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.airport_coaches.tile(p, e)
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.airport_coaches.blocks(p)
    }
}

struct BusLayer;
impl SiteLayer for BusLayer {
    fn id(&self) -> &'static str {
        "bus"
    }
    fn halo_tiles(&self) -> i32 {
        4
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.bus.pads.contains(&p).then_some(Tile {
            terrain: Terrain::Pavement,
            feature: None,
            elevation: e.min(255) as u8,
        })
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.bus.blockers.contains(&p)
    }
}

struct CivicCrossingMarkerLayer;
impl SiteLayer for CivicCrossingMarkerLayer {
    fn id(&self) -> &'static str {
        "civic_crossing_marker"
    }
    fn halo_tiles(&self) -> i32 {
        2
    }
    fn tile_at(&self, _w: &RegionalWorld, _p: Point, _e: u16) -> Option<Tile> {
        None
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.civic_crossing_marker_at(p).is_some()
    }
}

struct PostalLayer;
impl SiteLayer for PostalLayer {
    fn id(&self) -> &'static str {
        "postal"
    }
    fn halo_tiles(&self) -> i32 {
        4
    }
    fn tile_at(&self, _w: &RegionalWorld, _p: Point, _e: u16) -> Option<Tile> {
        None
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.postal_branches.blocks_collection_cart(p)
    }
}

struct LivestockFarmLayer;
impl SiteLayer for LivestockFarmLayer {
    fn id(&self) -> &'static str {
        "livestock_farm"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        let (_, role) = w.livestock_farm_at(p)?;
        let (terrain, feature) = match role {
            LivestockTile::Vehicle => (Terrain::Road, None),
            LivestockTile::Staff | LivestockTile::Ground => (Terrain::Pavement, None),
            LivestockTile::Wall | LivestockTile::Fence => {
                (Terrain::Floor, Some(crate::Feature::Wall))
            }
            LivestockTile::Door | LivestockTile::Gate => {
                (Terrain::Floor, Some(crate::Feature::Door))
            }
            LivestockTile::Room(_) | LivestockTile::Fixture(_) => (Terrain::Floor, None),
        };
        Some(Tile {
            terrain,
            feature,
            elevation: e.min(255) as u8,
        })
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.livestock_farm_at(p)
            .and_then(|(farm, role)| role.is_building().then_some(farm.id))
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(
            w.livestock_farms_in_chunk(c)
                .filter(|farm| farm.building.tiles.iter().any(|p| p.chunk() == c))
                .map(|farm| farm.building.clone()),
        );
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.livestock_farm_at(p)
            .is_some_and(|(_, role)| role.blocks())
    }
}

struct FeedMillLayer;
impl SiteLayer for FeedMillLayer {
    fn id(&self) -> &'static str {
        "feed_mill"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        let (_, role) = w.feed_mill_at(p)?;
        let (terrain, feature) = match role {
            FeedTile::Vehicle => (Terrain::Road, None),
            FeedTile::Ground | FeedTile::Staff => (Terrain::Pavement, None),
            FeedTile::Wall => (Terrain::Floor, Some(crate::Feature::Wall)),
            FeedTile::Door => (Terrain::Floor, Some(crate::Feature::Door)),
            FeedTile::Room(_) | FeedTile::Fixture(_) => (Terrain::Floor, None),
        };
        Some(Tile {
            terrain,
            feature,
            elevation: e.min(255) as u8,
        })
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.feed_mill_at(p)
            .and_then(|(mill, role)| role.is_building().then_some(mill.id))
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(
            w.feed_mills_in_chunk(c)
                .filter(|site| site.building.tiles.iter().any(|p| p.chunk() == c))
                .map(|site| site.building.clone()),
        );
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.feed_mill_at(p).is_some_and(|(_, role)| role.blocks())
    }
}

struct OilseedPressLayer;
impl SiteLayer for OilseedPressLayer {
    fn id(&self) -> &'static str {
        "oilseed_press"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        let (_, role) = w.oilseed_at(p)?;
        let (terrain, feature) = match role {
            OilseedTile::Vehicle => (Terrain::Road, None),
            OilseedTile::Ground | OilseedTile::Staff => (Terrain::Pavement, None),
            OilseedTile::Crop => (Terrain::Field, None),
            OilseedTile::Wall => (Terrain::Floor, Some(crate::Feature::Wall)),
            OilseedTile::Door => (Terrain::Floor, Some(crate::Feature::Door)),
            OilseedTile::Room(_) | OilseedTile::Fixture(_) => (Terrain::Floor, None),
        };
        Some(Tile {
            terrain,
            feature,
            elevation: e.min(255) as u8,
        })
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.oilseed_at(p)
            .and_then(|(press, role)| role.is_building().then_some(press.id))
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(
            w.oilseed_in_chunk(c)
                .filter(|site| site.building.tiles.iter().any(|p| p.chunk() == c))
                .map(|site| site.building.clone()),
        );
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.oilseed_at(p).is_some_and(|(_, role)| role.blocks())
    }
}

struct ConstructionLayer;
impl SiteLayer for ConstructionLayer {
    fn id(&self) -> &'static str {
        "construction"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        let (_, _, role) = w.construction_at(p)?;
        let (terrain, feature) = match role {
            ConstructionTile::Vehicle => (Terrain::Road, None),
            ConstructionTile::Ground
            | ConstructionTile::Staff
            | ConstructionTile::OutdoorFixture => (Terrain::Pavement, None),
            ConstructionTile::Wall => (Terrain::Floor, Some(crate::Feature::Wall)),
            ConstructionTile::Door => (Terrain::Floor, Some(crate::Feature::Door)),
            ConstructionTile::Room(_) | ConstructionTile::Fixture(_) => (Terrain::Floor, None),
        };
        Some(Tile {
            terrain,
            feature,
            elevation: e.min(255) as u8,
        })
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.construction_at(p)
            .and_then(|(_, yard, role)| role.is_building().then_some(yard.id))
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(
            w.construction_in_chunk(c)
                .filter_map(|(_, yard)| yard.building.as_ref())
                .filter(|plan| plan.tiles.iter().any(|p| p.chunk() == c))
                .cloned(),
        );
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.construction_at(p)
            .is_some_and(|(_, _, role)| role.blocks())
    }
}

struct GrainElevatorLayer;
impl SiteLayer for GrainElevatorLayer {
    fn id(&self) -> &'static str {
        "grain_elevator"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        let (_, role) = w.grain_elevator_at(p)?;
        Some(Tile {
            terrain: match role {
                GrainTile::Vehicle | GrainTile::Scale => Terrain::Road,
                GrainTile::Crop => Terrain::Field,
                _ => Terrain::Pavement,
            },
            elevation: e.min(255) as u8,
            feature: None,
        })
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.grain_elevator_at(p)
            .is_some_and(|(_, role)| role.blocks())
    }
}

struct WorksDistrictLayer;
impl SiteLayer for WorksDistrictLayer {
    fn id(&self) -> &'static str {
        "works_district"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.works.tile(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.works_tenant_at(p).map(|addr| addr.tenant.door)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(w.works.buildings_in_chunk(c));
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.works_tenant_at(p)
            .is_some_and(|addr| addr.plan().props.iter().any(|pr| pr.point == p))
    }
}

struct ParkingLayer;
impl SiteLayer for ParkingLayer {
    fn id(&self) -> &'static str {
        "parking"
    }
    fn halo_tiles(&self) -> i32 {
        4
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.parking.tile(p, e)
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, _w: &RegionalWorld, _p: Point) -> bool {
        false
    }
}

struct HighStreetLayer;
impl SiteLayer for HighStreetLayer {
    fn id(&self) -> &'static str {
        "highstreet"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.highstreet.tile(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.highstreet
            .contains(p)
            .then(|| w.highstreet.owner_on(p, 0))
            .flatten()
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        w.highstreet.append_buildings(c, out);
    }
    fn blocks_ground(&self, _w: &RegionalWorld, _p: Point) -> bool {
        false
    }
}

struct HallHotelLayer;
impl SiteLayer for HallHotelLayer {
    fn id(&self) -> &'static str {
        "hall_hotel"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.hall_hotels.tile(w, p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.hall_hotel_building_on(p, 0).map(|b| b.site.entrance)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(w.hall_hotels.buildings_in_chunk(w, c));
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.hall_hotels.blocks_ground(w, p).unwrap_or(false)
    }
}

struct HotelLayer;
impl SiteLayer for HotelLayer {
    fn id(&self) -> &'static str {
        "hotel"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.hotels.tile(w, p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.hotel_building_at(p).map(|b| b.site.entrance)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(w.hotels.buildings_in_chunk(w, c));
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.hotels.blocks_ground(w, p).unwrap_or(false)
    }
}

struct MotelLayer;
impl SiteLayer for MotelLayer {
    fn id(&self) -> &'static str {
        "motel"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.motels.tile(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.motel_building_at(p).map(|b| b.site.entrance)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(w.motels.buildings_in_chunk(c));
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.motel_building_at(p)
            .is_some_and(|b| w.motels.cached_plan(b).props.iter().any(|pr| pr.point == p))
    }
}

struct MedicalCampusLayer;
impl SiteLayer for MedicalCampusLayer {
    fn id(&self) -> &'static str {
        "medical_campus"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.medical_campus_at(p).map(|c| c.tile(p, e))
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.medical_campus_at(p)
            .and_then(|s| s.grade_cell(p).map(|_| s.entrance))
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(
            w.medical_campuses
                .iter()
                .filter(|site| site.has_storey_in(c))
                .map(|site| site.building().clone()),
        );
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.medical_campus_at(p).is_some_and(|s| s.blocks_ground(p))
    }
}

struct MarketReceivingLayer;
impl SiteLayer for MarketReceivingLayer {
    fn id(&self) -> &'static str {
        "market_receiving"
    }
    fn halo_tiles(&self) -> i32 {
        4
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.market_receivers.tile(p, e)
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, _w: &RegionalWorld, _p: Point) -> bool {
        false
    }
}

struct PublicCourtsLayer;
impl SiteLayer for PublicCourtsLayer {
    fn id(&self) -> &'static str {
        "public_courts"
    }
    fn halo_tiles(&self) -> i32 {
        4
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.public_courts.tile(p, e)
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, _w: &RegionalWorld, _p: Point) -> bool {
        false
    }
}

struct IndustryLayer;
impl SiteLayer for IndustryLayer {
    fn id(&self) -> &'static str {
        "industry"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.industry.tile(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.industry.building_at(p)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(w.industry.buildings_in_chunk(c));
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.industrial_site_at(p).is_some_and(|s| s.blocks_ground(p))
    }
}

struct CivicLayer;
impl SiteLayer for CivicLayer {
    fn id(&self) -> &'static str {
        "civic"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.civic.tile(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        if w.version >= PARK_FIELDHOUSE_REGION_GENERATOR_VERSION
            && let Some(id) = w.civic.park_building_at(p)
        {
            return Some(id);
        }
        w.civic.building_at(p)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(w.civic.buildings_in_chunk(c));
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        if w.version >= PARK_FIELDHOUSE_REGION_GENERATOR_VERSION
            && let Some(site) = w.civic.park_site_at(p)
        {
            return site.blocks_ground(p);
        }
        w.civic_site_at(p).is_some_and(|site| {
            site.blocks_ground(p)
                || w.civic_plant_at(p)
                    .is_some_and(|plant| plant.kind.is_tree())
        })
    }
}

struct FringeLayer;
impl SiteLayer for FringeLayer {
    fn id(&self) -> &'static str {
        "fringe"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.fringe.tile(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.fringe.building_at(p)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(w.fringe.buildings_in_chunk(c));
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.fringe_tile_at(p)
            .is_some_and(|role| role == FringeTile::Planting || w.fringe.fixture_at(p))
    }
}

struct EstateLayer;
impl SiteLayer for EstateLayer {
    fn id(&self) -> &'static str {
        "estate"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.estates.tile(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.estates.building_at(p)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(w.estates.buildings_in_chunk(c));
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.employment_estate_at(p)
            .is_some_and(|s| s.blocks_ground(p))
    }
}

struct TractLayer;
impl SiteLayer for TractLayer {
    fn id(&self) -> &'static str {
        "tract"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.tracts.tile(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.tracts.building_at(p)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(w.tracts.buildings_in_chunk(c));
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.settlement_tract_at(p).is_some() && w.tracts.blocks_ground(p)
    }
}

struct UrbanLayer;
impl SiteLayer for UrbanLayer {
    fn id(&self) -> &'static str {
        "urban"
    }
    fn halo_tiles(&self) -> i32 {
        8
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.urban.tile(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.urban.building_at(p)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        out.extend(w.urban.buildings_in_chunk(c));
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.urban_district_at(p).is_some() && w.urban.blocks_ground(p)
    }
}

struct VenuesV2Layer;
impl SiteLayer for VenuesV2Layer {
    fn id(&self) -> &'static str {
        "venues_v2"
    }
    fn halo_tiles(&self) -> i32 {
        12
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.venues_v2.tile_at(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.venues_v2.building_at(p)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        w.venues_v2.append_buildings_in_chunk(c, out);
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.venues_v2.blocks_ground(p)
    }
}

struct NtsMicroLayer;
impl SiteLayer for NtsMicroLayer {
    fn id(&self) -> &'static str {
        "nts_micro"
    }
    fn halo_tiles(&self) -> i32 {
        10
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.nts_micro.tile_at(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.nts_micro.building_at(p)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        w.nts_micro.append_buildings_in_chunk(c, out);
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.nts_micro.blocks_ground(p)
    }
}

/// A claimed lot replaces the entire previous ground use. Empty pavement
/// has no owner, and clear floor has no obstacle. Neither answer should
/// make a query continue down into a retired building or studio.
pub(super) enum VenueGround<'a> {
    Public(&'a super::ThirdPlaceSite),
    Modular(&'a super::PlacedVariantSite),
    Open(Terrain),
}

impl VenueGround<'_> {
    pub(super) fn tile(&self, point: Point, elevation_m: u16) -> Tile {
        let elevation = elevation_m.min(255) as u8;
        match self {
            Self::Public(site) => site.building_tile(point, elevation),
            Self::Modular(site) => site.building_tile(point, elevation),
            Self::Open(terrain) => Tile {
                terrain: *terrain,
                feature: None,
                elevation,
            },
        }
    }

    pub(super) fn owner(&self) -> Option<Point> {
        match self {
            Self::Public(site) => Some(site.plan.id),
            Self::Modular(site) => Some(site.plan.id),
            Self::Open(_) => None,
        }
    }

    pub(super) fn blocks(&self, point: Point) -> bool {
        let slots = match self {
            Self::Public(site) => &site.fixtures,
            Self::Modular(site) => &site.fixtures,
            Self::Open(_) => return false,
        };
        slots
            .iter()
            .any(|s| s.point == point && s.kind.plumbing().is_some())
    }
}

impl RegionalWorld {
    pub(super) fn venue_ground(&self, point: Point) -> Option<VenueGround<'_>> {
        self.urban_plan
            .ground_at(point)
            .or_else(|| self.modular_variants.ground_at(point))
    }
}

struct UrbanThirdPlacesLayer;
impl SiteLayer for UrbanThirdPlacesLayer {
    fn id(&self) -> &'static str {
        "urban_third_places"
    }
    fn halo_tiles(&self) -> i32 {
        12
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.urban_plan.tile_at(p, e)
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.urban_plan.building_at(p)
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        w.urban_plan.append_buildings_in_chunk(c, out);
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.urban_plan
            .ground_at(p)
            .is_some_and(|ground| ground.blocks(p))
    }
}

struct ModularVariantsLayer;
impl SiteLayer for ModularVariantsLayer {
    fn id(&self) -> &'static str {
        "modular_variants"
    }
    fn halo_tiles(&self) -> i32 {
        16
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.modular_variants
            .ground_at(p)
            .map(|ground| ground.tile(p, e))
    }
    fn building_at(&self, w: &RegionalWorld, p: Point) -> Option<Point> {
        w.modular_variants
            .ground_at(p)
            .and_then(|ground| ground.owner())
    }
    fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord, out: &mut Vec<BuildingPlan>) {
        w.modular_variants.append_buildings_in_chunk(c, out);
    }
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.modular_variants
            .ground_at(p)
            .is_some_and(|ground| ground.blocks(p))
    }
}

struct SurfaceRailLayer;
impl SiteLayer for SurfaceRailLayer {
    fn id(&self) -> &'static str {
        "surface_rail"
    }
    fn halo_tiles(&self) -> i32 {
        4
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.rail_ground_tile(p, e)
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.surface_rail.blocks_ground(p)
    }
    fn reserves_habitat(&self, w: &RegionalWorld, p: Point) -> bool {
        w.surface_rail.tile_at(p, 0).is_some()
    }
}

struct RuralParcelsLayer;
impl SiteLayer for RuralParcelsLayer {
    fn id(&self) -> &'static str {
        "rural_parcels"
    }
    fn halo_tiles(&self) -> i32 {
        4
    }
    fn tile_at(&self, w: &RegionalWorld, p: Point, e: u16) -> Option<Tile> {
        w.rural_parcels.tile_at(w, p, e)
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.rural_parcels.blocks_ground(p)
    }
    fn reserves_habitat(&self, w: &RegionalWorld, p: Point) -> bool {
        w.rural_parcels.reserves_habitat(p)
    }
}

struct UtilitiesLayer;
impl SiteLayer for UtilitiesLayer {
    fn id(&self) -> &'static str {
        "utilities"
    }
    fn halo_tiles(&self) -> i32 {
        2
    }
    fn tile_at(&self, _w: &RegionalWorld, _p: Point, _e: u16) -> Option<Tile> {
        None
    }
    fn building_at(&self, _w: &RegionalWorld, _p: Point) -> Option<Point> {
        None
    }
    fn buildings_in_chunk(&self, _w: &RegionalWorld, _c: ChunkCoord, _o: &mut Vec<BuildingPlan>) {}
    fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> bool {
        w.utilities.blocks_ground(w, p)
    }
}

#[cfg(test)]
mod tests {
    mod parcels;
    use super::*;

    #[test]
    fn regional_stage_dag_resolves_all_stages_in_valid_topological_order() {
        let dag = StageDag::regional_siting().expect("canonical DAG must be valid");
        let names: Vec<_> = dag.names().collect();
        assert_eq!(names.len(), REGIONAL_STAGE_SPECS.len());
        let pos = |name: &str| names.iter().position(|&n| n == name).unwrap();
        for spec in REGIONAL_STAGE_SPECS {
            for dep in spec.depends_on {
                assert!(
                    pos(dep) < pos(spec.name),
                    "{dep} must precede {}",
                    spec.name
                );
            }
        }
        assert!(dag.max_input_halo_m() >= 240);
    }

    #[test]
    fn stage_dag_rejects_cycles_and_unknown_dependencies() {
        let cycle = [
            StageSpec {
                name: "a",
                depends_on: &["b"],
                input_halo_m: 0,
            },
            StageSpec {
                name: "b",
                depends_on: &["a"],
                input_halo_m: 0,
            },
        ];
        assert_eq!(
            StageDag::build(&cycle).unwrap_err(),
            StageDagError::CycleDetected
        );

        let unknown = [StageSpec {
            name: "a",
            depends_on: &["missing"],
            input_halo_m: 0,
        }];
        assert!(matches!(
            StageDag::build(&unknown),
            Err(StageDagError::UnknownDependency {
                stage: "a",
                dependency: "missing"
            })
        ));
    }

    #[test]
    fn stage_dag_parallel_waves_group_independent_stages_by_longest_dependency_depth() {
        let dag = StageDag::regional_siting().expect("canonical DAG must be valid");
        assert_eq!(dag.max_input_halo_m(), 240);

        let waves = dag.parallel_waves();
        assert!(!waves.is_empty());
        let total_grouped: usize = waves.iter().map(Vec::len).sum();
        assert_eq!(total_grouped, REGIONAL_STAGE_SPECS.len());

        // Wave 0 contains strictly root stages (`stitched_roads`).
        assert_eq!(waves[0].len(), 1);
        assert_eq!(waves[0][0].name, "stitched_roads");

        // Wave 1 must group `county_joins` and `downtown_landmarks` together in parallel.
        let wave1_names: Vec<_> = waves[1].iter().map(|s| s.name).collect();
        assert_eq!(wave1_names, vec!["county_joins", "downtown_landmarks"]);

        let mut wave_of = BTreeMap::new();
        for (w_idx, wave) in waves.iter().enumerate() {
            for spec in wave {
                assert_eq!(dag.stage_wave(spec.name), Some(w_idx));
                assert!(wave_of.insert(spec.name, w_idx).is_none());
            }
        }
        // Every stage's wave index must equal `1 + max(dep waves)` (0 for roots),
        // proving both topological safety and no intra-wave dependencies.
        for (w_idx, wave) in waves.iter().enumerate() {
            for spec in wave {
                if spec.depends_on.is_empty() {
                    assert_eq!(w_idx, 0);
                } else {
                    let max_dep = spec
                        .depends_on
                        .iter()
                        .map(|dep| wave_of[dep])
                        .max()
                        .expect("non-empty deps");
                    assert_eq!(
                        w_idx,
                        max_dep + 1,
                        "stage {} placed in wave {w_idx}, expected {}",
                        spec.name,
                        max_dep + 1
                    );
                }
            }
        }
        // Verify downstream fan-out stages co-schedule into parallel waves.
        assert_eq!(wave_of["surface_rail"], wave_of["venues_v2"]);
        assert_eq!(wave_of["rural_parcels"], wave_of["utilities"]);
        assert_eq!(wave_of["district_canopy"], waves.len() - 1);
    }

    #[test]
    fn voronoi_settlement_macro_bin_ownership_captures_240m_halo_crossings() {
        use crate::region::SettlementKind;

        let dag = StageDag::regional_siting().expect("canonical DAG");
        assert_eq!(dag.max_input_halo_m(), 240);

        // Construct two settlements whose Voronoi perpendicular bisector lies at `x = 6_120`,
        // i.e. 120 m outside bin `(0, 0)` `[0..6000]` but strictly inside its `+240 m` halo `[..6240]`.
        let settlements = [
            Settlement {
                id: 10,
                center: Point::new(3_000, 3_000),
                kind: SettlementKind::Town,
                radius: 800,
            },
            Settlement {
                id: 20,
                center: Point::new(9_240, 3_000),
                kind: SettlementKind::Town,
                radius: 800,
            },
        ];

        assert_eq!(
            voronoi_nearest_settlement_owner(&settlements, Point::new(6_050, 3_000)).map(|s| s.id),
            Some(10)
        );
        assert_eq!(
            voronoi_nearest_settlement_owner(&settlements, Point::new(6_200, 3_000)).map(|s| s.id),
            Some(20)
        );
        // Exact bisector tie at x = 6_120 breaks deterministically toward lower settlement ID (10).
        assert_eq!(
            voronoi_nearest_settlement_owner(&settlements, Point::new(6_120, 3_000)).map(|s| s.id),
            Some(10)
        );

        let bin0 = settlement_macro_bin_at(Point::new(3_000, 3_000));
        assert_eq!(bin0, Point::new(0, 0));

        // Without halo (`0 m`), bin (0, 0) `[0..6000]` lies purely in settlement 10's Voronoi cell.
        let unpadded =
            voronoi_macro_bin_settlement_owners(&settlements, bin0, 0).expect("unpadded");
        assert_eq!(unpadded.primary_owner_id, 10);
        assert_eq!(unpadded.halo_owner_ids, vec![10]);

        // With StageDag's `240 m` input halo, `[−240..6240]` crosses `x = 6_120` into settlement 20!
        let padded = dag
            .macro_bin_voronoi_owners(&settlements, bin0)
            .expect("240m halo padded");
        assert_eq!(padded.halo_m, 240);
        assert_eq!(padded.padded_min, Point::new(-240, -240));
        assert_eq!(padded.padded_max, Point::new(6_240, 6_240));
        assert_eq!(padded.primary_owner_id, 10);
        assert_eq!(padded.halo_owner_ids, vec![10, 20]);

        // Verify against a real seeded RegionAtlas across sampled macro-bins that every point
        // inside `[padded_min, padded_max]` belongs to `halo_owner_ids`.
        let world = crate::surveys::version(42, crate::PCG_V2_REGION_GENERATOR_VERSION);
        let real_settlements = world.atlas().settlements();
        for by in (-20..20).step_by(7) {
            for bx in (-15..15).step_by(5) {
                let bin = Point::new(bx, by);
                let own = dag
                    .macro_bin_voronoi_owners(real_settlements, bin)
                    .expect("real bin ownership");
                for &sy in &[
                    own.padded_min.y,
                    (own.min.y + own.max.y) / 2,
                    own.padded_max.y,
                ] {
                    for &sx in &[
                        own.padded_min.x,
                        (own.min.x + own.max.x) / 2,
                        own.padded_max.x,
                    ] {
                        let winner =
                            voronoi_nearest_settlement_owner(real_settlements, Point::new(sx, sy))
                                .expect("winner");
                        assert!(
                            own.halo_owner_ids.contains(&winner.id),
                            "bin {bin:?} missing halo Voronoi owner {} at ({sx}, {sy})",
                            winner.id
                        );
                    }
                }
            }
        }
    }
}
