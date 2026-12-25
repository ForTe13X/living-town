//! Plan studio growth on level, vacant street frontages in occupied housing belts.
use std::{
    collections::BTreeSet,
    sync::{Arc, OnceLock},
};

use parking_lot::Mutex;
use rustc_hash::FxHashMap;

use super::{RegionalWorld, block_cache::LruCache, end_of_chunk};
use crate::{
    BuildingPlan, ChunkCoord, Feature, Point, Terrain, Tile,
    district::{Block, District, Ground, Rect},
    region::{Settlement, SettlementKind},
    sample,
    storeys::{FloorCellKind, FloorEdge},
    studio::StudioSite,
};

const PROGRAM: u64 = 0x90e1_e55f_ddc8_af7b;
const HALF_WINDOW: i32 = 500;
const BIN: i32 = 512;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct StudioBuilding {
    pub site: StudioSite,
    pub neighborhood: Point,
    pub settlement: u32,
    pub block: Point,
    pub street: Point,
    pub sidewalk: Point,
    // The stock catalogue only needs a descriptor. Materialize furnishings and storeys
    // when the building is actually played or streamed and share it across chunks.
    pub branched: bool,
    version: u32,
}

impl StudioBuilding {
    pub fn build_plan(&self, seed: u64) -> BuildingPlan {
        let mut plan = if self.branched {
            self.site.branched_plan(seed)
        } else {
            self.site.plan(seed)
        };
        crate::furnishing::seating::furnish(seed, self.version, &mut plan);
        plan
    }

    pub(super) fn tile_with_plan(
        &self,
        plan: &BuildingPlan,
        p: Point,
        height: u16,
    ) -> Option<Tile> {
        let feature = match plan.resolved_storeys.as_ref()?.floor(0)?.cell(p)? {
            FloorCellKind::Wall => Some(Feature::Wall),
            FloorCellKind::Door => Some(Feature::Door),
            _ => None,
        };
        Some(Tile {
            terrain: Terrain::Floor,
            feature,
            elevation: height.min(255) as u8,
        })
    }
    pub(super) fn blocks_ground_with_plan(&self, plan: &BuildingPlan, p: Point) -> bool {
        let Some(floor) = plan.resolved_storeys.as_ref().and_then(|s| s.floor(0)) else {
            return false;
        };
        floor.cell(p) == Some(FloorCellKind::Opening)
            || floor.props.iter().any(|prop| prop.point == p)
    }
}

/// Reserved homes and placements for one neighborhood. Each successful site adds
/// its complete unit count to the prior regional stock, with zero donor removals.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StudioBudget {
    pub settlement: u32,
    pub tier: SettlementKind,
    pub center: Point,
    pub reserved_buildings: usize,
    pub reserved_units: usize,
    pub filled_buildings: usize,
    pub filled_units: usize,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Neighborhood {
    anchor: Settlement,
    center: Point,
    bounds: Rect,
    blocks: Vec<Block>,
    slots: Vec<u8>,
    #[serde(with = "super::bin_codec::once_lock_serde")]
    buildings: OnceLock<Vec<StudioBuilding>>,
}

impl Neighborhood {
    fn buildings(&self, world: &RegionalWorld) -> &[StudioBuilding] {
        self.buildings.get_or_init(|| {
            let district = world.district(self.anchor);
            let mut fitted = Vec::new();
            for &block in &self.blocks {
                let Some(pair) = world.housing_mix_fit(district, block, self.anchor) else {
                    continue;
                };
                let units = self.slots[fitted.len()];
                if let Some(b) = fit_block(
                    world,
                    district,
                    block,
                    self.anchor,
                    Some(pair.description),
                    self.center,
                    units,
                ) {
                    fitted.push(b);
                    if fitted.len() == self.slots.len() {
                        break;
                    }
                }
            }
            fitted
        })
    }
}

const MAX_STUDIO_PLAN_CACHE: usize = 512;

