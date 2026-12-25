//! Bounded employment-plot fits off the existing county junction network.

mod site;

use rustc_hash::FxHashMap;
use std::collections::{BTreeMap, BTreeSet};

use crate::{
    BuildingPlan, ChunkCoord, Feature, Point, Terrain, Tile,
    region::{LandUse, Settlement},
    sample,
};

use super::{RegionalWorld, distance_squared, roads::append_route};
use site::{DRIVE_WIDTH, within};
pub use site::{EmploymentEstate, EstateBuilding, EstateBuildingKind, EstateTile};

const RANK: u64 = 0xc4cf_177d_eefd_a6b1;
const BIN: i32 = 12_000;
const AUDIT_PER_BAND: usize = 144;
const ACTIVE_PER_BAND: usize = 24;
const CROP_PERCENT: usize = 15;
const MAX_GRADE: u16 = 5;

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum EstateRoadSource {
    CountyJunction,
    StitchedJunction,
}

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum EstateBand {
    Near,
    Middle,
    Outer,
}

impl EstateBand {
    pub const ALL: [Self; 3] = [Self::Near, Self::Middle, Self::Outer];

    pub const fn limits_metres(self) -> [u32; 2] {
        match self {
            Self::Near => [0, 3_000],
            Self::Middle => [3_000, 6_000],
            Self::Outer => [6_000, 12_000],
        }
    }
}

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum EstateRejection {
    PublicAccess,
    OutsideRegion,
    Settlement,
    Water,
    ExistingUse,
    RoadConflict,
    Woodland,
    Cropland,
    Grade,
}

impl EstateRejection {
    pub const ALL: [Self; 9] = [
        Self::PublicAccess,
        Self::OutsideRegion,
        Self::Settlement,
        Self::Water,
        Self::ExistingUse,
        Self::RoadConflict,
        Self::Woodland,
        Self::Cropland,
        Self::Grade,
    ];
}

/// An exact inventory of nominal junctions before the bounded parcel-fit audit.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct EstateCandidateScreen {
    pub source: EstateRoadSource,
    pub junctions: usize,
    pub inside_settlement: usize,
    pub outside_bands: usize,
    pub candidates: usize,
}

/// The regional fit audit reports observed capacity in a bounded seeded sample.
/// Every evaluated candidate either has a fit or one rejection reason.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct EstateFitStats {
    pub source: EstateRoadSource,
    pub band: EstateBand,
    pub candidates: usize,
    pub evaluated: usize,
    pub fitted: usize,
    pub disjoint: usize,
    pub activated: usize,
    rejections: [usize; EstateRejection::ALL.len()],
}

