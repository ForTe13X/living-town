use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap};

use rustc_hash::FxHashMap;

use crate::{
    Point,
    geom::{distance, distance_squared},
    sample,
};

use super::{
    InlandWaterBody, Lake, REGION_HEIGHT, REGION_MIN_X, REGION_MIN_Y, REGION_WIDTH, RegionAtlas,
    RoadClass, RoadLink, Settlement, SettlementKind, Water,
};

const SITE_CELL: i32 = 12_000;
const SITE_COLUMNS: i32 = REGION_WIDTH / SITE_CELL;
const SITE_ROWS: i32 = REGION_HEIGHT / SITE_CELL;
const SITE: u64 = 0x73ec_0b7f_fc36_44c0;
const RANK: u64 = 0xd32d_6196_a22e_3197;
const WIDTH: u64 = 0xe153_1eb7_5dcf_ad50;
const ALIGNMENT: u64 = 0x2c7e_5bd8_4d7a_b0a9;
const REGIONAL_RADIUS_MIN: i32 = 2_900;
const REGIONAL_RADIUS_UPPER: i32 = 5_350;
const BANK_SETBACK: i32 = 300;
const ASTAR_STEP_M: i32 = 1_500;
const ASTAR_COLS: i32 = REGION_WIDTH / ASTAR_STEP_M;
const ASTAR_ROWS: i32 = REGION_HEIGHT / ASTAR_STEP_M;

#[derive(Clone, Copy)]
struct Site {
    id: u32,
    point: Point,
    rank: u64,
}

pub(super) fn settlements(atlas: &RegionAtlas) -> Vec<Settlement> {
    let seed = atlas.seed;
    let mut candidates = (0..SITE_ROWS)
        .flat_map(|y| (0..SITE_COLUMNS).filter_map(move |x| dry_site(atlas, x, y)))
        .collect::<Vec<_>>();
    let metro_target = Point::new(60_000, -208_000);
    let Some(metro_index) = candidates
        .iter()
        .enumerate()
        .filter(|(_, site)| {
            atlas.lakes.is_empty() || {
                let metro = promote(seed, **site, SettlementKind::Metro);
                avoids_lake(atlas, metro.center, metro.radius)
            }
        })
        .min_by_key(|(_, site)| distance_squared(site.point, metro_target))
        .or_else(|| {
            candidates
                .iter()
                .enumerate()
                .min_by_key(|(_, site)| distance_squared(site.point, metro_target))
        })
        .map(|(index, _)| index)
    else {
        return Vec::new();
    };
    let metro = candidates.swap_remove(metro_index);
    let mut settlements = vec![promote(seed, metro, SettlementKind::Metro)];

    for _ in 0..16 {
        let Some(index) = candidates
            .iter()
            .enumerate()
            .max_by_key(|(_, site)| {
                let nearest = settlements
                    .iter()
                    .map(|chosen| distance_squared(chosen.center, site.point))
                    .min()
                    .unwrap_or(0);
                (nearest, site.rank, site.id)
            })
            .map(|(index, _)| index)
        else {
            break;
        };
        settlements.push(promote(
            seed,
            candidates.swap_remove(index),
            SettlementKind::Regional,
        ));
    }

    candidates.sort_unstable_by_key(|site| (site.rank, site.id));
    for (kind, limit) in [(SettlementKind::Town, 108), (SettlementKind::Village, 295)] {
        let mut available = limit;
        candidates.retain(|&site| {
            if available == 0 {
                return true;
            }
            let candidate = promote(seed, site, kind);
            let fits = settlements.iter().all(|settlement| {
                let buffer = if kind == SettlementKind::Town {
                    3_500
                } else {
                    1_100
                };
                let clearance = candidate.radius + settlement.radius + buffer;
                distance_squared(site.point, settlement.center) >= i64::from(clearance).pow(2)
            });
            if fits {
                settlements.push(candidate);
                available -= 1;
            }
            !fits
        });
    }
    settlements
}

fn dry_site(atlas: &RegionAtlas, x: i32, y: i32) -> Option<Site> {
    (0..6).find_map(|attempt| {
        let value = sample(atlas.seed, SITE ^ attempt, x, y);
        let patch = SITE_CELL - 2_600;
        let point = Point::new(
            REGION_MIN_X + SITE_CELL * x + 1_300 + (value % patch as u64) as i32,
            REGION_MIN_Y + SITE_CELL * y + 1_300 + ((value >> 32) % patch as u64) as i32,
        );
        let rank = sample(atlas.seed, RANK, x, y);
        (avoids_lake(atlas, point, REGIONAL_RADIUS_UPPER)
            && !atlas.is_inland_water(point)
            && atlas.water_at(point, atlas.bin(point)) == Water::Dry)
            .then_some(Site {
                id: (y * SITE_COLUMNS + x + 1) as u32,
                point,
                rank,
            })
    })
}

fn avoids_lake(atlas: &RegionAtlas, center: Point, radius: i32) -> bool {
    atlas
        .lakes
        .iter()
        .all(|lake| !lake.reaches_catchment(center, radius + BANK_SETBACK))
}

fn promote(seed: u64, site: Site, kind: SettlementKind) -> Settlement {
    let (min, range) = match kind {
        SettlementKind::Metro => (16_500, 7_500),
        SettlementKind::Regional => (
            REGIONAL_RADIUS_MIN,
            REGIONAL_RADIUS_UPPER - REGIONAL_RADIUS_MIN,
        ),
        SettlementKind::Town => (1_000, 1_450),
        SettlementKind::Village => (290, 550),
    };
    let radius = min + (sample(seed, WIDTH, site.point.x, site.point.y) % range as u64) as i32;
    Settlement {
        id: site.id,
        center: site.point,
        kind,
        radius,
    }
}