fn default_studio_plan_cache() -> Mutex<LruCache<Point, Arc<BuildingPlan>>> {
    Mutex::new(LruCache::new(MAX_STUDIO_PLAN_CACHE))
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct StudioAtlas {
    neighborhoods: Vec<Neighborhood>,
    bins: FxHashMap<Point, Vec<usize>>,
    #[serde(skip)]
    catalogue: OnceLock<Vec<StudioBuilding>>,
    #[serde(skip, default = "default_studio_plan_cache")]
    plan_cache: Mutex<LruCache<Point, Arc<BuildingPlan>>>,
}

impl Default for StudioAtlas {
    fn default() -> Self {
        Self {
            neighborhoods: Vec::new(),
            bins: FxHashMap::default(),
            catalogue: OnceLock::new(),
            plan_cache: Mutex::new(LruCache::new(MAX_STUDIO_PLAN_CACHE)),
        }
    }
}

fn shifted(p: Point, dx: i32, dy: i32) -> Point {
    Point::new(p.x + dx, p.y + dy)
}
fn bin(p: Point) -> Point {
    Point::new(p.x.div_euclid(BIN), p.y.div_euclid(BIN))
}
fn inside(min: Point, max: Point, p: Point) -> bool {
    (min.x..max.x).contains(&p.x) && (min.y..max.y).contains(&p.y)
}
fn points(min: Point, max: Point) -> impl Iterator<Item = Point> {
    (min.y..max.y).flat_map(move |y| (min.x..max.x).map(move |x| Point::new(x, y)))
}

impl StudioAtlas {
    pub(super) fn new(world: &RegionalWorld) -> Self {
        let mut atlas = Self::default();
        let mut assigned = BTreeSet::new();
        for &anchor in world
            .atlas
            .settlements()
            .iter()
            .filter(|s| matches!(s.kind, SettlementKind::Metro | SettlementKind::Regional))
        {
            let district = world.district(anchor);
            let rings: &[i32] = if anchor.kind == SettlementKind::Metro {
                &[55, 75]
            } else {
                &[55]
            };
            let slots = if anchor.kind == SettlementKind::Metro {
                6
            } else {
                2
            };
            for &percent in rings {
                let radius = anchor.radius * percent / 100;
                // Eight compass directions, using an integer approximation for 1/sqrt(2).
                for (x, y) in [
                    (-1000, 0),
                    (1000, 0),
                    (0, -1000),
                    (0, 1000),
                    (-707, -707),
                    (707, -707),
                    (-707, 707),
                    (707, 707),
                ] {
                    let center = shifted(anchor.center, x * radius / 1000, y * radius / 1000);
                    let lo = district.block_at(shifted(center, -HALF_WINDOW, -HALF_WINDOW));
                    let hi = district.block_at(shifted(center, HALF_WINDOW - 1, HALF_WINDOW - 1));
                    let mut blocks: Vec<_> = points(lo.key, shifted(hi.key, 1, 1))
                        .filter(|&k| assigned.insert((anchor.id, k)))
                        .map(|k| district.block(k))
                        .collect();
                    // Closer street blocks draw on the neighborhood's unit budget first.
                    blocks.sort_by_key(|b| {
                        let p = Point::new(
                            (b.rect.min.x + b.rect.max.x) / 2,
                            (b.rect.min.y + b.rect.max.y) / 2,
                        );
                        (super::distance_squared(p, center), b.key)
                    });
                    let draw = sample(
                        world.seed ^ u64::from(anchor.id),
                        PROGRAM,
                        center.x,
                        center.y,
                    );
                    let capacities = (0..slots)
                        .map(|i| if (draw >> i) & 1 == 0 { 52 } else { 66 })
                        .collect();
                    let bounds = Rect {
                        min: lo.rect.min,
                        max: hi.rect.max,
                    };
                    let index = atlas.neighborhoods.len();
                    for cell in points(
                        bin(bounds.min),
                        shifted(bin(shifted(bounds.max, -1, -1)), 1, 1),
                    ) {
                        atlas.bins.entry(cell).or_default().push(index);
                    }
                    atlas.neighborhoods.push(Neighborhood {
                        anchor,
                        center,
                        bounds,
                        blocks,
                        slots: capacities,
                        buildings: OnceLock::new(),
                    });
                }
            }
        }
        atlas
    }

    pub(super) fn cached_plan(&self, seed: u64, b: &StudioBuilding) -> Arc<BuildingPlan> {
        if let Some(plan) = self.plan_cache.lock().get(&b.site.entrance) {
            return Arc::clone(plan);
        }
        let plan = Arc::new(b.build_plan(seed));
        self.plan_cache
            .lock()
            .insert(b.site.entrance, Arc::clone(&plan));
        plan
    }

    pub(super) fn at<'a>(&'a self, world: &RegionalWorld, p: Point) -> Option<&'a StudioBuilding> {
        self.bins
            .get(&bin(p))?
            .iter()
            .map(|&i| &self.neighborhoods[i])
            .filter(|n| inside(n.bounds.min, n.bounds.max, p))
            .flat_map(|n| n.buildings(world))
            .find(|b| b.site.contains(p))
    }
    pub(super) fn in_chunk<'a>(
        &'a self,
        world: &RegionalWorld,
        coord: ChunkCoord,
    ) -> Vec<&'a StudioBuilding> {
        if self.neighborhoods.is_empty() {
            return vec![];
        }
        let lo = coord.origin();
        self.in_rect(
            world,
            Rect {
                min: lo,
                max: end_of_chunk(lo),
            },
        )
    }
    pub(super) fn in_rect<'a>(
        &'a self,
        world: &RegionalWorld,
        rect: Rect,
    ) -> Vec<&'a StudioBuilding> {
        let lo = rect.min;
        let hi = rect.max;
        let mut zones = Vec::new();
        for k in points(bin(lo), shifted(bin(shifted(hi, -1, -1)), 1, 1)) {
            if let Some(entries) = self.bins.get(&k) {
                zones.extend(entries.iter().copied());
            }
        }
        zones.sort_unstable();
        zones.dedup();
        let rect = Rect { min: lo, max: hi };
        zones
            .into_iter()
            .map(|i| &self.neighborhoods[i])
            .filter(|n| n.bounds.intersects(lo, hi))
            .flat_map(|n| n.buildings(world))
            .filter(|b| {
                let (min, max) = b.site.bounds();
                rect.intersects(min, max)
            })
            .collect()
    }
}

