//! Low cover on the finished natural ground beside and behind an ordinary compound.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    CHUNK_SIZE, Chunk, ChunkCoord, Point, Terrain, Tile,
    landscape::noise,
    regional::{HIGHSTREET_COVER_REGION_GENERATOR_VERSION, RegionalWorld},
    sample,
};

use super::TractCompound;

const HALO: i32 = 6;
const COHORT: u64 = 0xc7b1_7d88_b9c1_e465;
const DENSITY: u64 = 0x3fbd_11f8_d1f9_72db;
const POPULATION: u64 = 0xaf92_fb0f_19a1_14db;
const PALETTE: u64 = 0x69f6_3b01_a4c3_12a9;
const FORM: u64 = 0xc3cd_f982_b47e_1967;
const ROOT_OFFSET: u64 = 0x44ab_a4e3_45ac_07c8;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HighStreetPlantKind {
    Grass,
    Forbs,
    Flowers,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HighStreetPlant {
    pub at: Point,
    pub owner: Point,
    /// World X and Y centimetres from the centre of the anchor cell.
    pub offset_cm: [i8; 2],
    pub kind: HighStreetPlantKind,
    pub variant: u8,
    pub yaw: u8,
    pub radius_dm: u8,
    pub height_dm: u8,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct HighStreetCover {
    pub plants: Vec<HighStreetPlant>,
    managed: Vec<Point>,
}

impl HighStreetCover {
    /// The exact ground owned by this fit, including the gaps between clumps.
    pub fn manages(&self, point: Point) -> bool {
        self.managed.binary_search(&point).is_ok()
    }
}

struct Halo<'a> {
    site: &'a TractCompound,
    seed: u64,
    threshold: i32,
}

impl<'a> Halo<'a> {
    fn new(seed: u64, site: &'a TractCompound) -> Self {
        let [dx, dy] = site.forward;
        let threshold = [site.produce.entrance, site.stationery.entrance, site.lobby]
            .map(|p| p.x * dx + p.y * dy)
            .into_iter()
            .max()
            .unwrap_or(i32::MIN);
        Self {
            site,
            seed: sample(seed, COHORT, site.id.x, site.id.y),
            threshold,
        }
    }

    fn distance(&self, p: Point) -> Option<i32> {
        let (min, max) = self.site.bounds;
        let [dx, dy] = self.site.forward;
        let x = (min.x - p.x).max(p.x - (max.x - 1)).max(0);
        let y = (min.y - p.y).max(p.y - (max.y - 1)).max(0);
        (x.max(y) <= HALO && p.x * dx + p.y * dy > self.threshold).then_some(x * x + y * y)
    }

    fn plant(&self, at: Point) -> Option<HighStreetPlant> {
        // A coherent density field keeps quiet gaps and fuller patches within
        // the same meadow. Its thresholds are separate from model variation.
        let density = 142 + (noise(self.seed, DENSITY, at, 6) - 128) / 2;
        let population = sample(self.seed, POPULATION, at.x, at.y);
        if i32::from(population as u8) >= density {
            return None;
        }
        let palette = noise(self.seed, PALETTE, at, 7);
        let form = sample(self.seed, FORM, at.x, at.y);
        let (kind, radius_dm, height_dm) = if palette > 164 && (form as u8) < 58 {
            (HighStreetPlantKind::Flowers, 3, 3)
        } else if palette > 127 {
            (HighStreetPlantKind::Forbs, 4, 2)
        } else {
            (HighStreetPlantKind::Grass, 4, 2 + ((form >> 8) & 1) as u8)
        };
        // The full natural neighbour ring leaves room to break up tile-centred
        // rows while retaining a common root for every visual tier.
        let root = sample(self.seed, ROOT_OFFSET, at.x, at.y);
        let offset_cm = [root as u16, (root >> 16) as u16].map(|draw| (draw % 45) as i8 - 22);
        Some(HighStreetPlant {
            at,
            owner: self.site.id,
            offset_cm,
            kind,
            variant: (form >> 24) as u8,
            yaw: (form >> 32) as u8,
            radius_dm,
            height_dm,
        })
    }
}

impl RegionalWorld {
    /// Lazily fit the side and rear landscape from the final region. Chunk
    /// order does not affect assignment where two compound halos overlap.
    pub fn highstreet_cover_in_chunk(&self, coord: ChunkCoord) -> HighStreetCover {
        if self.version < HIGHSTREET_COVER_REGION_GENERATOR_VERSION {
            return HighStreetCover::default();
        }
        let mut nearby = BTreeMap::new();
        for dx in -1..=1 {
            for dy in -1..=1 {
                let adjacent =
                    ChunkCoord::new(coord.x.saturating_add(dx), coord.y.saturating_add(dy));
                for site in self.highstreet.compounds_in_chunk(adjacent) {
                    nearby.entry(site.id).or_insert(site);
                }
            }
        }
        if nearby.is_empty() {
            return HighStreetCover::default();
        }

        let origin = coord.origin();
        let end = Point::new(origin.x + CHUNK_SIZE, origin.y + CHUNK_SIZE);
        let halos: Vec<_> = nearby
            .into_values()
            .filter(|site| {
                let (min, max) = site.bounds;
                min.x - HALO < end.x
                    && max.x + HALO > origin.x
                    && min.y - HALO < end.y
                    && max.y + HALO > origin.y
            })
            .map(|site| Halo::new(self.seed, site))
            .collect();
        if halos.is_empty() {
            return HighStreetCover::default();
        }

        let overhead: BTreeSet<_> = self
            .buildings_in_chunk(coord)
            .iter()
            .filter_map(|plan| plan.resolved_storeys.as_ref())
            .flat_map(|storeys| &storeys.floors)
            .filter(|floor| floor.level > 0)
            .flat_map(|floor| &floor.cells)
            .map(|cell| cell.point)
            .filter(|p| p.chunk() == coord)
            .collect();
        let yards = self.frontage_yards_in_chunk(coord);
        let mut chunks: BTreeMap<ChunkCoord, Chunk> = BTreeMap::new();
        let mut tile = |p: Point| -> Tile {
            chunks
                .entry(p.chunk())
                .or_insert_with(|| self.chunk(p.chunk()))
                .tile(p)
                .unwrap_or_else(|| self.tile(p))
        };
        let mut cover = HighStreetCover::default();
        // Point ordering is x, then y. Both vectors retain that order.
        for x in origin.x..end.x {
            for y in origin.y..end.y {
                let at = Point::new(x, y);
                let Some((_, owner)) = halos
                    .iter()
                    .filter_map(|halo| Some(((halo.distance(at)?, halo.site.id), halo)))
                    .min_by_key(|(key, _)| *key)
                else {
                    continue;
                };
                let center = tile(at);
                if center.terrain != Terrain::Grass
                    || center.feature.is_some()
                    || overhead.contains(&at)
                    || self.compound_at(at).is_some()
                    || self.parking_pavement_at(at)
                    || self.residential_drive_at(at).is_some()
                    || self.settlement_tract_at(at).is_some()
                    || self.urban_district_at(at).is_some()
                    || self.neighborhood_park_at(at).is_some()
                    || self.civic_site_at(at).is_some()
                    || yards.iter().any(|yard| yard.surface(at).is_some())
                {
                    continue;
                }
                let natural = (-1..=1).all(|u| {
                    (-1..=1).all(|v| {
                        let t = tile(Point::new(at.x + u, at.y + v));
                        t.feature.is_none() && matches!(t.terrain, Terrain::Grass | Terrain::Forest)
                    })
                });
                if natural {
                    cover.managed.push(at);
                    cover.plants.extend(owner.plant(at));
                }
            }
        }
        cover
    }
}
