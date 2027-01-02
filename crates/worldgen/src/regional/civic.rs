//! Select and index library grounds beside existing settlement approaches.

mod park_access;
mod planting;
mod site;

use rustc_hash::FxHashMap;
use std::collections::{BTreeMap, BTreeSet};

use crate::{BuildingPlan, ChunkCoord, Feature, Point, Terrain, Tile, sample};

use super::{
    LIBRARY_UPPER_REGION_GENERATOR_VERSION, ParkPlant, RegionalWorld, Settlement, SettlementKind,
    distance_squared,
};

pub use park_access::{ParkFieldhouseAccess, ParkFieldhouseSurface};
pub use site::{
    CivicSite, CivicTile, RecreationFacility, RecreationFixture, RecreationTier, RecreationZone,
};

const LIBRARY_SITING: u64 = 0xaf91_ef2d_80fc_d797;
const INSIDE_EDGE: i32 = 120;
const OUTSIDE_EDGE: i32 = 210;
const PROBE_SPACING: usize = 24;
const MAX_GRADE: u16 = 4;

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct CivicAtlas {
    sites: Vec<CivicSite>,
    chunks: FxHashMap<ChunkCoord, Vec<ChunkSite>>,
    grounds: FxHashMap<ChunkCoord, Vec<ParkPlant>>,
    park_fieldhouses: BTreeMap<Point, ParkFieldhouseAccess>,
    park_surfaces: FxHashMap<Point, ParkFieldhouseSurface>,
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
struct ChunkSite {
    index: usize,
    building: bool,
}

impl CivicAtlas {
    pub(super) fn claims_chunk(&self, chunk: ChunkCoord) -> bool {
        self.chunks.contains_key(&chunk)
    }

    pub(super) fn for_version(mut self, version: u32) -> Self {
        for site in &mut self.sites {
            site.fitted_washroom = super::fitted_public_washrooms(version);
        }
        self
    }

    pub(super) fn fit_grounds(&mut self, seed: u64, version: u32) {
        for &site in &self.sites {
            for plant in planting::fit(seed, version, site) {
                self.grounds
                    .entry(plant.at.chunk())
                    .or_default()
                    .push(plant);
            }
        }
        for plants in self.grounds.values_mut() {
            plants.sort_unstable_by_key(|plant| plant.at);
        }
    }

    fn plants(&self, coord: ChunkCoord) -> &[ParkPlant] {
        self.grounds.get(&coord).map_or(&[], Vec::as_slice)
    }

    pub(super) fn all_sites(&self) -> &[CivicSite] {
        &self.sites
    }

    fn plant_at(&self, point: Point) -> Option<&ParkPlant> {
        let plants = self.plants(point.chunk());
        let index = plants.binary_search_by_key(&point, |plant| plant.at).ok()?;
        plants.get(index)
    }

    pub(super) fn plan(world: &RegionalWorld) -> Self {
        use rayon::prelude::*;
        let mut atlas = Self::default();
        let Some(roads) = &world.stitched else {
            return atlas;
        };
        let eligible: Vec<Settlement> = world
            .atlas
            .settlements()
            .iter()
            .copied()
            .filter(|anchor| {
                let roll = sample(world.seed, LIBRARY_SITING, anchor.center.x, anchor.center.y);
                match anchor.kind {
                    SettlementKind::Metro | SettlementKind::Regional => true,
                    SettlementKind::Town if roll % 100 < 57 => true,
                    _ => false,
                }
            })
            .collect();
        let empty = Self::default();
        let eval_anchor = |anchor: Settlement, against: &Self| -> Option<CivicSite> {
            let mut exits: Vec<_> = world
                .atlas
                .roads()
                .iter()
                .filter_map(|link| {
                    let other = if link.from == anchor.id {
                        link.to
                    } else if link.to == anchor.id {
                        link.from
                    } else {
                        return None;
                    };
                    let rank = sample(world.seed, LIBRARY_SITING, anchor.id as i32, other as i32);
                    Some((link.class, rank, other))
                })
                .collect();
            exits.sort_unstable();
            let prefix = (2 * (anchor.radius + OUTSIDE_EDGE) + 16) as usize;
            for (_, _, other) in exits.into_iter().take(3) {
                if let Some(path) = roads.route(anchor.id, other, prefix)
                    && let Some(site) = against.fit_approach(world, anchor, &path)
                {
                    let site =
                        if world.version() >= super::RECREATION_CENTER_REGION_GENERATOR_VERSION {
                            site.fit_recreation(world.seed)
                        } else {
                            site
                        };
                    let site = if world.version() >= LIBRARY_UPPER_REGION_GENERATOR_VERSION
                        && site.recreation().is_none()
                    {
                        site.fit_upper(world.seed)
                    } else {
                        site
                    };
                    return Some(site);
                }
            }
            None
        };
        let optimistic: Vec<(Settlement, Option<CivicSite>)> = eligible
            .into_par_iter()
            .map(|anchor| (anchor, eval_anchor(anchor, &empty)))
            .collect();
        for (anchor, cand) in optimistic {
            let Some(site) = cand else {
                continue;
            };
            let overlaps = atlas.sites.iter().any(|other| {
                site.min.x < other.max.x
                    && site.max.x > other.min.x
                    && site.min.y < other.max.y
                    && site.max.y > other.min.y
            });
            if !overlaps {
                atlas.insert(site);
            } else if let Some(recomputed) = eval_anchor(anchor, &atlas) {
                atlas.insert(recomputed);
            }
        }
        atlas
    }

    fn fit_approach(
        &self,
        world: &RegionalWorld,
        anchor: Settlement,
        path: &[Point],
    ) -> Option<CivicSite> {
        let inner = i64::from((anchor.radius - INSIDE_EDGE).max(anchor.radius / 2)).pow(2);
        let outer = i64::from(anchor.radius + OUTSIDE_EDGE).pow(2);
        let first = path
            .iter()
            .position(|&point| distance_squared(anchor.center, point) >= inner)?;
        let last = path
            .iter()
            .position(|&point| distance_squared(anchor.center, point) > outer)
            .unwrap_or(path.len())
            .min(path.len().saturating_sub(6));
        let roll = sample(world.seed, LIBRARY_SITING, path[first].x, path[first].y);
        let offset = (roll % (PROBE_SPACING / 2) as u64) as usize;
        for index in (first.max(6) + offset..last).step_by(PROBE_SPACING) {
            let point = path[index];
            if world.tile(point).terrain != Terrain::Road || !world.atlas.is_dry_ground(point) {
                continue;
            }
            let before = path[index - 6];
            let after = path[index + 6];
            let normal = if (after.x - before.x).abs() >= (after.y - before.y).abs() {
                [0, 1]
            } else {
                [1, 0]
            };
            let sign = if sample(world.seed, LIBRARY_SITING, point.x, point.y) & 1 == 0 {
                1
            } else {
                -1
            };
            for side in [sign, -sign] {
                let forward = normal.map(|axis| axis * side);
                if let Some(site) = self.fit_shoulder(world, anchor, point, forward) {
                    return Some(site);
                }
            }
        }
        None
    }

    fn fit_shoulder(
        &self,
        world: &RegionalWorld,
        anchor: Settlement,
        point: Point,
        forward: [i32; 2],
    ) -> Option<CivicSite> {
        let [dx, dy] = forward;
        let first_dry = (1..=24)
            .map(|step| Point::new(point.x + dx * step, point.y + dy * step))
            .find(|&point| world.tile(point).terrain != Terrain::Road)?;
        let access = Point::new(first_dry.x - dx, first_dry.y - dy);
        let site = CivicSite::new(world.seed, access, forward)?;
        if self.sites.iter().any(|other| {
            site.min.x < other.max.x
                && site.max.x > other.min.x
                && site.min.y < other.max.y
                && site.max.y > other.min.y
        }) {
            return None;
        }
        Self::fits_ground(world, anchor, site).then_some(site)
    }

    fn fits_ground(world: &RegionalWorld, anchor: Settlement, site: CivicSite) -> bool {
        let Some(at) = world.atlas.sample(site.access) else {
            return false;
        };
        let access = world.tile(site.access);
        if access.terrain != Terrain::Road
            || access.feature.is_some()
            || !world.atlas.is_dry_ground(site.access)
        {
            return false;
        }
        let mut land_in_town = BTreeSet::new();
        let mut low = at.elevation_m;
        let mut high = at.elevation_m;
        for (point, role) in site.tiles() {
            let Some(context) = world.atlas.sample(point) else {
                return false;
            };
            if !world.atlas.is_dry_ground(point)
                || context.settlement.is_some_and(|town| town.id != anchor.id)
                || world.site_tile(point, context.elevation_m).is_some()
                || world
                    .farmsteads
                    .as_ref()
                    .is_some_and(|farms| farms.tile(point).is_some())
            {
                return false;
            }
            let base = world.compose(point, context, None);
            if base.feature.is_some()
                || !(base.terrain == Terrain::Grass
                    || (role == CivicTile::Path && base.terrain == Terrain::Pavement))
            {
                return false;
            }
            low = low.min(context.elevation_m);
            high = high.max(context.elevation_m);
            if high - low > MAX_GRADE {
                return false;
            }
            if context.settlement.is_some() {
                land_in_town.insert(point.chunk());
            }
        }
        // Resolve full parcel layouts only after the inexpensive ground checks.
        !land_in_town.into_iter().any(|coord| {
            world
                .buildings_in_chunk(coord)
                .iter()
                .any(|plan| plan.tiles.iter().any(|&point| site.tile(point).is_some()))
        })
    }

    fn insert(&mut self, site: CivicSite) {
        let index = self.sites.len();
        self.sites.push(site);
        let mut touched = BTreeMap::<_, bool>::new();
        for (point, role) in site.tiles() {
            *touched.entry(point.chunk()).or_default() |= role.is_building();
        }
        for (coord, building) in touched {
            self.chunks
                .entry(coord)
                .or_default()
                .push(ChunkSite { index, building });
        }
    }

    fn entries(&self, coord: ChunkCoord) -> impl Iterator<Item = ChunkSite> + '_ {
        self.chunks.get(&coord).into_iter().flatten().copied()
    }

    fn in_chunk(&self, coord: ChunkCoord) -> impl Iterator<Item = CivicSite> + '_ {
        self.entries(coord).map(|entry| self.sites[entry.index])
    }

    fn at(&self, point: Point) -> Option<(CivicSite, CivicTile)> {
        self.in_chunk(point.chunk())
            .find_map(|site| site.tile(point).map(|role| (site, role)))
    }

    pub(super) fn building_at(&self, point: Point) -> Option<Point> {
        self.at(point)
            .and_then(|(site, role)| role.is_building().then_some(site.id))
    }

    pub(super) fn park_site_at(&self, point: Point) -> Option<CivicSite> {
        self.at(point)
            .and_then(|(site, _)| site.is_park_fieldhouse().then_some(site))
    }

    pub(super) fn park_building_at(&self, point: Point) -> Option<Point> {
        self.at(point).and_then(|(site, role)| {
            (site.is_park_fieldhouse() && role.is_building()).then_some(site.id)
        })
    }

    pub(super) fn buildings_in_chunk(
        &self,
        coord: ChunkCoord,
    ) -> impl Iterator<Item = BuildingPlan> + '_ {
        self.entries(coord)
            .filter(|entry| entry.building)
            .map(|entry| self.sites[entry.index].plan())
    }

    pub(super) fn tile(&self, point: Point, elevation_m: u16) -> Option<Tile> {
        if self.park_surfaces.contains_key(&point) {
            return Some(Tile {
                terrain: Terrain::Pavement,
                feature: None,
                elevation: elevation_m.min(255) as u8,
            });
        }
        let (_, role) = self.at(point)?;
        let (terrain, feature) = match role {
            CivicTile::Lawn => {
                let trunk = self
                    .plant_at(point)
                    .is_some_and(|plant| plant.kind.is_tree());
                (Terrain::Grass, trunk.then_some(Feature::Wall))
            }
            CivicTile::Planting => (Terrain::Grass, Some(Feature::Wall)),
            CivicTile::Path => (Terrain::Pavement, None),
            CivicTile::Wall => (Terrain::Floor, Some(Feature::Wall)),
            CivicTile::Door => (Terrain::Floor, Some(Feature::Door)),
            CivicTile::Room(_) => (Terrain::Floor, None),
        };
        Some(Tile {
            terrain,
            feature,
            elevation: elevation_m.min(255) as u8,
        })
    }
}

impl RegionalWorld {
    pub fn civic_sites(&self) -> &[CivicSite] {
        &self.civic.sites
    }

    pub fn civic_site_at(&self, point: Point) -> Option<CivicSite> {
        self.civic.at(point).map(|(site, _)| site)
    }

    pub fn civic_sites_in_chunk(&self, coord: ChunkCoord) -> Vec<CivicSite> {
        self.civic.in_chunk(coord).collect()
    }

    pub fn civic_plants_in_chunk(&self, coord: ChunkCoord) -> &[ParkPlant] {
        self.civic.plants(coord)
    }

    pub fn civic_plant_at(&self, point: Point) -> Option<&ParkPlant> {
        self.civic.plant_at(point)
    }
}