impl RegionalWorld {
    /// Occupancy uses the actual storey mask, including a stair opening in that floor.
    pub(super) fn studio_at_envelope(&self, point: Point) -> Option<&StudioBuilding> {
        self.studios
            .at(self, point)
            .or_else(|| self.transfers.at(self, point))
    }
    pub fn studio_building_on(&self, point: Point, level: i8) -> Option<&StudioBuilding> {
        let b = self.studio_at_envelope(point)?;
        let plan = self.studios.cached_plan(self.seed, b);
        plan.resolved_storeys.as_ref()?.floor(level)?.cell(point)?;
        Some(b)
    }
    pub fn studio_building_at(&self, point: Point) -> Option<&StudioBuilding> {
        self.studio_building_on(point, 0)
    }
    /// Physical boundary in either direction, including an approach from public land.
    pub fn studio_edge_between(&self, from: Point, to: Point, level: i8) -> Option<FloorEdge> {
        if u64::from(from.x.abs_diff(to.x)) + u64::from(from.y.abs_diff(to.y)) != 1 {
            return None;
        }
        let b = self
            .studio_at_envelope(from)
            .or_else(|| self.studio_at_envelope(to))?;
        let plan = self.studios.cached_plan(self.seed, b);
        plan.resolved_storeys
            .as_ref()?
            .floor(level)?
            .edge_between(from, to)
            .copied()
    }
    /// One physically eligible, still-unfunded studio frontage on the housing-mix
    /// block containing `point`. Useful for estimating expansion without changing
    /// the live housing budget. The result includes the public road and sidewalk.
    pub fn vacant_studio_frontage(
        &self,
        point: Point,
        units: u8,
    ) -> Option<(StudioSite, Point, Point)> {
        if !matches!(units, 52 | 66) {
            return None;
        }
        let anchor = self.atlas.sample(point)?.settlement?;
        let district = self.district(anchor);
        let block = district.block_at(point);
        let pair = self.housing_mix_fit(district, block, anchor)?.description;
        let fit = fit_block(self, district, block, anchor, Some(pair), point, units)?;
        self.studio_at_envelope(fit.site.entrance)
            .is_none()
            .then_some((fit.site, fit.street, fit.sidewalk))
    }

    /// Exact regional stock, resolving any neighborhoods that have not been visited.
    pub fn studio_buildings(&self) -> &[StudioBuilding] {
        self.studios.catalogue.get_or_init(|| {
            self.studios
                .neighborhoods
                .iter()
                .flat_map(|n| n.buildings(self).iter().cloned())
                .chain(self.studio_transfers().map(|t| t.receiver.clone()))
                .collect()
        })
    }
    pub fn studio_budgets(&self) -> Vec<StudioBudget> {
        self.studios
            .neighborhoods
            .iter()
            .map(|n| {
                let b = n.buildings(self);
                StudioBudget {
                    settlement: n.anchor.id,
                    tier: n.anchor.kind,
                    center: n.center,
                    reserved_buildings: n.slots.len(),
                    reserved_units: n.slots.iter().map(|&x| usize::from(x)).sum(),
                    filled_buildings: b.len(),
                    filled_units: b.iter().map(|b| usize::from(b.site.units)).sum(),
                }
            })
            .collect()
    }
}