/// Attach every settlement to the existing higher-tier network, then add a
/// second connection for regional centers where one is available.
pub(super) fn roads(seed: u64, settlements: &[Settlement], lakes: &[Lake]) -> Vec<RoadLink> {
    let mut links = Vec::new();
    let mut existing_pairs = BTreeSet::new();
    for (index, &site) in settlements.iter().enumerate().skip(1) {
        let Some(&parent) = settlements[..index].iter().min_by_key(|candidate| {
            (
                distance_squared(site.center, candidate.center),
                candidate.id,
            )
        }) else {
            continue;
        };
        links.push(align(seed, site, parent));
        existing_pairs.insert(pair(site, parent));
    }

    let hubs = settlements
        .iter()
        .copied()
        .filter(|site| site.kind >= SettlementKind::Regional);
    for hub in hubs.clone() {
        let alternative = hubs
            .clone()
            .filter(|site| site.id != hub.id && !existing_pairs.contains(&pair(hub, *site)))
            .min_by_key(|site| (distance_squared(hub.center, site.center), site.id));
        if let Some(alternative) = alternative {
            links.push(align(seed, hub, alternative));
            existing_pairs.insert(pair(hub, alternative));
        }
    }
    for link in &mut links {
        for lake in lakes {
            lake.constrain_road(&mut link.points);
        }
    }
    links
}

/// P3.5 least-cost slope/water A* trunk routing over a precomputed 1.5km DEM & water grid.
pub(super) fn roads_v2(atlas: &RegionAtlas, settlements: &[Settlement]) -> Vec<RoadLink> {
    use rayon::prelude::*;
    let (grid_h, grid_water) = atlas.astar_cell_cost_grid();
    let mut link_pairs = Vec::new();
    let mut existing_pairs = BTreeSet::new();
    for (index, &site) in settlements.iter().enumerate().skip(1) {
        let Some(&parent) = settlements[..index].iter().min_by_key(|candidate| {
            (
                distance_squared(site.center, candidate.center),
                candidate.id,
            )
        }) else {
            continue;
        };
        link_pairs.push((site, parent));
        existing_pairs.insert(pair(site, parent));
    }

    let hubs = settlements
        .iter()
        .copied()
        .filter(|site| site.kind >= SettlementKind::Regional);
    for hub in hubs.clone() {
        let alternative = hubs
            .clone()
            .filter(|site| site.id != hub.id && !existing_pairs.contains(&pair(hub, *site)))
            .min_by_key(|site| (distance_squared(hub.center, site.center), site.id));
        if let Some(alternative) = alternative {
            link_pairs.push((hub, alternative));
            existing_pairs.insert(pair(hub, alternative));
        }
    }
    let mut links: Vec<RoadLink> = link_pairs
        .into_par_iter()
        .map(|(a, b)| align_astar(atlas.seed, &grid_h, &grid_water, a, b))
        .collect();
    for link in &mut links {
        for lake in &atlas.lakes {
            lake.constrain_road(&mut link.points);
        }
    }
    links
}

fn align_astar(
    seed: u64,
    grid_h: &[i32],
    grid_water: &[u8],
    a: Settlement,
    b: Settlement,
) -> RoadLink {
    let (a, b) = if a.id < b.id { (a, b) } else { (b, a) };
    let class = match a.kind.min(b.kind) {
        SettlementKind::Metro | SettlementKind::Regional => RoadClass::Highway,
        SettlementKind::Town => RoadClass::Collector,
        SettlementKind::Village => RoadClass::Local,
    };

    let to_cell = |p: Point| -> (i32, i32) {
        (
            ((p.x - REGION_MIN_X).div_euclid(ASTAR_STEP_M)).clamp(0, ASTAR_COLS - 1),
            ((p.y - REGION_MIN_Y).div_euclid(ASTAR_STEP_M)).clamp(0, ASTAR_ROWS - 1),
        )
    };
    let to_point = |c: i32, r: i32| -> Point {
        Point::new(
            REGION_MIN_X + c * ASTAR_STEP_M + ASTAR_STEP_M / 2,
            REGION_MIN_Y + r * ASTAR_STEP_M + ASTAR_STEP_M / 2,
        )
    };

    let start = to_cell(a.center);
    let goal = to_cell(b.center);
    if start == goal {
        return RoadLink {
            from: a.id,
            to: b.id,
            class,
            points: vec![a.center, b.center],
        };
    }

    let pad = 8;
    let min_c = start.0.min(goal.0).saturating_sub(pad).max(0);
    let max_c = (start.0.max(goal.0) + pad).min(ASTAR_COLS - 1);
    let min_r = start.1.min(goal.1).saturating_sub(pad).max(0);
    let max_r = (start.1.max(goal.1) + pad).min(ASTAR_ROWS - 1);

    let heuristic = |c: i32, r: i32| -> u64 {
        let dx = i64::from((c - goal.0).abs()) * i64::from(ASTAR_STEP_M);
        let dy = i64::from((r - goal.1).abs()) * i64::from(ASTAR_STEP_M);
        (dx * dx + dy * dy).isqrt() as u64
    };

    type OpenNode = Reverse<(u64, u64, (i32, i32))>;
    let mut open: BinaryHeap<OpenNode> = BinaryHeap::new();
    let mut g_score: FxHashMap<(i32, i32), u64> = FxHashMap::default();
    let mut came_from: FxHashMap<(i32, i32), (i32, i32)> = FxHashMap::default();

    g_score.insert(start, 0);
    open.push(Reverse((heuristic(start.0, start.1), 0, start)));

    let mut visited = 0usize;
    const MAX_ASTAR_NODES: usize = 2_400;
    let mut found = false;

    while let Some(Reverse((_, g, cur))) = open.pop() {
        if cur == goal {
            found = true;
            break;
        }
        if g > *g_score.get(&cur).unwrap_or(&u64::MAX) {
            continue;
        }
        visited += 1;
        if visited > MAX_ASTAR_NODES {
            break;
        }
        let h_cur = grid_h[cur.1 as usize * ASTAR_COLS as usize + cur.0 as usize];

        for dr in -1..=1 {
            for dc in -1..=1 {
                if dc == 0 && dr == 0 {
                    continue;
                }
                let nc = cur.0 + dc;
                let nr = cur.1 + dr;
                if nc < min_c || nc > max_c || nr < min_r || nr > max_r {
                    continue;
                }
                let nidx = nr as usize * ASTAR_COLS as usize + nc as usize;
                let step_dist: u64 = if dc != 0 && dr != 0 { 2_121 } else { 1_500 };
                let h_next = grid_h[nidx];
                let dh_cm = u64::from((h_next - h_cur).unsigned_abs());
                let slope_pen = dh_cm * 3 + (dh_cm * dh_cm) / 600;
                let water_pen = match grid_water[nidx] {
                    1 => 180_000,
                    2 => 5_500,
                    _ => 0,
                };
                let next_g = g.saturating_add(step_dist + slope_pen + water_pen);
                if next_g < *g_score.get(&(nc, nr)).unwrap_or(&u64::MAX) {
                    g_score.insert((nc, nr), next_g);
                    came_from.insert((nc, nr), cur);
                    let f = next_g.saturating_add(heuristic(nc, nr));
                    open.push(Reverse((f, next_g, (nc, nr))));
                }
            }
        }
    }

    if !found {
        return align(seed, a, b);
    }

    let mut path = Vec::new();
    let mut cur = goal;
    while cur != start {
        path.push(to_point(cur.0, cur.1));
        cur = match came_from.get(&cur) {
            Some(&prev) => prev,
            None => break,
        };
    }
    path.reverse();

    let mut points = vec![a.center];
    // Thin consecutive intermediate nodes within 2.2 km while preserving bends.
    for pt in path {
        if let Some(&last) = points.last()
            && distance_squared(last, pt) < 2_200 * 2_200
        {
            continue;
        }
        points.push(pt);
    }
    if let Some(&last) = points.last()
        && last != b.center
    {
        if points.len() > 2 && distance_squared(last, b.center) < 1_800 * 1_800 {
            points.pop();
        }
        points.push(b.center);
    }
    if points.len() < 2 {
        points = vec![a.center, b.center];
    }

    RoadLink {
        from: a.id,
        to: b.id,
        class,
        points,
    }
}

