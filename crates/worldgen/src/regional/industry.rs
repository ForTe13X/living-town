use rustc_hash::{FxHashMap, FxHashSet};
use std::{cmp::Reverse, collections::BTreeMap};

use crate::{
    BuildingPlan, ChunkCoord, Feature, Point, Terrain, Tile,
    region::{RoadClass, RoadLink},
    sample,
};

use super::{
    IndustrialSite, IndustryTile, RegionalWorld, Settlement, SettlementKind, distance_squared,
};

mod corrugated;
pub use corrugated::{CorrugatedLink, CorrugatedTier};
mod machining;
pub use machining::MachineShopFreight;

const SITE: u64 = 0x40c1_f72a_89e3_7bb7;
const GATEWAY: u64 = 0xbfe8_e759_08ce_b9f1;
const GATEWAY_MARGIN: i32 = 64;
const GATEWAY_REACH: usize = 1_152;
const PROBE_SPACING: usize = 128;
const FIELD_VERGE_METRES: i32 = 2;

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct IndustryAtlas {
    sites: Vec<IndustrialSite>,
    /// Road centerline on the town side of corridors with an admitted works.
    pub(super) approaches: BTreeMap<u32, Vec<Point>>,
    pub(super) freight_approaches: Vec<FreightApproach>,
    machining: BTreeMap<Point, MachineShopFreight>,
    corrugated: BTreeMap<Point, CorrugatedLink>,
    carton_customers: BTreeMap<Point, Point>,
    chunks: FxHashMap<ChunkCoord, IndustryChunk>,
}

