//! Connected development on bounded samples of existing settlement approaches.

mod compound;
pub(in crate::regional) mod site;

pub(in crate::regional) use compound::HighStreetAtlas;
pub use compound::{
    CompoundAddress, HardwareFit, HighStreetCover, HighStreetDoorFrame, HighStreetFacade,
    HighStreetFacadeBay, HighStreetFacadeOpening, HighStreetFacadeSide, HighStreetFrontage,
    HighStreetParcels, HighStreetPlant, HighStreetPlantKind, HighStreetStudy, ShopDisplay,
    ShopDisplayKind, ShopWindow, SideReceiving, SourceFrontage, TractCompound, TractShop,
    TractShopKind,
};

use rustc_hash::{FxHashMap, FxHashSet};
use std::{cmp::Reverse, collections::BTreeSet};

use crate::{
    BuildingPlan, ChunkCoord, Feature, Point, Terrain, Tile,
    district::BuildingLot,
    region::{LandUse, Settlement, SettlementKind},
    sample,
};

use super::{RegionalWorld, distance_squared, end_of_chunk};
use site::{Frame, within};
pub use site::{SettlementTract, TractBlock, TractParcel, TractParcelKind, TractTile};

const RANK: u64 = 0x6d0d_222f_459e_29b7;
const DRAW: u64 = 0xcd64_140d_4195_3927;
const REACH: i32 = 2_000;
const PER_TIER: [usize; 4] = [8, 6, 4, 1];
const TIERS: [SettlementKind; 4] = [
    SettlementKind::Village,
    SettlementKind::Town,
    SettlementKind::Regional,
    SettlementKind::Metro,
];

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum TractRejection {
    RoadMouth,
    Terrain,
    Settlement,
    Water,
    ExistingUse,
    Grade,
    Overlap,
    Donors,
}

impl TractRejection {
    pub const ALL: [Self; 8] = [
        Self::RoadMouth,
        Self::Terrain,
        Self::Settlement,
        Self::Water,
        Self::ExistingUse,
        Self::Grade,
        Self::Overlap,
        Self::Donors,
    ];
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TractFitStats {
    pub tier: SettlementKind,
    pub candidates: usize,
    pub evaluated: usize,
    pub ground_fitted: usize,
    pub fitted: usize,
    pub activated: usize,
    rejections: [usize; TractRejection::ALL.len()],
}

impl TractFitStats {
    pub fn rejected(self, reason: TractRejection) -> usize {
        self.rejections[reason as usize]
    }
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct TractAtlas {
    tracts: Vec<SettlementTract>,
    stats: Vec<TractFitStats>,
    chunks: FxHashMap<ChunkCoord, Vec<usize>>,
    donors: FxHashSet<Point>,
    donor_chunks: FxHashMap<ChunkCoord, Vec<BuildingLot>>,
}

#[derive(Clone, Copy)]
struct Nomination {
    index: usize,
    center: Point,
    forward: [i32; 2],
    lead: i32,
    count: usize,
}

impl TractAtlas {
    pub(super) fn claims_chunk(&self, chunk: ChunkCoord) -> bool {
        self.chunks.contains_key(&chunk) || self.donor_chunks.contains_key(&chunk)
    }

    pub(super) fn extend_commercial_street(
        &mut self,
        tract: Point,
        parcels: Vec<TractParcel>,
        tiles: std::collections::BTreeMap<Point, TractTile>,
        streets: Vec<super::CommercialStreet>,
    ) {
        let Some(id) = self.tracts.iter().position(|s| s.id == tract) else {
            return;
        };
        for coordinate in tiles.keys().map(|p| p.chunk()).collect::<BTreeSet<_>>() {
            let owners = self.chunks.entry(coordinate).or_default();
            if !owners.contains(&id) {
                owners.push(id);
            }
        }
        let t = &mut self.tracts[id];
        t.parcels.extend(parcels);
        t.extension.extend(tiles);
        t.commercial_streets.extend(streets);
    }

    pub(super) fn infill_shops(&mut self, tract: Point, parcels: Vec<TractParcel>) {
        if let Some(site) = self.tracts.iter_mut().find(|site| site.id == tract) {
            // Infill may subdivide an empty end of a house's lawn. Its own bounds
            // have priority there; the house, its walk and its parking stay intact.
            site.parcels.splice(..0, parcels);
        }
    }