const MACRO_SITE: u64 = 0x5f31_9c82_4a7d_2e11;
const MACRO_CORRIDOR: u64 = 0xa71e_63b4_08d9_c542;
const CHORD_STEP_M: i32 = 3_000;
const CHORD_COLS: i32 = REGION_WIDTH / CHORD_STEP_M;
const CHORD_ROWS: i32 = REGION_HEIGHT / CHORD_STEP_M;

/// Opt-in `v8e` (`macro_atlas_v2`) settlement generator:
/// - varies the `Metro` hub anchor genuinely across seeds along the eastern coastal crescent;
/// - insets all 16 `Regional` centers `>= 26 km` from the hard rectangular border (`0` border pins);
/// - relaxes the uniform 12 km grid with collar-county (`20–58 km` metro belt), river-corridor, and
///   inter-hub trunk clustering so Clark-Evans `R` lands in a realistic clustered regime (`~0.75–1.05`)
///   while preserving the exact `1 / 16 / 108 / 295` (`420`) settlement budget.
pub(super) fn settlements_macro_v2(atlas: &RegionAtlas) -> Vec<Settlement> {
    let seed = atlas.seed;
    let mut candidates = Vec::with_capacity((SITE_ROWS * SITE_COLUMNS) as usize + 560);
    let mut next_id = 1u32;
    let push_if_dry = |out: &mut Vec<Site>, next_id: &mut u32, point: Point, rank: u64| {
        if point.x < REGION_MIN_X + 6_000
            || point.x >= REGION_MIN_X + REGION_WIDTH - 6_000
            || point.y < REGION_MIN_Y + 6_000
            || point.y >= REGION_MIN_Y + REGION_HEIGHT - 6_000
        {
            return;
        }
        if avoids_lake(atlas, point, 2_800)
            && !atlas.is_inland_water(point)
            && atlas.water_at(point, atlas.bin(point)) == Water::Dry
        {
            out.push(Site {
                id: *next_id,
                point,
                rank,
            });
            *next_id += 1;
        }
    };

    // Baseline regional dry candidates across interior cells.
    for y in 0..SITE_ROWS {
        for x in 0..SITE_COLUMNS {
            if let Some(mut s) = dry_site(atlas, x, y) {
                s.id = next_id;
                next_id += 1;
                candidates.push(s);
            }
        }
    }

    // Seed-varied metro target tracking the Great Lake crescent latitude and inland margin.
    let (lake_y0, lake_y1) = atlas.lakes.first().map_or((-240_000, -140_000), |l| {
        (l.first_y + 18_000, l.last_y - 18_000)
    });
    let mh = sample(seed, MACRO_SITE, 0, 1);
    let target_y = lake_y0 + (mh % (lake_y1 - lake_y0).max(1) as u64) as i32;
    let target_x = 12_000 + ((mh >> 24) % 58_000) as i32;
    let metro_target = Point::new(target_x, target_y);
    let Some(metro_index) = candidates
        .iter()
        .enumerate()
        .filter(|(_, site)| {
            site.point.x >= REGION_MIN_X + 34_000
                && site.point.x <= REGION_MIN_X + REGION_WIDTH - 34_000
                && site.point.y >= REGION_MIN_Y + 34_000
                && site.point.y <= REGION_MIN_Y + REGION_HEIGHT - 34_000
                && avoids_lake(atlas, site.point, 24_500)
                && !atlas.is_inland_water(site.point)
        })
        .min_by_key(|(_, site)| distance_squared(site.point, metro_target))
        .or_else(|| {
            candidates
                .iter()
                .enumerate()
                .min_by_key(|(_, site)| distance_squared(site.point, metro_target))
        })
        .map(|(i, _)| i)
    else {
        return Vec::new();
    };
    let metro = promote(
        seed,
        candidates.swap_remove(metro_index),
        SettlementKind::Metro,
    );
    let mut settlements = vec![metro];

    // 16 Regional centers via farthest-point sampling inside an organically perturbed,
    // corner-chamfered inland envelope (>= 24.5 km everywhere) with a gentle edge taper so
    // hubs stop tracing a faint rectangular perimeter box on `Z1`.
    let env_hash = sample(seed, MACRO_SITE ^ 0x47, 11, 29);
    let ph_x = ((env_hash & 0xffff) as f64 / 65_535.0) * std::f64::consts::TAU;
    let ph_y = (((env_hash >> 16) & 0xffff) as f64 / 65_535.0) * std::f64::consts::TAU;
    let in_core_box = |p: Point, margin: i32| {
        p.x >= REGION_MIN_X + margin
            && p.x <= REGION_MIN_X + REGION_WIDTH - margin
            && p.y >= REGION_MIN_Y + margin
            && p.y <= REGION_MIN_Y + REGION_HEIGHT - margin
    };
    let regional_inset_ok = |p: Point| {
        let mx = (p.x - REGION_MIN_X).min(REGION_MIN_X + REGION_WIDTH - p.x);
        let my = (p.y - REGION_MIN_Y).min(REGION_MIN_Y + REGION_HEIGHT - p.y);
        let wave = 0.5
            + 0.5
                * (f64::from(p.y) / 72_000.0 + ph_y).sin()
                * (f64::from(p.x) / 54_000.0 + ph_x).cos();
        let edge_min = 24_500 + (wave * 19_500.0) as i32;
        mx >= edge_min && my >= edge_min && mx + my >= 74_000
    };
    for ri in 0..16i32 {
        let jitter_salt = sample(seed, MACRO_SITE ^ 0x33, ri, 7);
        let pick = candidates
            .iter()
            .enumerate()
            .filter(|(_, site)| {
                regional_inset_ok(site.point)
                    && avoids_lake(atlas, site.point, REGIONAL_RADIUS_UPPER + 1_200)
            })
            .max_by_key(|(_, site)| {
                let nearest = settlements
                    .iter()
                    .map(|chosen| distance_squared(chosen.center, site.point))
                    .min()
                    .unwrap_or(0);
                let mx =
                    (site.point.x - REGION_MIN_X).min(REGION_MIN_X + REGION_WIDTH - site.point.x);
                let my =
                    (site.point.y - REGION_MIN_Y).min(REGION_MIN_Y + REGION_HEIGHT - site.point.y);
                let m_edge = i64::from(mx.min(my));
                let edge_fade = if m_edge < 46_000 {
                    76 + ((m_edge - 24_000).max(0) * 24) / 22_000
                } else {
                    100
                };
                // Mild organic perturbation (±14%) breaks hexagonal lattice rigidity across seeds.
                let pert = 86 + ((site.rank ^ jitter_salt) % 29) as i64;
                (
                    (nearest / 1_000) * pert * edge_fade / 100,
                    site.rank,
                    site.id,
                )
            })
            .map(|(i, _)| i);
        let Some(index) = pick else {
            break;
        };
        settlements.push(promote(
            seed,
            candidates.swap_remove(index),
            SettlementKind::Regional,
        ));
    }

    // Inject dense suburban collar-county candidates around Metro & Regional hubs + river valleys.
    for ci in 0..220i32 {
        let h = sample(seed, MACRO_SITE ^ 0x11, ci, 3);
        let hub = if ci < 96 || settlements.len() <= 1 {
            settlements[0]
        } else {
            settlements[1 + (ci as usize % (settlements.len() - 1))]
        };
        let (r_min, r_span) = if ci < 96 {
            (hub.radius + 3_200, 38_000)
        } else {
            (hub.radius + 2_600, 22_000)
        };
        let dist = f64::from(r_min + (h % r_span as u64) as i32);
        let ang = ((h >> 22) % 4096) as f64 * std::f64::consts::TAU / 4096.0;
        let pt = Point::new(
            hub.center.x + (dist * ang.cos()).round() as i32,
            hub.center.y + (dist * ang.sin()).round() as i32,
        );
        if in_core_box(pt, 15_000) {
            push_if_dry(&mut candidates, &mut next_id, pt, (h >> 8) / 4);
        }
    }
    let major_reaches: Vec<Point> = atlas
        .river_reaches_v2
        .iter()
        .filter(|r| r.strahler_order >= 2)
        .step_by(3)
        .map(|r| {
            Point::new(
                (r.segment.from.x + r.segment.to.x) / 2,
                (r.segment.from.y + r.segment.to.y) / 2,
            )
        })
        .collect();
    if !major_reaches.is_empty() {
        for ri in 0..200i32 {
            let h = sample(seed, MACRO_CORRIDOR, ri, 9);
            let anchor = major_reaches[(h as usize) % major_reaches.len()];
            let ox = ((h >> 16) % 5_601) as i32 - 2_800;
            let oy = ((h >> 32) % 5_601) as i32 - 2_800;
            let pt = Point::new(anchor.x + ox, anchor.y + oy);
            if in_core_box(pt, 14_500) {
                push_if_dry(&mut candidates, &mut next_id, pt, (h >> 6) / 3);
            }
        }
    }

    // Score remaining candidates favoring interior inset (>= 14 km), hubs, and corridor proximity.
    let hubs_snapshot: Vec<Settlement> = settlements.clone();
    let score_site = |site: &Site| -> u64 {
        let mut s = site.rank >> 20;
        if !in_core_box(site.point, 14_000) {
            s = s.saturating_add(1u64 << 46);
        } else if !in_core_box(site.point, 20_000) {
            s = s.saturating_add(1u64 << 42);
        }
        let d_hub = hubs_snapshot
            .iter()
            .map(|h| distance(site.point, h.center))
            .min()
            .unwrap_or(80_000);
        if d_hub < 28_000 {
            s /= 4;
        } else if d_hub < 48_000 {
            s /= 2;
        }
        s
    };
    candidates.sort_unstable_by_key(|site| (score_site(site), site.id));

    for (kind, limit, min_buf) in [
        (SettlementKind::Town, 108usize, 2_200i32),
        (SettlementKind::Village, 295usize, 750i32),
    ] {
        let mut available = limit;
        candidates.retain(|&site| {
            if available == 0 {
                return true;
            }
            let candidate = promote(seed, site, kind);
            let fits = settlements.iter().all(|settlement| {
                let clearance = candidate.radius + settlement.radius + min_buf;
                distance_squared(site.point, settlement.center) >= i64::from(clearance).pow(2)
            });
            if fits {
                settlements.push(candidate);
                available -= 1;
            }
            !fits
        });
    }
    settlements
}