impl EstateFitStats {
    pub fn rejected(self, reason: EstateRejection) -> usize {
        self.rejections[reason as usize]
    }
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct EstateAtlas {
    sites: Vec<EmploymentEstate>,
    chunks: FxHashMap<ChunkCoord, Vec<usize>>,
    fit: Vec<EstateFitStats>,
    screen: Vec<EstateCandidateScreen>,
}

struct Candidate {
    point: Point,
    settlement: u32,
    legs: Vec<Point>,
}

impl EstateAtlas {
    pub(super) fn plan(world: &RegionalWorld) -> Self {
        let mut result = Self::default();
        let mut graph = BTreeMap::<Point, Vec<Point>>::new();
        for edge in world.atlas.county_segments() {
            graph.entry(edge.from).or_default().push(edge.to);
            graph.entry(edge.to).or_default().push(edge.from);
        }
        let (centres, reach) = settlement_index(world.atlas.settlements());
        let mut candidates: [Vec<Candidate>; 3] = Default::default();
        let mut screen = EstateCandidateScreen {
            source: EstateRoadSource::CountyJunction,
            junctions: 0,
            inside_settlement: 0,
            outside_bands: 0,
            candidates: 0,
        };
        for (point, legs) in graph {
            if legs.len() < 3 {
                continue;
            }
            screen.junctions += 1;
            let Some((gap, settlement)) = nearest_settlement(point, &centres, reach) else {
                screen.outside_bands += 1;
                continue;
            };
            if gap <= 0 {
                screen.inside_settlement += 1;
            } else if let Some(band) = EstateBand::ALL
                .into_iter()
                .find(|band| gap < band.limits_metres()[1] as i32)
            {
                screen.candidates += 1;
                candidates[band as usize].push(Candidate {
                    point,
                    settlement,
                    legs,
                });
            } else {
                screen.outside_bands += 1;
            }
        }
        result.screen.push(screen);
        result.screen.push(stitched_screen(world));
        let mut disjoint = Vec::new();
        for (band, mut entries) in EstateBand::ALL.into_iter().zip(candidates) {
            entries.sort_unstable_by_key(|candidate| {
                (
                    sample(world.seed, RANK, candidate.point.x, candidate.point.y),
                    candidate.point,
                )
            });
            let mut stats = EstateFitStats {
                source: EstateRoadSource::CountyJunction,
                band,
                candidates: entries.len(),
                evaluated: 0,
                fitted: 0,
                disjoint: 0,
                activated: 0,
                rejections: [0; EstateRejection::ALL.len()],
            };
            use rayon::prelude::*;
            let batch: Vec<_> = entries.into_iter().take(AUDIT_PER_BAND).collect();
            let outcomes: Vec<_> = batch
                .into_par_iter()
                .map(|entry| fit(world, entry, band))
                .collect();
            for outcome in outcomes {
                stats.evaluated += 1;
                match outcome {
                    Ok(site) => {
                        stats.fitted += 1;
                        if disjoint
                            .iter()
                            .copied()
                            .any(|earlier| overlaps(site, earlier))
                        {
                            continue;
                        }
                        disjoint.push(site);
                        stats.disjoint += 1;
                        if stats.activated < ACTIVE_PER_BAND {
                            result.insert(site);
                            stats.activated += 1;
                        }
                    }
                    Err(reason) => stats.rejections[reason as usize] += 1,
                }
            }
            result.fit.push(stats);
        }
        result
    }

    fn insert(&mut self, site: EmploymentEstate) {
        let id = self.sites.len();
        let chunks: BTreeSet<_> = site.tiles().map(|(point, _)| point.chunk()).collect();
        self.sites.push(site);
        for coord in chunks {
            self.chunks.entry(coord).or_default().push(id);
        }
    }

    pub(super) fn in_chunk(
        &self,
        coord: ChunkCoord,
    ) -> impl Iterator<Item = EmploymentEstate> + '_ {
        self.chunks
            .get(&coord)
            .into_iter()
            .flatten()
            .map(|&id| self.sites[id])
    }

    pub(super) fn at(&self, point: Point) -> Option<(EmploymentEstate, EstateTile)> {
        self.in_chunk(point.chunk())
            .find_map(|site| site.tile(point).map(|role| (site, role)))
    }

    pub(super) fn building_at(&self, point: Point) -> Option<Point> {
        self.in_chunk(point.chunk())
            .find_map(|site| site.building_at(point).map(|b| b.id))
    }

    pub(super) fn tile(&self, point: Point, elevation_m: u16) -> Option<Tile> {
        use EstateTile::*;
        let (_, role) = self.at(point)?;
        let (terrain, feature) = match role {
            Drive | Yard | Parking | Walk => (Terrain::Pavement, None),
            Lawn => (Terrain::Grass, None),
            Planting => (Terrain::Grass, Some(Feature::Wall)),
            Wall => (Terrain::Floor, Some(Feature::Wall)),
            Door => (Terrain::Floor, Some(Feature::Door)),
            Room(_) => (Terrain::Floor, None),
        };
        Some(Tile {
            terrain,
            feature,
            elevation: elevation_m.min(255) as u8,
        })
    }

    pub(super) fn buildings_in_chunk(
        &self,
        coord: ChunkCoord,
    ) -> impl Iterator<Item = BuildingPlan> + '_ {
        let min = coord.origin();
        let max = super::end_of_chunk(min);
        self.in_chunk(coord)
            .flat_map(|estate| estate.buildings)
            .filter_map(move |building| {
                let (a, b) = building.bounds();
                if !bounds_overlap(a, b, min, max) {
                    return None;
                }
                let plan = building.plan();
                plan.tiles
                    .iter()
                    .any(|&point| within(point, min, max))
                    .then_some(plan)
            })
    }
}

impl RegionalWorld {
    pub fn employment_estates(&self) -> &[EmploymentEstate] {
        &self.estates.sites
    }