    pub(super) fn infill_postal(&mut self, tract: Point, parcel: TractParcel, paving: &[Point]) {
        if let Some(site) = self.tracts.iter_mut().find(|site| site.id == tract) {
            site.parcels.insert(0, parcel);
            site.infill_paths.extend(paving);
        }
    }

    pub(super) fn pave_postal_route(
        &mut self,
        tract: Point,
        paving: impl IntoIterator<Item = Point>,
    ) {
        if let Some(site) = self.tracts.iter_mut().find(|site| site.id == tract) {
            site.infill_paths.extend(paving);
        }
    }

    pub(super) fn fitted_plans_mut(&mut self) -> impl Iterator<Item = &mut crate::BuildingPlan> {
        self.tracts
            .iter_mut()
            .flat_map(|s| &mut s.parcels)
            .filter_map(|p| p.plan.as_mut())
    }
    pub(super) fn service_parcels_mut(&mut self) -> impl Iterator<Item = &mut TractParcel> {
        self.tracts
            .iter_mut()
            .flat_map(|s| &mut s.parcels)
            .filter(|p| p.kind == TractParcelKind::Service)
    }
    pub(super) fn fit_compounds(&mut self, seed: u64, version: u32) {
        use rayon::prelude::*;
        self.tracts.par_iter_mut().for_each(|tract| {
            compound::fit_sites(seed, version, tract);
        });
    }

    pub(super) fn fit_parks(&mut self, seed: u64, version: u32) {
        use rayon::prelude::*;
        self.tracts.par_iter_mut().for_each(|site| {
            site.park =
                super::NeighborhoodPark::fit(seed, version, site.tier, &site.parcels, |p| {
                    site.tile(p)
                });
        });
    }

    pub(super) fn plan(world: &RegionalWorld) -> Self {
        let mut result = Self::default();
        let Some(roads) = &world.stitched else {
            return result;
        };
        // Versions 21–39 first considered one previously published village frontage.
        // Keep its parcel addresses readable for saved worlds. Fresh worlds rank
        // every settlement and road by the same rules and use sampled nominations.
        let archived_village = (world.version < super::UNIFORM_TRACT_REGION_GENERATOR_VERSION
            && world.seed == 731)
            .then_some(410);
        for (tier, limit) in TIERS.into_iter().zip(PER_TIER) {
            let mut stats = TractFitStats {
                tier,
                candidates: 0,
                evaluated: 0,
                ground_fitted: 0,
                fitted: 0,
                activated: 0,
                rejections: [0; TractRejection::ALL.len()],
            };
            let mut anchors: Vec<_> = world
                .atlas
                .settlements()
                .iter()
                .copied()
                .filter(|anchor| anchor.kind == tier)
                .collect();
            anchors.sort_unstable_by_key(|anchor| {
                let preferred = archived_village == Some(anchor.id);
                (
                    !preferred,
                    sample(world.seed, RANK, anchor.center.x, anchor.center.y),
                    anchor.id,
                )
            });
            for anchor in anchors.into_iter().take(limit) {
                let mut exits = Vec::new();
                for link in world.atlas.roads() {
                    let other = if link.from == anchor.id {
                        link.to
                    } else if link.to == anchor.id {
                        link.from
                    } else {
                        continue;
                    };
                    let preferred = archived_village == Some(anchor.id) && other == 409;
                    exits.push((
                        !preferred,
                        Reverse(link.class),
                        sample(world.seed, DRAW, anchor.id as i32, other as i32),
                        other,
                    ));
                }
                exits.sort_unstable();
                for (ordinary, _, _, other) in exits.into_iter().take(2) {
                    let road = [anchor.id, other];
                    let limit = (2 * (anchor.radius + REACH + 300)) as usize;
                    let Some(path) = roads.route(road[0], road[1], limit) else {
                        continue;
                    };
                    let mut proposed = nominations(world.seed, anchor, &path);
                    if !ordinary
                        && let Some(index) =
                            path.iter().position(|&p| p == Point::new(-11_642, -52_156))
                    {
                        // The previously checked 56 m four-block envelope remains
                        // an ordinary fitted site with the same ownership geometry.
                        proposed.insert(
                            0,
                            Nomination {
                                index,
                                center: path[index],
                                forward: [0, 1],
                                lead: 80,
                                count: 4,
                            },
                        );
                    }
                    stats.candidates += proposed.len();
                    let mut built = false;
                    for proposal in proposed {
                        stats.evaluated += 1;
                        match result.fit(world, anchor, road, &path, proposal, &mut stats) {
                            Ok(tract) => {
                                stats.fitted += 1;
                                result.insert(tract);
                                stats.activated += 1;
                                built = true;
                                break;
                            }
                            Err(reason) => stats.rejections[reason as usize] += 1,
                        }
                    }
                    if built {
                        break;
                    }
                }
            }
            result.stats.push(stats);
        }
        result
    }

