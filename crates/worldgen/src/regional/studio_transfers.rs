//! Transfer complete ordinary apartment buildings into nearby studios without adding dwellings.
//! Wards follow eight existing street blocks on each axis. All decisions in one ward are atomic.
use super::{RegionalWorld, StudioBuilding, end_of_chunk, studios::fit_block};
use crate::{
    BuildingKind, ChunkCoord, Point, Terrain,
    district::{Block, BuildingLot, Rect},
    region::{Settlement, SettlementKind},
    sample,
};
use rustc_hash::FxHashMap;
use std::{collections::BTreeSet, sync::OnceLock};

const SIDE: i32 = 8;
const BIN: i32 = 1024;
const WALK: u32 = 600;
const DRAW: u64 = 0xd1d2_9128_c61a_1018;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct StudioDonor {
    pub door: Point,
    pub units: u8,
    pub walking_metres: u16,
    /// Axis-aligned polyline, from the former door to the receiver entrance.
    pub route: Vec<Point>,
}
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct StudioTransfer {
    pub receiver: StudioBuilding,
    pub donors: Vec<StudioDonor>,
}
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct StudioWardBudget {
    pub center: Point,
    pub settlement: u32,
    pub tier: SettlementKind,
    pub baseline_units: usize,
    pub baseline_small: usize,
    pub baseline_large: usize,
    /// Sixteen equal-area land samples per street block within the settlement.
    pub estimated_land_m2: usize,
    pub target_small: usize,
    /// Unadjusted local ACS density-class reference.
    pub target_large: usize,
    /// Calibrated local share of the statewide large-building budget, before integer fitting.
    pub allocated_large: usize,
    pub candidate_buildings: usize,
    pub candidate_units: usize,
    pub examined_frontages: usize,
    pub fitted_frontages: usize,
    pub funded_units: usize,
    pub funded_buildings: usize,
}
#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct ResolvedWard {
    pub(super) donors: BTreeSet<Point>,
    transfers: Vec<StudioTransfer>,
    budget: StudioWardBudget,
}
#[derive(serde::Serialize, serde::Deserialize)]
struct Ward {
    anchor: Settlement,
    key: Point,
    rect: Rect,
    center: Point,
    catalog_units: usize,
    catalog_small: usize,
    catalog_large: usize,
    #[serde(with = "super::bin_codec::once_lock_serde")]
    decided: OnceLock<ResolvedWard>,
}
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct TransferAtlas {
    wards: Vec<Ward>,
    by_key: FxHashMap<(u32, Point), usize>,
    bins: FxHashMap<Point, Vec<usize>>,
}
fn grid(a: Point, n: i32) -> Point {
    Point::new(a.x.div_euclid(n), a.y.div_euclid(n))
}
fn plus(a: Point, x: i32, y: i32) -> Point {
    Point::new(a.x + x, a.y + y)
}
fn keys(a: Point, b: Point) -> impl Iterator<Item = Point> {
    (a.y..=b.y).flat_map(move |y| (a.x..=b.x).map(move |x| Point::new(x, y)))
}
fn middle(rect: Rect) -> Point {
    Point::new((rect.min.x + rect.max.x) / 2, (rect.min.y + rect.max.y) / 2)
}
fn metres(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}
fn area(rect: Rect) -> usize {
    ((rect.max.x - rect.min.x) * (rect.max.y - rect.min.y)) as usize
}
impl TransferAtlas {
    pub(super) fn new(w: &RegionalWorld) -> Self {
        let mut a = Self::default();
        for &s in w
            .atlas
            .settlements()
            .iter()
            .filter(|s| matches!(s.kind, SettlementKind::Metro | SettlementKind::Regional))
        {
            let d = w.district(s);
            let lo = grid(d.block_at(plus(s.center, -s.radius, -s.radius)).key, SIDE);
            let hi = grid(d.block_at(plus(s.center, s.radius, s.radius)).key, SIDE);
            for k in keys(lo, hi) {
                let low = Point::new(k.x * SIDE, k.y * SIDE);
                let rect = Rect {
                    min: d.block(low).rect.min,
                    max: d.block(plus(low, SIDE - 1, SIDE - 1)).rect.max,
                };
                let nearest = Point::new(
                    s.center.x.clamp(rect.min.x, rect.max.x),
                    s.center.y.clamp(rect.min.y, rect.max.y),
                );
                if super::distance_squared(nearest, s.center) > i64::from(s.radius).pow(2) {
                    continue;
                }
                let index = a.wards.len();
                a.by_key.insert((s.id, k), index);
                for b in keys(grid(rect.min, BIN), grid(plus(rect.max, -1, -1), BIN)) {
                    a.bins.entry(b).or_default().push(index);
                }
                a.wards.push(Ward {
                    anchor: s,
                    key: k,
                    rect,
                    center: middle(rect),
                    catalog_units: 0,
                    catalog_small: 0,
                    catalog_large: 0,
                    decided: OnceLock::new(),
                });
            }
        }
        let mut count = |p: Point, n: usize| {
            if n == 0 {
                return;
            }
            if let Some(indices) = a.bins.get(&grid(p, BIN)) {
                for &i in indices {
                    let ward = &mut a.wards[i];
                    if ward.rect.contains(p)
                        && w.atlas
                            .sample(p)
                            .and_then(|s| s.settlement)
                            .is_some_and(|s| s.id == ward.anchor.id)
                    {
                        ward.catalog_units += n;
                        if (5..=9).contains(&n) {
                            ward.catalog_small += n;
                        }
                        if n >= 50 {
                            ward.catalog_large += n;
                        }
                        break;
                    }
                }
            }
        };
        for f in w.farmsteads() {
            count(f.house, 1);
        }
        for f in w.fringe_sites() {
            count(f.id, 1);
        }
        for p in w
            .settlement_tracts()
            .iter()
            .flat_map(|t| &t.parcels)
            .chain(w.urban_districts().iter().flat_map(|d| &d.parcels))
            .filter_map(|p| p.plan_ref())
        {
            count(
                p.door,
                p.dwellings
                    .len()
                    .max(usize::from(p.kind == BuildingKind::House)),
            );
        }
        a
    }
    pub(super) fn by_block<'a>(
        &'a self,
        w: &RegionalWorld,
        s: Settlement,
        k: Point,
    ) -> Option<&'a ResolvedWard> {
        self.by_key
            .get(&(s.id, grid(k, SIDE)))
            .map(|&i| self.wards[i].resolve(w))
    }
    fn ward_at<'a>(&'a self, w: &RegionalWorld, p: Point) -> Option<&'a Ward> {
        let ids = self.bins.get(&grid(p, BIN))?;
        let owner = w.atlas.catchment_at(p)?.id;
        ids.iter()
            .map(|&i| &self.wards[i])
            .find(|ward| ward.anchor.id == owner && ward.rect.contains(p))
    }
    pub(super) fn at<'a>(&'a self, w: &RegionalWorld, p: Point) -> Option<&'a StudioBuilding> {
        self.ward_at(w, p)?
            .resolve(w)
            .transfers
            .iter()
            .map(|t| &t.receiver)
            .find(|s| s.site.contains(p))
    }
    pub(super) fn in_chunk<'a>(
        &'a self,
        w: &RegionalWorld,
        c: ChunkCoord,
    ) -> Vec<&'a StudioBuilding> {
        let rect = Rect {
            min: c.origin(),
            max: end_of_chunk(c.origin()),
        };
        let mut result = vec![];
        let mut indices = Vec::new();
        for k in keys(grid(rect.min, BIN), grid(plus(rect.max, -1, -1), BIN)) {
            if let Some(ids) = self.bins.get(&k) {
                indices.extend_from_slice(ids);
            }
        }
        indices.sort_unstable();
        indices.dedup();
        for i in indices {
            let ward = &self.wards[i];
            if ward.rect.intersects(rect.min, rect.max) {
                result.extend(
                    ward.resolve(w)
                        .transfers
                        .iter()
                        .map(|t| &t.receiver)
                        .filter(|b| {
                            let (a, b) = b.site.bounds();
                            rect.intersects(a, b)
                        }),
                );
            }
        }
        result
    }
}
impl RegionalWorld {
    pub fn studio_transfers_near(&self, p: Point) -> &[StudioTransfer] {
        self.transfers
            .ward_at(self, p)
            .map_or(&[], |w| &w.resolve(self).transfers)
    }
    pub fn studio_ward_budget_at(&self, p: Point) -> Option<&StudioWardBudget> {
        Some(&self.transfers.ward_at(self, p)?.resolve(self).budget)
    }
    pub fn studio_transfer_centers(&self) -> impl Iterator<Item = Point> + '_ {
        self.transfers.wards.iter().map(|w| w.center)
    }
    pub fn studio_transfers(&self) -> impl Iterator<Item = &StudioTransfer> {
        self.transfers
            .wards
            .iter()
            .flat_map(|w| &w.resolve(self).transfers)
    }
    pub fn studio_ward_budgets(&self) -> impl Iterator<Item = &StudioWardBudget> {
        self.transfers.wards.iter().map(|w| &w.resolve(self).budget)
    }
    /// Prewarm all independent wards with a bounded number of worker threads.
    pub fn resolve_studio_wards(&self, workers: usize) {
        let wards = &self.transfers.wards;
        if wards.is_empty() {
            return;
        }
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..workers.clamp(1, 32) {
                scope.spawn(|| {
                    while let Some(ward) =
                        wards.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                    {
                        ward.resolve(self);
                    }
                });
            }
        });
    }
}
fn targets(n: usize, land: usize) -> (usize, usize) {
    let (all, large, small) = match n * 1_000_000 / land.max(1) {
        0..150 => (1372265, 16951, 28634),
        150..600 => (1567930, 65755, 72220),
        600..1500 => (1269612, 72916, 85045),
        1500..3000 => (520190, 48493, 54624),
        _ => (727455, 224438, 102378),
    };
    ((n * large).div_ceil(all), (n * small).div_ceil(all))
}
#[derive(Clone, Copy)]
struct Candidate {
    lot: BuildingLot,
    block: Block,
    units: u8,
}
impl Ward {
    fn resolve(&self, w: &RegionalWorld) -> &ResolvedWard {
        self.decided.get_or_init(|| self.plan(w))
    }
    fn plan(&self, w: &RegionalWorld) -> ResolvedWard {
        let s = self.anchor;
        let district = w.district(s);
        let mut budget = StudioWardBudget {
            center: self.center,
            settlement: s.id,
            tier: s.kind,
            baseline_units: self.catalog_units,
            baseline_small: self.catalog_small,
            baseline_large: self.catalog_large,
            estimated_land_m2: 0,
            target_small: 0,
            target_large: 0,
            allocated_large: 0,
            candidate_buildings: 0,
            candidate_units: 0,
            examined_frontages: 0,
            fitted_frontages: 0,
            funded_units: 0,
            funded_buildings: 0,
        };
        let mut prior = BTreeSet::new();
        for b in w.studios.in_rect(w, self.rect) {
            if b.settlement == s.id && self.rect.contains(b.site.entrance) {
                prior.insert(b.block);
                budget.baseline_units += usize::from(b.site.units);
                budget.baseline_large += usize::from(b.site.units);
            }
        }
        let mut choices = vec![];
        let mut candidates = vec![];
        let start = Point::new(self.key.x * SIDE, self.key.y * SIDE);
        for k in keys(start, plus(start, SIDE - 1, SIDE - 1)) {
            let b = district.block(k);
            let rect = b.rect;
            let width = rect.max.x - rect.min.x;
            let height = rect.max.y - rect.min.y;
            let mut land = 0;
            for j in 0..4 {
                for i in 0..4 {
                    let p = plus(rect.min, (2 * i + 1) * width / 8, (2 * j + 1) * height / 8);
                    if w.atlas
                        .land_at(p)
                        .and_then(|ground| ground.settlement())
                        .is_some_and(|a| a.id == s.id)
                    {
                        land += 1;
                    }
                }
            }
            budget.estimated_land_m2 += area(rect) * land / 16;
            let lots = w.lots_in(district, b, s, rect.min, rect.max);
            let mut inhabited = false;
            for lot in lots {
                let n = usize::from(lot.dwelling_count());
                budget.baseline_units += n;
                if (5..=9).contains(&n) {
                    budget.baseline_small += n;
                }
                if n >= 50 {
                    budget.baseline_large += n;
                }
                inhabited |= n > 0;
                if let Some(units) = lot.belt_apartment_units()
                    && lot.door != w.first_outpost()
                {
                    candidates.push(Candidate {
                        lot,
                        block: b,
                        units,
                    });
                    budget.candidate_units += usize::from(units);
                }
            }
            if inhabited && !prior.contains(&k) && w.attached_fit(district, b, s).is_none() {
                let pair = w.housing_mix_fit(district, b, s).map(|p| p.description);
                choices.push((
                    pair.is_none(),
                    sample(w.seed ^ u64::from(s.id), DRAW, k.x, k.y),
                    k,
                    b,
                    pair,
                ));
            }
        }
        budget.candidate_buildings = candidates.len();
        (budget.target_large, budget.target_small) =
            targets(budget.baseline_units, budget.estimated_land_m2);
        // Generated wards concentrate many more households in the two highest density
        // classes than real Illinois tracts. Preserve the first three class rates,
        // then admit 43.5% of the premium above the middle class. Fit once on seeds
        // 42, 731 and 20261117 before applying the schedule to held-out worlds.
        let middle_quota = (budget.baseline_units * 72_916).div_ceil(1_269_612);
        budget.allocated_large = budget.target_large.min(
            middle_quota + (budget.target_large.saturating_sub(middle_quota) * 435 + 500) / 1000,
        );
        let mut checked_donors = FxHashMap::default();
        let mut donors = BTreeSet::new();
        let mut transfers = vec![];
        choices.sort_by_key(|&(general, draw, k, _, _)| (general, draw, k));
        let mut roads = FxHashMap::default();
        for (_, _, _, block, pair) in choices {
            let need = budget
                .allocated_large
                .saturating_sub(budget.baseline_large + budget.funded_units);
            let remaining = budget
                .baseline_small
                .saturating_sub(budget.target_small + budget.funded_units)
                .min(budget.candidate_units - budget.funded_units);
            if need <= 26 || remaining < 52 {
                break;
            }
            if candidates
                .iter()
                .filter(|d| {
                    !donors.contains(&d.lot.door)
                        && metres(d.lot.door, middle(block.rect)) <= WALK + 120
                })
                .map(|d| usize::from(d.units))
                .sum::<usize>()
                < 52
            {
                continue;
            }
            budget.examined_frontages += 1;
            let Some(mut receiver) = fit_block(w, district, block, s, pair, self.center, 52) else {
                continue;
            };
            budget.fitted_frontages += 1;
            let mut near: Vec<_> = candidates
                .iter()
                .filter(|d| {
                    !donors.contains(&d.lot.door)
                        && metres(d.lot.door, receiver.site.entrance) <= WALK
                })
                .collect();
            near.sort_by_key(|d| (metres(d.lot.door, receiver.site.entrance), d.lot.door));
            let preferred = if need >= 66 && (need % 52 > 13 || need < 104) {
                [66, 52]
            } else {
                [52, 66]
            };
            let mut options = vec![];
            let mut dp = [None::<(usize, usize)>; 67];
            dp[0] = Some((0, 0));
            for d in near {
                if !*checked_donors.entry(d.lot.door).or_insert_with(|| {
                    d.lot.footprint_tiles().all(|p| {
                        w.atlas
                            .elevation_at(p)
                            .is_some_and(|height| w.site_tile(p, height).is_none())
                            && w.farmsteads.as_ref().is_none_or(|a| a.tile(p).is_none())
                    })
                }) {
                    continue;
                }
                let Some(info) = public_route(w, s, *d, &receiver, &mut roads) else {
                    continue;
                };
                let u = usize::from(d.units);
                let index = options.len();
                options.push(info);
                for n in (u..=66).rev() {
                    if dp[n].is_none() && dp[n - u].is_some() {
                        dp[n] = Some((n - u, index));
                    }
                }
                if dp[preferred[0]].is_some() && preferred[0] <= remaining {
                    break;
                }
                if preferred[0] > remaining && dp[52].is_some() {
                    break;
                }
            }
            let Some(units) = preferred
                .into_iter()
                .find(|&n| n <= remaining && need.abs_diff(n) < need && dp[n].is_some())
            else {
                continue;
            };
            let mut n = units;
            let mut moved = vec![];
            while n > 0 {
                let Some((prev, i)) = dp[n] else {
                    break;
                };
                let d = options[i].clone();
                donors.insert(d.door);
                moved.push(d);
                n = prev;
            }
            receiver.site.units = units as u8;
            budget.funded_units += units;
            budget.funded_buildings += 1;
            transfers.push(StudioTransfer {
                receiver,
                donors: moved,
            });
        }
        ResolvedWard {
            donors,
            transfers,
            budget,
        }
    }
}
#[derive(Clone, Copy)]
struct RoadTile {
    terrain: Terrain,
    height: u16,
}
fn public_route(
    w: &RegionalWorld,
    s: Settlement,
    d: Candidate,
    r: &StudioBuilding,
    roads: &mut FxHashMap<Point, Option<RoadTile>>,
) -> Option<StudioDonor> {
    let door = d.lot.door;
    let north = d.lot.outward_from_door(1).y < door.y;
    let a = Point::new(
        door.x,
        if north {
            d.block.rect.min.y
        } else {
            d.block.rect.max.y
        },
    );
    let b = r.street;
    let dst = r.site.entrance;
    if metres(door, a) > 32 {
        return None;
    }
    let mut paths = vec![];
    if a.y == b.y {
        paths.push(vec![a, b]);
    } else if r.site.inward.x != 0 {
        paths.push(vec![a, Point::new(b.x, a.y), b]);
    } else {
        let rr = w.district(s).block(r.block).rect;
        for x in [d.block.rect.min.x, d.block.rect.max.x, rr.min.x, rr.max.x] {
            paths.push(vec![a, Point::new(x, a.y), Point::new(x, b.y), b]);
        }
    }
    paths.sort_by_key(|p| p.windows(2).map(|x| metres(x[0], x[1])).sum::<u32>());
    let dcr = d.block.rect;
    let mut peers = None;
    for path in paths {
        let mut route = vec![door];
        route.extend(path);
        route.push(dst);
        let walk = route.windows(2).map(|p| metres(p[0], p[1])).sum::<u32>();
        if walk > WALK {
            continue;
        }
        let mut h = w.atlas.sample(door)?.elevation_m;
        let mut ok = true;
        for (index, pair) in route.windows(2).enumerate() {
            let from = pair[0];
            let to = pair[1];
            let dir = Point::new((to.x - from.x).signum(), (to.y - from.y).signum());
            for step in 1..=metres(from, to) as i32 {
                let p = plus(from, dir.x * step, dir.y * step);
                let cell = *roads.entry(p).or_insert_with(|| {
                    let sample = w.atlas.sample(p)?;
                    if sample.water || sample.settlement?.id != s.id {
                        return None;
                    }
                    let tile = w
                        .site_tile(p, sample.elevation_m)
                        .unwrap_or_else(|| w.compose(p, sample, None));
                    (tile.feature.is_none() && tile.walkable()).then_some(RoadTile {
                        terrain: tile.terrain,
                        height: sample.elevation_m,
                    })
                });
                let Some(tile) = cell else {
                    ok = false;
                    break;
                };
                if tile.height.abs_diff(h) > 1 {
                    ok = false;
                    break;
                }
                h = tile.height;
                if index == 0 {
                    if !matches!(
                        tile.terrain,
                        Terrain::Grass | Terrain::Field | Terrain::Pavement | Terrain::Road
                    ) {
                        ok = false;
                        break;
                    }
                    if peers
                        .get_or_insert_with(|| {
                            w.lots_in(w.district(s), d.block, s, dcr.min, dcr.max)
                                .collect::<Vec<_>>()
                        })
                        .iter()
                        .any(|l| l.contains(p))
                    {
                        ok = false;
                        break;
                    }
                } else if index + 1 < route.len() - 1
                    && !matches!(
                        tile.terrain,
                        Terrain::Pavement | Terrain::Road | Terrain::Bridge
                    )
                {
                    ok = false;
                    break;
                }
            }
            if !ok {
                break;
            }
        }
        if ok {
            route.dedup();
            return Some(StudioDonor {
                door,
                units: d.units,
                walking_metres: walk as u16,
                route,
            });
        }
    }
    None
}