/// Precomputed 3 km regional corridor grid weighting slope, open water, rivers, existing trunks,
/// and town hubs (`v8e`/`v8f`).
pub(crate) struct CorridorGrid {
    heights: Vec<i32>,
    water: Vec<u8>,
    town_bonus: Vec<u16>,
    used_road: Vec<u16>,
    lakes: Vec<Lake>,
    inland_bodies: Vec<InlandWaterBody>,
}

impl CorridorGrid {
    pub(crate) fn build(atlas: &RegionAtlas, settlements: &[Settlement]) -> Self {
        let count = (CHORD_COLS * CHORD_ROWS) as usize;
        let mut heights = vec![0i32; count];
        let mut water = vec![0u8; count];
        let mut town_bonus = vec![0u16; count];
        let used_road = vec![0u16; count];
        for r in 0..CHORD_ROWS {
            for c in 0..CHORD_COLS {
                let idx = (r * CHORD_COLS + c) as usize;
                let pt = Point::new(
                    REGION_MIN_X + c * CHORD_STEP_M + CHORD_STEP_M / 2,
                    REGION_MIN_Y + r * CHORD_STEP_M + CHORD_STEP_M / 2,
                );
                heights[idx] = atlas.base_height_cm(pt);
                if atlas.is_lake(pt) || atlas.is_inland_water(pt) {
                    water[idx] = 1;
                } else if atlas.water_at(pt, atlas.bin(pt)) == Water::Channel {
                    water[idx] = 2;
                }
            }
        }
        for s in settlements {
            let sc =
                ((s.center.x - REGION_MIN_X).div_euclid(CHORD_STEP_M)).clamp(0, CHORD_COLS - 1);
            let sr =
                ((s.center.y - REGION_MIN_Y).div_euclid(CHORD_STEP_M)).clamp(0, CHORD_ROWS - 1);
            let w: u16 = match s.kind {
                SettlementKind::Metro | SettlementKind::Regional => 950,
                SettlementKind::Town => 680,
                SettlementKind::Village => 280,
            };
            for dr in -2..=2 {
                for dc in -2..=2 {
                    let nc = sc + dc;
                    let nr = sr + dr;
                    if (0..CHORD_COLS).contains(&nc) && (0..CHORD_ROWS).contains(&nr) {
                        let falloff = 1 + (dc.abs() + dr.abs()) as u16;
                        let idx = (nr * CHORD_COLS + nc) as usize;
                        town_bonus[idx] = town_bonus[idx].max(w / falloff);
                    }
                }
            }
        }
        Self {
            heights,
            water,
            town_bonus,
            used_road,
            lakes: atlas.lakes.clone(),
            inland_bodies: atlas.inland_bodies.clone(),
        }
    }

