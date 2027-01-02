//! Grade-level motor courts on real highway and collector approaches. The complete
//! parcel and approaches preserve all previous buildings, streets and protected properties.
use super::{RegionalWorld, block_cache::LruCache, distance_squared, end_of_chunk};
mod district;
mod town;
use crate::{
    BuildingPlan, ChunkCoord, Feature, Point, Terrain, Tile,
    district::Rect,
    motel::{MotelGallery, MotelPaving, MotelSite},
    region::{RoadClass, Settlement, SettlementKind},
    sample,
    storeys::{FloorCellKind, FloorEdge, FloorPlan, StoreyPosition},
};
pub use district::MotelDistrictMeasurements;
use parking_lot::Mutex;
use rayon::prelude::*;
use rustc_hash::FxHashMap;
use std::{
    cmp::Reverse,
    sync::{Arc, OnceLock},
};
use town::TownLots;
const PROGRAM: u64 = 0xe744_3d0f_36e1_d28b;
const GATEWAY: u64 = 0x1ef8_719d_ab29_a052;
const LIMIT: usize = 3200;
const SPACING: usize = 139;
const COURT_DEPTH: i32 = 10;
// Two metre pedestrian path, a planted separation, and a five metre vehicle driveway.
const LANES: [i32; 7] = [-1, 0, 5, 6, 7, 8, 9];

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum MotelContext {
    RuralGateway,
    TownNeighborhood,
}

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum MotelDistrictFit {
    TownCollector,
    SparseCollector,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct MotelBuilding {
    pub site: MotelSite,
    pub context: MotelContext,
    /// A collector frontage selected with its surrounding indoor buildings.
    pub district_fit: Option<MotelDistrictFit>,
    /// Original ordinary building entrances within 150 m of reception, used for town admission.
    pub nearby_ordinary: Option<usize>,
    pub settlement: u32,
    pub tier: SettlementKind,
    pub road: [u32; 2],
    pub road_class: RoadClass,
    /// Points along the original stitched centerline, the last existing road tile,
    /// and the paved walkway immediately outside reception.
    pub street: Point,
    pub access: Point,
    pub sidewalk: Point,
    /// Distance from the settlement center along the real stitched road.
    pub approach_metres: usize,
    version: u32,
    seed: u64,
    apron_depth: i32,
    shoulders: [i32; 7],
    bounds: Rect,
    #[serde(skip)]
    plan: Arc<OnceLock<BuildingPlan>>,
    #[serde(skip)]
    gallery: Arc<OnceLock<Option<MotelGallery>>>,
}
impl MotelBuilding {
    pub fn district_fit(&self) -> Option<MotelDistrictFit> {
        self.district_fit
    }
    /// Half-open reservation covering the building, court and roadside approaches.
    pub fn parcel_bounds(&self) -> (Point, Point) {
        (self.bounds.min, self.bounds.max)
    }
    /// Three-by-five metre parking stalls, beside a five metre manoeuvring aisle.
    pub fn parking_bays(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        let end = 4 + 4 * i32::from(self.site.front_bays.max(self.site.rear_bays));
        let depth = self.apron_depth
            + i32::from(self.district_fit == Some(MotelDistrictFit::TownCollector));
        (11..=end - 2).step_by(3).map(move |x| {
            let r = enclose(self.at(x, depth - 5), self.at(x + 2, depth - 1));
            (r.min, r.max)
        })
    }
    pub fn plan(&self) -> &BuildingPlan {
        self.plan.get_or_init(|| {
            self.site
                .plan_with_gallery(self.seed, self.version, self.gallery())
        })
    }
    pub fn gallery(&self) -> Option<&MotelGallery> {
        self.gallery
            .get_or_init(|| {
                MotelGallery::select_for_district(
                    &self.site,
                    self.seed,
                    self.version,
                    self.district_fit,
                )
            })
            .as_ref()
    }
    pub fn floor_on(&self, level: i8) -> Option<&FloorPlan> {
        self.plan().resolved_storeys.as_ref()?.floor(level)
    }
    pub fn private_side_for_lock(&self, at: StoreyPosition) -> Option<Point> {
        match at.level {
            0 => self.site.private_side_for_lock(self.seed, at.point),
            1 => self
                .gallery()?
                .guests
                .iter()
                .find(|g| g.entrance == at.point)
                .map(|g| g.entrance),
            _ => None,
        }
    }
    pub fn initially_locked(&self, at: StoreyPosition) -> bool {
        if at.level == 0 {
            return self.site.initially_locked(self.seed, at.point);
        }
        self.private_side_for_lock(at).is_some()
            && !sample(self.seed, 0x58a1_0421, at.point.x, at.point.y).is_multiple_of(4)
    }
    /// Five parallel vehicle paths from the last tile of the original road to the forecourt.
    pub fn vehicle_lanes(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        (2..LANES.len()).map(|i| {
            (
                self.at(LANES[i], self.shoulders[i]),
                self.at(LANES[i], self.apron_depth),
            )
        })
    }
    pub fn pedestrian_approach(&self) -> impl Iterator<Item = Point> + '_ {
        (0..=self.apron_depth + 3).map(|d| self.at(0, d))
    }
    fn at(&self, across: i32, depth: i32) -> Point {
        frame(self.street, self.site.inward, across, depth)
    }
    fn driveway(&self, p: Point) -> Option<MotelPaving> {
        let offset = Point::new(p.x - self.street.x, p.y - self.street.y);
        let inward = self.site.inward;
        let along = if inward.x == 0 { offset.x } else { offset.y };
        let depth = offset.x * inward.x + offset.y * inward.y;
        if depth >= self.apron_depth {
            return None;
        }
        if (3..=4 + 4 * i32::from(self.site.front_bays.max(self.site.rear_bays))).contains(&along)
            && depth >= self.apron_depth - COURT_DEPTH
        {
            return Some(MotelPaving::Forecourt);
        }
        let i = LANES.iter().position(|&a| a == along)?;
        (depth > self.shoulders[i]).then_some(if i < 2 {
            MotelPaving::Walkway
        } else {
            MotelPaving::Forecourt
        })
    }
    pub fn paving_at(&self, p: Point) -> Option<MotelPaving> {
        self.driveway(p).or_else(|| self.site.paving_at(p))
    }
    fn parcel_contains(&self, p: Point) -> bool {
        self.site.contains(p) || self.driveway(p).is_some()
    }
    fn tile_with_plan(&self, plan: &BuildingPlan, p: Point, h: u16) -> Option<Tile> {
        let floor = plan.resolved_storeys.as_ref()?.floor(0)?;
        let role = self
            .site
            .contains(p)
            .then(|| {
                floor
                    .cell(p)
                    .filter(|_| self.site.space_at(self.seed, p).is_some())
            })
            .flatten();
        let (terrain, feature) = if let Some(role) = role {
            (
                Terrain::Floor,
                match role {
                    FloorCellKind::Wall => Some(Feature::Wall),
                    FloorCellKind::Door => Some(Feature::Door),
                    _ => None,
                },
            )
        } else {
            self.paving_at(p)?;
            (Terrain::Pavement, None)
        };
        Some(Tile {
            terrain,
            feature,
            elevation: h.min(255) as u8,
        })
    }

    fn build_plan(&self) -> BuildingPlan {
        let gallery = self.gallery.get().map_or_else(
            || {
                MotelGallery::select_for_district(
                    &self.site,
                    self.seed,
                    self.version,
                    self.district_fit,
                )
            },
            Clone::clone,
        );
        self.site
            .plan_with_gallery(self.seed, self.version, gallery.as_ref())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MotelSitingStats {
    pub context: MotelContext,
    pub tier: SettlementKind,
    pub eligible_approaches: usize,
    pub selected_approaches: usize,
    pub checked_frontages: usize,
    pub filled_sites: usize,
    pub guest_rooms: usize,
}
impl MotelSitingStats {
    fn new(tier: SettlementKind, context: MotelContext) -> Self {
        Self {
            context,
            tier,
            eligible_approaches: 0,
            selected_approaches: 0,
            checked_frontages: 0,
            filled_sites: 0,
            guest_rooms: 0,
        }
    }
}
const MAX_MOTEL_PLAN_CACHE: usize = 512;

fn default_motel_plan_cache() -> Mutex<LruCache<Point, Arc<BuildingPlan>>> {
    Mutex::new(LruCache::new(MAX_MOTEL_PLAN_CACHE))
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct MotelAtlas {
    sites: Vec<MotelBuilding>,
    chunks: FxHashMap<ChunkCoord, Vec<usize>>,
    stats: Vec<MotelSitingStats>,
    #[serde(skip, default = "default_motel_plan_cache")]
    plan_cache: Mutex<LruCache<Point, Arc<BuildingPlan>>>,
}

impl Default for MotelAtlas {
    fn default() -> Self {
        Self {
            sites: Vec::new(),
            chunks: FxHashMap::default(),
            stats: Vec::new(),
            plan_cache: Mutex::new(LruCache::new(MAX_MOTEL_PLAN_CACHE)),
        }
    }
}
fn frame(p: Point, n: Point, along: i32, depth: i32) -> Point {
    Point::new(
        p.x + along * n.y.abs() + depth * n.x,
        p.y + along * n.x.abs() + depth * n.y,
    )
}
fn enclose(a: Point, b: Point) -> Rect {
    Rect {
        min: Point::new(a.x.min(b.x), a.y.min(b.y)),
        max: Point::new(a.x.max(b.x) + 1, a.y.max(b.y) + 1),
    }
}
fn points(r: Rect) -> impl Iterator<Item = Point> {
    (r.min.y..r.max.y).flat_map(move |y| (r.min.x..r.max.x).map(move |x| Point::new(x, y)))
}
fn rooms(roll: u64) -> (u8, u8) {
    match roll % 4 {
        0 => (12, 9),
        1 => (6, 4),
        _ => {
            let front = 4 + ((roll >> 8) % 9) as u8;
            let rear = 3 + ((roll >> 17) % 9) as u8;
            (front, if rear == front { rear + 1 } else { rear })
        }
    }
}
const PROTECTED_BIN: i32 = 128;

pub(super) struct ProtectedIndex {
    bins: FxHashMap<Point, Vec<(Point, Point)>>,
}

impl ProtectedIndex {
    fn new(rects: impl Iterator<Item = (Point, Point)>) -> Self {
        let mut bins: FxHashMap<Point, Vec<(Point, Point)>> = FxHashMap::default();
        for (min, max) in rects {
            let lo_x = min.x.div_euclid(PROTECTED_BIN);
            let hi_x = (max.x - 1).max(min.x).div_euclid(PROTECTED_BIN);
            let lo_y = min.y.div_euclid(PROTECTED_BIN);
            let hi_y = (max.y - 1).max(min.y).div_euclid(PROTECTED_BIN);
            for by in lo_y..=hi_y {
                for bx in lo_x..=hi_x {
                    bins.entry(Point::new(bx, by)).or_default().push((min, max));
                }
            }
        }
        Self { bins }
    }

    fn intersects(&self, bounds: Rect) -> bool {
        let lo_x = bounds.min.x.div_euclid(PROTECTED_BIN);
        let hi_x = (bounds.max.x - 1)
            .max(bounds.min.x)
            .div_euclid(PROTECTED_BIN);
        let lo_y = bounds.min.y.div_euclid(PROTECTED_BIN);
        let hi_y = (bounds.max.y - 1)
            .max(bounds.min.y)
            .div_euclid(PROTECTED_BIN);
        for by in lo_y..=hi_y {
            for bx in lo_x..=hi_x {
                if let Some(entries) = self.bins.get(&Point::new(bx, by))
                    && entries
                        .iter()
                        .any(|&(low, high)| bounds.intersects(low, high))
                {
                    return true;
                }
            }
        }
        false
    }
}

impl MotelAtlas {
    pub(super) fn for_world(w: &RegionalWorld) -> Arc<Self> {
        Arc::new(Self::plan(w))
    }

    pub(super) fn cached_plan(&self, b: &MotelBuilding) -> Arc<BuildingPlan> {
        if let Some(plan) = self.plan_cache.lock().get(&b.site.entrance) {
            return Arc::clone(plan);
        }
        let plan = Arc::new(b.build_plan());
        self.plan_cache
            .lock()
            .insert(b.site.entrance, Arc::clone(&plan));
        plan
    }
    fn plan(w: &RegionalWorld) -> Self {
        let mut m = Self::default();
        // Reserve the entire earlier property, including grass inside a working site.
        let protected = ProtectedIndex::new(
            w.public_courts()
                .iter()
                .map(|s| (s.min, s.max))
                .chain(w.fringe_sites().iter().map(|s| (s.min, s.max)))
                .chain(w.industrial_sites().iter().map(|s| (s.min, s.max)))
                .chain(w.civic_sites().iter().map(|s| (s.min, s.max)))
                .chain(w.employment_estates().iter().map(|s| (s.min, s.max)))
                .chain(w.settlement_tracts().iter().map(|s| (s.min, s.max)))
                .chain(w.urban_districts().iter().map(|s| (s.min, s.max))),
        );
        let Some(roads) = &w.stitched else { return m };
        let empty = Self::default();
        for (tier, max_links, participation) in [
            (SettlementKind::Metro, 4, 100),
            (SettlementKind::Regional, 2, 85),
            (SettlementKind::Town, 1, 28),
        ] {
            let mut stats = MotelSitingStats::new(tier, MotelContext::RuralGateway);
            let mut selected_links = Vec::new();
            for &a in w.atlas.settlements().iter().filter(|s| s.kind == tier) {
                let mut links: Vec<_> = w
                    .atlas
                    .roads()
                    .iter()
                    .filter(|r| r.class >= RoadClass::Collector)
                    .filter_map(|r| {
                        let other = if r.from == a.id {
                            r.to
                        } else if r.to == a.id {
                            r.from
                        } else {
                            return None;
                        };
                        Some((
                            Reverse(r.class),
                            sample(w.seed, GATEWAY, a.id as i32, other as i32),
                            other,
                        ))
                    })
                    .collect();
                stats.eligible_approaches += links.len();
                if sample(w.seed, PROGRAM, a.center.x, a.center.y) % 100 >= participation {
                    continue;
                }
                links.sort_unstable();
                for (Reverse(class), rank, other) in links.into_iter().take(max_links) {
                    stats.selected_approaches += 1;
                    selected_links.push((a, class, rank, other));
                }
            }
            struct LinkOutcome {
                a: Settlement,
                class: RoadClass,
                rank: u64,
                other: u32,
                checked: usize,
                fitted: Option<(Point, (u8, u8), MotelBuilding)>,
            }
            let evaluated: Vec<LinkOutcome> = selected_links
                .into_par_iter()
                .map(|(a, class, rank, other)| {
                    let prefix = 2 * (a.radius + 100) as usize + LIMIT + 24;
                    let mut checked = 0usize;
                    let Some(route) = roads.route(a.id, other, prefix) else {
                        return LinkOutcome {
                            a,
                            class,
                            rank,
                            other,
                            checked,
                            fitted: None,
                        };
                    };
                    let Some(exit) = route.iter().position(|&p| {
                        distance_squared(a.center, p) >= i64::from(a.radius + 100).pow(2)
                    }) else {
                        return LinkOutcome {
                            a,
                            class,
                            rank,
                            other,
                            checked,
                            fitted: None,
                        };
                    };
                    let first = exit.max(12) + ((rank >> 20) as usize % SPACING);
                    let last = (exit + LIMIT).min(route.len().saturating_sub(12));
                    let capacities = rooms(rank);
                    let mut fitted = None;
                    for i in (first..last).step_by(SPACING) {
                        checked += 1;
                        let p = route[i];
                        let before = route[i - 10];
                        let after = route[i + 10];
                        let horizontal = after.x.abs_diff(before.x) >= after.y.abs_diff(before.y);
                        let side = if sample(w.seed, PROGRAM, p.x, p.y) & 1 == 0 {
                            1
                        } else {
                            -1
                        };
                        let site = [side, -side].into_iter().find_map(|sign| {
                            let inward = if horizontal {
                                Point::new(0, sign)
                            } else {
                                Point::new(sign, 0)
                            };
                            empty.fit(
                                w,
                                &protected,
                                None,
                                Frontage {
                                    a,
                                    other,
                                    class,
                                    street: p,
                                    inward,
                                    distance: i,
                                    rooms: capacities,
                                },
                            )
                        });
                        if let Some(site) = site {
                            fitted = Some((p, capacities, site));
                            break;
                        }
                    }
                    LinkOutcome {
                        a,
                        class,
                        rank,
                        other,
                        checked,
                        fitted,
                    }
                })
                .collect();

            for outcome in evaluated {
                let Some((win_p, capacities, site)) = outcome.fitted else {
                    stats.checked_frontages += outcome.checked;
                    continue;
                };
                let conflict = m
                    .sites
                    .iter()
                    .any(|s| distance_squared(s.site.entrance, win_p) < 1_200 * 1_200);
                if !conflict {
                    stats.checked_frontages += outcome.checked;
                    stats.filled_sites += 1;
                    stats.guest_rooms += usize::from(capacities.0) + usize::from(capacities.1);
                    m.insert(site);
                    continue;
                }
                let a = outcome.a;
                let class = outcome.class;
                let rank = outcome.rank;
                let other = outcome.other;
                let prefix = 2 * (a.radius + 100) as usize + LIMIT + 24;
                let Some(route) = roads.route(a.id, other, prefix) else {
                    continue;
                };
                let Some(exit) = route.iter().position(|&p| {
                    distance_squared(a.center, p) >= i64::from(a.radius + 100).pow(2)
                }) else {
                    continue;
                };
                let first = exit.max(12) + ((rank >> 20) as usize % SPACING);
                let last = (exit + LIMIT).min(route.len().saturating_sub(12));
                let capacities = rooms(rank);
                for i in (first..last).step_by(SPACING) {
                    stats.checked_frontages += 1;
                    let p = route[i];
                    let before = route[i - 10];
                    let after = route[i + 10];
                    let horizontal = after.x.abs_diff(before.x) >= after.y.abs_diff(before.y);
                    let side = if sample(w.seed, PROGRAM, p.x, p.y) & 1 == 0 {
                        1
                    } else {
                        -1
                    };
                    if m.sites
                        .iter()
                        .any(|s| distance_squared(s.site.entrance, p) < 1_000_000)
                    {
                        continue;
                    }
                    let fitted = [side, -side].into_iter().find_map(|sign| {
                        let inward = if horizontal {
                            Point::new(0, sign)
                        } else {
                            Point::new(sign, 0)
                        };
                        m.fit(
                            w,
                            &protected,
                            None,
                            Frontage {
                                a,
                                other,
                                class,
                                street: p,
                                inward,
                                distance: i,
                                rooms: capacities,
                            },
                        )
                    });
                    if let Some(site) = fitted {
                        stats.filled_sites += 1;
                        stats.guest_rooms += usize::from(capacities.0) + usize::from(capacities.1);
                        m.insert(site);
                        break;
                    }
                }
            }
            m.stats.push(stats);
        }
        m.select_town_neighborhoods(w, &protected);
        if w.version() >= super::COURT_DISTRICT_REGION_GENERATOR_VERSION {
            m.select_collector_districts(w, &protected);
        }
        m
    }
    fn fit(
        &self,
        w: &RegionalWorld,
        protected: &ProtectedIndex,
        town: Option<&mut TownLots>,
        f: Frontage,
    ) -> Option<MotelBuilding> {
        self.fit_program(w, protected, town, f, None)
    }
    fn fit_program(
        &self,
        w: &RegionalWorld,
        protected: &ProtectedIndex,
        mut town: Option<&mut TownLots>,
        f: Frontage,
        district_fit: Option<MotelDistrictFit>,
    ) -> Option<MotelBuilding> {
        let allowed = town.as_ref().map(|_| f.a.id);
        let at = |x, z| frame(f.street, f.inward, x, z);
        let mut shoulders = [0; LANES.len()];
        let mut heights = [0; LANES.len()];
        for (i, &x) in LANES.iter().enumerate() {
            // This common transversal must be on the same stitched road. Its seven
            // distinct curb depths follow the real pixelated verge of an oblique road.
            heights[i] = road_level(w, at(x, 0), allowed)?;
            shoulders[i] = (1..=26).find(|&z| {
                if let Some(height) = road_level(w, at(x, z), allowed) {
                    heights[i] = height;
                    false
                } else {
                    true
                }
            })? - 1;
        }
        let curb = *shoulders.iter().max()?;
        let setbacks: &[i32] = match district_fit {
            Some(MotelDistrictFit::TownCollector) => &[10, 13, 17],
            Some(MotelDistrictFit::SparseCollector) => &[30, 35, 27, 40],
            None => &[13, 19, 28, 40, 52],
        };
        for &setback in setbacks {
            let apron_depth = curb + setback;
            let entrance = at(0, apron_depth + 3);
            let site = MotelSite {
                entrance,
                inward: f.inward,
                grade_bay_depth: if district_fit == Some(MotelDistrictFit::SparseCollector) {
                    10
                } else {
                    9
                },
                front_bays: f.rooms.0,
                rear_bays: f.rooms.1,
            };
            let (lo, hi) = site.bounds();
            let parcel = Rect { min: lo, max: hi };
            let court = enclose(
                at(3, apron_depth - COURT_DEPTH),
                at(4 + 4 * i32::from(f.rooms.0.max(f.rooms.1)), apron_depth - 1),
            );
            let mut bounds = Rect {
                min: Point::new(parcel.min.x.min(court.min.x), parcel.min.y.min(court.min.y)),
                max: Point::new(parcel.max.x.max(court.max.x), parcel.max.y.max(court.max.y)),
            };
            for (i, x) in LANES.into_iter().enumerate() {
                let p = at(x, shoulders[i] + 1);
                bounds.min = Point::new(bounds.min.x.min(p.x), bounds.min.y.min(p.y));
                bounds.max = Point::new(bounds.max.x.max(p.x + 1), bounds.max.y.max(p.y + 1));
            }
            if self
                .sites
                .iter()
                .any(|b| b.bounds.intersects(bounds.min, bounds.max))
            {
                continue;
            }
            if protected.intersects(bounds)
                || w.farmsteads
                    .as_ref()
                    .is_some_and(|farms| farms.overlaps(bounds))
            {
                continue;
            }
            let clear = w.vacancy_survey();
            let Some(grade) = vacant(&clear, w, entrance, allowed, false) else {
                continue;
            };
            // The building plate sits on one natural elevation, with no imported fill.
            if ![
                lo,
                Point::new(hi.x - 1, lo.y),
                Point::new(lo.x, hi.y - 1),
                Point::new(hi.x - 1, hi.y - 1),
            ]
            .into_iter()
            .all(|p| vacant(&clear, w, p, allowed, false) == Some(grade))
            {
                continue;
            }
            let lanes = LANES.into_iter().enumerate().all(|(i, x)| {
                let mut h = heights[i];
                (shoulders[i] + 1..=apron_depth).all(|z| {
                    let Some(n) = vacant(&clear, w, at(x, z), allowed, true) else {
                        return false;
                    };
                    let ok = n.abs_diff(h) <= 1;
                    h = n;
                    ok
                })
            });
            if !lanes
                || !points(court)
                    .chain(points(parcel))
                    .all(|p| vacant(&clear, w, p, allowed, false) == Some(grade))
            {
                continue;
            }
            let nearby_ordinary = if let Some(t) = town.as_deref_mut() {
                if w.atlas
                    .catchment_at(entrance)
                    .is_none_or(|s| s.id != f.a.id)
                    || !t.preserves_ordinary(w, bounds)
                {
                    continue;
                }
                let nearby = t.neighbors(w, entrance);
                if district_fit.is_none() && !(6..=28).contains(&nearby) {
                    continue;
                }
                Some(nearby)
            } else {
                None
            };
            return Some(MotelBuilding {
                district_fit,
                context: if nearby_ordinary.is_some() {
                    MotelContext::TownNeighborhood
                } else {
                    MotelContext::RuralGateway
                },
                nearby_ordinary,
                site,
                settlement: f.a.id,
                tier: f.a.kind,
                road: [f.a.id, f.other],
                road_class: f.class,
                street: f.street,
                access: at(0, shoulders[1]),
                sidewalk: at(0, apron_depth + 2),
                approach_metres: f.distance,
                version: w.version(),
                seed: w.seed,
                apron_depth,
                shoulders,
                bounds,
                plan: Arc::new(OnceLock::new()),
                gallery: Arc::default(),
            });
        }
        None
    }
    fn insert(&mut self, site: MotelBuilding) {
        let r = site.bounds;
        let lo = r.min.chunk();
        let hi = Point::new(r.max.x - 1, r.max.y - 1).chunk();
        let index = self.sites.len();
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                self.chunks
                    .entry(ChunkCoord::new(x, y))
                    .or_default()
                    .push(index);
            }
        }
        self.sites.push(site);
    }
    fn at(&self, p: Point) -> Option<&MotelBuilding> {
        self.chunks
            .get(&p.chunk())?
            .iter()
            .map(|&i| &self.sites[i])
            .find(|s| s.parcel_contains(p))
    }
    pub(super) fn tile(&self, p: Point, h: u16) -> Option<Tile> {
        let b = self.at(p)?;
        let plan = self.cached_plan(b);
        b.tile_with_plan(&plan, p, h)
    }
    pub(super) fn buildings_in_chunk(
        &self,
        c: ChunkCoord,
    ) -> impl Iterator<Item = BuildingPlan> + '_ {
        let lo = c.origin();
        let hi = end_of_chunk(lo);
        self.chunks
            .get(&c)
            .into_iter()
            .flatten()
            .map(|&i| &self.sites[i])
            .filter_map(move |s| {
                let (a, b) = s.site.bounds();
                if !(Rect { min: lo, max: hi }).intersects(a, b) {
                    return None;
                }
                let plan = self.cached_plan(s);
                plan.resolved_storeys
                    .as_ref()
                    .is_some_and(|model| {
                        model
                            .floors
                            .iter()
                            .any(|floor| floor.cells.iter().any(|t| t.point.chunk() == c))
                    })
                    .then(|| (*plan).clone())
            })
    }
}
#[derive(Clone, Copy)]
struct Frontage {
    a: Settlement,
    other: u32,
    class: RoadClass,
    street: Point,
    inward: Point,
    distance: usize,
    rooms: (u8, u8),
}
fn road_level(w: &RegionalWorld, p: Point, allowed: Option<u32>) -> Option<u16> {
    if !w.stitched.as_ref()?.covers(p) {
        return None;
    }
    // Covers has already settled the regional road. Test only the
    // surfaces which can supersede it, keeping a farm drive drivable.
    let land = w.atlas.land_at(p)?;
    if land.settlement().is_some_and(|a| Some(a.id) != allowed) || w.bridge_deck_at(p) {
        return None;
    }
    let height = land.elevation_m();
    if w.site_tile(p, height).is_some()
        || w.farmsteads
            .as_ref()
            .and_then(|f| f.tile(p))
            .is_some_and(|t| t.terrain != Terrain::Road)
    {
        return None;
    }
    Some(height)
}
fn vacant(
    clear: &impl Fn(Point) -> bool,
    w: &RegionalWorld,
    p: Point,
    allowed: Option<u32>,
    crossing: bool,
) -> Option<u16> {
    let s = w.atlas.sample(p)?;
    if s.settlement.is_some_and(|a| Some(a.id) != allowed) || s.water || !clear(p) {
        return None;
    }
    let t = w.compose(p, s, None);
    ((matches!(t.terrain, Terrain::Grass | Terrain::Field)
        || (crossing && allowed.is_some() && t.terrain == Terrain::Pavement))
        && t.feature.is_none())
    .then_some(s.elevation_m)
}

