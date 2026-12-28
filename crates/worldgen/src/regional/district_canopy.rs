//! Mature street and park trees fitted after buildings, access and plats.
use rustc_hash::FxHashMap;
use std::{collections::BTreeSet, sync::OnceLock};

use crate::{CHUNK_SIZE, ChunkCoord, Point, Terrain, region::MoistureRegime, sample};

use super::{
    NeighborhoodPark, ParkKind, ParkPlant, ParkPlantKind, RegionalWorld, TractTile,
    landscape::envelope_clear, urban_verges::UrbanBlockEdge,
};

const STREET: u64 = 0xb9d2_4dc5_eb37_6b01;
const PARK: u64 = 0x268b_e862_4f25_47d5;
const FORM: u64 = 0xc182_c854_af65_b6f2;
const TREE_LIMIT: usize = 8;
const INTERSECTION_CLEARANCE: u32 = 6;
const ROOT_CLEARANCE_DM: i32 = 13;

const MACRO_BIN_METRES: i32 = 24_000;

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct CanopyMacroBin {
    parks: Vec<usize>,
    urban: Vec<usize>,
    tracts: Vec<usize>,
    #[serde(skip)]
    chunks: OnceLock<FxHashMap<ChunkCoord, Vec<ParkPlant>>>,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct DistrictCanopy {
    bins: FxHashMap<(i32, i32), CanopyMacroBin>,
    chunk_owner: FxHashMap<ChunkCoord, (i32, i32)>,
}

impl DistrictCanopy {
    pub(super) fn fit(world: &RegionalWorld) -> Self {
        let mut canopy = Self::default();
        fn assign_bounds(canopy: &mut DistrictCanopy, min: Point, max: Point) -> (i32, i32) {
            let mut target = (
                min.x.div_euclid(MACRO_BIN_METRES),
                min.y.div_euclid(MACRO_BIN_METRES),
            );
            let lo = Point::new(min.x - CHUNK_SIZE, min.y - CHUNK_SIZE).chunk();
            let hi = Point::new(max.x + CHUNK_SIZE, max.y + CHUNK_SIZE).chunk();
            let mut to_merge = Vec::new();
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    if let Some(&existing) = canopy.chunk_owner.get(&ChunkCoord::new(x, y))
                        && existing != target
                        && !to_merge.contains(&existing)
                    {
                        to_merge.push(existing);
                    }
                }
            }
            if let Some(&first) = to_merge.first() {
                target = first;
            }
            canopy.bins.entry(target).or_default();
            for other in to_merge {
                if other == target {
                    continue;
                }
                if let Some(old) = canopy.bins.remove(&other) {
                    let dst = canopy.bins.entry(target).or_default();
                    dst.parks.extend(old.parks);
                    dst.urban.extend(old.urban);
                    dst.tracts.extend(old.tracts);
                }
                for owner in canopy.chunk_owner.values_mut() {
                    if *owner == other {
                        *owner = target;
                    }
                }
            }
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    canopy.chunk_owner.insert(ChunkCoord::new(x, y), target);
                }
            }
            target
        }

        for (index, park) in world.neighborhood_parks().enumerate() {
            let key = assign_bounds(&mut canopy, park.min, park.max);
            canopy.bins.entry(key).or_default().parks.push(index);
        }
        for (index, district) in world.urban_districts().iter().enumerate() {
            let key = assign_bounds(&mut canopy, district.min, district.max);
            canopy.bins.entry(key).or_default().urban.push(index);
        }
        for (index, tract) in world.settlement_tracts().iter().enumerate() {
            let key = assign_bounds(&mut canopy, tract.min, tract.max);
            canopy.bins.entry(key).or_default().tracts.push(index);
        }
        canopy
    }

    fn build_bin(
        world: &RegionalWorld,
        bin: &CanopyMacroBin,
    ) -> FxHashMap<ChunkCoord, Vec<ParkPlant>> {
        let mut fit = Fitter {
            world,
            chunks: FxHashMap::default(),
            established: FxHashMap::default(),
        };
        for (coord, plant) in world.urban_verges.trees() {
            fit.established.entry(coord).or_default().push(plant);
        }
        let all_parks: Vec<_> = world.neighborhood_parks().collect();
        for &park_idx in &bin.parks {
            let park = all_parks[park_idx];
            for &plant in park.plants().filter(|plant| plant.kind.is_tree()) {
                fit.established
                    .entry(plant.at.chunk())
                    .or_default()
                    .push(plant);
            }
        }

        // Parks reserve their lawns first. A neighboring street row still
        // leaves the new park crowns at their fitted separation.
        for &park_idx in &bin.parks {
            fit.park(all_parks[park_idx]);
        }
        for &district_idx in &bin.urban {
            let district = &world.urban_districts()[district_idx];
            let crossing = |c: &super::UrbanCrossing| c.entry.into_iter().chain(c.exit());
            let mut approaches: Vec<_> = district
                .crossings()
                .iter()
                .chain(district.civic_crossing().map(|c| &c.crossing))
                .flat_map(crossing)
                .collect();
            approaches.extend(district.parks().flat_map(|park| park.entrances));
            let curves: BTreeSet<_> = district
                .approach_curves()
                .iter()
                .flat_map(|curve| curve.reserved_cells().iter().copied())
                .collect();
            let tile = |p| district.tile(p);
            let keep_clear = |p| {
                curves.contains(&p)
                    || approaches
                        .iter()
                        .any(|&mouth| distance_squared(p, mouth) < INTERSECTION_CLEARANCE.pow(2))
                    || district.parks().any(|park| park.tile(p).is_some())
            };
            for edge in district
                .blocks
                .into_iter()
                .flat_map(UrbanBlockEdge::of_block)
            {
                let first = edge.at(0, 0);
                let turn = sample(world.seed(), STREET, first.x, first.y);
                let spacing = 8 + (turn % 2) as usize;
                for along in (7 + ((turn >> 8) % 3) as i32..edge.length - 7).step_by(spacing) {
                    let offset = ((turn.rotate_left(along as u32) >> 10) % 3) as i32 - 1;
                    let u = along + offset;
                    if !edge.has_curb(district, u) {
                        continue;
                    }
                    fit.street_row(
                        [0, 1, 2, 3, 4].map(|depth| edge.at(u, depth)),
                        tile,
                        keep_clear,
                    );
                }
            }
        }
        for &tract_idx in &bin.tracts {
            let tract = &world.settlement_tracts()[tract_idx];
            let center = tract.street_centerline();
            let [dx, dy] = tract.forward;
            let crossing = center
                .iter()
                .copied()
                .filter(|&point| {
                    [-6, 6].into_iter().any(|side| {
                        tract.tile(shift(point, [dy, -dx], side)) == Some(TractTile::Path)
                    })
                })
                .collect::<Vec<_>>();
            let phase = (sample(world.seed(), STREET, tract.id.x, tract.id.y) % 4) as usize;
            let tile = |p| tract.tile(p);
            let keep_clear = |p| {
                crossing
                    .iter()
                    .any(|&mouth| distance_squared(p, mouth) < INTERSECTION_CLEARANCE.pow(2))
                    || tract
                        .park
                        .as_ref()
                        .is_some_and(|park| park.tile(p).is_some())
            };
            for point in center
                .iter()
                .copied()
                .take(center.len().saturating_sub(7))
                .skip(7 + phase)
                .step_by(8)
            {
                for direction in [-1, 1] {
                    let across = [dy * direction, -dx * direction];
                    if tract.tile(shift(point, across, 3)) != Some(TractTile::Street)
                        || [4, 5].into_iter().any(|n| {
                            tract.tile(shift(point, across, n)) != Some(TractTile::Sidewalk)
                        })
                    {
                        continue;
                    }
                    fit.street_row(
                        [6, 7, 8, 9, 10].map(|n| shift(point, across, n)),
                        tile,
                        keep_clear,
                    );
                }
            }
        }
        for plants in fit.chunks.values_mut() {
            plants.sort_unstable_by_key(|plant| plant.at);
        }
        fit.chunks
    }
}

