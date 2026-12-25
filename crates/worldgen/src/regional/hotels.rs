//! Hotel precincts search whole, vacant parcels on existing central grids and town approaches.
//! The statewide index stores only precinct bounds. Each small search runs on first visit.
mod corridors;
pub(in crate::regional) mod hall;
mod siting;
use super::{RegionalWorld, block_cache::LruCache, end_of_chunk};
use crate::{
    BuildingPlan, ChunkCoord, Feature, Point, PropRole, Terrain, Tile,
    district::Rect,
    furnishing::service_landing::{self, ServiceLanding, ServiceLandingKind},
    hotel::{HotelEscalator, HotelKitchenStation, HotelServiceCorridor, HotelSite, ResolvedHotel},
    region::{RoadClass, Settlement, SettlementKind},
    storeys::{FloorCellKind, FloorEdge, FloorEdgeKind, FloorPlan},
};
use parking_lot::Mutex;
use rustc_hash::FxHashMap;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct HotelBuilding {
    pub site: HotelSite,
    pub settlement: u32,
    pub tier: SettlementKind,
    pub block: Point,
    /// The public street centerline and the outdoor tile immediately outside the lobby.
    pub street: Point,
    pub sidewalk: Point,
    /// Previous-version ordinary entrances within 150 metres of the lobby.
    pub neighboring_entrances: usize,
    pub grade_variation_metres: u16,
    /// Present for sites entered directly from a pre-existing inter-settlement link.
    pub frontage: Option<HotelRoadFrontage>,
    version: u32,
    seed: u64,
    /// One square of pedestrian access around all facades, plus the walk out to the existing sidewalk.
    skirt: Rect,
    walk: Rect,
    #[serde(skip)]
    plan: Arc<OnceLock<ResolvedHotel>>,
    #[serde(skip)]
    service_landing: Arc<OnceLock<Option<ServiceLanding>>>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HotelRoadFrontage {
    pub link: [u32; 2],
    pub class: RoadClass,
    pub curb: Point,
    /// The admission test counts ordinary grade plot rectangles. The paired census uses exact polygons.
    pub neighboring_plots_50m: usize,
    pub neighboring_plots_150m: usize,
    /// Shortest Euclidean separation from the grade envelope to a tile of the named road.
    pub road_separation_squared: i32,
}
impl HotelBuilding {
    fn resolved(&self) -> &ResolvedHotel {
        self.plan
            .get_or_init(|| self.site.resolve(self.seed, self.version))
    }

    pub fn plan(&self) -> &BuildingPlan {
        &self.resolved().plan
    }

    pub fn service_corridor(&self) -> Option<&HotelServiceCorridor> {
        self.resolved().service_corridor.as_ref()
    }

    pub fn escalator(&self) -> Option<HotelEscalator> {
        self.resolved().escalator
    }

    fn floor(&self, level: i8) -> Option<&FloorPlan> {
        self.plan().resolved_storeys.as_ref()?.floor(level)
    }
    pub(crate) fn service_landing(&self) -> Option<&ServiceLanding> {
        self.service_landing
            .get_or_init(|| {
                self.floor(0)?.edges.iter().find_map(|edge| {
                    let FloorEdgeKind::Door { anchor } = edge.kind else {
                        return None;
                    };
                    let outside = slide(anchor, self.site.inward, 1);
                    if ![edge.a, edge.b].contains(&outside) || !self.skirt.contains(outside) {
                        return None;
                    }
                    service_landing::fit(
                        self.plan(),
                        ServiceLandingKind::HotelService,
                        anchor,
                        outside,
                        |slot| {
                            slot.role == PropRole::Counter
                                && self.site.kitchen_station(slot.point)
                                    == Some(HotelKitchenStation::Prep)
                        },
                    )
                })
            })
            .as_ref()
    }

    pub(super) fn blocks_ground_resolved(&self, resolved: &ResolvedHotel, p: Point) -> bool {
        resolved
            .escalator
            .is_some_and(|machine| machine.run_at(p).is_some())
            || resolved
                .plan
                .resolved_storeys
                .as_ref()
                .and_then(|s| s.floor(0))
                .is_some_and(|f| {
                    f.cell(p) == Some(FloorCellKind::Opening)
                        || f.props.iter().any(|prop| prop.point == p)
                })
    }
    pub fn street_to_lobby(&self) -> impl Iterator<Item = Point> + '_ {
        let n = self.site.inward;
        let length = (self.street.x - self.site.entrance.x).abs()
            + (self.street.y - self.site.entrance.y).abs();
        (0..=length).map(move |i| slide(self.street, n, i))
    }
    fn tile_with_resolved(&self, resolved: &ResolvedHotel, p: Point, height: u16) -> Option<Tile> {
        let (terrain, feature) = if self.site.contains(p) {
            match resolved.plan.resolved_storeys.as_ref()?.floor(0)?.cell(p)? {
                FloorCellKind::Wall => (Terrain::Floor, Some(Feature::Wall)),
                FloorCellKind::Door => (Terrain::Floor, Some(Feature::Door)),
                _ => (Terrain::Floor, None),
            }
        } else if self.skirt.contains(p) || self.walk.contains(p) {
            (Terrain::Pavement, None)
        } else {
            return None;
        };
        Some(Tile {
            terrain,
            feature,
            elevation: height.min(255) as u8,
        })
    }
}
fn slide(p: Point, n: Point, d: i32) -> Point {
    Point::new(p.x + n.x * d, p.y + n.y * d)
}
fn bin(p: Point) -> Point {
    let size = crate::CHUNK_SIZE * 24;
    Point::new(p.x.div_euclid(size), p.y.div_euclid(size))
}
fn points(r: Rect) -> impl Iterator<Item = Point> {
    (r.min.y..r.max.y).flat_map(move |y| (r.min.x..r.max.x).map(move |x| Point::new(x, y)))
}
fn exclusive_corner(min: Point, max: Point) -> Rect {
    Rect {
        min,
        max: Point::new(max.x + 1, max.y + 1),
    }
}
fn last(r: Rect) -> Point {
    Point::new(r.max.x - 1, r.max.y - 1)
}

