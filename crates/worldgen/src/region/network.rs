use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap};

use rustc_hash::FxHashMap;

use crate::{
    Point,
    geom::{distance, distance_squared},
    sample,
};

use super::{
    Lake, REGION_HEIGHT, REGION_MIN_X, REGION_MIN_Y, REGION_WIDTH, RegionAtlas, RoadClass,
    RoadLink, Settlement, SettlementKind, Water,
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
    let metro_index = candidates
        .iter()
        .enumerate()
        .filter(|(_, site)| {
            atlas.lakes.is_empty() || {
                let metro = promote(seed, **site, SettlementKind::Metro);
                avoids_lake(atlas, metro.center, metro.radius)
            }
        })
        .min_by_key(|(_, site)| distance_squared(site.point, metro_target))
        .map(|(index, _)| index)
        .expect("atlas has dry land for a metropolitan anchor");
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
                    .expect("metro chosen before other sites");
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
        let &parent = settlements[..index]
            .iter()
            .min_by_key(|candidate| {
                (
                    distance_squared(site.center, candidate.center),
                    candidate.id,
                )
            })
            .expect("the network has an earlier site");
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
    let (grid_h, grid_water) = atlas.astar_cell_cost_grid();
    let mut links = Vec::new();
    let mut existing_pairs = BTreeSet::new();
    for (index, &site) in settlements.iter().enumerate().skip(1) {
        let &parent = settlements[..index]
            .iter()
            .min_by_key(|candidate| {
                (
                    distance_squared(site.center, candidate.center),
                    candidate.id,
                )
            })
            .expect("the network has an earlier site");
        links.push(align_astar(atlas.seed, &grid_h, &grid_water, site, parent));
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
            links.push(align_astar(
                atlas.seed,
                &grid_h,
                &grid_water,
                hub,
                alternative,
            ));
            existing_pairs.insert(pair(hub, alternative));
        }
    }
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