#[derive(Clone, Copy)]
struct Surface {
    terrain: Terrain,
    buildable: bool,
    clear: bool,
    height: u16,
}

fn surface(world: &RegionalWorld, p: Point, owner: u32) -> Surface {
    let Some(sample) = world.atlas.sample(p) else {
        // A settlement's belt can cross the playable atlas boundary.
        return Surface {
            terrain: Terrain::Water,
            buildable: false,
            clear: false,
            height: 0,
        };
    };
    if !sample.settlement.is_some_and(|s| s.id == owner) || sample.water {
        return Surface {
            terrain: Terrain::Water,
            buildable: false,
            clear: false,
            height: sample.elevation_m,
        };
    }
    // Read the underlying regional and district layers directly. Looking up the final
    // tile here would recursively request the neighborhood currently being fitted.
    let tile = world.compose(p, sample, None);
    let clear = tile.walkable()
        && tile.feature.is_none()
        && world.site_tile(p, sample.elevation_m).is_none()
        && world
            .farmsteads
            .as_ref()
            .is_none_or(|a| a.tile(p).is_none())
        && world.urban_donor_at(p).is_none()
        && world.tract_donor_at(p).is_none()
        && world.fringe_donor_at(p).is_none();
    Surface {
        terrain: tile.terrain,
        buildable: clear
            && sample.road.is_none()
            && matches!(tile.terrain, Terrain::Grass | Terrain::Field),
        clear,
        height: sample.elevation_m,
    }
}

#[derive(Clone, Copy)]
struct Entrance {
    site: StudioSite,
    street: Point,
    sidewalk: Point,
}

fn entrances(block: Block, district: District, units: u8) -> Vec<Entrance> {
    let mut candidates = Vec::new();
    for inward in [
        Point::new(1, 0),
        Point::new(-1, 0),
        Point::new(0, 1),
        Point::new(0, -1),
    ] {
        let vertical = inward.x == 0;
        let (start, end) = if vertical {
            (block.rect.min.x, block.rect.max.x)
        } else {
            (block.rect.min.y, block.rect.max.y)
        };
        for t in start..end {
            let street = Point::new(
                match inward.x {
                    1 => block.rect.min.x,
                    -1 => block.rect.max.x,
                    _ => t,
                },
                match inward.y {
                    1 => block.rect.min.y,
                    -1 => block.rect.max.y,
                    _ => t,
                },
            );
            let at = |k| shifted(street, inward.x * k, inward.y * k);
            let Some(sidewalk) = (1..9)
                .map(at)
                .rfind(|&p| district.ground(block, p) == Ground::Sidewalk)
            else {
                continue;
            };
            for setback in [2, 4, 6] {
                let entrance = shifted(sidewalk, setback * inward.x, setback * inward.y);
                let site = StudioSite {
                    entrance,
                    inward,
                    units,
                };
                let (min, max) = site.bounds();
                if [min, shifted(max, -1, -1)].into_iter().all(|p| {
                    inside(block.rect.min, block.rect.max, p)
                        && district.ground(block, p) == Ground::Yard
                }) {
                    candidates.push(Entrance {
                        site,
                        street,
                        sidewalk,
                    });
                }
            }
        }
    }
    candidates.sort_by_key(|e| (e.site.entrance, e.street));
    candidates
}