/// The stored trunk from the town-side gateway band to an admitted site's road contact.
#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct FreightApproach {
    pub(super) settlement: u32,
    pub(super) industry_access: Point,
    pub(super) centerline: Vec<Point>,
    pub(super) town_contacts: usize,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct IndustryChunk {
    sites: Vec<ChunkSite>,
    field_verges: FxHashSet<Point>,
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
struct ChunkSite {
    id: usize,
    hall: bool,
}

impl IndustryAtlas {
    pub(super) fn claims_chunk(&self, chunk: ChunkCoord) -> bool {
        self.chunks.contains_key(&chunk)
    }

    pub(super) fn plan(world: &RegionalWorld) -> Self {
        use rayon::prelude::*;

        let mut atlas = Self::default();
        let Some(roads) = &world.stitched else {
            return atlas;
        };
        let anchors: Vec<(Settlement, usize, usize)> = world
            .atlas
            .settlements()
            .iter()
            .copied()
            .filter_map(|anchor| {
                let roll = sample(world.seed, SITE, anchor.center.x, anchor.center.y);
                let (links_per_anchor, sites_per_link) = match anchor.kind {
                    SettlementKind::Metro => (3, 3),
                    SettlementKind::Regional => (2, 2),
                    SettlementKind::Town if roll % 100 < 62 => (1, 1),
                    _ => return None,
                };
                Some((anchor, links_per_anchor, sites_per_link))
            })
            .collect();

        let plan_for_anchor = |base: &mut IndustryAtlas,
                               anchor: Settlement,
                               links_per_anchor: usize,
                               sites_per_link: usize| {
            let mut links: Vec<_> = world
                .atlas
                .roads()
                .iter()
                .filter_map(|link| {
                    let other = other_end(link, anchor)?;
                    let order = sample(world.seed, GATEWAY, anchor.id as i32, other as i32);
                    (link.class >= RoadClass::Collector)
                        .then_some(((Reverse(link.class), order, other), other))
                })
                .collect();
            links.sort_unstable_by_key(|&(rank, _)| rank);
            for (_, other) in links.into_iter().take(links_per_anchor) {
                let prefix = 2 * (anchor.radius + GATEWAY_MARGIN) as usize + GATEWAY_REACH + 20;
                if let Some(path) = roads.route(anchor.id, other, prefix) {
                    base.plan_gateway(world, anchor, &path, sites_per_link);
                }
            }
        };

        let local_atlases: Vec<((Settlement, usize, usize), IndustryAtlas)> = anchors
            .par_iter()
            .copied()
            .map(|(anchor, links_per_anchor, sites_per_link)| {
                let mut local = IndustryAtlas::default();
                plan_for_anchor(&mut local, anchor, links_per_anchor, sites_per_link);
                ((anchor, links_per_anchor, sites_per_link), local)
            })
            .collect();

        for ((anchor, links_per_anchor, sites_per_link), local) in local_atlases {
            let cross_overlap = local
                .sites
                .iter()
                .any(|ls| atlas.sites.iter().any(|es| bounds_overlap(*ls, *es)));
            if cross_overlap {
                plan_for_anchor(&mut atlas, anchor, links_per_anchor, sites_per_link);
            } else {
                for site in local.sites {
                    atlas.insert(site);
                }
                for (aid, pts) in local.approaches {
                    atlas.approaches.entry(aid).or_default().extend(pts);
                }
                atlas.freight_approaches.extend(local.freight_approaches);
                atlas.machining.extend(local.machining);
                atlas.corrugated.extend(local.corrugated);
                atlas.carton_customers.extend(local.carton_customers);
            }
        }
        atlas.clear_field_edges(world);
        atlas
    }

    fn plan_gateway(
        &mut self,
        world: &RegionalWorld,
        anchor: Settlement,
        road: &[Point],
        limit: usize,
    ) {
        let min_radius = i64::from(anchor.radius + GATEWAY_MARGIN).pow(2);
        let Some(exit) = road
            .iter()
            .position(|&point| distance_squared(anchor.center, point) >= min_radius)
        else {
            return;
        };
        let phase =
            sample(world.seed, GATEWAY, road[exit].x, road[exit].y) as usize % (PROBE_SPACING / 2);
        let last = (exit + GATEWAY_REACH).min(road.len().saturating_sub(10));
        let mut placed = 0;
        let machine_shops = world.version >= super::MACHINE_SHOP_REGION_GENERATOR_VERSION;
        let mut gateway = Vec::new();
        let mut freight_contact = None;
        for index in (exit.max(8) + phase..last).step_by(PROBE_SPACING) {
            let reference = road[index];
            let slope = [
                road[index + 8].x - road[index - 8].x,
                road[index + 8].y - road[index - 8].y,
            ];
            let perpendicular = if slope[0].abs() >= slope[1].abs() {
                [0, 1]
            } else {
                [1, 0]
            };
            let sign = if sample(world.seed, SITE, reference.x, reference.y) & 1 == 0 {
                1
            } else {
                -1
            };
            for direction in [sign, -sign] {
                let forward = perpendicular.map(|component| component * direction);
                let Some(site) = self.fit(world, reference, forward) else {
                    continue;
                };
                let mut site = site;
                if world.version >= super::FACILITY_REGION_GENERATOR_VERSION {
                    site.fit_factory(world, anchor);
                    if world.version >= super::MILL_GALLERY_REGION_GENERATOR_VERSION {
                        site.fit_mill_gallery();
                    }
                }
                if world.version >= super::WORKS_DISTRICT_REGION_GENERATOR_VERSION
                    && site.mill_gallery().is_some()
                {
                    let roll = sample(world.seed, 0x11b9_340d, site.access.x, site.access.y);
                    if !roll.is_multiple_of(3) {
                        // Both sparse reference sites sit farther inland than the mixed frontage.
                        // Keep the compact gateway when its longer, dry drive cannot be reserved.
                        let extra = if roll & 4 == 0 { 39 } else { 68 };
                        if let Some(deep) = site.deeper(world.seed, extra)
                            && self.sites.iter().all(|s| !bounds_overlap(deep, *s))
                            && Self::fits_ground(world, deep)
                        {
                            site = deep;
                        }
                    }
                }
                if world.version >= super::FACTORY_WORKCELL_REGION_GENERATOR_VERSION {
                    site.fit_workcells();
                }
                if world.version >= super::STOCKIST_WAREHOUSE_REGION_GENERATOR_VERSION {
                    site.fit_stockist();
                }
                if machine_shops {
                    gateway.push((self.sites.len(), index));
                }
                if world.version >= super::CONNECTED_WORKS_REGION_GENERATOR_VERSION
                    && freight_contact.is_none()
                {
                    freight_contact = Some((index, site.access));
                }
                self.insert(site);
                placed += 1;
                break;
            }
            if placed == limit {
                break;
            }
        }
        if machine_shops {
            self.fit_machine_shops(&gateway, road);
        }
        if world.version >= super::CORRUGATED_REGION_GENERATOR_VERSION {
            self.fit_corrugated_links(world, &gateway, road);
        }
        if placed > 0 && world.version >= super::FRONTAGE_ZONE_REGION_GENERATOR_VERSION {
            let inner = i64::from((anchor.radius - 440).max(anchor.radius / 2)).pow(2);
            if let Some((site, industry_access)) = freight_contact {
                let first = road[..exit]
                    .iter()
                    .rposition(|&p| distance_squared(p, anchor.center) < inner)
                    .map_or(0, |index| index + 1);
                self.freight_approaches.push(FreightApproach {
                    settlement: anchor.id,
                    industry_access,
                    centerline: road[first..=site].to_vec(),
                    town_contacts: exit - first + 1,
                });
            }
            let traces = self.approaches.entry(anchor.id).or_default();
            traces.extend(
                road[..=exit]
                    .iter()
                    .copied()
                    .step_by(40)
                    .filter(|&p| distance_squared(p, anchor.center) >= inner),
            );
        }
    }

    fn fit(
        &self,
        world: &RegionalWorld,
        centerline: Point,
        forward: [i32; 2],
    ) -> Option<IndustrialSite> {
        if world.tile(centerline).terrain != Terrain::Road || !world.atlas.is_dry_ground(centerline)
        {
            return None;
        }
        let [dx, dy] = forward;
        let next = (1..=24)
            .map(|step| Point::new(centerline.x + dx * step, centerline.y + dy * step))
            .find(|&point| world.tile(point).terrain != Terrain::Road)?;
        let access = Point::new(next.x - dx, next.y - dy);
        for lead in [10, 16, 22, 26] {
            let Some(mut site) = IndustrialSite::new(world.seed, access, forward, lead) else {
                continue;
            };
            site.wide_loading_dock = world.features.real_scale_buildings;
            if !self
                .sites
                .iter()
                .any(|earlier| bounds_overlap(site, *earlier))
                && Self::fits_ground(world, site)
            {
                return Some(site);
            }
        }
        None
    }

    fn fits_ground(world: &RegionalWorld, site: IndustrialSite) -> bool {
        let mut low = u16::MAX;
        let mut high = 0;
        if !world.atlas.is_dry_ground(site.access) {
            return false;
        }
        for (point, role) in site.tiles() {
            let Some(context) = world.atlas.sample(point) else {
                return false;
            };
            if context.settlement.is_some()
                || !world.atlas.is_dry_ground(point)
                || world
                    .farmsteads
                    .as_ref()
                    .is_some_and(|farms| farms.tile(point).is_some())
            {
                return false;
            }
            let existing = world.compose(point, context, None);
            let along = (point.x - site.access.x) * site.forward[0]
                + (point.y - site.access.y) * site.forward[1];
            let apron_join = role == IndustryTile::Drive
                && (1..=4).contains(&along)
                && existing.terrain == Terrain::Road
                && world
                    .stitched
                    .as_ref()
                    .is_some_and(|roads| roads.covers(point));
            if existing.feature.is_some()
                || !(apron_join || matches!(existing.terrain, Terrain::Grass | Terrain::Field))
            {
                return false;
            }
            low = low.min(context.elevation_m);
            high = high.max(context.elevation_m);
            if high - low > 5 {
                return false;
            }
        }
        true
    }

    fn insert(&mut self, site: IndustrialSite) {
        let id = self.sites.len();
        self.sites.push(site);
        let mut touched = BTreeMap::<_, bool>::new();
        for (point, role) in site.tiles() {
            *touched.entry(point.chunk()).or_default() |= is_hall(role);
        }
        for (coord, hall) in touched {
            self.chunks
                .entry(coord)
                .or_default()
                .sites
                .push(ChunkSite { id, hall });
        }
    }

    fn clear_field_edges(&mut self, world: &RegionalWorld) {
        use rayon::prelude::*;

        let reach = FIELD_VERGE_METRES;
        let snapshot: &IndustryAtlas = self;
        let verge_batches: Vec<Vec<Point>> = snapshot
            .sites
            .par_iter()
            .map(|&site| {
                let mut pts = Vec::new();
                for y in site.min.y - reach..site.max.y + reach {
                    for x in site.min.x - reach..site.max.x + reach {
                        let point = Point::new(x, y);
                        if snapshot.at(point).is_some() {
                            continue;
                        }
                        let adjoining = (-reach..=reach).any(|dy| {
                            let width = reach - dy.abs();
                            (-width..=width)
                                .any(|dx| site.tile(Point::new(x + dx, y + dy)).is_some())
                        });
                        if adjoining
                            && world.atlas.sample(point).is_some_and(|sample| {
                                world.compose(point, sample, None).terrain == Terrain::Field
                            })
                            && !world
                                .farmsteads
                                .as_ref()
                                .is_some_and(|farms| farms.tile(point).is_some())
                        {
                            pts.push(point);
                        }
                    }
                }
                pts
            })
            .collect();

        for pts in verge_batches {
            for point in pts {
                self.chunks
                    .entry(point.chunk())
                    .or_default()
                    .field_verges
                    .insert(point);
            }
        }
    }

    pub(super) fn sites(&self) -> &[IndustrialSite] {
        &self.sites
    }

    pub(super) fn in_chunk(&self, coord: ChunkCoord) -> impl Iterator<Item = IndustrialSite> + '_ {
        self.entries(coord).map(|entry| self.sites[entry.id])
    }

    fn entries(&self, coord: ChunkCoord) -> impl Iterator<Item = ChunkSite> + '_ {
        self.chunks
            .get(&coord)
            .into_iter()
            .flat_map(|chunk| chunk.sites.iter().copied())
    }

    pub(super) fn at(&self, point: Point) -> Option<(IndustrialSite, IndustryTile)> {
        self.in_chunk(point.chunk())
            .find_map(|site| site.tile(point).map(|role| (site, role)))
    }

    pub(super) fn building_at(&self, point: Point) -> Option<Point> {
        self.at(point)
            .and_then(|(site, role)| is_hall(role).then_some(site.id))
    }

    pub(super) fn buildings_in_chunk(
        &self,
        coord: ChunkCoord,
    ) -> impl Iterator<Item = BuildingPlan> + '_ {
        self.entries(coord)
            .filter(|entry| entry.hall)
            .map(|entry| self.sites[entry.id].plan())
    }

    pub(super) fn tile(&self, point: Point, elevation_m: u16) -> Option<Tile> {
        let chunk = self.chunks.get(&point.chunk())?;
        let elevation = elevation_m.min(255) as u8;
        if chunk.field_verges.contains(&point) {
            return Some(Tile {
                terrain: Terrain::Grass,
                feature: None,
                elevation,
            });
        }
        let role = chunk
            .sites
            .iter()
            .find_map(|entry| self.sites[entry.id].tile(point))?;
        let (terrain, feature) = match role {
            IndustryTile::Drive => (Terrain::Road, None),
            IndustryTile::Yard => (Terrain::Pavement, None),
            IndustryTile::Pallets => (Terrain::Pavement, Some(Feature::Wall)),
            IndustryTile::Wall => (Terrain::Floor, Some(Feature::Wall)),
            IndustryTile::Door => (Terrain::Floor, Some(Feature::Door)),
            IndustryTile::Room(_) => (Terrain::Floor, None),
        };
        Some(Tile {
            terrain,
            feature,
            elevation,
        })
    }
}

fn other_end(link: &RoadLink, anchor: Settlement) -> Option<u32> {
    if link.from == anchor.id {
        Some(link.to)
    } else {
        (link.to == anchor.id).then_some(link.from)
    }
}

fn bounds_overlap(a: IndustrialSite, b: IndustrialSite) -> bool {
    a.min.x < b.max.x && b.min.x < a.max.x && a.min.y < b.max.y && b.min.y < a.max.y
}

fn is_hall(role: IndustryTile) -> bool {
    matches!(
        role,
        IndustryTile::Wall | IndustryTile::Door | IndustryTile::Room(_)
    )
}
