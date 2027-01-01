//! Select or reject whole house clusters on existing regional road approaches.

pub(super) mod compact;
mod site;

use std::collections::{BTreeMap, BTreeSet};

use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::{
    BuildingPlan, ChunkCoord, Feature, Point, Terrain, Tile, district::BuildingLot, sample,
};

use super::{
    COMPACT_REGION_GENERATOR_VERSION, RegionalWorld, Settlement, SettlementKind, distance_squared,
};

pub use compact::CompactHouseFamily;
pub use site::{FringeSite, FringeTile};

const FRINGE: u64 = 0x280b_4958_a37d_59e1;
const DONOR: u64 = 0xe9a0_2d74_cb51_608d;
const EXIT_MARGIN: i32 = 72;
const ROAD_REACH: usize = 2_800;
const CLUSTER_SPACING: usize = 448;
const MIN_PARCEL_SPACING: usize = 48;
const MIN_CLUSTER_CLEARANCE: i64 = 200;
const MAX_PARCEL_GRADE: u16 = 5;

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct FringeAtlas {
    sites: Vec<FringeSite>,
    chunks: FxHashMap<ChunkCoord, Vec<ChunkSite>>,
    retired: FxHashSet<Point>,
    donor_chunks: FxHashMap<ChunkCoord, Vec<usize>>,
    solid_fixtures: FxHashSet<Point>,
    furnished: FxHashMap<Point, BuildingPlan>,
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
struct ChunkSite {
    index: usize,
    building: bool,
}

impl FringeAtlas {
    pub(super) fn fit_bedrooms(&mut self, seed: u64, version: u32) {
        let mut plans: Vec<&mut BuildingPlan> = self.furnished.values_mut().collect();
        let added_lists: Vec<Vec<Point>> = plans
            .par_iter_mut()
            .map(|plan| {
                let first_added = plan.props.len();
                crate::furnishing::domestic::fit_bedrooms(seed, version, plan);
                plan.props[first_added..]
                    .iter()
                    .map(|prop| prop.point)
                    .collect()
            })
            .collect();
        for pts in added_lists {
            self.solid_fixtures.extend(pts);
        }
    }

    pub(super) fn plan(world: &RegionalWorld) -> Self {
        let mut atlas = Self::default();
        let Some(roads) = &world.stitched else {
            return atlas;
        };
        struct PlannedSettlement {
            anchor: Settlement,
            donors: Vec<BuildingLot>,
            routes: Vec<([u32; 2], Vec<Point>)>,
            sites: Vec<FringeSite>,
            bbox: Option<(Point, Point)>,
        }
        let prepared: Vec<Option<PlannedSettlement>> = world
            .atlas
            .settlements()
            .par_iter()
            .copied()
            .map(|anchor| {
                let (limit, approaches) = match anchor.kind {
                    SettlementKind::Metro => (128, 6),
                    SettlementKind::Regional => (48, 4),
                    SettlementKind::Town => (12, 2),
                    SettlementKind::Village => return None,
                };
                let donors = donors(world, anchor, limit);
                if donors.len() < 2 {
                    return None;
                }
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
                        let rank = sample(world.seed, FRINGE, anchor.id as i32, other as i32);
                        Some((link.class, rank, other))
                    })
                    .collect();
                exits.sort_unstable();
                let prefix = 2 * (anchor.radius + EXIT_MARGIN) as usize + ROAD_REACH + 32;
                let routes: Vec<_> = exits
                    .into_iter()
                    .take(approaches)
                    .filter_map(|(_, _, other)| {
                        let road = [anchor.id, other];
                        let path = roads.route(road[0], road[1], prefix)?;
                        Some((road, path))
                    })
                    .collect();
                let mut local = Layout::default();
                let mut bbox: Option<(Point, Point)> = None;
                let mut remaining = donors.as_slice();
                for (road, path) in &routes {
                    let radius = i64::from(anchor.radius + EXIT_MARGIN).pow(2);
                    if let Some(exit) = path
                        .iter()
                        .position(|&point| distance_squared(anchor.center, point) >= radius)
                    {
                        let end = (exit + ROAD_REACH).min(path.len().saturating_sub(1));
                        for &p in &path[exit..=end] {
                            bbox = Some(match bbox {
                                Some((lo, hi)) => (
                                    Point::new(lo.x.min(p.x), lo.y.min(p.y)),
                                    Point::new(hi.x.max(p.x), hi.y.max(p.y)),
                                ),
                                None => (p, p),
                            });
                        }
                    }
                    let placed = local.along_approach(world, anchor, *road, path, remaining);
                    remaining = &remaining[placed..];
                    if remaining.len() < 2 {
                        break;
                    }
                }
                Some(PlannedSettlement {
                    anchor,
                    donors,
                    routes,
                    sites: local.sites,
                    bbox,
                })
            })
            .collect();

        let mut accepted = Layout::default();
        for entry in prepared.into_iter().flatten() {
            let overlaps_earlier = entry.bbox.is_some_and(|(lo, hi)| {
                let pad = MIN_CLUSTER_CLEARANCE as i32 + 800;
                accepted.sites.iter().any(|existing| {
                    existing.cluster.x >= lo.x - pad
                        && existing.cluster.x <= hi.x + pad
                        && existing.cluster.y >= lo.y - pad
                        && existing.cluster.y <= hi.y + pad
                })
            });
            if !overlaps_earlier {
                accepted.sites.extend(entry.sites);
            } else {
                let mut remaining = entry.donors.as_slice();
                for (road, path) in &entry.routes {
                    let placed =
                        accepted.along_approach(world, entry.anchor, *road, path, remaining);
                    remaining = &remaining[placed..];
                    if remaining.len() < 2 {
                        break;
                    }
                }
            }
        }
        // Only final parcels need plans, fixtures and a chunk index. Indexed
        // parallel collection preserves settlement, approach and door order.
        let furnished: Vec<_> = accepted
            .sites
            .into_par_iter()
            .map(|site| {
                let mut plan = site.plan();
                crate::furnishing::seating::furnish(world.seed, world.version(), &mut plan);
                crate::furnishing::domestic::fit(world.seed, world.version(), &mut plan);
                (site, plan)
            })
            .collect();
        for (site, plan) in furnished {
            atlas.insert_furnished(site, plan, world.version());
        }
        atlas
    }
}