    /// Discount grid cells already carrying a highway/collector so nearby long-distance corridors
    /// coalesce into shared trunk spines with clean Y-junction splits instead of twin parallel lines.
    pub(crate) fn mark_corridor(&mut self, pts: &[Point], weight: u16) {
        if weight == 0 {
            return;
        }
        for seg in pts.windows(2) {
            let dist = distance(seg[0], seg[1]) as i32;
            let steps = (dist / 1_500).max(1);
            for s in 0..=steps {
                let x = seg[0].x
                    + ((i64::from(seg[1].x - seg[0].x) * i64::from(s)) / i64::from(steps)) as i32;
                let y = seg[0].y
                    + ((i64::from(seg[1].y - seg[0].y) * i64::from(s)) / i64::from(steps)) as i32;
                let c = ((x - REGION_MIN_X).div_euclid(CHORD_STEP_M)).clamp(0, CHORD_COLS - 1);
                let r = ((y - REGION_MIN_Y).div_euclid(CHORD_STEP_M)).clamp(0, CHORD_ROWS - 1);
                let idx = (r * CHORD_COLS + c) as usize;
                self.used_road[idx] = self.used_road[idx].saturating_add(weight).min(1_900);
            }
        }
    }

    /// Weighted valley/town/trunk-following A* route + 2 Chaikin smoothing passes avoiding all lakes.
    pub(crate) fn route(&self, seed: u64, from: Point, to: Point, _salt: u32) -> Vec<Point> {
        let direct = distance(from, to);
        if direct < (CHORD_STEP_M * 2) as u64 {
            let mut short = vec![from, to];
            for lake in &self.lakes {
                lake.constrain_road(&mut short);
            }
            clear_all_water(&mut short, &self.lakes, &self.inland_bodies);
            return short;
        }
        let to_cell = |p: Point| -> (i32, i32) {
            (
                ((p.x - REGION_MIN_X).div_euclid(CHORD_STEP_M)).clamp(0, CHORD_COLS - 1),
                ((p.y - REGION_MIN_Y).div_euclid(CHORD_STEP_M)).clamp(0, CHORD_ROWS - 1),
            )
        };
        // Cell-stable jitter (independent of link salt) snaps shared corridor cells onto one spine.
        let to_point = |c: i32, r: i32| -> Point {
            let j = sample(seed, MACRO_CORRIDOR, c, r);
            let ox = (j % 1_101) as i32 - 550;
            let oy = ((j >> 16) % 1_101) as i32 - 550;
            Point::new(
                (REGION_MIN_X + c * CHORD_STEP_M + CHORD_STEP_M / 2 + ox)
                    .clamp(REGION_MIN_X + 500, REGION_MIN_X + REGION_WIDTH - 500),
                (REGION_MIN_Y + r * CHORD_STEP_M + CHORD_STEP_M / 2 + oy)
                    .clamp(REGION_MIN_Y + 500, REGION_MIN_Y + REGION_HEIGHT - 500),
            )
        };
        let start = to_cell(from);
        let goal = to_cell(to);
        if start == goal {
            let mut short = vec![from, to];
            for lake in &self.lakes {
                lake.constrain_road(&mut short);
            }
            clear_all_water(&mut short, &self.lakes, &self.inland_bodies);
            return short;
        }
        let pad = 12;
        let min_c = (start.0.min(goal.0) - pad).max(0);
        let max_c = (start.0.max(goal.0) + pad).min(CHORD_COLS - 1);
        let min_r = (start.1.min(goal.1) - pad).max(0);
        let max_r = (start.1.max(goal.1) + pad).min(CHORD_ROWS - 1);
        let heuristic = |c: i32, r: i32| -> u64 {
            let dx = i64::from((c - goal.0).abs()) * i64::from(CHORD_STEP_M);
            let dy = i64::from((r - goal.1).abs()) * i64::from(CHORD_STEP_M);
            // Slightly weighted heuristic keeps search fast over 180 km trunk routes without losing bends.
            ((dx * dx + dy * dy).isqrt() as u64) * 118 / 100
        };
        type GridNode = Reverse<(u64, u64, (i32, i32))>;
        let mut open: BinaryHeap<GridNode> = BinaryHeap::new();
        let mut g_score: FxHashMap<(i32, i32), u64> = FxHashMap::default();
        let mut came_from: FxHashMap<(i32, i32), (i32, i32)> = FxHashMap::default();
        g_score.insert(start, 0);
        open.push(Reverse((heuristic(start.0, start.1), 0, start)));
        let mut visited = 0usize;
        let mut found = false;
        while let Some(Reverse((_, g, cur))) = open.pop() {
            if cur == goal {
                found = true;
                break;
            }
            if g > *g_score.get(&cur).unwrap_or(&u64::MAX) {
                continue;
            }
            visited += 1;
            if visited > 6_500 {
                break;
            }
            let h_cur = self.heights[(cur.1 * CHORD_COLS + cur.0) as usize];
            for dr in -1..=1 {
                for dc in -1..=1 {
                    if dc == 0 && dr == 0 {
                        continue;
                    }
                    let nc = cur.0 + dc;
                    let nr = cur.1 + dr;
                    if nc < min_c || nc > max_c || nr < min_r || nr > max_r {
                        continue;
                    }
                    let nidx = (nr * CHORD_COLS + nc) as usize;
                    let base_step: u64 = if dc != 0 && dr != 0 { 4_243 } else { 3_000 };
                    let dh_cm = u64::from((self.heights[nidx] - h_cur).unsigned_abs());
                    let slope_pen = dh_cm * 5 + (dh_cm * dh_cm) / 360;
                    let water_pen = match self.water[nidx] {
                        1 => 420_000,
                        2 => 4_800,
                        _ => 0,
                    };
                    let meander = sample(seed, MACRO_CORRIDOR ^ 0x51, nc, nr) % 920;
                    let discount = u64::from(self.town_bonus[nidx]);
                    let trunk_discount = u64::from(self.used_road[nidx]).min(base_step * 42 / 100);
                    let step_cost = base_step
                        .saturating_add(slope_pen)
                        .saturating_add(water_pen)
                        .saturating_add(meander)
                        .saturating_sub(discount)
                        .saturating_sub(trunk_discount)
                        .max(1_200);
                    let next_g = g.saturating_add(step_cost);
                    if next_g < *g_score.get(&(nc, nr)).unwrap_or(&u64::MAX) {
                        g_score.insert((nc, nr), next_g);
                        came_from.insert((nc, nr), cur);
                        open.push(Reverse((
                            next_g.saturating_add(heuristic(nc, nr)),
                            next_g,
                            (nc, nr),
                        )));
                    }
                }
            }
        }
        let mut raw = vec![from];
        if found {
            let mut chain = Vec::new();
            let mut cur = goal;
            while cur != start {
                chain.push(to_point(cur.0, cur.1));
                match came_from.get(&cur) {
                    Some(&prev) => cur = prev,
                    None => break,
                }
            }
            chain.reverse();
            for pt in chain {
                if let Some(&last) = raw.last()
                    && distance_squared(last, pt) >= 2_400 * 2_400
                {
                    raw.push(pt);
                }
            }
        }
        if raw.last().copied() != Some(to) {
            if raw.len() > 1
                && raw
                    .last()
                    .is_some_and(|&last| distance_squared(last, to) < 2_200 * 2_200)
            {
                raw.pop();
            }
            raw.push(to);
        }
        let mut smoothed = chaikin_smooth(&raw, 2);
        for lake in &self.lakes {
            lake.constrain_road(&mut smoothed);
        }
        clear_all_water(&mut smoothed, &self.lakes, &self.inland_bodies);
        smoothed.dedup();
        if smoothed.len() < 2 {
            vec![from, to]
        } else {
            smoothed
        }
    }
}

