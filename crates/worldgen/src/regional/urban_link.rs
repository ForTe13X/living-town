//! Fit connected streets directly to ranked, existing metropolitan approaches.

mod civic_crossings;
mod crossings;
mod curves;
mod density;
mod pocket;
mod site;

use rustc_hash::{FxHashMap, FxHashSet};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
};

use crate::{
    BuildingPlan, ChunkCoord, Feature, Point, Terrain, Tile,
    district::BuildingLot,
    region::{LandUse, Settlement, SettlementKind},
    sample,
};

use super::{
    RegionalWorld, TractParcel, TractTile, distance_squared, end_of_chunk, tract::site::within,
};
pub use civic_crossings::{CivicCrossingMarker, CivicPedestrianCrossing, CivicWalkChange};
pub use crossings::{UrbanCrossing, UrbanCrossingTile};
pub use curves::{UrbanApproachCurve, UrbanCurveSample};
pub use density::UrbanDensityFitStats;
use site::{Grid, HALF};
pub use site::{UrbanBlock, UrbanBlockCoverage, UrbanDistrict, UrbanDwellingRelocation};

const RANK: u64 = 0x9374_e61e_f016_6395;
const MAX_FRINGE: i32 = 3_800;
const CROP_FRINGE: i32 = 1_050;
const MAX_CONVERTED_CROP: usize = 8_000;
const MEDIUM_SHORTLIST: usize = 24;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SiteSize {
    Compact,
    Medium,
}

impl SiteSize {
    fn dimensions(self, roll: u64) -> (i32, i32) {
        match self {
            Self::Compact => (38 + (roll % 3) as i32, 38),
            Self::Medium => (50 + (roll % 5) as i32, 70 + ((roll / 5) % 7) as i32),
        }
    }