    pub fn employment_estates_in_chunk(&self, coord: ChunkCoord) -> Vec<EmploymentEstate> {
        self.estates.in_chunk(coord).collect()
    }

    pub fn employment_estate_at(&self, point: Point) -> Option<EmploymentEstate> {
        self.estates.at(point).map(|(site, _)| site)
    }

    pub fn employment_estate_tile_at(&self, point: Point) -> Option<EstateTile> {
        self.estates.at(point).map(|(_, tile)| tile)
    }

    pub fn estate_fit_statistics(&self) -> &[EstateFitStats] {
        &self.estates.fit
    }

    pub fn estate_candidate_screen(&self) -> &[EstateCandidateScreen] {
        &self.estates.screen
    }
}

fn stitched_screen(world: &RegionalWorld) -> EstateCandidateScreen {
    let mut degree = FxHashMap::<u32, usize>::default();
    for link in world.atlas.roads() {
        *degree.entry(link.from).or_default() += 1;
        *degree.entry(link.to).or_default() += 1;
    }
    // These are stitched network ties at settlement-center endpoints.
    // Crossings between unrelated geometric road legs are a separate inventory.
    let junctions = degree.values().filter(|&&links| links >= 3).count();
    EstateCandidateScreen {
        source: EstateRoadSource::StitchedJunction,
        junctions,
        inside_settlement: junctions,
        outside_bands: 0,
        candidates: 0,
    }
}

fn settlement_index(settlements: &[Settlement]) -> (FxHashMap<Point, Vec<Settlement>>, i32) {
    let mut bins = FxHashMap::<Point, Vec<Settlement>>::default();
    let mut radius = 0;
    for &settlement in settlements {
        radius = radius.max(settlement.radius);
        bins.entry(bin(settlement.center))
            .or_default()
            .push(settlement);
    }
    (bins, (12_000 + radius + BIN - 1) / BIN)
}

fn bin(point: Point) -> Point {
    Point::new(point.x.div_euclid(BIN), point.y.div_euclid(BIN))
}

fn nearest_settlement(
    point: Point,
    bins: &FxHashMap<Point, Vec<Settlement>>,
    reach: i32,
) -> Option<(i32, u32)> {
    let home = bin(point);
    (-reach..=reach)
        .flat_map(|y| {
            (-reach..=reach).filter_map(move |x| bins.get(&Point::new(home.x + x, home.y + y)))
        })
        .flatten()
        .map(|settlement| {
            (
                distance_squared(point, settlement.center).isqrt() as i32 - settlement.radius,
                settlement.id,
            )
        })
        .min()
}

fn fit(
    world: &RegionalWorld,
    entry: Candidate,
    band: EstateBand,
) -> Result<EmploymentEstate, EstateRejection> {
    use EstateRejection::*;
    let Candidate {
        point,
        settlement,
        mut legs,
    } = entry;
    if !public_road(world, point) {
        return Err(PublicAccess);
    }
    legs.retain(|&end| road_trace(world, point, along(point, end, 24)));
    if legs.len() < 3 {
        return Err(PublicAccess);
    }
    legs.sort_unstable_by_key(|end| (sample(world.seed, RANK.rotate_left(13), end.x, end.y), *end));
    let mut reason = PublicAccess;
    for end in legs.into_iter().take(2) {
        let draw = sample(
            world.seed,
            RANK.rotate_left(19),
            point.x ^ end.x,
            point.y ^ end.y,
        );
        let center = along(point, end, 92 + (draw % 45) as i32);
        if !road_trace(world, point, center) {
            continue;
        }
        let sign = if draw & (1 << 20) == 0 { 1 } else { -1 };
        let perpendicular = if point.x.abs_diff(end.x) >= point.y.abs_diff(end.y) {
            [0, sign]
        } else {
            [sign, 0]
        };
        for forward in [perpendicular, perpendicular.map(|axis| -axis)] {
            let Some((access, shoulder)) = road_shoulders(world, center, forward) else {
                continue;
            };
            let site = EmploymentEstate::new(
                world.seed,
                point,
                center,
                access,
                forward,
                shoulder,
                settlement,
                EstateRoadSource::CountyJunction,
                band,
            );
            match fits_ground(world, site) {
                Ok(()) => return Ok(site),
                Err(failure) => reason = reason.max(failure),
            }
        }
    }
    Err(reason)
}