/// Cluster spacing and parcel overlap depend only on occupied land.
/// A speculative layout must not need a second furnished atlas.
#[derive(Default)]
struct Layout {
    sites: Vec<FringeSite>,
}

impl Layout {
    fn along_approach(
        &mut self,
        world: &RegionalWorld,
        anchor: Settlement,
        road: [u32; 2],
        path: &[Point],
        donors: &[BuildingLot],
    ) -> usize {
        let radius = i64::from(anchor.radius + EXIT_MARGIN).pow(2);
        let Some(exit) = path
            .iter()
            .position(|&point| distance_squared(anchor.center, point) >= radius)
        else {
            return 0;
        };
        let phase = sample(world.seed, FRINGE, path[exit].x, path[exit].y) as usize % 97;
        let end = (exit + ROAD_REACH).min(path.len().saturating_sub(1));
        let mut placed = 0;
        for start in
            (exit + 8 + phase..end.saturating_sub(MIN_PARCEL_SPACING + 20)).step_by(CLUSTER_SPACING)
        {
            let cluster = path[start + MIN_PARCEL_SPACING];
            let roll = sample(world.seed, FRINGE, cluster.x, cluster.y);
            if roll % 100 >= 72
                || self.sites.iter().any(|site| {
                    distance_squared(site.cluster, cluster) < MIN_CLUSTER_CLEARANCE.pow(2)
                })
            {
                continue;
            }
            let spacing = match (roll >> 38) % 10 {
                0..=6 => MIN_PARCEL_SPACING + (roll >> 21) as usize % 26,
                7..=8 => 75 + (roll >> 21) as usize % 44,
                _ => 120 + (roll >> 21) as usize % 44,
            };
            if start + spacing + 8 >= end {
                continue;
            }
            let before = path[start + spacing - 8];
            let after = path[start + spacing + 8];
            let axis = if (after.x - before.x).abs() >= (after.y - before.y).abs() {
                [0, 1]
            } else {
                [1, 0]
            };
            let preferred = if roll & 0x100 == 0 { 1 } else { -1 };
            for sign in [preferred, -preferred] {
                let forward = axis.map(|component| component * sign);
                let mut group = Vec::new();
                for slot in 0..3 + ((roll >> 15) as usize & 1) {
                    let Some(&donor) = donors.get(placed + group.len()) else {
                        break;
                    };
                    let jitter = (roll.rotate_right(19 * slot as u32) % 13) as usize;
                    let index = start + slot * spacing + jitter;
                    if index >= end {
                        break;
                    }
                    let point = path[index];
                    if let Some(site) =
                        self.fit_shoulder(world, point, forward, road, cluster, donor)
                        && !group.iter().any(|&existing| bounds_overlap(site, existing))
                    {
                        group.push(site);
                    }
                }
                if group.len() >= 2 {
                    placed += group.len();
                    for site in group {
                        let site = if world.version >= COMPACT_REGION_GENERATOR_VERSION {
                            site.with_compact_house(world.seed)
                        } else {
                            site
                        };
                        self.sites.push(site);
                    }
                    break;
                }
            }
            if donors.len() - placed < 2 {
                break;
            }
        }
        placed
    }