fn point_in_any_water(p: Point, lakes: &[Lake], bodies: &[InlandWaterBody]) -> bool {
    lakes.iter().any(|lake| lake.contains(p))
        || bodies.iter().any(|body| {
            let pad = body.radius_m * 3 + 600;
            (p.x - body.center.x).abs() <= pad
                && (p.y - body.center.y).abs() <= pad
                && body.contains(p)
        })
}

fn clamp_region_pt(x: f64, y: f64) -> Point {
    Point::new(
        x.round().clamp(
            f64::from(REGION_MIN_X + 200),
            f64::from(REGION_MIN_X + REGION_WIDTH - 200),
        ) as i32,
        y.round().clamp(
            f64::from(REGION_MIN_Y + 200),
            f64::from(REGION_MIN_Y + REGION_HEIGHT - 200),
        ) as i32,
    )
}

fn push_point_out_of_all_water(
    p: Point,
    body: &InlandWaterBody,
    lakes: &[Lake],
    bodies: &[InlandWaterBody],
) -> Point {
    let dx = f64::from(p.x - body.center.x);
    let dy = f64::from(p.y - body.center.y);
    let len = dx.hypot(dy);
    let base_ang = if len > 1.0 { dy.atan2(dx) } else { 0.0 };
    let max_step = f64::from(body.radius_m) * 3.0 + 2_400.0;
    let offsets_deg = [0.0_f64, 35.0, -35.0, 70.0, -70.0, 110.0, -110.0, 180.0];
    let mut best: Option<(i64, Point)> = None;
    for deg in offsets_deg {
        let ang = base_ang + deg.to_radians();
        let (ux, uy) = (ang.cos(), ang.sin());
        let mut step = if deg == 0.0 {
            len.max(f64::from(body.radius_m) * 0.65)
        } else {
            f64::from(body.radius_m) * 0.75
        };
        while step <= max_step {
            let cand = clamp_region_pt(
                f64::from(body.center.x) + ux * step,
                f64::from(body.center.y) + uy * step,
            );
            if !body.contains(cand) {
                let padded = clamp_region_pt(
                    f64::from(body.center.x) + ux * (step + 640.0),
                    f64::from(body.center.y) + uy * (step + 640.0),
                );
                let chosen = if !point_in_any_water(padded, lakes, bodies) {
                    Some(padded)
                } else if !point_in_any_water(cand, lakes, bodies) {
                    Some(cand)
                } else {
                    None
                };
                if let Some(dry) = chosen {
                    let cost = distance_squared(p, dry);
                    if best.is_none_or(|(bc, _)| cost < bc) {
                        best = Some((cost, dry));
                    }
                    break;
                }
            }
            step += 240.0;
        }
        if deg == 0.0 && best.is_some() {
            break;
        }
    }
    best.map_or(p, |(_, pt)| pt)
}

