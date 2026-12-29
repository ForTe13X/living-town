//! Outdoor starting points discovered in the same habitat visible during ordinary play.
use crate::{Sandbox, WorldSource};
use std::collections::{BTreeMap, BTreeSet};
use worldgen::{
    CHUNK_SIZE, ChunkCoord, Point, Terrain,
    ecology::{EcologyChunk, PlantKind, Species},
    region::LandUse,
    regional::RegionalWorld,
    storeys::StoreyPosition,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OutdoorSite {
    Park,
    Meadow,
    Woodland,
    Wetland,
}

impl OutdoorSite {
    pub const ALL: [Self; 4] = [Self::Park, Self::Meadow, Self::Woodland, Self::Wetland];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Park => "park",
            Self::Meadow => "meadow",
            Self::Woodland => "woodland",
            Self::Wetland => "wetland",
        }
    }

    fn species(self) -> Option<Species> {
        match self {
            Self::Park => None,
            Self::Meadow => Some(Species::Hare),
            Self::Woodland => Some(Species::Grouse),
            Self::Wetland => Some(Species::Mallard),
        }
    }

    fn habitat(self, terrain: Terrain) -> bool {
        matches!(
            (self, terrain),
            (Self::Meadow, Terrain::Grass)
                | (Self::Woodland, Terrain::Forest)
                | (Self::Wetland, Terrain::Sand | Terrain::Grass)
        )
    }

    fn plant(self, plant: PlantKind) -> bool {
        matches!(
            (self, plant),
            (Self::Meadow, PlantKind::Wildflower | PlantKind::MeadowGrass)
                | (Self::Woodland, PlantKind::Fern)
                | (Self::Wetland, PlantKind::Reed)
        )
    }
}

impl Sandbox {
    pub fn new_outdoor_visit(seed: u64, kind: OutdoorSite) -> Option<Self> {
        Self::new_region(seed)?.enter_outdoor_visit(kind)
    }

    /// Discover wildlife in the caller's selected atlas, including its terrain and overlays.
    /// Avoid moving to an unrelated starting building or initializing the same region twice.
    pub fn from_outdoor_region(region: RegionalWorld, kind: OutdoorSite) -> Option<Self> {
        Self::from_source(WorldSource::Region(Box::new(region))).enter_outdoor_visit(kind)
    }

    pub fn fresh_outdoor_visit(&self, kind: OutdoorSite) -> Option<Self> {
        Self::from_shared_source(self.generator.clone()).enter_outdoor_visit(kind)
    }

    fn enter_outdoor_visit(mut self, kind: OutdoorSite) -> Option<Self> {
        let at = if kind == OutdoorSite::Park {
            let WorldSource::Region(region) = self.worldgen() else {
                return None;
            };
            region
                .neighborhood_parks()
                .map(|p| p.center)
                .min_by_key(|&p| (distance(p, region.spawn()), p))?
        } else {
            let centers = match self.worldgen() {
                WorldSource::Expedition(_) => rings(self.player(), CHUNK_SIZE, 8)
                    .into_iter()
                    .map(Point::chunk)
                    .collect(),
                WorldSource::Region(r) if kind == OutdoorSite::Wetland => banks(r),
                WorldSource::Region(r) => countryside(r, kind),
            };
            let mut cache = BTreeMap::new();
            let mut unique = BTreeSet::new();
            centers
                .into_iter()
                .filter(|c| unique.insert(*c))
                .take(96)
                .find_map(|coord| self.wildlife_view(kind, coord, &mut cache))?
        };
        self.restore_position(StoreyPosition {
            point: at,
            level: 0,
        })
        .then_some(self)
    }