fn along(from: Point, to: Point, metres: i32) -> Point {
    let length = distance_squared(from, to).isqrt().max(1) as i32;
    Point::new(
        from.x + (to.x - from.x) * metres / length,
        from.y + (to.y - from.y) * metres / length,
    )
}

fn public_road(world: &RegionalWorld, point: Point) -> bool {
    world.atlas.is_dry_ground(point)
        && world.tile(point).terrain == Terrain::Road
        && world
            .atlas
            .sample(point)
            .is_some_and(|sample| sample.settlement.is_none())
}

fn road_trace(world: &RegionalWorld, from: Point, to: Point) -> bool {
    let mut points = Vec::new();
    append_route(std::iter::once((from, to)), &mut points, 220);
    points.first() == Some(&from)
        && points.last() == Some(&to)
        && points.into_iter().all(|point| public_road(world, point))
}

fn road_shoulders(
    world: &RegionalWorld,
    center: Point,
    [dx, dy]: [i32; 2],
) -> Option<(Point, [i32; 5])> {
    let last_road = |x: i32| {
        let position =
            |step| Point::new(center.x + x * dy + step * dx, center.y - x * dx + step * dy);
        if !public_road(world, position(0)) {
            return None;
        }
        let step = (1..=20).find(|&step| world.tile(position(step)).terrain != Terrain::Road)?;
        let edge = position(step - 1);
        let outside = position(step);
        (world.atlas.is_dry_ground(edge)
            && world
                .atlas
                .sample(edge)?
                .elevation_m
                .abs_diff(world.atlas.sample(outside)?.elevation_m)
                <= 1)
            .then_some(step - 1)
    };
    let edge = last_road(0)?;
    let mut shoulder = [0; 5];
    for x in -DRIVE_WIDTH..=DRIVE_WIDTH {
        shoulder[(x + DRIVE_WIDTH) as usize] = last_road(x)? - edge;
    }
    let access = Point::new(center.x + dx * edge, center.y + dy * edge);
    Some((access, shoulder))
}

fn fits_ground(world: &RegionalWorld, site: EmploymentEstate) -> Result<(), EstateRejection> {
    use EstateRejection::*;
    let mut low = u16::MAX;
    let mut high = 0;
    let mut crop = 0;
    let mut total = 0;
    let crop_limit =
        (site.max.x - site.min.x) as usize * (site.max.y - site.min.y) as usize * CROP_PERCENT
            / 100;
    for (point, _) in site.tiles() {
        let Some(sample) = world.atlas.sample(point) else {
            return Err(OutsideRegion);
        };
        if sample.settlement.is_some() {
            return Err(Settlement);
        }
        if !world.atlas.is_dry_ground(point) {
            return Err(Water);
        }
        if world.site_tile(point, sample.elevation_m).is_some()
            || world
                .farmsteads
                .as_ref()
                .is_some_and(|farms| farms.tile(point).is_some())
        {
            return Err(ExistingUse);
        }
        let existing = world.compose(point, sample, None);
        match existing.terrain {
            Terrain::Forest => return Err(Woodland),
            Terrain::Road | Terrain::Bridge => return Err(RoadConflict),
            Terrain::Grass | Terrain::Field if existing.feature.is_none() => {}
            _ => return Err(ExistingUse),
        }
        match sample.land_use {
            LandUse::Woodland => return Err(Woodland),
            LandUse::Cropland => {
                crop += 1;
                if crop > crop_limit {
                    return Err(Cropland);
                }
            }
            LandUse::Pasture => {}
            _ => return Err(ExistingUse),
        }
        total += 1;
        low = low.min(sample.elevation_m);
        high = high.max(sample.elevation_m);
        if high - low > MAX_GRADE {
            return Err(Grade);
        }
    }
    if crop * 100 > total * CROP_PERCENT {
        return Err(Cropland);
    }
    Ok(())
}

fn bounds_overlap(a_min: Point, a_max: Point, b_min: Point, b_max: Point) -> bool {
    a_min.x < b_max.x && a_max.x > b_min.x && a_min.y < b_max.y && a_max.y > b_min.y
}

fn overlaps(a: EmploymentEstate, b: EmploymentEstate) -> bool {
    bounds_overlap(a.min, a.max, b.min, b.max)
}
