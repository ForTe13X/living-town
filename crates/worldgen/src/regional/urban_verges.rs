//! Fit layered planting to the public meadow at the edges of occupied blocks.

use std::collections::{BTreeMap, BTreeSet};

use crate::{ChunkCoord, Point, Terrain, sample};

use super::{
    ParkPlant, ParkPlantKind, RegionalWorld, TractTile, UrbanBlock, UrbanDistrict,
    landscape::envelope_clear,
};

const CLUMP: u64 = 0x8591_fdc7_fcb2_46a0;
const FORM: u64 = 0x2a46_ba11_a176_67e3;
const SIGHT_RADIUS: u32 = 6;

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct UrbanVergeAtlas {
    chunks: BTreeMap<ChunkCoord, Vec<ParkPlant>>,
}

impl UrbanVergeAtlas {
    pub(super) fn trees(&self) -> impl Iterator<Item = (ChunkCoord, ParkPlant)> + '_ {
        self.chunks.iter().flat_map(|(&coord, plants)| {
            plants
                .iter()
                .filter(|plant| plant.kind.is_tree())
                .map(move |&plant| (coord, plant))
        })
    }

    pub(super) fn intersecting(&self, footprint: &BTreeSet<Point>) -> Vec<ParkPlant> {
        let nearby: BTreeSet<_> = footprint
            .iter()
            .flat_map(|&p| {
                [-3, 3]
                    .into_iter()
                    .flat_map(move |x| [-3, 3].map(|y| Point::new(p.x + x, p.y + y).chunk()))
            })
            .collect();
        let mut affected: Vec<_> = nearby
            .into_iter()
            .filter_map(|chunk| self.chunks.get(&chunk))
            .flatten()
            .filter(|plant| {
                !envelope_clear(plant.at, i32::from(plant.radius_dm), |p| {
                    !footprint.contains(&p)
                })
            })
            .copied()
            .collect();
        affected.sort_unstable_by_key(|plant| plant.at);
        affected
    }

    pub(super) fn clear_at(&mut self, points: &[Point]) {
        let chunks: BTreeSet<_> = points.iter().map(|p| p.chunk()).collect();
        for chunk in chunks {
            if let Some(plants) = self.chunks.get_mut(&chunk) {
                plants.retain(|plant| points.binary_search(&plant.at).is_err());
            }
        }
    }

    pub(super) fn fit(world: &RegionalWorld) -> Self {
        use rayon::prelude::*;

        let mut atlas = Self::default();
        let per_district: Vec<_> = world
            .urban_districts()
            .par_iter()
            .map(|district| district_plants(world, district))
            .collect();
        for plants in per_district {
            for plant in plants.into_values() {
                atlas
                    .chunks
                    .entry(plant.at.chunk())
                    .or_default()
                    .push(plant);
            }
        }
        for plants in atlas.chunks.values_mut() {
            plants.sort_unstable_by_key(|p| p.at);
        }
        atlas
    }
}

impl RegionalWorld {
    /// Decorative trees and understory rooted in this signed chunk.
    pub fn urban_verge_plants_in_chunk(&self, coord: ChunkCoord) -> &[ParkPlant] {
        self.urban_verges
            .chunks
            .get(&coord)
            .map_or(&[], Vec::as_slice)
    }

    pub fn urban_verge_plant_at(&self, at: Point) -> Option<&ParkPlant> {
        let plants = self.urban_verge_plants_in_chunk(at.chunk());
        plants
            .binary_search_by_key(&at, |plant| plant.at)
            .ok()
            .map(|index| &plants[index])
    }
}

#[derive(Clone, Copy)]
pub(super) struct UrbanBlockEdge {
    first: Point,
    along: [i32; 2],
    pub(super) inward: [i32; 2],
    pub(super) length: i32,
}

impl UrbanBlockEdge {
    pub(super) fn of_block(block: UrbanBlock) -> [Self; 4] {
        let min = block.min;
        let max = Point::new(block.max.x - 1, block.max.y - 1);
        let x = block.max.x - min.x;
        let y = block.max.y - min.y;
        [
            Self {
                first: min,
                along: [1, 0],
                inward: [0, 1],
                length: x,
            },
            Self {
                first: Point::new(max.x, min.y),
                along: [0, 1],
                inward: [-1, 0],
                length: y,
            },
            Self {
                first: max,
                along: [-1, 0],
                inward: [0, -1],
                length: x,
            },
            Self {
                first: Point::new(min.x, max.y),
                along: [0, -1],
                inward: [1, 0],
                length: y,
            },
        ]
    }

    pub(super) fn at(self, along: i32, inward: i32) -> Point {
        Point::new(
            self.first.x + along * self.along[0] + inward * self.inward[0],
            self.first.y + along * self.along[1] + inward * self.inward[1],
        )
    }

    pub(super) fn has_curb(self, district: &UrbanDistrict, along: i32) -> bool {
        district.tile(self.at(along, -3)) == Some(TractTile::Street)
            && [-2, -1]
                .into_iter()
                .all(|offset| district.tile(self.at(along, offset)) == Some(TractTile::Sidewalk))
    }
}