    fn homes(self) -> usize {
        match self {
            Self::Compact => 4,
            Self::Medium => 6,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum UrbanRejection {
    RoadMouth,
    Settlement,
    Terrain,
    Water,
    ExistingUse,
    Grade,
    Overlap,
    Donors,
    Cropland,
    Parcels,
}

impl UrbanRejection {
    pub const ALL: [Self; 10] = [
        Self::RoadMouth,
        Self::Settlement,
        Self::Terrain,
        Self::Water,
        Self::ExistingUse,
        Self::Grade,
        Self::Overlap,
        Self::Donors,
        Self::Cropland,
        Self::Parcels,
    ];
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UrbanFitStats {
    pub tier: SettlementKind,
    pub eligible_settlements: usize,
    pub examined_settlements: usize,
    pub candidates: usize,
    pub evaluated: usize,
    pub ground_fitted: usize,
    pub fitted: usize,
    pub activated: usize,
    /// A bounded second fit on the already admitted medium districts in v23.
    pub density: UrbanDensityFitStats,
    reasons: [usize; UrbanRejection::ALL.len()],
}

impl UrbanFitStats {
    pub fn rejected(self, reason: UrbanRejection) -> usize {
        self.reasons[reason as usize]
    }
}

#[derive(Default)]
pub(super) struct UrbanAtlas {
    sites: Vec<UrbanDistrict>,
    stats: Vec<UrbanFitStats>,
    chunks: FxHashMap<ChunkCoord, Vec<usize>>,
    civic_markers: BTreeMap<Point, CivicCrossingMarker>,
    donors: FxHashSet<Point>,
    donor_chunks: FxHashMap<ChunkCoord, Vec<BuildingLot>>,
}

impl UrbanAtlas {
    pub(super) fn fitted_plans_mut(&mut self) -> impl Iterator<Item = &mut crate::BuildingPlan> {
        self.sites
            .iter_mut()
            .flat_map(|s| &mut s.parcels)
            .filter_map(|p| p.plan.as_mut())
    }
    pub(super) fn service_parcels_mut(&mut self) -> impl Iterator<Item = &mut TractParcel> {
        self.sites
            .iter_mut()
            .flat_map(|s| &mut s.parcels)
            .filter(|p| p.kind == super::TractParcelKind::Service)
    }
    pub(super) fn insert_service_parcel(
        &mut self,
        district: Point,
        parcel: TractParcel,
        paving: &[Point],
    ) {
        let site = self
            .sites
            .iter_mut()
            .find(|site| site.id == district)
            .expect("service parcel belongs to an existing urban district");
        site.parcels.push(parcel);
        site.infill_paths.extend(paving);
    }
    pub(super) fn pave_postal_route(
        &mut self,
        district: Point,
        paving: impl IntoIterator<Item = Point>,
    ) {
        let site = self
            .sites
            .iter_mut()
            .find(|site| site.id == district)
            .expect("postal collection belongs to an existing urban district");
        site.infill_paths.extend(paving);
    }
    pub(super) fn fit_parks(&mut self, seed: u64, version: u32) {
        use rayon::prelude::*;
        self.sites.par_iter_mut().for_each(|site| {
            site.park =
                super::NeighborhoodPark::fit(seed, version, site.tier, &site.parcels, |p| {
                    site.tile(p)
                });
        });
    }

    pub(super) fn plan(world: &RegionalWorld) -> Self {
        let mut atlas = Self::default();
        for (tier, limit) in [(SettlementKind::Metro, 1), (SettlementKind::Regional, 6)] {
            let mut anchors: Vec<_> = world
                .atlas
                .settlements()
                .iter()
                .copied()
                .filter(|a| a.kind == tier)
                .collect();
            anchors
                .sort_unstable_by_key(|a| (sample(world.seed, RANK, a.center.x, a.center.y), a.id));
            let mut stats = UrbanFitStats {
                tier,
                eligible_settlements: anchors.len(),
                examined_settlements: 0,
                candidates: 0,
                evaluated: 0,
                ground_fitted: 0,
                fitted: 0,
                activated: 0,
                density: UrbanDensityFitStats::default(),
                reasons: [0; UrbanRejection::ALL.len()],
            };
            let selected: Vec<Settlement> = anchors.into_iter().take(limit).collect();
            if selected.len() > 1 {
                use rayon::prelude::*;
                let optimistic: Vec<(Settlement, Option<UrbanDistrict>, UrbanFitStats)> = selected
                    .par_iter()
                    .copied()
                    .map(|anchor| {
                        let mut local_stats = UrbanFitStats {
                            tier,
                            eligible_settlements: 0,
                            examined_settlements: 1,
                            candidates: 0,
                            evaluated: 0,
                            ground_fitted: 0,
                            fitted: 0,
                            activated: 0,
                            density: UrbanDensityFitStats::default(),
                            reasons: [0; UrbanRejection::ALL.len()],
                        };
                        let site = atlas.fit_approaches(world, anchor, &mut local_stats);
                        (anchor, site, local_stats)
                    })
                    .collect();
                let mut accepted_boxes: Vec<(Point, Point)> = Vec::new();
                for (anchor, cand, local_stats) in optimistic {
                    let near_accepted = accepted_boxes.iter().any(|&(min, max)| {
                        let reach = anchor.radius + MAX_FRINGE + 300;
                        anchor.center.x - reach < max.x
                            && anchor.center.x + reach > min.x
                            && anchor.center.y - reach < max.y
                            && anchor.center.y + reach > min.y
                    });
                    if !near_accepted {
                        stats.examined_settlements += local_stats.examined_settlements;
                        stats.candidates += local_stats.candidates;
                        stats.evaluated += local_stats.evaluated;
                        stats.ground_fitted += local_stats.ground_fitted;
                        stats.fitted += local_stats.fitted;
                        for (dst, src) in stats.reasons.iter_mut().zip(local_stats.reasons) {
                            *dst += src;
                        }
                        if let Some(site) = cand {
                            accepted_boxes.push((site.min, site.max));
                            atlas.insert(site);
                            stats.activated += 1;
                        }
                    } else {
                        stats.examined_settlements += 1;
                        if let Some(site) = atlas.fit_approaches(world, anchor, &mut stats) {
                            accepted_boxes.push((site.min, site.max));
                            atlas.insert(site);
                            stats.activated += 1;
                        }
                    }
                }
            } else {
                for anchor in selected {
                    stats.examined_settlements += 1;
                    if let Some(site) = atlas.fit_approaches(world, anchor, &mut stats) {
                        atlas.insert(site);
                        stats.activated += 1;
                    }
                }
            }
            atlas.stats.push(stats);
        }
        if world.version >= super::URBAN_DENSITY_REGION_GENERATOR_VERSION {
            atlas.fit_density(world);
        }
        atlas
    }

    fn fit_approaches(
        &self,
        world: &RegionalWorld,
        anchor: Settlement,
        stats: &mut UrbanFitStats,
    ) -> Option<UrbanDistrict> {
        let roads = world.stitched.as_ref()?;
        let mut exits = Vec::new();
        for link in world.atlas.roads() {
            let other = if link.from == anchor.id {
                link.to
            } else if link.to == anchor.id {
                link.from
            } else {
                continue;
            };
            exits.push((
                Reverse(link.class),
                sample(
                    world.seed,
                    RANK.rotate_left(12),
                    anchor.id as i32,
                    other as i32,
                ),
                other,
            ));
        }
        exits.sort_unstable();
        let max_links = if anchor.kind == SettlementKind::Metro {
            8
        } else {
            4
        };
        let mut medium_left = if anchor.kind == SettlementKind::Metro
            || sample(
                world.seed,
                RANK.rotate_right(5),
                anchor.center.x,
                anchor.center.y,
            )
            .is_multiple_of(2)
        {
            MEDIUM_SHORTLIST
        } else {
            0
        };
        let mut fallback = None::<UrbanDistrict>;
        for (_, _, other) in exits.into_iter().take(max_links) {
            let road = [anchor.id, other];
            let Some(path) = roads.route(
                anchor.id,
                other,
                (2 * (anchor.radius + MAX_FRINGE + 400)) as usize,
            ) else {
                continue;
            };
            let options = candidates(world, anchor, &path);
            stats.candidates += options.len();
            let mut verified = 0;
            for (index, forward) in options {
                for size in [SiteSize::Medium, SiteSize::Compact] {
                    match size {
                        SiteSize::Medium if medium_left == 0 => continue,
                        SiteSize::Medium => {
                            medium_left -= 1;
                            stats.candidates += 1;
                        }
                        SiteSize::Compact
                            if fallback
                                .as_ref()
                                .is_some_and(|site| site.converted_crop_m2 == 0) =>
                        {
                            continue;
                        }
                        SiteSize::Compact => {}
                    }
                    stats.evaluated += 1;
                    match self.fit(
                        world,
                        anchor,
                        road,
                        &path,
                        index,
                        forward,
                        size,
                        &mut verified,
                        stats,
                    ) {
                        Ok(site) => {
                            stats.fitted += 1;
                            if site.converted_crop_m2 == 0
                                && (size == SiteSize::Medium || medium_left == 0)
                            {
                                return Some(site);
                            }
                            if fallback.as_ref().is_none_or(|existing| {
                                existing.converted_crop_m2 > site.converted_crop_m2
                            }) {
                                fallback = Some(site);
                            }
                        }
                        Err(reason) => stats.reasons[reason as usize] += 1,
                    }
                }
                if medium_left == 0
                    && fallback
                        .as_ref()
                        .is_some_and(|site| site.converted_crop_m2 == 0)
                {
                    return fallback;
                }
            }
        }
        fallback
    }

    #[allow(clippy::too_many_arguments)]
    fn fit(
        &self,
        world: &RegionalWorld,
        anchor: Settlement,
        road: [u32; 2],
        path: &[Point],
        index: usize,
        forward: [i32; 2],
        size: SiteSize,
        verified: &mut usize,
        stats: &mut UrbanFitStats,
    ) -> Result<UrbanDistrict, UrbanRejection> {
        use UrbanRejection::*;
        let (grid, endpoints) = grade_grid(world, path, index, forward, size)?;
        let (min, max) = grid.bounds();
        if self.sites.iter().any(|s| overlaps(s.min, s.max, min, max)) {
            return Err(Overlap);
        }
        let crop_m2 = check_terrain(world, anchor, grid)?;
        stats.ground_fitted += 1;
        if path.first() != Some(&anchor.center) {
            return Err(RoadMouth);
        }
        let last = *endpoints.iter().max().unwrap();
        while *verified <= last {
            if !matches!(
                world.tile(path[*verified]).terrain,
                crate::Terrain::Road | crate::Terrain::Bridge
            ) {
                return Err(RoadMouth);
            }
            *verified += 1;
        }
        let donors = world
            .tracts
            .select_donors(world, anchor, grid.origin, size.homes(), |id| {
                self.donors.contains(&id)
            });
        if donors.len() != size.homes() {
            return Err(Donors);
        }
        let approaches = [0, 1].map(|tap| {
            let idx = endpoints[tap];
            let mut points = path[..=idx].to_vec();
            let (x, y) = grid.local(path[idx]);
            points.extend((y + 1..=grid.shoulders[tap][HALF as usize]).map(|y| grid.at(x, y)));
            points
        });
        UrbanDistrict::compile(
            world.seed,
            grid,
            road,
            anchor.kind,
            donors,
            approaches,
            crop_m2,
        )
        .ok_or(Parcels)
    }

    fn insert(&mut self, site: UrbanDistrict) {
        let id = self.sites.len();
        for coord in site
            .grid
            .points()
            .map(|p| p.chunk())
            .collect::<BTreeSet<_>>()
        {
            self.chunks.entry(coord).or_default().push(id);
        }
        for relocation in site.dwelling_relocations() {
            index_donor(&mut self.donors, &mut self.donor_chunks, relocation);
        }
        self.sites.push(site);
    }

    pub(super) fn is_donor(&self, point: Point) -> bool {
        self.donors.contains(&point)
    }

    pub(super) fn donor_at(&self, point: Point) -> Option<Point> {
        self.donor_chunks
            .get(&point.chunk())?
            .iter()
            .find(|lot| lot.contains(point))
            .map(|lot| lot.door)
    }

    fn in_chunk(&self, coord: ChunkCoord) -> impl Iterator<Item = &UrbanDistrict> {
        self.chunks
            .get(&coord)
            .into_iter()
            .flatten()
            .map(|&id| &self.sites[id])
    }

    fn at(&self, point: Point) -> Option<(&UrbanDistrict, TractTile)> {
        self.in_chunk(point.chunk())
            .find_map(|site| site.tile(point).map(|tile| (site, tile)))
    }

    pub(super) fn building_at(&self, point: Point) -> Option<Point> {
        self.in_chunk(point.chunk())
            .find_map(|site| site.parcel_at(point).map(|parcel| parcel.id))
    }

    pub(super) fn blocks_ground(&self, point: Point) -> bool {
        self.in_chunk(point.chunk()).any(|site| {
            site.parcel_at(point)
                .is_some_and(|parcel| parcel.blocks_ground(point))
        })
    }

    pub(super) fn buildings_in_chunk(
        &self,
        coord: ChunkCoord,
    ) -> impl Iterator<Item = BuildingPlan> + '_ {
        let min = coord.origin();
        let max = end_of_chunk(min);
        self.in_chunk(coord)
            .flat_map(|site| &site.parcels)
            .filter_map(move |parcel| {
                let plan = parcel.plan_ref()?;
                (overlaps(min, max, parcel.min, parcel.max)
                    && plan.tiles.iter().any(|&p| within(p, min, max)))
                .then(|| plan.clone())
            })
    }

    pub(super) fn tile(&self, point: Point, elevation_m: u16) -> Option<Tile> {
        use TractTile::*;
        let elevation = elevation_m.min(255) as u8;
        if self.donor_at(point).is_some() {
            return Some(Tile {
                terrain: Terrain::Grass,
                feature: None,
                elevation,
            });
        }
        let (_, role) = self.at(point)?;
        let (terrain, feature) = match role {
            Street => (Terrain::Road, None),
            Sidewalk | Path => (Terrain::Pavement, None),
            Lawn | Meadow => (Terrain::Grass, None),
            Planting => (Terrain::Grass, Some(Feature::Wall)),
            ParkBench { .. } | PavilionPost => (Terrain::Pavement, Some(Feature::Wall)),
            Wall => (Terrain::Floor, Some(Feature::Wall)),
            Door => (Terrain::Floor, Some(Feature::Door)),
            Room(_) => (Terrain::Floor, None),
        };
        Some(Tile {
            terrain,
            feature,
            elevation,
        })
    }
}

fn index_donor(
    donors: &mut FxHashSet<Point>,
    chunks: &mut FxHashMap<ChunkCoord, Vec<BuildingLot>>,
    relocation: UrbanDwellingRelocation,
) {
    donors.insert(relocation.donor);
    for coord in relocation
        .donor_tiles()
        .map(|p| p.chunk())
        .collect::<BTreeSet<_>>()
    {
        chunks.entry(coord).or_default().push(relocation.lot);
    }
}

impl RegionalWorld {
    pub(super) fn fit_pocket_greens(&mut self) {
        let fits: Vec<_> = self
            .urban_districts()
            .iter()
            .map(|d| pocket::fit(self, d))
            .collect();
        for (site, park) in self.urban.sites.iter_mut().zip(fits) {
            site.pocket_green = park;
        }
    }

    pub(super) fn fit_urban_crossings(&mut self) {
        let crossings: Vec<_> = self
            .urban_districts()
            .iter()
            .map(|site| crossings::fit(self, site))
            .collect();
        for (site, crossings) in self.urban.sites.iter_mut().zip(crossings) {
            site.crossings = crossings;
        }
    }

    pub(super) fn fit_civic_crossings(&mut self) {
        let fitted: Vec<_> = self
            .urban_districts()
            .iter()
            .map(|site| civic_crossings::fit(self, site))
            .collect();
        for (site, crossing) in self.urban.sites.iter_mut().zip(fitted) {
            if let Some(crossing) = crossing {
                self.urban
                    .civic_markers
                    .extend(crossing.markers.into_iter().flatten().map(|m| (m.point, m)));
                site.crossings.push(crossing.crossing);
                site.civic_crossing = Some(crossing);
            }
        }
    }

    #[cfg(feature = "legacy-worldgen")]
    pub(super) fn fit_urban_approach_curves(&mut self) {
        self.fit_approach_curves(false);
    }

    pub(super) fn fit_rounded_urban_approach_curves(&mut self) {
        self.fit_approach_curves(true);
    }

    fn fit_approach_curves(&mut self, rounded: bool) {
        let mut reserved = BTreeSet::new();
        let fits: Vec<_> = self
            .urban_districts()
            .iter()
            .map(|district| curves::fit(self, district, &mut reserved, rounded))
            .collect();
        for (district, roads) in self.urban.sites.iter_mut().zip(fits) {
            for point in roads.iter().flat_map(|r| r.asphalt_cells()) {
                district.min.x = district.min.x.min(point.x);
                district.min.y = district.min.y.min(point.y);
                district.max.x = district.max.x.max(point.x + 1);
                district.max.y = district.max.y.max(point.y + 1);
            }
            district.curves = roads;
        }
        // Reindex the final owned cells, including new neighbouring chunks
        // and excluding any old chunks that no longer carry a district tile.
        self.urban.chunks.clear();
        for (id, district) in self.urban.sites.iter().enumerate() {
            for coord in district
                .tiles()
                .map(|(p, _)| p.chunk())
                .collect::<BTreeSet<_>>()
            {
                self.urban.chunks.entry(coord).or_default().push(id);
            }
        }
    }

    pub fn urban_districts(&self) -> &[UrbanDistrict] {
        &self.urban.sites
    }
    pub fn urban_district_at(&self, point: Point) -> Option<&UrbanDistrict> {
        self.urban.at(point).map(|(site, _)| site)
    }
    pub fn urban_district_tile_at(&self, point: Point) -> Option<TractTile> {
        self.urban.at(point).map(|(_, tile)| tile)
    }
    pub fn urban_crossing_at(&self, point: Point) -> Option<UrbanCrossingTile> {
        self.urban_district_at(point)?.crossing_at(point)
    }
    pub fn urban_approach_curve_at(&self, point: Point) -> Option<&UrbanApproachCurve> {
        self.urban_district_at(point)?.approach_curve_at(point)
    }
    pub fn urban_districts_in_chunk(&self, coord: ChunkCoord) -> Vec<&UrbanDistrict> {
        self.urban.in_chunk(coord).collect()
    }
    pub fn urban_donor_at(&self, point: Point) -> Option<Point> {
        self.urban.donor_at(point)
    }
    pub fn urban_fit_statistics(&self) -> &[UrbanFitStats] {
        &self.urban.stats
    }
}

fn candidates(world: &RegionalWorld, anchor: Settlement, path: &[Point]) -> Vec<(usize, [i32; 2])> {
    let in_scope =
        i64::from(anchor.radius + 90).pow(2)..i64::from(anchor.radius + MAX_FRINGE - 190).pow(2);
    let phase = (sample(world.seed, RANK, anchor.center.x, anchor.center.y) % 61) as usize;
    let mut points: Vec<_> = (8 + phase..path.len().saturating_sub(8))
        .step_by(102)
        .filter(|&i| in_scope.contains(&distance_squared(anchor.center, path[i])))
        .collect();
    points.sort_unstable_by_key(|&i| {
        let p = path[i];
        let pastured_edge = world
            .atlas
            .sample(p)
            .is_some_and(|sample| sample.land_use == LandUse::Pasture);
        (!pastured_edge, sample(world.seed, RANK, p.x, p.y), i)
    });
    points
        .into_iter()
        .take(16)
        .flat_map(|i| {
            let [a, b] = [path[i - 8], path[i + 8]];
            let normal = if a.x.abs_diff(b.x) >= a.y.abs_diff(b.y) {
                [0, 1]
            } else {
                [1, 0]
            };
            [(i, normal), (i, normal.map(|value| -value))]
        })
        .collect()
}

fn grade_grid(
    world: &RegionalWorld,
    path: &[Point],
    i: usize,
    forward: [i32; 2],
    size: SiteSize,
) -> Result<(Grid, [usize; 2]), UrbanRejection> {
    use UrbanRejection::RoadMouth;
    let origin = path[i];
    let (half_width, block_depth) =
        size.dimensions(sample(world.seed, RANK.rotate_left(28), origin.x, origin.y));
    let mut grid = Grid {
        origin,
        forward,
        half_width,
        block_depth,
        front: 0,
        shoulders: [[0; 7]; 2],
    };
    let mut endpoints = [0; 2];
    let dry_road = |p| world.tile(p).terrain == Terrain::Road && world.atlas.is_dry_ground(p);
    for (tap, x) in [-half_width, half_width].into_iter().enumerate() {
        let index = (i.saturating_sub(120)..=(i + 120).min(path.len() - 1))
            .filter(|&j| grid.local(path[j]).0 == x)
            .min_by_key(|&j| (grid.local(path[j]).1.abs(), j))
            .ok_or(RoadMouth)?;
        endpoints[tap] = index;
        let (_, along) = grid.local(path[index]);
        for (lane, offset) in (-HALF..=HALF).enumerate() {
            if !dry_road(grid.at(x + offset, along)) {
                return Err(RoadMouth);
            }
            let first = (along + 1..=along + 26)
                .find(|&y| !dry_road(grid.at(x + offset, y)))
                .ok_or(RoadMouth)?;
            let road = world
                .atlas
                .sample(grid.at(x + offset, first - 1))
                .ok_or(RoadMouth)?;
            let shoulder = world
                .atlas
                .sample(grid.at(x + offset, first))
                .ok_or(RoadMouth)?;
            if road.elevation_m.abs_diff(shoulder.elevation_m) > 1 {
                return Err(RoadMouth);
            }
            grid.shoulders[tap][lane] = first - 1;
        }
    }
    if endpoints[0].abs_diff(endpoints[1]) < 2 * half_width as usize {
        return Err(RoadMouth);
    }
    grid.front = grid.shoulders.into_iter().flatten().max().unwrap() + 10;
    Ok((grid, endpoints))
}

fn check_terrain(
    world: &RegionalWorld,
    anchor: Settlement,
    grid: Grid,
) -> Result<usize, UrbanRejection> {
    use UrbanRejection::*;
    let region_end = i64::from(anchor.radius + MAX_FRINGE).pow(2);
    let agricultural_end = i64::from(anchor.radius + CROP_FRINGE).pow(2);
    let inspect = |point| {
        let sample = world.atlas.sample(point).ok_or(Terrain)?;
        let distance = distance_squared(anchor.center, point);
        if sample.settlement.is_some() || distance >= region_end {
            return Err(Settlement);
        }
        if !world.atlas.is_dry_ground(point) {
            return Err(Water);
        }
        match sample.land_use {
            LandUse::Pasture => {}
            LandUse::Cropland if distance < agricultural_end => {}
            LandUse::Cropland => return Err(Cropland),
            _ => return Err(Terrain),
        }
        if world.site_tile(point, sample.elevation_m).is_some()
            || world
                .farmsteads
                .as_ref()
                .is_some_and(|farms| farms.tile(point).is_some())
        {
            return Err(ExistingUse);
        }
        let prior = world.compose(point, sample, None);
        if !matches!(prior.terrain, crate::Terrain::Grass | crate::Terrain::Field)
            || prior.feature.is_some()
        {
            return Err(ExistingUse);
        }
        Ok((sample.elevation_m, prior.terrain == crate::Terrain::Field))
    };
    let far = 2 * grid.block_depth - 8;
    for (x, y) in [
        (-32, 6),
        (32, 6),
        (-32, far),
        (32, far),
        (0, grid.block_depth),
    ] {
        inspect(grid.at(x, grid.front + y))?;
    }
    let mut low = u16::MAX;
    let mut high = 0;
    let mut crop = 0;
    for point in grid.points() {
        let (height, field) = inspect(point)?;
        low = low.min(height);
        high = high.max(height);
        if high - low > 6 {
            return Err(Grade);
        }
        crop += usize::from(field);
        if crop > MAX_CONVERTED_CROP {
            return Err(Cropland);
        }
    }
    Ok(crop)
}

fn overlaps(a: Point, b: Point, c: Point, d: Point) -> bool {
    a.x < d.x && c.x < b.x && a.y < d.y && c.y < b.y
}