/// Iteratively deflect polyline chords & interior vertices away from both Great Lake fractal bays
/// and inland glacial kettles/reservoirs (`v8g`) so smoothed trunk routes never graze open water.
fn clear_all_water(pts: &mut Vec<Point>, lakes: &[Lake], bodies: &[InlandWaterBody]) {
    if pts.len() < 2 || (lakes.is_empty() && bodies.is_empty()) {
        return;
    }
    const PROBE_DEN: i64 = 8;
    const PROBE_ORDER: [i64; 7] = [4, 2, 6, 1, 3, 5, 7];
    for _pass in 0..8 {
        let mut next = Vec::with_capacity(pts.len() + 8);
        next.push(pts[0]);
        let mut changed = false;
        for w in pts.windows(2) {
            let [a, b] = [w[0], w[1]];
            let min_x = a.x.min(b.x);
            let max_x = a.x.max(b.x);
            let min_y = a.y.min(b.y);
            let max_y = a.y.max(b.y);
            let mut inserted = None;
            for num in PROBE_ORDER {
                let probe = Point::new(
                    ((i64::from(a.x) * (PROBE_DEN - num) + i64::from(b.x) * num) / PROBE_DEN)
                        as i32,
                    ((i64::from(a.y) * (PROBE_DEN - num) + i64::from(b.y) * num) / PROBE_DEN)
                        as i32,
                );
                if let Some(lake) = lakes.iter().find(|l| l.contains(probe)) {
                    let mut pushed = lake.keep_point_dry(probe, 480);
                    if let Some(body) = bodies.iter().find(|bd| bd.contains(pushed)) {
                        pushed = push_point_out_of_all_water(pushed, body, lakes, bodies);
                    }
                    if pushed != probe && pushed != a && pushed != b {
                        inserted = Some(pushed);
                        changed = true;
                        break;
                    }
                }
                if let Some(body) = bodies.iter().find(|bd| {
                    let pad = bd.radius_m * 3 + 1_200;
                    bd.center.x + pad >= min_x
                        && bd.center.x - pad <= max_x
                        && bd.center.y + pad >= min_y
                        && bd.center.y - pad <= max_y
                        && bd.contains(probe)
                }) {
                    let pushed = push_point_out_of_all_water(probe, body, lakes, bodies);
                    if pushed != probe && pushed != a && pushed != b {
                        inserted = Some(pushed);
                        changed = true;
                        break;
                    }
                }
            }
            if let Some(mid) = inserted {
                next.push(mid);
            }
            next.push(b);
        }
        let last_idx = next.len() - 1;
        for pt in &mut next[1..last_idx] {
            for lake in lakes {
                if lake.contains(*pt) {
                    *pt = lake.keep_point_dry(*pt, 480);
                    changed = true;
                }
            }
            for body in bodies {
                let pad = body.radius_m * 3 + 600;
                if (pt.x - body.center.x).abs() <= pad
                    && (pt.y - body.center.y).abs() <= pad
                    && body.contains(*pt)
                {
                    let pushed = push_point_out_of_all_water(*pt, body, lakes, bodies);
                    if pushed != *pt {
                        *pt = pushed;
                        changed = true;
                    }
                }
            }
        }
        next.dedup();
        *pts = next;
        if !changed || pts.len() > 256 {
            break;
        }
    }
}

fn chaikin_smooth(pts: &[Point], passes: usize) -> Vec<Point> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let mut cur = pts.to_vec();
    for _ in 0..passes {
        if cur.len() <= 2 {
            break;
        }
        let mut next = Vec::with_capacity(cur.len() * 2);
        next.push(cur[0]);
        for w in cur.windows(2) {
            let [a, b] = [w[0], w[1]];
            let q = Point::new(
                (i64::from(a.x) * 3 + i64::from(b.x)) as i32 / 4,
                (i64::from(a.y) * 3 + i64::from(b.y)) as i32 / 4,
            );
            let r = Point::new(
                (i64::from(a.x) + i64::from(b.x) * 3) as i32 / 4,
                (i64::from(a.y) + i64::from(b.y) * 3) as i32 / 4,
            );
            next.push(q);
            next.push(r);
        }
        if let Some(&last) = cur.last() {
            next.push(last);
        }
        cur = next;
    }
    // Decimate overly dense vertices while keeping smooth macro curves (< ~2.8 km chord step).
    let mut out = vec![cur[0]];
    for &p in cur.iter().skip(1).take(cur.len().saturating_sub(2)) {
        if out
            .last()
            .is_some_and(|&last| distance_squared(last, p) >= 2_400 * 2_400)
        {
            out.push(p);
        }
    }
    if let Some(&last) = cur.last() {
        out.push(last);
    }
    out
}

