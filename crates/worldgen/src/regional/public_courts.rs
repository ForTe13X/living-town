use rustc_hash::FxHashMap;
use std::collections::{BTreeMap, BTreeSet};

use crate::{CourtKind, Point, PublicCourt, Terrain, Tile, region::Settlement};

use super::{ChunkCoord, RegionalWorld, SettlementKind, distance_squared};

mod market;

pub use market::{
    MarketPavilion, MarketPavilionKind, MarketPavilionTile, MarketStall, MarketStallKind,
};

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct CourtAtlas {
    courts: Vec<PublicCourt>,
    by_chunk: FxHashMap<ChunkCoord, Vec<usize>>,
    market_pavilions: Vec<MarketPavilion>,
    markets_by_court: FxHashMap<Point, usize>,
}

impl CourtAtlas {
    pub(super) fn claims_chunk(&self, chunk: ChunkCoord) -> bool {
        self.by_chunk.contains_key(&chunk)
    }

    pub(super) fn plan(world: &RegionalWorld) -> Self {
        use rayon::prelude::*;
        let per_settlement: Vec<Vec<PublicCourt>> = world
            .atlas
            .settlements()
            .par_iter()
            .copied()
            .map(|anchor| {
                let radius = match anchor.kind {
                    SettlementKind::Metro => 1_850,
                    SettlementKind::Regional => 460,
                    SettlementKind::Town => 185,
                    SettlementKind::Village => return Vec::new(),
                };
                let district = world.district(anchor);
                let radius_squared = i64::from(radius).pow(2);
                let mut local = Vec::new();
                for block in district.blocks_near_center(radius) {
                    let Some(court) = district.court_candidate(block) else {
                        continue;
                    };
                    if distance_squared(court.id, anchor.center) > radius_squared {
                        continue;
                    }
                    let lots: Vec<_> = world
                        .lots_in(district, block, anchor, court.min, court.max)
                        .collect();
                    let supported = |point| {
                        let sample = world.atlas.sample(point)?;
                        let tile = world.compose(point, sample, None);
                        (sample.settlement?.id == anchor.id
                            && !sample.water
                            && tile.walkable()
                            && tile.feature.is_none()
                            && matches!(tile.terrain, Terrain::Grass | Terrain::Pavement)
                            && !lots.iter().any(|lot| lot.contains(point)))
                        .then_some(tile)
                    };
                    // A through path opens onto the sidewalk in both directions
                    // along each street. A road overlay cannot occupy either mouth.
                    let sidewalks = court.entrances.into_iter().all(|point| {
                        [-2, 0, 2].into_iter().all(|dy| {
                            supported(Point::new(point.x, point.y + dy))
                                .is_some_and(|tile| tile.terrain == Terrain::Pavement)
                        })
                    });
                    if sidewalks && court.tiles().all(|(point, _)| supported(point).is_some()) {
                        local.push(court);
                    }
                }
                local
            })
            .collect();
        let mut atlas = Self::default();
        for courts in per_settlement {
            for court in courts {
                atlas.insert(court);
            }
        }
        atlas
    }

    pub(super) fn with_market_pavilions(world: &RegionalWorld) -> Self {
        use rayon::prelude::*;
        let courts = &world.public_courts;
        let mut atlas = Self {
            courts: courts.courts.clone(),
            by_chunk: courts.by_chunk.clone(),
            ..Self::default()
        };
        let built: Vec<(Settlement, MarketPavilion)> = courts
            .all()
            .par_iter()
            .filter(|court| court.kind == CourtKind::Market)
            .filter_map(|&court| {
                let anchor = world.atlas.catchment_at(court.id)?;
                let pavilion = MarketPavilion::fit(court, |point| {
                    let sample = world.atlas.sample(point)?;
                    let original = MarketPavilionTile::from(court.tile(point)?);
                    (world.tile(point) == original.project(sample.elevation_m)
                        && world.building_id_at(point).is_none())
                    .then_some(sample.elevation_m)
                })?;
                Some((anchor, pavilion))
            })
            .collect();
        let mut settlements = BTreeMap::<u32, (Settlement, Vec<MarketPavilion>)>::new();
        for (anchor, pavilion) in built {
            settlements
                .entry(anchor.id)
                .or_insert_with(|| (anchor, Vec::new()))
                .1
                .push(pavilion);
        }
        for (anchor, mut pavilions) in settlements.into_values() {
            let (limit, spacing, extension_preference): (usize, i64, i64) = match anchor.kind {
                SettlementKind::Village => continue,
                SettlementKind::Town => (1, 0, 55),
                SettlementKind::Regional => (2, 280, 130),
                SettlementKind::Metro => (12, 450, 210),
            };
            // Within a settlement, rank connected central sites first. A modest
            // preference for the longer roof rewards capacity when access is similar.
            pavilions.sort_unstable_by_key(|pavilion| {
                let radius_squared = distance_squared(anchor.center, pavilion.court.id);
                let bonus = if pavilion.kind == MarketPavilionKind::Extended {
                    extension_preference.pow(2)
                } else {
                    0
                };
                let [west, east] = pavilion.court.entrances;
                (
                    radius_squared - bonus,
                    west.x.abs_diff(east.x),
                    pavilion.court.id,
                )
            });
            let mut accepted = Vec::with_capacity(limit);
            for pavilion in pavilions {
                if accepted
                    .iter()
                    .any(|&other| distance_squared(pavilion.court.id, other) < spacing.pow(2))
                {
                    continue;
                }
                accepted.push(pavilion.court.id);
                atlas
                    .markets_by_court
                    .insert(pavilion.court.id, atlas.market_pavilions.len());
                atlas.market_pavilions.push(pavilion);
                if accepted.len() == limit {
                    break;
                }
            }
        }
        atlas
    }

    fn insert(&mut self, court: PublicCourt) {
        let id = self.courts.len();
        self.courts.push(court);
        for coord in court
            .tiles()
            .map(|(point, _)| point.chunk())
            .collect::<BTreeSet<_>>()
        {
            self.by_chunk.entry(coord).or_default().push(id);
        }
    }

    pub(super) fn all(&self) -> &[PublicCourt] {
        &self.courts
    }

    pub(super) fn in_chunk(&self, coord: ChunkCoord) -> impl Iterator<Item = PublicCourt> + '_ {
        self.by_chunk
            .get(&coord)
            .into_iter()
            .flatten()
            .map(|&id| self.courts[id])
    }

    pub(super) fn market_pavilions(&self) -> &[MarketPavilion] {
        &self.market_pavilions
    }

    pub(super) fn market_pavilion(&self, id: Point) -> Option<&MarketPavilion> {
        self.markets_by_court
            .get(&id)
            .map(|&index| &self.market_pavilions[index])
    }

    pub(super) fn market_pavilion_at(&self, point: Point) -> Option<&MarketPavilion> {
        self.market_pavilions_in_chunk(point.chunk())
            .find(|pavilion| pavilion.tile(point).is_some())
    }

    pub(super) fn market_pavilions_in_chunk(
        &self,
        coord: ChunkCoord,
    ) -> impl Iterator<Item = &MarketPavilion> + '_ {
        self.in_chunk(coord)
            .filter_map(|court| self.market_pavilion(court.id))
    }

    pub(super) fn tile(&self, point: Point, elevation_m: u16) -> Option<Tile> {
        let role = self.in_chunk(point.chunk()).find_map(|court| {
            if let Some(pavilion) = self.market_pavilion(court.id) {
                pavilion.tile(point)
            } else {
                court.tile(point).map(MarketPavilionTile::from)
            }
        })?;
        Some(role.project(elevation_m))
    }
}