#[cfg(all(test, feature = "legacy-worldgen"))]
mod tests {
    use super::*;
    #[test]
    fn compressed_stock_matches_expanded_dwellings_in_core_and_belt() {
        let world =
            RegionalWorld::with_version(42, super::super::STUDIO_REGION_GENERATOR_VERSION).unwrap();
        let metro = *world
            .atlas
            .settlements()
            .iter()
            .find(|s| s.kind == SettlementKind::Metro)
            .unwrap();
        let district = world.district(metro);
        let mut tested = 0;
        let mut sizes = BTreeSet::new();
        for center in [
            metro.center,
            plus(metro.center, metro.radius / 2, 0),
            Point::new(51921, -212423),
        ] {
            let low = district.block_at(center).key;
            for key in keys(low, plus(low, 2, 2)) {
                let b = district.block(key);
                for lot in world.lots_in(district, b, metro, b.rect.min, b.rect.max) {
                    let plan = lot.plan();
                    let units = plan
                        .dwellings
                        .len()
                        .max(usize::from(plan.kind == BuildingKind::House));
                    assert_eq!(usize::from(lot.dwelling_count()), units, "{:?}", lot.door);
                    sizes.insert(units);
                    tested += 1;
                }
            }
        }
        assert!(tested >= 50 && sizes.len() >= 4);
    }
}