impl RegionalWorld {
    pub fn public_canopy_in_chunk(&self, coord: ChunkCoord) -> &[ParkPlant] {
        let Some(&key) = self.district_canopy.chunk_owner.get(&coord) else {
            return &[];
        };
        let Some(bin) = self.district_canopy.bins.get(&key) else {
            return &[];
        };
        let chunks = bin
            .chunks
            .get_or_init(|| DistrictCanopy::build_bin(self, bin));
        chunks.get(&coord).map_or(&[], Vec::as_slice)
    }

    pub fn public_tree_at(&self, point: Point) -> Option<&ParkPlant> {
        let trees = self.public_canopy_in_chunk(point.chunk());
        trees
            .binary_search_by_key(&point, |plant| plant.at)
            .ok()
            .map(|index| &trees[index])
    }
}

struct Fitter<'a> {
    world: &'a RegionalWorld,
    chunks: FxHashMap<ChunkCoord, Vec<ParkPlant>>,
    established: FxHashMap<ChunkCoord, Vec<ParkPlant>>,
}

impl Fitter<'_> {
    fn park(&mut self, park: &NeighborhoodPark) {
        // Leave small pocket greens at their established planting scale.
        if (park.max.x - park.min.x).min(park.max.y - park.min.y) < 15
            || park.compact_birch().is_some()
        {
            return;
        }
        let clear = |p| {
            park.entrances
                .into_iter()
                .all(|gate| distance_squared(p, gate) >= 36)
                && park
                    .pavilion
                    .is_none_or(|pavilion| pavilion.roof_cell(p).is_none())
                && park
                    .pause_court()
                    .is_none_or(|court| !court.cells.contains(&p))
                && self.world.park_fieldhouse_surface_at(p).is_none()
        };
        let mut candidates: Vec<_> = park
            .tiles()
            .filter(|&(point, role)| {
                role == TractTile::Lawn
                    && distance_squared(point, park.center) >= 25
                    && clear(point)
            })
            .map(|(point, _)| (sample(self.world.seed(), PARK, point.x, point.y), point))
            .collect();
        candidates.sort_unstable();
        let limit = match park.kind {
            ParkKind::VillageGreen => 4,
            ParkKind::FormalGarden => 6,
            ParkKind::NeighborhoodSquare => 5,
        };
        let mut added = 0;
        for (rank, point) in candidates {
            if added == limit {
                break;
            }
            let moist = self
                .world
                .atlas()
                .climate_at(point)
                .is_some_and(|climate| climate.regime == MoistureRegime::Damp);
            let profile = match (park.kind, rank % 5, moist) {
                (ParkKind::FormalGarden, 0 | 1, true) => (ParkPlantKind::Birch, 23, 73),
                (_, 0 | 1, _) => (ParkPlantKind::Oak, 31, 78),
                _ => (ParkPlantKind::Elm, 32, 78),
            };
            let clear = |p| {
                park.entrances
                    .into_iter()
                    .all(|gate| distance_squared(p, gate) >= 36)
                    && park
                        .pavilion
                        .is_none_or(|pavilion| pavilion.roof_cell(p).is_none())
                    && park
                        .pause_court()
                        .is_none_or(|court| !court.cells.contains(&p))
                    && !park.plant_at(p).is_some_and(|plant| plant.kind.is_tree())
            };
            let adult = tree(point, profile, rank);
            let modest = tree(point, (profile.0, profile.1 - 5, profile.2 - 7), rank);
            let fitted = [adult, modest]
                .into_iter()
                .find(|plant| self.fits(plant, |p| park.tile(p), clear));
            if let Some(plant) = fitted {
                self.insert(plant);
                added += 1;
            }
        }
    }

    fn street_row(
        &mut self,
        cells: [Point; 5],
        tile: impl Fn(Point) -> Option<TractTile>,
        keep_clear: impl Fn(Point) -> bool,
    ) {
        let rank = sample(self.world.seed(), FORM, cells[0].x, cells[0].y);
        let radius = 29 + ((rank >> 12) % 7) as u8;
        let height = 75 + ((rank >> 20) % 11) as u8;
        for point in cells {
            let tall = tree(point, (ParkPlantKind::Elm, radius, height), rank);
            let narrow = tree(point, (ParkPlantKind::Elm, 23, 68), rank);
            if let Some(plant) = [tall, narrow]
                .into_iter()
                .find(|p| self.fits(p, &tile, |q| !keep_clear(q)))
            {
                self.insert(plant);
                return;
            }
        }
    }

    fn fits(
        &self,
        plant: &ParkPlant,
        tile: impl Fn(Point) -> Option<TractTile>,
        allow: impl Fn(Point) -> bool,
    ) -> bool {
        let root = plant.at;
        if self
            .world
            .rail_reserves_point(root, f64::from(plant.radius_dm) * 0.1 + 0.3)
        {
            return false;
        }
        let coord = root.chunk();
        if self
            .chunks
            .get(&coord)
            .is_some_and(|trees| trees.len() >= TREE_LIMIT)
        {
            return false;
        }
        if !envelope_clear(root, ROOT_CLEARANCE_DM, |p| {
            allow(p)
                && matches!(tile(p), Some(TractTile::Meadow | TractTile::Lawn))
                && self.world.tile(p).terrain == Terrain::Grass
                && self.world.residential_front_garden_at(p).is_none()
                && self.world.urban_verge_plant_at(p).is_none()
                && self.world.civic_plant_at(p).is_none()
        }) {
            return false;
        }
        for z in coord.y - 1..=coord.y + 1 {
            for x in coord.x - 1..=coord.x + 1 {
                let near = ChunkCoord::new(x, z);
                let trees = self
                    .established
                    .get(&near)
                    .into_iter()
                    .flatten()
                    .chain(self.chunks.get(&near).into_iter().flatten())
                    .chain(
                        self.world
                            .civic_plants_in_chunk(near)
                            .iter()
                            .filter(|p| p.kind.is_tree()),
                    );
                if trees.into_iter().any(|other| {
                    100 * distance_squared(root, other.at)
                        < (u32::from(plant.radius_dm) + u32::from(other.radius_dm) + 6).pow(2)
                }) {
                    return false;
                }
            }
        }
        let Some(ground) = self.world.atlas().sample(root) else {
            return false;
        };
        envelope_clear(root, i32::from(plant.radius_dm), |p| {
            if !allow(p) {
                return false;
            }
            let final_tile = self.world.tile(p);
            let terrain_fits = match tile(p) {
                Some(TractTile::Lawn | TractTile::Meadow | TractTile::Planting) => {
                    final_tile.terrain == Terrain::Grass
                }
                Some(TractTile::Sidewalk | TractTile::Path) if plant.kind == ParkPlantKind::Elm => {
                    final_tile.terrain == Terrain::Pavement
                }
                _ => false,
            };
            terrain_fits
                && final_tile.feature.is_none()
                && !self.world.parking_pavement_at(p)
                && self.world.residential_drive_at(p).is_none()
                && self.world.park_fieldhouse_surface_at(p).is_none()
                && !self.world.non_canopy_ground_detail_blocks_at(p)
                && self.world.atlas().sample(p).is_some_and(|sample| {
                    !sample.water && sample.elevation_m.abs_diff(ground.elevation_m) <= 1
                })
        })
    }

    fn insert(&mut self, plant: ParkPlant) {
        self.chunks.entry(plant.at.chunk()).or_default().push(plant);
    }
}

fn tree(at: Point, profile: (ParkPlantKind, u8, u8), rank: u64) -> ParkPlant {
    ParkPlant {
        at,
        kind: profile.0,
        radius_dm: profile.1,
        height_dm: profile.2,
        variant: (rank >> 32) as u8,
        yaw: (rank >> 48) as u8,
    }
}

fn shift(point: Point, [dx, dy]: [i32; 2], distance: i32) -> Point {
    Point::new(point.x + dx * distance, point.y + dy * distance)
}

fn distance_squared(a: Point, b: Point) -> u32 {
    let x = a.x.abs_diff(b.x).min(CHUNK_SIZE as u32 * 4);
    let y = a.y.abs_diff(b.y).min(CHUNK_SIZE as u32 * 4);
    x.pow(2) + y.pow(2)
}