    fn fit_shoulder(
        &self,
        world: &RegionalWorld,
        road_point: Point,
        forward: [i32; 2],
        road: [u32; 2],
        cluster: Point,
        donor: BuildingLot,
    ) -> Option<FringeSite> {
        if world.tile(road_point).terrain != Terrain::Road || !world.atlas.is_dry_ground(road_point)
        {
            return None;
        }
        let [dx, dy] = forward;
        let first_off_road = (1..=24)
            .map(|step| Point::new(road_point.x + dx * step, road_point.y + dy * step))
            .find(|&point| world.tile(point).terrain != Terrain::Road)?;
        let access = Point::new(first_off_road.x - dx, first_off_road.y - dy);
        let mut shoulder = [0; 5];
        for (index, edge) in shoulder.iter_mut().enumerate() {
            let across = index as i32 - 2;
            let at = |depth| {
                Point::new(
                    access.x + across * dy + depth * dx,
                    access.y - across * dx + depth * dy,
                )
            };
            if world.tile(at(-4)).terrain != Terrain::Road {
                return None;
            }
            let first = (-3..=5).find(|&depth| world.tile(at(depth)).terrain != Terrain::Road)?;
            *edge = first - 1;
            if !world.atlas.is_dry_ground(at(*edge)) {
                return None;
            }
        }
        if shoulder[2] != 0 {
            return None;
        }
        let site = FringeSite::new(world.seed, access, forward, road, cluster, donor, shoulder)?;
        if self
            .sites
            .iter()
            .copied()
            .any(|existing| bounds_overlap(site, existing))
        {
            return None;
        }
        fits_ground(world, site).then_some(site)
    }
}

impl FringeAtlas {
    fn insert_furnished(&mut self, site: FringeSite, plan: BuildingPlan, version: u32) {
        let index = self.sites.len();
        self.sites.push(site);
        self.retired.insert(site.donor);
        self.solid_fixtures
            .extend(plan.props.iter().map(|prop| prop.point));
        self.solid_fixtures.extend(
            plan.domestic_rooms(0)
                .iter()
                .flat_map(|room| &room.fixtures)
                .flat_map(|fixture| fixture.footprint.iter().copied()),
        );
        if version >= super::SEATING_GROUP_REGION_GENERATOR_VERSION {
            self.furnished.insert(site.id, plan);
        }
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
        for coord in site
            .donor_tiles()
            .map(Point::chunk)
            .collect::<BTreeSet<_>>()
        {
            self.donor_chunks.entry(coord).or_default().push(index);
        }
    }

    fn entries(&self, coord: ChunkCoord) -> impl Iterator<Item = ChunkSite> + '_ {
        self.chunks.get(&coord).into_iter().flatten().copied()
    }

    fn in_chunk(&self, coord: ChunkCoord) -> impl Iterator<Item = FringeSite> + '_ {
        self.entries(coord).map(|entry| self.sites[entry.index])
    }

    fn at(&self, point: Point) -> Option<(FringeSite, FringeTile)> {
        self.in_chunk(point.chunk())
            .find_map(|site| site.tile(point).map(|role| (site, role)))
    }

    pub(super) fn is_donor(&self, id: Point) -> bool {
        self.retired.contains(&id)
    }

    pub(super) fn building_at(&self, point: Point) -> Option<Point> {
        self.at(point)
            .and_then(|(site, role)| role.is_building().then_some(site.id))
    }

    pub(super) fn buildings_in_chunk(
        &self,
        coord: ChunkCoord,
    ) -> impl Iterator<Item = BuildingPlan> + '_ {
        self.entries(coord)
            .filter(|entry| entry.building)
            .map(|entry| self.house(self.sites[entry.index]))
    }

    pub(super) fn fixture_at(&self, point: Point) -> bool {
        self.solid_fixtures.contains(&point)
    }
    fn house(&self, site: FringeSite) -> BuildingPlan {
        self.furnished
            .get(&site.id)
            .cloned()
            .unwrap_or_else(|| site.plan())
    }

    pub(super) fn tile(&self, point: Point, elevation_m: u16) -> Option<Tile> {
        let (_, role) = self.at(point)?;
        let (terrain, feature) = match role {
            FringeTile::Lawn => (Terrain::Grass, None),
            FringeTile::Planting => (Terrain::Grass, Some(Feature::Wall)),
            FringeTile::Drive => (Terrain::Pavement, None),
            FringeTile::Wall => (Terrain::Floor, Some(Feature::Wall)),
            FringeTile::Door => (Terrain::Floor, Some(Feature::Door)),
            FringeTile::Floor => (Terrain::Floor, None),
        };
        Some(Tile {
            terrain,
            feature,
            elevation: elevation_m.min(255) as u8,
        })
    }
}