    fn fit(
        &self,
        world: &RegionalWorld,
        anchor: Settlement,
        road: [u32; 2],
        path: &[Point],
        proposal: Nomination,
        stats: &mut TractFitStats,
    ) -> Result<SettlementTract, TractRejection> {
        let frame = frontage(world, proposal)?;
        let (min, max) = frame.bounds();
        if self
            .tracts
            .iter()
            .any(|site| intersects(min, max, site.min, site.max))
        {
            return Err(TractRejection::Overlap);
        }
        fits_ground(world, anchor, frame, false)?;
        stats.ground_fitted += 1;
        let donors = self.select_donors(world, anchor, frame.center, 2 * (frame.count - 1), |_| {
            false
        });
        if donors.len() != 2 * (frame.count - 1) {
            return Err(TractRejection::Donors);
        }
        let road_approach = &path[..=proposal.index];
        if road_approach.first() != Some(&anchor.center)
            || !road_approach
                .iter()
                .all(|&point| matches!(world.tile(point).terrain, Terrain::Road | Terrain::Bridge))
        {
            return Err(TractRejection::RoadMouth);
        }
        Ok(SettlementTract::new(
            world.seed,
            world.version,
            frame,
            road,
            anchor.kind,
            Some(&donors),
            road_approach.to_vec(),
        ))
    }

    pub(super) fn select_donors(
        &self,
        world: &RegionalWorld,
        anchor: Settlement,
        near: Point,
        count: usize,
        unavailable: impl Fn(Point) -> bool,
    ) -> Vec<BuildingLot> {
        let district = world.district(anchor);
        let probe = |percent| {
            Point::new(
                anchor.center.x + (near.x - anchor.center.x) * percent / 100,
                anchor.center.y + (near.y - anchor.center.y) * percent / 100,
            )
        };
        let mut keys = BTreeSet::new();
        for center in [anchor.center, probe(38), probe(53), probe(68)] {
            let key = district.block_at(center).key;
            for y in key.y - 1..=key.y + 1 {
                for x in key.x - 1..=key.x + 1 {
                    keys.insert(Point::new(x, y));
                }
            }
        }
        let mut keys: Vec<_> = keys.into_iter().collect();
        keys.sort_unstable_by_key(|key| {
            (sample(world.seed, RANK.rotate_left(27), key.x, key.y), *key)
        });
        let mut donors = Vec::new();
        for key in keys {
            let block = district.block(key);
            for lot in world.lots_in(district, block, anchor, block.rect.min, block.rect.max) {
                if lot.is_single_house_candidate()
                    && lot.door != world.objective.door
                    && !lot.contains(world.spawn)
                    && !lot.contains(world.relay)
                    && !self.donors.contains(&lot.door)
                    && !unavailable(lot.door)
                    && !world.select_cellar(lot)
                    && world.building_id_at(lot.door) == Some(lot.door)
                    && lot.plan().dwellings.len() == 1
                {
                    donors.push(lot);
                    if donors.len() == count {
                        return donors;
                    }
                }
            }
        }
        donors
    }