#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct HotelSitingStats {
    pub road_faces: usize,
    pub unsuitable_curbs: usize,
    pub lower_rank: usize,
    pub blocks_examined: usize,
    pub frontages_examined: usize,
    pub blocked_by_property: usize,
    pub blocked_by_ground: usize,
    pub blocked_by_parking: usize,
    pub blocked_by_neighbors: usize,
    pub sites: usize,
}
#[derive(serde::Serialize, serde::Deserialize)]
struct Precinct {
    settlement: Settlement,
    blocks: Rect,
    bounds: Rect,
    corridor: Option<corridors::Corridor>,
    #[serde(with = "super::bin_codec::once_lock_serde")]
    result: OnceLock<(Option<HotelBuilding>, HotelSitingStats)>,
}
impl Precinct {
    fn result(&self, w: &RegionalWorld) -> &(Option<HotelBuilding>, HotelSitingStats) {
        self.result.get_or_init(|| match &self.corridor {
            Some(c) => c.fit(w, self.settlement, self.bounds),
            None => siting::select(w, self),
        })
    }
}
const MAX_HOTEL_PLAN_CACHE: usize = 512;

fn default_hotel_resolved_cache() -> Mutex<LruCache<Point, Arc<ResolvedHotel>>> {
    Mutex::new(LruCache::new(MAX_HOTEL_PLAN_CACHE))
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct HotelAtlas {
    precincts: Vec<Precinct>,
    bins: FxHashMap<Point, Vec<usize>>,
    #[serde(skip)]
    catalogue: OnceLock<Vec<HotelBuilding>>,
    #[serde(skip, default = "default_hotel_resolved_cache")]
    resolved_cache: Mutex<LruCache<Point, Arc<ResolvedHotel>>>,
}

impl Default for HotelAtlas {
    fn default() -> Self {
        Self {
            precincts: Vec::new(),
            bins: FxHashMap::default(),
            catalogue: OnceLock::new(),
            resolved_cache: Mutex::new(LruCache::new(MAX_HOTEL_PLAN_CACHE)),
        }
    }
}

impl HotelAtlas {
    fn cached_resolved(&self, b: &HotelBuilding) -> Arc<ResolvedHotel> {
        if let Some(resolved) = self.resolved_cache.lock().get(&b.site.entrance) {
            return Arc::clone(resolved);
        }
        let resolved = Arc::new(b.site.resolve(b.seed, b.version));
        self.resolved_cache
            .lock()
            .insert(b.site.entrance, Arc::clone(&resolved));
        resolved
    }

    pub(super) fn blocks_ground(&self, w: &RegionalWorld, p: Point) -> Option<bool> {
        let b = self.at(w, p)?;
        if !b.site.contains(p) {
            return None;
        }
        let resolved = self.cached_resolved(b);
        Some(b.blocks_ground_resolved(&resolved, p))
    }
    pub(super) fn new(w: &RegionalWorld) -> Self {
        let mut atlas = Self::default();
        for &settlement in w
            .atlas
            .settlements()
            .iter()
            .filter(|s| matches!(s.kind, SettlementKind::Metro | SettlementKind::Regional))
        {
            let district = w.district(settlement);
            // Four nonoverlapping metropolitan central districts, one per regional center.
            let centers: &[(i32, i32, i32)] = if settlement.kind == SettlementKind::Metro {
                &[(-24, -24, 24), (0, -24, 24), (-24, 0, 24), (0, 0, 24)]
            } else {
                &[(-8, -8, 16)]
            };
            for &(x, y, width) in centers {
                let blocks = Rect {
                    min: Point::new(x, y),
                    max: Point::new(x + width, y + width),
                };
                let bounds = Rect {
                    min: district.block(blocks.min).rect.min,
                    max: district.block(last(blocks)).rect.max,
                };
                atlas.insert(Precinct {
                    settlement,
                    blocks,
                    bounds,
                    corridor: None,
                    result: OnceLock::new(),
                });
            }
        }
        if w.version() >= super::HOTEL_INTERIOR_REGION_GENERATOR_VERSION {
            atlas.add_corridors(w);
        }
        atlas
    }
    fn insert(&mut self, precinct: Precinct) {
        let index = self.precincts.len();
        let bounds = precinct.bounds;
        for cell in points(exclusive_corner(bin(bounds.min), bin(last(bounds)))) {
            self.bins.entry(cell).or_default().push(index);
        }
        self.precincts.push(precinct);
    }
    fn at<'a>(&'a self, w: &RegionalWorld, p: Point) -> Option<&'a HotelBuilding> {
        self.bins
            .get(&bin(p))?
            .iter()
            .map(|&i| &self.precincts[i])
            .filter(|s| s.bounds.contains(p))
            .filter_map(|s| s.result(w).0.as_ref())
            .find(|hotel| hotel.skirt.contains(p) || hotel.walk.contains(p))
    }
    pub(super) fn tile(&self, w: &RegionalWorld, p: Point, h: u16) -> Option<Tile> {
        let b = self.at(w, p)?;
        let resolved = self.cached_resolved(b);
        b.tile_with_resolved(&resolved, p, h)
    }
    pub(super) fn buildings_in_chunk(&self, w: &RegionalWorld, c: ChunkCoord) -> Vec<BuildingPlan> {
        let r = Rect {
            min: c.origin(),
            max: end_of_chunk(c.origin()),
        };
        // Each index bin contains exactly 24 by 24 streaming chunks.
        self.bins
            .get(&bin(r.min))
            .into_iter()
            .flatten()
            .map(|&i| &self.precincts[i])
            .filter(|p| p.bounds.intersects(r.min, r.max))
            .filter_map(|p| p.result(w).0.as_ref())
            .filter(|b| {
                let (a, z) = b.site.bounds();
                r.intersects(a, z)
            })
            .filter_map(|b| {
                let resolved = self.cached_resolved(b);
                resolved
                    .plan
                    .resolved_storeys
                    .as_ref()
                    .is_some_and(|s| {
                        s.floors
                            .iter()
                            .any(|f| f.cells.iter().any(|cell| cell.point.chunk() == c))
                    })
                    .then(|| resolved.plan.clone())
            })
            .collect()
    }
}
impl RegionalWorld {
    pub(super) fn hotel_entrances(&self, near: Point) -> impl Iterator<Item = Point> + '_ {
        let mut precincts: Vec<_> = self.hotels.precincts.iter().collect();
        precincts.sort_unstable_by_key(|p| {
            (
                super::distance_squared(near, p.settlement.center),
                p.settlement.id,
            )
        });
        precincts
            .into_iter()
            .filter_map(|p| Some(p.result(self).0.as_ref()?.site.entrance))
    }

    pub fn hotel_buildings(&self) -> &[HotelBuilding] {
        self.hotels.catalogue.get_or_init(|| {
            self.hotels
                .precincts
                .iter()
                .filter_map(|p| p.result(self).0.clone())
                .collect()
        })
    }
    /// A native tour can stop at the first fitted precinct without evaluating the rest of the state.
    pub fn first_corridor_hotel(&self) -> Option<&HotelBuilding> {
        self.hotels
            .precincts
            .iter()
            .filter(|p| p.corridor.is_some())
            .find_map(|p| p.result(self).0.as_ref())
    }
    pub fn hotel_corridor_stats(
        &self,
    ) -> impl Iterator<Item = (Settlement, [u32; 2], RoadClass, HotelSitingStats)> + '_ {
        self.hotels.precincts.iter().filter_map(|p| {
            Some((
                p.settlement,
                p.corridor.as_ref()?.link,
                p.corridor.as_ref()?.class,
                p.result(self).1,
            ))
        })
    }
    pub fn first_hotel(&self) -> Option<&HotelBuilding> {
        self.hotels
            .precincts
            .iter()
            .find_map(|p| p.result(self).0.as_ref())
    }
    pub fn hotel_siting_stats(
        &self,
    ) -> impl Iterator<Item = (SettlementKind, HotelSitingStats)> + '_ {
        self.hotels
            .precincts
            .iter()
            .map(|p| (p.settlement.kind, p.result(self).1))
    }
    pub fn hotel_building_on(&self, p: Point, level: i8) -> Option<&HotelBuilding> {
        let b = self.hotels.at(self, p)?;
        if !b.site.contains(p) {
            return None;
        }
        let resolved = self.hotels.cached_resolved(b);
        resolved
            .plan
            .resolved_storeys
            .as_ref()?
            .floor(level)?
            .cell(p)?;
        Some(b)
    }
    pub fn hotel_building_at(&self, p: Point) -> Option<&HotelBuilding> {
        self.hotel_building_on(p, 0)
    }
    pub fn hotel_edge_between(&self, from: Point, to: Point, level: i8) -> Option<FloorEdge> {
        if from.x.abs_diff(to.x).saturating_add(from.y.abs_diff(to.y)) != 1 {
            return None;
        }
        let b = self
            .hotels
            .at(self, from)
            .or_else(|| self.hotels.at(self, to))?;
        let resolved = self.hotels.cached_resolved(b);
        resolved
            .plan
            .resolved_storeys
            .as_ref()?
            .floor(level)?
            .edge_between(from, to)
            .copied()
    }
}