impl RegionalWorld {
    /// The region's installed interior for a registered roadside house, including
    /// the same occupied ground-floor tiles that the collision index uses.
    pub fn fringe_house_plan(&self, door: Point) -> Option<BuildingPlan> {
        let site = self.fringe_site_at(door)?;
        (site.id == door).then(|| self.fringe.house(site))
    }
    pub fn fringe_sites(&self) -> &[FringeSite] {
        &self.fringe.sites
    }

    pub fn fringe_site_at(&self, point: Point) -> Option<FringeSite> {
        self.fringe.at(point).map(|(site, _)| site)
    }

    pub fn fringe_tile_at(&self, point: Point) -> Option<FringeTile> {
        self.fringe.at(point).map(|(_, role)| role)
    }

    pub fn fringe_sites_in_chunk(&self, coord: ChunkCoord) -> Vec<FringeSite> {
        self.fringe.in_chunk(coord).collect()
    }

    /// Identity of an archived house whose footprint was vacated in this version.
    pub fn fringe_donor_at(&self, point: Point) -> Option<Point> {
        self.fringe
            .donor_chunks
            .get(&point.chunk())?
            .iter()
            .find_map(|&index| {
                let site = self.fringe.sites[index];
                site.owns_donor(point).then_some(site.donor)
            })
    }
}

fn donors(world: &RegionalWorld, anchor: Settlement, limit: usize) -> Vec<BuildingLot> {
    let district = world.district(anchor);
    let mut keys = BTreeSet::new();
    for y in -9..=9 {
        for x in -9..=9 {
            if !(36..=94).contains(&(x * x + y * y)) {
                continue;
            }
            let point = Point::new(
                anchor.center.x + x * anchor.radius / 11,
                anchor.center.y + y * anchor.radius / 11,
            );
            keys.insert(district.block_at(point).key);
        }
    }
    let mut keys: Vec<_> = keys.into_iter().collect();
    keys.sort_unstable_by_key(|&key| {
        (
            sample(world.seed ^ u64::from(anchor.id), DONOR, key.x, key.y),
            key,
        )
    });
    let mut donors = Vec::new();
    for key in keys.into_iter().take(5 * limit) {
        let block = district.block(key);
        for lot in world.lots_in(district, block, anchor, block.rect.min, block.rect.max) {
            if lot.is_fitted_detached()
                && !lot.contains(world.relay)
                && !lot.contains(world.spawn)
                && lot.door != world.objective.door
                && !world.select_cellar(lot)
                && lot.plan().dwellings.len() == 1
            {
                donors.push(lot);
                if donors.len() == limit {
                    return donors;
                }
            }
        }
    }
    donors
}

fn bounds_overlap(left: FringeSite, right: FringeSite) -> bool {
    left.min.x < right.max.x
        && right.min.x < left.max.x
        && left.min.y < right.max.y
        && right.min.y < left.max.y
}

fn fits_ground(world: &RegionalWorld, site: FringeSite) -> bool {
    let Some(access) = world
        .atlas
        .land_at(site.access)
        .and_then(|g| g.dry_rural_sample())
    else {
        return false;
    };
    let mut low = access.elevation_m;
    let mut high = access.elevation_m;
    for (point, _) in site.tiles() {
        let Some(at) = world
            .atlas
            .land_at(point)
            .and_then(|g| g.dry_rural_sample())
        else {
            return false;
        };
        if world.site_tile(point, at.elevation_m).is_some()
            || world
                .farmsteads
                .as_ref()
                .is_some_and(|farms| farms.tile(point).is_some())
        {
            return false;
        }
        let old = world.compose(point, at, None);
        if old.feature.is_some() || !matches!(old.terrain, Terrain::Grass | Terrain::Field) {
            return false;
        }
        low = low.min(at.elevation_m);
        high = high.max(at.elevation_m);
        if high - low > MAX_PARCEL_GRADE {
            return false;
        }
    }
    true
}