pub(super) fn fit_block(
    world: &RegionalWorld,
    district: District,
    block: Block,
    anchor: Settlement,
    pair: Option<super::HousingMixPair>,
    neighborhood: Point,
    units: u8,
) -> Option<StudioBuilding> {
    let width = (block.rect.max.x - block.rect.min.x + 1) as usize;
    let height = (block.rect.max.y - block.rect.min.y + 1) as usize;
    let idx =
        |p: Point| (p.x - block.rect.min.x) as usize + width * (p.y - block.rect.min.y) as usize;
    let mut reserved_mask = vec![0u8; width * height];
    let mut mark_reserved = |p: Point| {
        if inside(block.rect.min, block.rect.max, p) {
            reserved_mask[idx(p)] = 1;
        }
    };
    if let Some(p) = pair {
        for pt in p.street_route() {
            mark_reserved(pt);
        }
    }
    let lots: Vec<_> = world
        .lots_in(district, block, anchor, block.rect.min, block.rect.max)
        .collect();
    // Retain each existing lot, primary approach and any independently entered shop flat.
    for &lot in &lots {
        for pt in lot.footprint_tiles() {
            mark_reserved(pt);
        }
        for d in 1..=24 {
            let p = lot.outward_from_door(d);
            if district.ground(block, p) != Ground::Yard {
                break;
            }
            mark_reserved(p);
        }
        if let Some(shop) = world
            .accessible_shop(lot, anchor)
            .or_else(|| world.shop_front_crossing(lot, anchor))
        {
            for pt in shop.resident_approach {
                mark_reserved(pt);
            }
        }
    }
    // Prefix counts make a whole 896 m² occupancy test four indexed reads.
    let mut counts = vec![0i32; width * height];
    for y in block.rect.min.y..block.rect.max.y {
        let row = (y - block.rect.min.y) as usize * width;
        for x in block.rect.min.x..block.rect.max.x {
            let k = (x - block.rect.min.x) as usize + row;
            counts[k + width + 1] =
                i32::from(reserved_mask[k]) + counts[k + width] + counts[k + 1] - counts[k];
        }
    }
    let s_min_x = block.rect.min.x - 2;
    let s_min_y = block.rect.min.y - 2;
    let s_w = (block.rect.max.x - block.rect.min.x + 5) as usize;
    let s_h = (block.rect.max.y - block.rect.min.y + 5) as usize;
    let mut surface_grid = vec![None::<Surface>; s_w * s_h];
    let mut get = |p: Point| -> Surface {
        let gx = p.x - s_min_x;
        let gy = p.y - s_min_y;
        if gx >= 0 && (gx as usize) < s_w && gy >= 0 && (gy as usize) < s_h {
            let gi = gx as usize + s_w * gy as usize;
            if let Some(s) = surface_grid[gi] {
                return s;
            }
            let s = surface(world, p, anchor.id);
            surface_grid[gi] = Some(s);
            s
        } else {
            surface(world, p, anchor.id)
        }
    };
    for e in entrances(block, district, units) {
        let (min, max) = e.site.bounds();
        if counts[idx(max)]
            - counts[idx(Point::new(min.x, max.y))]
            - counts[idx(Point::new(max.x, min.y))]
            + counts[idx(min)]
            != 0
        {
            continue;
        }
        let inward = e.site.inward;
        let mut p = e.street;
        let mut elevation = get(p).height;
        let approach = std::iter::from_fn(|| {
            if p == e.site.entrance {
                return None;
            }
            let current = p;
            p = shifted(p, inward.x, inward.y);
            Some(current)
        })
        .all(|p| {
            let s = get(p);
            let expected = match district.ground(block, p) {
                Ground::Street => s.terrain == Terrain::Road,
                Ground::Sidewalk => s.terrain == Terrain::Pavement,
                Ground::Yard => matches!(s.terrain, Terrain::Grass | Terrain::Field),
            };
            let walk = s.clear
                && expected
                && s.height.abs_diff(elevation) <= 1
                && !lots.iter().any(|lot| lot.contains(p));
            elevation = s.height;
            walk
        });
        if !approach {
            continue;
        }
        let grade = get(e.site.entrance).height;
        if grade.abs_diff(elevation) > 1 {
            continue;
        }
        // 4-corner fast probe before full 896 m² interior scan (100% bit-exact).
        let corners_ok = [
            min,
            Point::new(max.x - 1, min.y),
            Point::new(min.x, max.y - 1),
            Point::new(max.x - 1, max.y - 1),
        ]
        .into_iter()
        .all(|pt| {
            let s = get(pt);
            s.buildable && s.height == grade
        });
        if !corners_ok {
            continue;
        }
        if points(min, max).all(|p| {
            let s = get(p);
            s.buildable && s.height == grade
        }) {
            return Some(StudioBuilding {
                site: e.site,
                neighborhood,
                settlement: anchor.id,
                block: block.key,
                street: e.street,
                sidewalk: e.sidewalk,
                branched: world.version() >= super::STUDIO_TRANSFER_REGION_GENERATOR_VERSION,
                version: world.version(),
            });
        }
    }
    None
}