    fn wildlife_view(
        &self,
        kind: OutdoorSite,
        center: ChunkCoord,
        cache: &mut BTreeMap<ChunkCoord, EcologyChunk>,
    ) -> Option<Point> {
        let species = kind.species()?;
        let animals: Vec<_> = cache
            .entry(center)
            .or_insert_with(|| self.ecology_chunk(center))
            .animals(0)
            .filter(|a| a.species == species)
            .collect();
        let public = |p: Point| match self.worldgen() {
            WorldSource::Expedition(_) => true,
            WorldSource::Region(r) => {
                r.atlas()
                    .sample(p)
                    .is_some_and(|s| s.settlement.is_none() && s.land_use != LandUse::Cropland)
                    && r.farmsteads()
                        .iter()
                        .all(|f| distance(f.house, p) > 100 && distance(f.shed, p) > 100)
            }
        };
        for a in animals {
            let terrain = self.tile(a.at).terrain;
            if !(kind.habitat(terrain) || kind == OutdoorSite::Wetland && terrain == Terrain::Water)
                || !public(a.at)
            {
                continue;
            }
            let min = Point::new(a.at.x - 5, a.at.y - 5).chunk();
            let max = Point::new(a.at.x + 5, a.at.y + 5).chunk();
            let mut views = Vec::new();
            for y in min.y..=max.y {
                for x in min.x..=max.x {
                    let c = ChunkCoord::new(x, y);
                    for patch in &cache
                        .entry(c)
                        .or_insert_with(|| self.ecology_chunk(c))
                        .vegetation
                    {
                        let d = distance(patch.at, a.at);
                        if (1..=5).contains(&d) && kind.plant(patch.kind) {
                            views.push((
                                patch.kind == PlantKind::MeadowGrass,
                                d.abs_diff(3),
                                patch.at,
                            ));
                        }
                    }
                }
            }
            views.sort_unstable();
            if let Some(p) = views.into_iter().map(|(_, _, p)| p).find(|&p| {
                kind.habitat(self.tile(p).terrain)
                    && public(p)
                    && self.is_walkable(p)
                    && self.worldgen().building_id_at(p).is_none()
            }) {
                return Some(p);
            }
        }
        None
    }
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

// Coarse atlas reads locate suitable country before detailed parcel and wildlife
// generation. Sample square perimeters outward in an invariant order.
fn rings(center: Point, spacing: i32, radius: i32) -> Vec<Point> {
    let mut points = vec![center];
    for r in 1..=radius {
        for i in -r..r {
            for (x, y) in [(i, -r), (r, i), (-i, r), (-r, -i)] {
                points.push(Point::new(center.x + x * spacing, center.y + y * spacing));
            }
        }
    }
    points
}

fn countryside(r: &RegionalWorld, kind: OutdoorSite) -> Vec<ChunkCoord> {
    let land = if kind == OutdoorSite::Woodland {
        LandUse::Woodland
    } else {
        LandUse::Pasture
    };
    rings(r.spawn(), 1024, 32)
        .into_iter()
        .filter(|&p| {
            r.atlas()
                .sample(p)
                .is_some_and(|s| s.settlement.is_none() && s.road.is_none() && s.land_use == land)
        })
        .take(96)
        .map(Point::chunk)
        .collect()
}

fn banks(r: &RegionalWorld) -> Vec<ChunkCoord> {
    let atlas = r.atlas();
    let mut sites = atlas.shore_sites();
    sites.sort_by_key(|s| (distance(s.dry, r.spawn()), s.dry));
    let mut points = Vec::new();
    for row in 0_i32..12 {
        for site in &sites {
            let Some(lake) = atlas.lake_at(site.water) else {
                continue;
            };
            let offset = if row % 2 == 0 {
                row / 2
            } else {
                -(row + 1) / 2
            };
            let y = site.dry.y + offset * CHUNK_SIZE;
            if let Some(x) = lake.shoreline_x(y) {
                for delta in [0, 4, -4] {
                    points.push(Point::new(x + delta, y).chunk());
                }
            }
        }
    }
    let mut rivers = atlas.rivers().to_vec();
    rivers.sort_by_key(|s| distance(s.from, r.spawn()));
    for segment in rivers.into_iter().take(32) {
        let bank = i32::from(segment.width_m.div_ceil(2));
        for (x, y) in [(bank, 0), (-bank, 0), (0, bank), (0, -bank)] {
            points.push(Point::new(segment.from.x + x, segment.from.y + y).chunk());
        }
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn outdoor_visits_find_existing_habitat_and_reuse_the_immutable_region() {
        for seed in [42, 731, 97] {
            let base = Sandbox::new_region(seed).unwrap();
            for kind in OutdoorSite::ALL {
                let started = Instant::now();
                let world = base
                    .fresh_outdoor_visit(kind)
                    .unwrap_or_else(|| panic!("seed={seed} {kind:?}"));
                eprintln!(
                    "seed={seed} {} {:?} search_ms={:.2}",
                    kind.slug(),
                    world.player(),
                    started.elapsed().as_secs_f64() * 1000.
                );
                assert!(std::sync::Arc::ptr_eq(&base.generator, &world.generator));
                assert!(
                    world.is_walkable(world.player()) && world.active_building_plan().is_none()
                );
                assert_eq!(
                    world.player(),
                    base.fresh_outdoor_visit(kind).unwrap().player()
                );
                let WorldSource::Region(region) = world.worldgen() else {
                    panic!()
                };
                if kind == OutdoorSite::Park {
                    assert!(
                        region
                            .neighborhood_parks()
                            .any(|p| p.center == world.player())
                    );
                    continue;
                }
                let p = world.player();
                let patch = world.ecology_chunk(p.chunk());
                assert!(
                    patch
                        .vegetation
                        .iter()
                        .any(|v| v.at == p && kind.plant(v.kind))
                );
                let nearby = rings(p.chunk().origin(), CHUNK_SIZE, 1)
                    .into_iter()
                    .any(|q| {
                        world.ecology_chunk(q.chunk()).animals(0).any(|a| {
                            Some(a.species) == kind.species()
                                && (1..=5).contains(&distance(p, a.at))
                        })
                    });
                assert!(nearby);
                assert!(region.atlas().sample(p).unwrap().settlement.is_none());
            }
        }
    }
}