fn district_plants(world: &RegionalWorld, district: &UrbanDistrict) -> BTreeMap<Point, ParkPlant> {
    // Preserve the complete crossing mouths and the public gate approaches.
    let mut keep_clear: Vec<_> = district
        .crossings()
        .iter()
        .flat_map(|c| c.entry.into_iter().chain(c.exit()))
        .collect();
    keep_clear.extend(district.park.iter().flat_map(|park| park.entrances));
    let quiet_meadow = |p: Point| {
        district.tile(p) == Some(TractTile::Meadow)
            && keep_clear
                .iter()
                .all(|&gate| distance_squared(p, gate) >= SIGHT_RADIUS.pow(2))
            && !world.parking_pavement_at(p)
            && world.residential_drive_at(p).is_none()
            && {
                let tile = world.tile(p);
                tile.terrain == Terrain::Grass && tile.feature.is_none()
            }
    };
    let district_seed = sample(world.seed(), CLUMP, district.id.x, district.id.y);
    let mut plants = BTreeMap::<Point, ParkPlant>::new();
    for edge in district
        .blocks
        .into_iter()
        .flat_map(UrbanBlockEdge::of_block)
    {
        let roll = sample(district_seed, CLUMP, edge.first.x, edge.first.y);
        let start = 7 + (roll % 4) as i32;
        let spacing = 8 + ((roll >> 3) % 4) as usize;
        for along in (start..edge.length - 7).step_by(spacing) {
            let marker = edge.at(along, 0);
            let shape = sample(district_seed, FORM, marker.x, marker.y);
            let jitter = ((shape >> 9) % 5) as i32 - 2;
            let Some(tree) = fit_tree(
                world,
                district,
                &plants,
                quiet_meadow,
                edge,
                along + jitter,
                shape,
            ) else {
                continue;
            };
            plants.insert(tree.at, tree);
            for (i, (side, setback)) in [(-3, 1), (2, -1), (3, 1), (-2, 2)].into_iter().enumerate()
            {
                let at = translate(translate(tree.at, edge.along, side), edge.inward, setback);
                if plants.contains_key(&at) {
                    continue;
                }
                let rank = sample(district_seed, FORM, at.x, at.y);
                let kind = match (i, rank % 4) {
                    (0, _) | (3, 0) => ParkPlantKind::Shrub,
                    (_, 1 | 2) => ParkPlantKind::Flowers,
                    _ => ParkPlantKind::GroundCover,
                };
                let (radius, height) = match kind {
                    ParkPlantKind::Shrub => (5, 7 + (rank % 4) as u8),
                    ParkPlantKind::Flowers => (4, 4 + (rank % 3) as u8),
                    _ => (4, 2 + (rank % 3) as u8),
                };
                if envelope_clear(at, i32::from(radius), quiet_meadow) {
                    plants.insert(at, plant(at, kind, radius, height, rank));
                }
            }
        }
    }
    plants
}

fn fit_tree(
    world: &RegionalWorld,
    district: &UrbanDistrict,
    plants: &BTreeMap<Point, ParkPlant>,
    quiet_meadow: impl Fn(Point) -> bool,
    edge: UrbanBlockEdge,
    along: i32,
    form: u64,
) -> Option<ParkPlant> {
    let depth = 2 + ((form >> 7) % 3) as i32;
    let birch = (
        ParkPlantKind::Birch,
        14 + (form % 3) as u8,
        47 + ((form >> 3) % 11) as u8,
    );
    let oak = (
        ParkPlantKind::Oak,
        17 + (form % 4) as u8,
        43 + ((form >> 3) % 10) as u8,
    );
    let profiles = if form & 3 == 0 {
        [birch, oak]
    } else {
        [oak, birch]
    };
    for u in [along, along - 1, along + 1] {
        if !edge.has_curb(district, u) {
            continue;
        }
        for setback in [depth, 2, 4, 5] {
            let at = edge.at(u, setback);
            if plants.contains_key(&at) {
                continue;
            }
            let Some(ground) = world.atlas().sample(at) else {
                continue;
            };
            for (kind, radius, height) in profiles {
                let separated = plants.values().filter(|p| p.kind.is_tree()).all(|p| {
                    distance_squared(at, p.at) * 100 > (u32::from(radius + p.radius_dm) + 7).pow(2)
                });
                if separated
                    && envelope_clear(at, i32::from(radius), |p| {
                        quiet_meadow(p)
                            && world.atlas().sample(p).is_some_and(|land| {
                                !land.water && land.elevation_m.abs_diff(ground.elevation_m) <= 1
                            })
                    })
                {
                    return Some(plant(at, kind, radius, height, form));
                }
            }
        }
    }
    None
}

fn plant(at: Point, kind: ParkPlantKind, radius_dm: u8, height_dm: u8, form: u64) -> ParkPlant {
    ParkPlant {
        at,
        kind,
        radius_dm,
        height_dm,
        variant: (form >> 32) as u8,
        yaw: (form >> 48) as u8,
    }
}

fn translate(p: Point, [x, y]: [i32; 2], n: i32) -> Point {
    Point::new(p.x + x * n, p.y + y * n)
}

fn distance_squared(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x).pow(2) + a.y.abs_diff(b.y).pow(2)
}