impl RegionalWorld {
    /// Sparse exact lodging catalogue; building geometry is shared and materialized on demand.
    pub fn motels(&self) -> &[MotelBuilding] {
        &self.motels.sites
    }
    pub fn motel_siting_stats(&self) -> &[MotelSitingStats] {
        &self.motels.stats
    }
    /// Includes buildings, the paved motor court and the two approaches beyond the parcel.
    pub fn motel_parcel_at(&self, p: Point) -> Option<&MotelBuilding> {
        self.motels.at(p)
    }
    pub fn motel_building_on(&self, p: Point, level: i8) -> Option<&MotelBuilding> {
        let b = self.motels.at(p)?;
        let plan = self.motels.cached_plan(b);
        plan.resolved_storeys.as_ref()?.floor(level)?.cell(p)?;
        Some(b)
    }
    pub fn motel_building_at(&self, p: Point) -> Option<&MotelBuilding> {
        self.motel_building_on(p, 0)
    }
    pub fn motel_edge_between(&self, from: Point, to: Point, level: i8) -> Option<FloorEdge> {
        if from.x.abs_diff(to.x).saturating_add(from.y.abs_diff(to.y)) != 1 {
            return None;
        }
        let b = self.motels.at(from).or_else(|| self.motels.at(to))?;
        let plan = self.motels.cached_plan(b);
        plan.resolved_storeys
            .as_ref()?
            .floor(level)?
            .edge_between(from, to)
            .copied()
    }
}

#[cfg(all(test, feature = "legacy-worldgen"))]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Isolates the lodging placement stage of repeated regional creation"]
    fn time_cold_motel_placement_and_same_seed_catalogue_hit() {
        for seed in [42, 101, 11282026] {
            let mut base = RegionalWorld::with_version(
                seed,
                super::super::STUDIO_TRANSFER_REGION_GENERATOR_VERSION,
            )
            .unwrap();
            // Exactly the state of the new version after v28 layers, before lodging admission.
            base.version = super::super::MOTEL_REGION_GENERATOR_VERSION;
            let t = std::time::Instant::now();
            let initial = MotelAtlas::for_world(&base);
            let cold = t.elapsed().as_secs_f64() * 1e3;
            assert!(initial.sites.iter().all(|s| s.plan.get().is_none()));
            println!(
                "seed={seed} sites={} cold_motel_ms={cold:.3}",
                initial.sites.len()
            );
        }
    }
}