    fn insert(&mut self, tract: SettlementTract) {
        let id = self.tracts.len();
        for coord in tract
            .frame
            .area()
            .map(|point| point.chunk())
            .collect::<BTreeSet<_>>()
        {
            self.chunks.entry(coord).or_default().push(id);
        }
        for parcel in &tract.parcels {
            let Some(lot) = parcel.donor_lot() else {
                continue;
            };
            self.donors.insert(lot.door);
            for coord in parcel
                .donor_tiles()
                .map(|point| point.chunk())
                .collect::<BTreeSet<_>>()
            {
                self.donor_chunks.entry(coord).or_default().push(lot);
            }
        }
        self.tracts.push(tract);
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

    fn in_chunk(&self, coord: ChunkCoord) -> impl Iterator<Item = &SettlementTract> {
        self.chunks
            .get(&coord)
            .into_iter()
            .flatten()
            .map(|&id| &self.tracts[id])
    }

    fn at(&self, point: Point) -> Option<(&SettlementTract, TractTile)> {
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
            .flat_map(|site| site.parcels.iter().map(move |parcel| (site, parcel)))
            .filter_map(move |(site, parcel)| {
                let plan = parcel.plan_ref()?;
                let grade = intersects(min, max, parcel.min, parcel.max)
                    && plan.tiles.iter().any(|&point| within(point, min, max));
                let upper =
                    site.compounds.iter().any(|c| c.lobby == plan.id)
                        && plan.resolved_storeys.as_ref().is_some_and(|levels| {
                            levels.floors.iter().skip(1).any(|floor| {
                                floor.cells.iter().any(|cell| cell.point.chunk() == coord)
                            })
                        });
                (grade || upper).then(|| plan.clone())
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

impl RegionalWorld {
    /// Add at most one town and one metropolitan edge neighborhood per world.
    /// Each new home occupies previously unbuilt ground and is counted at its new address.
    pub(super) fn extend_settled_fringe(&mut self) {
        for tier in [SettlementKind::Town, SettlementKind::Metro] {
            if let Some(site) = self.fringe_extension_candidate(tier) {
                self.tracts.insert(site);
            }
        }
    }

    fn fringe_extension_candidate(&self, tier: SettlementKind) -> Option<SettlementTract> {
        use rayon::prelude::*;
        let roads = self.stitched.as_ref()?;
        let mut anchors: Vec<_> = self
            .atlas
            .settlements()
            .iter()
            .copied()
            .filter(|a| a.kind == tier)
            .collect();
        anchors.sort_unstable_by_key(|a| {
            sample(self.seed, RANK.rotate_left(13), a.center.x, a.center.y)
        });
        let pairs: Vec<(Settlement, u32)> = anchors
            .into_iter()
            .take(8)
            .flat_map(|anchor| {
                let mut exits: Vec<_> = self
                    .atlas
                    .roads()
                    .iter()
                    .filter_map(|link| {
                        if link.from == anchor.id {
                            Some((Reverse(link.class), link.to))
                        } else if link.to == anchor.id {
                            Some((Reverse(link.class), link.from))
                        } else {
                            None
                        }
                    })
                    .collect();
                exits.sort_unstable();
                exits.into_iter().map(move |(_, other)| (anchor, other))
            })
            .collect();
        pairs.into_par_iter().find_map_first(|(anchor, other)| {
            let limit = (2 * (anchor.radius + REACH + 300)) as usize;
            let path = roads.route(anchor.id, other, limit)?;
            for proposal in nominations(self.seed, anchor, &path) {
                let Ok(frame) = frontage(self, proposal) else {
                    continue;
                };
                if fits_ground(self, anchor, frame, true).is_err() {
                    continue;
                }
                let approach = &path[..=proposal.index];
                if approach.first() == Some(&anchor.center)
                    && approach
                        .par_iter()
                        .all(|&p| matches!(self.tile(p).terrain, Terrain::Road | Terrain::Bridge))
                {
                    return Some(SettlementTract::new(
                        self.seed,
                        self.version,
                        frame,
                        [anchor.id, other],
                        tier,
                        None,
                        approach.to_vec(),
                    ));
                }
            }
            None
        })
    }

    pub fn settlement_tracts(&self) -> &[SettlementTract] {
        &self.tracts.tracts
    }

    pub fn settlement_tract_at(&self, point: Point) -> Option<&SettlementTract> {
        self.tracts.at(point).map(|(site, _)| site)
    }

    pub fn settlement_tract_tile_at(&self, point: Point) -> Option<TractTile> {
        self.tracts.at(point).map(|(_, role)| role)
    }

    pub fn settlement_tracts_in_chunk(&self, coord: ChunkCoord) -> Vec<&SettlementTract> {
        self.tracts.in_chunk(coord).collect()
    }

    pub fn tract_donor_at(&self, point: Point) -> Option<Point> {
        self.tracts.donor_at(point)
    }

    pub fn tract_fit_statistics(&self) -> &[TractFitStats] {
        &self.tracts.stats
    }
}

fn nominations(seed: u64, anchor: Settlement, road: &[Point]) -> Vec<Nomination> {
    let min = i64::from(anchor.radius + 60).pow(2);
    let max = i64::from(anchor.radius + REACH - 200).pow(2);
    let phase = (sample(seed, DRAW, anchor.center.x, anchor.center.y) % 91) as usize;
    let mut points: Vec<_> = (8 + phase..road.len().saturating_sub(8))
        .step_by(112)
        .filter(|&index| (min..max).contains(&distance_squared(road[index], anchor.center)))
        .collect();
    points.sort_unstable_by_key(|&index| (sample(seed, RANK, road[index].x, road[index].y), index));
    let mut candidates = Vec::new();
    for index in points.into_iter().take(12) {
        let center = road[index];
        let [a, b] = [road[index - 8], road[index + 8]];
        let side = if a.x.abs_diff(b.x) >= a.y.abs_diff(b.y) {
            [0, 1]
        } else {
            [1, 0]
        };
        let roll = sample(seed, DRAW, center.x, center.y);
        let sign = if roll & 1 == 0 { 1 } else { -1 };
        let lead = 12 + ((roll >> 4) % 13) as i32;
        for forward in [side.map(|axis| axis * sign), side.map(|axis| -axis * sign)] {
            for count in [4, 3] {
                candidates.push(Nomination {
                    index,
                    center,
                    forward,
                    lead,
                    count,
                });
            }
        }
    }
    candidates
}

fn frontage(world: &RegionalWorld, proposal: Nomination) -> Result<Frame, TractRejection> {
    let mut frame = Frame {
        center: proposal.center,
        forward: proposal.forward,
        shoulders: [0; 7],
        start: 0,
        count: proposal.count,
    };
    let road = |p| world.tile(p).terrain == Terrain::Road && world.atlas.is_dry_ground(p);
    for (index, across) in (-3..=3).enumerate() {
        if !road(frame.world(across, 0)) {
            return Err(TractRejection::RoadMouth);
        }
        let step = (1..=32)
            .find(|&y| !road(frame.world(across, y)))
            .ok_or(TractRejection::RoadMouth)?;
        let ground = world
            .atlas
            .sample(frame.world(across, step))
            .ok_or(TractRejection::RoadMouth)?;
        let edge = world
            .atlas
            .sample(frame.world(across, step - 1))
            .ok_or(TractRejection::RoadMouth)?;
        if ground.elevation_m.abs_diff(edge.elevation_m) > 1 {
            return Err(TractRejection::RoadMouth);
        }
        frame.shoulders[index] = step - 1;
    }
    frame.start = frame.shoulders.iter().copied().max().unwrap_or(0) + proposal.lead;
    Ok(frame)
}

fn fits_ground(
    world: &RegionalWorld,
    anchor: Settlement,
    frame: Frame,
    extension: bool,
) -> Result<(), TractRejection> {
    use TractRejection::*;
    let limit = i64::from(anchor.radius + REACH).pow(2);
    let clear = world.vacancy_survey();
    let eligible = |point| {
        let sample = world.atlas.sample(point).ok_or(Terrain)?;
        if sample.settlement.is_some() || distance_squared(point, anchor.center) >= limit {
            return Err(Settlement);
        }
        if !world.atlas.is_dry_ground(point) {
            return Err(Water);
        }
        if sample.land_use != LandUse::Pasture
            && !(extension && sample.land_use == LandUse::Cropland)
        {
            return Err(Terrain);
        }
        if !clear(point) {
            return Err(ExistingUse);
        }
        let old = if extension {
            world.tile(point)
        } else {
            world.compose(point, sample, None)
        };
        if (old.terrain != crate::Terrain::Grass
            && !(extension && old.terrain == crate::Terrain::Field))
            || old.feature.is_some()
        {
            return Err(ExistingUse);
        }
        Ok(sample.elevation_m)
    };
    let mut low = u16::MAX;
    let mut high = 0;
    let coarse = [(-52, 8), (52, 8), (-52, 104), (52, 104), (0, 60)];
    for p in coarse
        .into_iter()
        .map(|(x, y)| frame.world(x, frame.start + y))
        .filter(|&point| frame.owns(point))
        .chain(frame.area())
    {
        let height = eligible(p)?;
        low = low.min(height);
        high = high.max(height);
        if high - low > 6 {
            return Err(Grade);
        }
    }
    Ok(())
}

fn intersects(a: Point, b: Point, c: Point, d: Point) -> bool {
    a.x < d.x && c.x < b.x && a.y < d.y && c.y < b.y
}