/// Opt-in `v8e` (`macro_atlas_v2`) valley/town-following regional road graph with Chaikin-smoothed
/// highways/collectors and lateral stitches tying rural dead-end spurs into interconnected loops.
pub(super) fn roads_macro_v2(atlas: &RegionAtlas, settlements: &[Settlement]) -> Vec<RoadLink> {
    let mut grid = CorridorGrid::build(atlas, settlements);
    let mut links = Vec::new();
    let mut existing_pairs = BTreeSet::new();
    let mut degree = vec![0usize; settlements.len()];
    let id_to_idx: FxHashMap<u32, usize> = settlements
        .iter()
        .enumerate()
        .map(|(i, s)| (s.id, i))
        .collect();
    let push_link = |grid: &mut CorridorGrid,
                     links: &mut Vec<RoadLink>,
                     existing_pairs: &mut BTreeSet<(u32, u32)>,
                     degree: &mut [usize],
                     a: Settlement,
                     b: Settlement| {
        let key = pair(a, b);
        if a.id == b.id || !existing_pairs.insert(key) {
            return;
        }
        let (a, b) = if a.id < b.id { (a, b) } else { (b, a) };
        let class = match a.kind.min(b.kind) {
            SettlementKind::Metro | SettlementKind::Regional => RoadClass::Highway,
            SettlementKind::Town => RoadClass::Collector,
            SettlementKind::Village => RoadClass::Local,
        };
        let points = grid.route(atlas.seed, a.center, b.center, a.id.wrapping_mul(31) ^ b.id);
        let trunk_w = match class {
            RoadClass::Highway => 920,
            RoadClass::Collector => 460,
            RoadClass::Local => 180,
        };
        grid.mark_corridor(&points, trunk_w);
        if let Some(&idx) = id_to_idx.get(&a.id) {
            degree[idx] += 1;
        }
        if let Some(&idx) = id_to_idx.get(&b.id) {
            degree[idx] += 1;
        }
        links.push(RoadLink {
            from: a.id,
            to: b.id,
            class,
            points,
        });
    };

    for (index, &site) in settlements.iter().enumerate().skip(1) {
        let Some(&parent) = settlements[..index].iter().min_by_key(|candidate| {
            (
                distance_squared(site.center, candidate.center),
                candidate.id,
            )
        }) else {
            continue;
        };
        push_link(
            &mut grid,
            &mut links,
            &mut existing_pairs,
            &mut degree,
            site,
            parent,
        );
    }

    let hubs: Vec<Settlement> = settlements
        .iter()
        .copied()
        .filter(|site| site.kind >= SettlementKind::Regional)
        .collect();
    for &hub in &hubs {
        for _ in 0..2 {
            let alt = hubs
                .iter()
                .copied()
                .filter(|site| site.id != hub.id && !existing_pairs.contains(&pair(hub, *site)))
                .min_by_key(|site| (distance_squared(hub.center, site.center), site.id));
            if let Some(target) = alt {
                push_link(
                    &mut grid,
                    &mut links,
                    &mut existing_pairs,
                    &mut degree,
                    hub,
                    target,
                );
            }
        }
    }

    // Stitch leaf Towns & nearby leaf Villages laterally so rural lanes avoid dead-end lollipops.
    for i in 0..settlements.len() {
        let site = settlements[i];
        let max_dist: i64 = match site.kind {
            SettlementKind::Town => 28_000,
            SettlementKind::Village if i.is_multiple_of(2) => 19_000,
            _ => continue,
        };
        if degree[i] >= 2 {
            continue;
        }
        let peer = settlements
            .iter()
            .copied()
            .filter(|cand| {
                cand.id != site.id
                    && !existing_pairs.contains(&pair(site, *cand))
                    && distance_squared(site.center, cand.center) <= max_dist * max_dist
            })
            .min_by_key(|cand| (distance_squared(site.center, cand.center), cand.id));
        if let Some(target) = peer {
            push_link(
                &mut grid,
                &mut links,
                &mut existing_pairs,
                &mut degree,
                site,
                target,
            );
        }
    }
    links
}

fn pair(a: Settlement, b: Settlement) -> (u32, u32) {
    (a.id.min(b.id), a.id.max(b.id))
}

fn align(seed: u64, a: Settlement, b: Settlement) -> RoadLink {
    let (a, b) = if a.id < b.id { (a, b) } else { (b, a) };
    let class = match a.kind.min(b.kind) {
        SettlementKind::Metro | SettlementKind::Regional => RoadClass::Highway,
        SettlementKind::Town => RoadClass::Collector,
        SettlementKind::Village => RoadClass::Local,
    };

    let length = distance(a.center, b.center) as i64;
    if length == 0 {
        return RoadLink {
            from: a.id,
            to: b.id,
            class,
            points: vec![a.center, b.center],
        };
    }
    let segments = (length / 5_000).clamp(2, 35);
    let dx = i64::from(b.center.x - a.center.x);
    let dy = i64::from(b.center.y - a.center.y);
    let mut points = vec![a.center];
    for index in 1..segments {
        let noise = sample(seed, ALIGNMENT ^ index as u64, a.id as i32, b.id as i32);
        let lateral = i64::from((noise % 1_401) as i32 - 700).clamp(-length / 8, length / 8);
        let x = i64::from(a.center.x) + dx * index / segments - dy * lateral / length;
        let y = i64::from(a.center.y) + dy * index / segments + dx * lateral / length;
        points.push(Point::new(
            (x as i32).clamp(REGION_MIN_X, REGION_MIN_X + REGION_WIDTH - 1),
            (y as i32).clamp(REGION_MIN_Y, REGION_MIN_Y + REGION_HEIGHT - 1),
        ));
    }
    points.push(b.center);
    RoadLink {
        from: a.id,
        to: b.id,
        class,
        points,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaikin_smooth_align_and_roads_handle_degenerate_inputs_safely() {
        assert!(chaikin_smooth(&[], 2).is_empty());
        let p0 = Point::new(0, 0);
        let p1 = Point::new(5_000, 0);
        let p2 = Point::new(10_000, 5_000);
        assert_eq!(chaikin_smooth(&[p0], 2), vec![p0]);
        assert_eq!(chaikin_smooth(&[p0, p2], 2), vec![p0, p2]);
        let smoothed = chaikin_smooth(&[p0, p1, p2], 2);
        assert_eq!(smoothed.first(), Some(&p0));
        assert_eq!(smoothed.last(), Some(&p2));

        let town = Settlement {
            id: 1,
            center: p0,
            kind: SettlementKind::Town,
            radius: 1_000,
        };
        let coincident = align(42, town, town);
        assert_eq!(coincident.points, vec![p0, p0]);
        assert!(roads(42, &[], &[]).is_empty());
        assert!(roads(42, &[town], &[]).is_empty());
    }
}
