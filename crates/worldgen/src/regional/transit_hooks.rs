//! Deterministic placement and query hooks for RV sites, Ferry piers/channels,
//! and SurfaceRail showcase/regional stops.
//!
//! Computed lazily on demand so `v215` frozen tile/chunk/building hashes remain bit-identical.

use crate::{
    CHUNK_SIZE, ChunkCoord, Point, Terrain,
    geom::distance_squared,
    region::SettlementKind,
    regional::{RailLineKind, RailSegment, RailStation, RegionalWorld},
    sample,
};
use rustc_hash::FxHashMap;
use std::sync::OnceLock;

const TRANSIT_HOOK_SALT: u64 = 0x5256_4645_5252_5901;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RvSiteKind {
    CampBay,
    ParkwayTurnout,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RvSite {
    pub id: Point,
    pub center: Point,
    pub forward: [i32; 2],
    pub settlement_id: u32,
    pub kind: RvSiteKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FerryRouteCandidate {
    pub id: Point,
    pub pier_a: Point,
    pub pier_b: Point,
    pub channel_start: Point,
    pub channel_end: Point,
    pub forward: [i32; 2],
    pub settlement_id: u32,
}

#[derive(Clone, Debug, Default)]
pub(super) struct TransitHooksCache {
    // Each survey reads the same finished world but has a different scope.
    // A rail or ferry lookup must not place campers around every town.
    rv: OnceLock<RvSurvey>,
    ferries: OnceLock<Vec<FerryRouteCandidate>>,
    fallback_rail: OnceLock<(Vec<RailStation>, Vec<RailSegment>)>,
}

impl RegionalWorld {
    pub fn ferry_routes(&self) -> &[FerryRouteCandidate] {
        self.transit_hooks
            .ferries
            .get_or_init(|| find_ferry_routes(self))
    }

    pub(super) fn rail_hooks(&self) -> (&[RailStation], &[RailSegment]) {
        let stations = self.surface_rail.stations();
        if !stations.is_empty() {
            return (stations, self.surface_rail.segments());
        }
        let (stops, segments) = self
            .transit_hooks
            .fallback_rail
            .get_or_init(|| find_surface_rail_hooks(self));
        (stops, segments)
    }

    fn rv_survey(&self) -> &RvSurvey {
        self.transit_hooks.rv.get_or_init(|| RvSurvey::plan(self))
    }

    pub fn rv_sites(&self) -> &[RvSite] {
        let survey = self.rv_survey();
        survey.all.get_or_init(|| {
            let mut sites: Vec<_> = survey
                .towns
                .iter()
                .filter_map(|town| town.resolve(self))
                .collect();
            if sites.is_empty() {
                sites.extend(fallback_rv_site(self));
            }
            sites
        })
    }

    pub fn rv_sites_in_chunk(&self, coord: ChunkCoord) -> Vec<RvSite> {
        let survey = self.rv_survey();

        // The fallback can only appear along this strip, and only when every
        // town failed. Usually the first town suffices to rule it out.
        let (start, end) = fallback_strip(self.spawn());
        if survey.all.get().is_some()
            || (rect_overlaps_chunk(rv_bounds(start).0, rv_bounds(end).1, coord)
                && !survey.towns.iter().any(|t| t.resolve(self).is_some()))
        {
            return self
                .rv_sites()
                .iter()
                .copied()
                .filter(|s| s.overlaps(coord))
                .collect();
        }
        survey
            .near
            .get(&coord)
            .into_iter()
            .flatten()
            .filter_map(|&i| survey.towns[i].resolve(self))
            .filter(|site| site.overlaps(coord))
            .collect()
    }
}

fn is_dry_open_pad(
    world: &RegionalWorld,
    center: Point,
    forward: [i32; 2],
    half_w: i32,
    half_l: i32,
) -> bool {
    let right = [-forward[1], forward[0]];
    let mut base_elev = None;
    for along in -half_l..=half_l {
        for across in -half_w..=half_w {
            let p = Point::new(
                center.x + forward[0] * along + right[0] * across,
                center.y + forward[1] * along + right[1] * across,
            );
            let Some(s) = world.atlas().sample(p) else {
                return false;
            };
            if s.water || !world.atlas().is_dry_ground(p) {
                return false;
            }
            if let Some(e0) = base_elev {
                if s.elevation_m.abs_diff(e0) > 1 {
                    return false;
                }
            } else {
                base_elev = Some(s.elevation_m);
            }
            let tile = world.tile(p);
            if tile.feature.is_some()
                || !matches!(
                    tile.terrain,
                    Terrain::Grass | Terrain::Field | Terrain::Pavement | Terrain::Sand
                )
                || world.building_id_at(p).is_some()
                || world.ground_detail_blocks_at(p)
                || world.urban_verge_plant_at(p).is_some()
                || world.civic_plant_at(p).is_some()
            {
                return false;
            }
            // Keep clear of curbside road-edge pavement rows where standalone streetlamps spawn.
            if tile.terrain == Terrain::Pavement
                && [(-1, 0), (1, 0), (0, -1), (0, 1)]
                    .into_iter()
                    .any(|(ox, oy)| {
                        world.tile(Point::new(p.x + ox, p.y + oy)).terrain == Terrain::Road
                    })
            {
                return false;
            }
        }
    }
    true
}

fn align_forward_to_nearest_road(
    world: &RegionalWorld,
    center: Point,
    fallback: [i32; 2],
) -> [i32; 2] {
    for r in 1..=16_i32 {
        for dy in -r..=r {
            for dx in -r..=r {
                if dx.abs() != r && dy.abs() != r {
                    continue;
                }
                let p = Point::new(center.x + dx, center.y + dy);
                if world.tile(p).terrain != Terrain::Road {
                    continue;
                }
                let ew = usize::from(world.tile(Point::new(p.x - 1, p.y)).terrain == Terrain::Road)
                    + usize::from(world.tile(Point::new(p.x + 1, p.y)).terrain == Terrain::Road);
                let ns = usize::from(world.tile(Point::new(p.x, p.y - 1)).terrain == Terrain::Road)
                    + usize::from(world.tile(Point::new(p.x, p.y + 1)).terrain == Terrain::Road);
                if ew > ns {
                    return [1, 0];
                }
                if ns > ew {
                    return [0, 1];
                }
            }
        }
    }
    fallback
}

const RV_MARGIN: i32 = 4;

fn rv_bounds(c: Point) -> (Point, Point) {
    (
        Point::new(c.x - RV_MARGIN, c.y - RV_MARGIN),
        Point::new(c.x + RV_MARGIN, c.y + RV_MARGIN),
    )
}

impl RvSite {
    fn overlaps(&self, coord: ChunkCoord) -> bool {
        let (min, max) = rv_bounds(self.center);
        rect_overlaps_chunk(min, max, coord)
    }
}

#[derive(Clone, Debug, Default)]
struct RvSurvey {
    towns: Vec<RvTown>,
    near: FxHashMap<ChunkCoord, Vec<usize>>,
    all: OnceLock<Vec<RvSite>>,
}

#[derive(Clone, Debug, Default)]
struct RvTown {
    proposals: Vec<RvSite>,
    site: OnceLock<Option<RvSite>>,
}

impl RvTown {
    fn resolve(&self, world: &RegionalWorld) -> Option<RvSite> {
        *self.site.get_or_init(|| {
            self.proposals.iter().find_map(|&proposal| {
                let p = proposal.center;
                // Both orientations include the centre. Reject blocked centres
                // before surveying up to 1,088 surrounding road positions.
                if !is_dry_open_pad(world, p, proposal.forward, 0, 0) {
                    return None;
                }
                let forward = align_forward_to_nearest_road(world, p, proposal.forward);
                is_dry_open_pad(world, p, forward, 3, 5).then_some(RvSite {
                    forward,
                    ..proposal
                })
            })
        })
    }
}

impl RvSurvey {
    // Index possible footprints, not completed fits. Querying a chunk may
    // fit an entire town, in canonical priority order, never just the subset
    // visible there. Overlapping town lists retain the original spawn order.
    fn plan(world: &RegionalWorld) -> Self {
        let mut survey = Self::default();
        let mut settlements: Vec<_> = world
            .atlas()
            .settlements()
            .iter()
            .filter(|s| {
                matches!(
                    s.kind,
                    SettlementKind::Metro | SettlementKind::Regional | SettlementKind::Town
                )
            })
            .copied()
            .collect();
        settlements.sort_unstable_by_key(|s| {
            (
                distance_squared(s.center, world.spawn()),
                s.kind as u8,
                s.id,
            )
        });

        for s in settlements.into_iter().take(24) {
            let mut town = RvTown::default();
            let index = survey.towns.len();
            // Ring search near outer parkway / town edge so the RV bay sits cleanly off main grid roads.
            let base_r = (s.radius * 3 / 5).clamp(90, 420);
            for ring in [base_r, base_r + 60, (s.radius / 3).max(48), 36, 54] {
                for dir_idx in 0..8 {
                    let h = sample(world.seed(), TRANSIT_HOOK_SALT, s.center.x + dir_idx, ring);
                    let (dx, dy, forward) = match dir_idx {
                        0 => (ring, 0, [0, 1]),
                        1 => (-ring, 0, [0, -1]),
                        2 => (0, ring, [1, 0]),
                        3 => (0, -ring, [-1, 0]),
                        4 => (ring / 2, ring / 2, [1, 0]),
                        5 => (-ring / 2, ring / 2, [0, 1]),
                        6 => (ring / 2, -ring / 2, [0, -1]),
                        _ => (-ring / 2, -ring / 2, [-1, 0]),
                    };
                    let cand = Point::new(s.center.x + dx, s.center.y + dy);
                    let site = RvSite {
                        id: cand,
                        center: cand,
                        forward,
                        settlement_id: s.id,
                        kind: if (h & 1) == 0 {
                            RvSiteKind::CampBay
                        } else {
                            RvSiteKind::ParkwayTurnout
                        },
                    };
                    town.proposals.push(site);
                    let (lo, hi) = rv_bounds(site.center);
                    for y in lo.chunk().y..=hi.chunk().y {
                        for x in lo.chunk().x..=hi.chunk().x {
                            let owners = survey.near.entry(ChunkCoord::new(x, y)).or_default();
                            if owners.last() != Some(&index) {
                                owners.push(index);
                            }
                        }
                    }
                }
            }
            survey.towns.push(town);
        }
        survey
    }
}

fn fallback_strip(spawn: Point) -> (Point, Point) {
    (
        Point::new(spawn.x + 18, spawn.y + 12),
        Point::new(spawn.x + 179, spawn.y + 12),
    )
}

fn fallback_rv_site(world: &RegionalWorld) -> Option<RvSite> {
    let (start, end) = fallback_strip(world.spawn());
    for x in start.x..=end.x {
        let cand = Point::new(x, start.y);
        if is_dry_open_pad(world, cand, [0, 1], 2, 4) {
            return Some(RvSite {
                id: cand,
                center: cand,
                forward: [0, 1],
                settlement_id: 0,
                kind: RvSiteKind::ParkwayTurnout,
            });
        }
    }
    None
}

fn find_ferry_routes(world: &RegionalWorld) -> Vec<FerryRouteCandidate> {
    let mut routes = Vec::new();
    let spawn = world.spawn();

    // 1. Check river reaches near settlements for navigable channel + dry shore pier.
    let mut candidates: Vec<(i64, Point, [i32; 2], u32)> = Vec::new();
    let mut settlements: Vec<_> = world.atlas().settlements().to_vec();
    settlements.sort_unstable_by_key(|s| distance_squared(s.center, spawn));

    let real_scale = world.features().real_scale_transit;
    let min_river_w = if real_scale { 18 } else { 14 };
    for river in world.atlas().rivers() {
        if river.width_m < min_river_w {
            continue;
        }
        let mid = Point::new(
            (river.from.x + river.to.x) / 2,
            (river.from.y + river.to.y) / 2,
        );
        let nearest_s = settlements
            .iter()
            .min_by_key(|s| distance_squared(s.center, mid))
            .map_or(0, |s| s.id);
        let dx = river.to.x - river.from.x;
        let dy = river.to.y - river.from.y;
        let forward = if dx.abs() >= dy.abs() {
            [dx.signum().max(1) * if dx < 0 { -1 } else { 1 }, 0]
        } else {
            [0, if dy < 0 { -1 } else { 1 }]
        };
        candidates.push((distance_squared(mid, spawn), mid, forward, nearest_s));
    }
    for shore in world.atlas().shore_sites() {
        candidates.push((distance_squared(shore.dry, spawn), shore.water, [0, 1], 0));
    }
    candidates.sort_unstable_by_key(|c| c.0);

    for (_, center, forward, settlement_id) in candidates.into_iter().take(64) {
        if routes.len() >= 12 {
            break;
        }
        if let Some(route) = try_fit_water_channel(world, center, forward, settlement_id)
            && !routes
                .iter()
                .any(|r: &FerryRouteCandidate| distance_squared(r.id, route.id) < 512 * 512)
        {
            routes.push(route);
        }
    }

    // Also probe around metro/regional river street ends if none matched width >= 14.
    if routes.is_empty() {
        for river in world.atlas().rivers() {
            let mid = Point::new(
                (river.from.x + river.to.x) / 2,
                (river.from.y + river.to.y) / 2,
            );
            let dx = river.to.x - river.from.x;
            let dy = river.to.y - river.from.y;
            let forward = if dx.abs() >= dy.abs() {
                [if dx < 0 { -1 } else { 1 }, 0]
            } else {
                [0, if dy < 0 { -1 } else { 1 }]
            };
            if let Some(route) = try_fit_water_channel(world, mid, forward, 0) {
                routes.push(route);
                break;
            }
        }
    }

    routes
}

fn try_fit_water_channel(
    world: &RegionalWorld,
    seed_pt: Point,
    forward: [i32; 2],
    settlement_id: u32,
) -> Option<FerryRouteCandidate> {
    let perp = [-forward[1], forward[0]];
    // Find an actual water point near seed_pt.
    let mut water_pt = None;
    for r in 0..=48 {
        for sign in [1, -1] {
            let probe = Point::new(
                seed_pt.x + perp[0] * r * sign,
                seed_pt.y + perp[1] * r * sign,
            );
            if world.tile(probe).terrain == Terrain::Water {
                water_pt = Some(probe);
                break;
            }
        }
        if water_pt.is_some() {
            break;
        }
    }
    let mut water_pt = water_pt?;
    if world.features().real_scale_transit {
        // Center the ferry channel midway between opposing dry banks to clear the 7.90 m catamaran beam.
        let span = |dir: i32| {
            let mut last = 0;
            for s in 1..=36 {
                let p = Point::new(
                    water_pt.x + perp[0] * s * dir,
                    water_pt.y + perp[1] * s * dir,
                );
                if world.tile(p).terrain == Terrain::Water {
                    last = s;
                } else {
                    break;
                }
            }
            last
        };
        let mid_off = (span(1) - span(-1)) / 2;
        let centered = Point::new(
            water_pt.x + perp[0] * mid_off,
            water_pt.y + perp[1] * mid_off,
        );
        if world.tile(centered).terrain == Terrain::Water {
            water_pt = centered;
        }
    }

    // Find a dry pier bank adjacent (along perp or -forward) to the water channel.
    let mut pier_a = None;
    for step in 1..=36 {
        for sign in [1, -1] {
            let p = Point::new(
                water_pt.x + perp[0] * step * sign,
                water_pt.y + perp[1] * step * sign,
            );
            let t = world.tile(p);
            if t.terrain != Terrain::Water && t.walkable() && world.building_id_at(p).is_none() {
                pier_a = Some(p);
                break;
            }
        }
        if pier_a.is_some() {
            break;
        }
    }
    let pier_a = pier_a?;

    // Check water channel length >= 20 m along `forward` from `water_pt`.
    let mut len = 0;
    for d in 0..=48 {
        let p = Point::new(water_pt.x + forward[0] * d, water_pt.y + forward[1] * d);
        if world.tile(p).terrain == Terrain::Water {
            len = d;
        } else {
            break;
        }
    }
    let min_len = if world.features().real_scale_transit {
        34
    } else {
        20
    };
    if len < min_len {
        return None;
    }
    let channel_start = water_pt;
    let channel_end = Point::new(water_pt.x + forward[0] * len, water_pt.y + forward[1] * len);
    let pier_b = Point::new(pier_a.x + forward[0] * len, pier_a.y + forward[1] * len);
    Some(FerryRouteCandidate {
        id: pier_a,
        pier_a,
        pier_b,
        channel_start,
        channel_end,
        forward,
        settlement_id,
    })
}

fn is_clear_rail_tile(world: &RegionalWorld, p: Point, ref_elev: u16) -> bool {
    let Some(s) = world.atlas().sample(p) else {
        return false;
    };
    if s.water || !world.atlas().is_dry_ground(p) || s.elevation_m.abs_diff(ref_elev) > 1 {
        return false;
    }
    let tile = world.tile(p);
    if tile.feature.is_some()
        || !matches!(
            tile.terrain,
            Terrain::Road | Terrain::Grass | Terrain::Field | Terrain::Pavement | Terrain::Sand
        )
    {
        return false;
    }
    !world.ground_detail_blocks_at(p)
        && world.building_id_at(p).is_none()
        && world.corner_commons_at(p).is_none()
        && world.neighborhood_park_at(p).is_none()
        && world.urban_verge_plant_at(p).is_none()
        && world.civic_plant_at(p).is_none()
        && world.civic_site_at(p).is_none()
        && !world.parking_pavement_at(p)
        && !world.bus_shelter_pad_at(p)
}

fn score_rail_corridor(
    world: &RegionalWorld,
    start: Point,
    dir: [i32; 2],
    span_m: i32,
) -> Option<i32> {
    let ref_elev = world.atlas().sample(start)?.elevation_m;
    let right = [-dir[1], dir[0]];
    let mut road_score = 0i32;
    // Check track corridor + 12 m nose/tail overhang at both ends and +/- 3 m lateral margin.
    for along in -12..=(span_m + 12) {
        for across in -3..=3 {
            let p = Point::new(
                start.x + dir[0] * along + right[0] * across,
                start.y + dir[1] * along + right[1] * across,
            );
            if !is_clear_rail_tile(world, p, ref_elev) {
                return None;
            }
            if across.abs() <= 1 && world.tile(p).terrain == Terrain::Road {
                road_score += 2;
            }
        }
    }
    Some(road_score)
}

fn find_surface_rail_hooks(world: &RegionalWorld) -> (Vec<RailStation>, Vec<RailSegment>) {
    // Synthesize deterministic clear outer-avenue/corridor showcase rail stops + segments for v215
    // without mutating v215 tiles. Ensure +/- 3 m lateral and +/- 12 m longitudinal clearance from
    // buildings, trees, planters, corner commons, parks, and parked cars.
    let mut stations = Vec::new();
    let mut segments = Vec::new();
    let mut hubs: Vec<_> = world
        .atlas()
        .settlements()
        .iter()
        .filter(|s| matches!(s.kind, SettlementKind::Metro | SettlementKind::Regional))
        .copied()
        .collect();
    hubs.sort_unstable_by_key(|s| distance_squared(s.center, world.spawn()));

    const SPAN_M: i32 = 48;
    for hub in hubs.into_iter().take(4) {
        let mut best: Option<(i32, Point, [i32; 2])> = None;
        let r0 = (hub.radius / 3).clamp(120, 320);
        let radii = [
            r0,
            r0 + 48,
            r0 + 96,
            (hub.radius / 2).max(160),
            hub.radius - 48,
            hub.radius + 32,
            64,
        ];
        'search: for &r in &radii {
            for &dir in &[[1, 0], [0, 1], [-1, 0], [0, -1]] {
                for shift in [-96, -48, 0, 48, 96, 144, -144] {
                    let perp = [-dir[1], dir[0]];
                    let start = Point::new(
                        hub.center.x + dir[0] * (-r) + perp[0] * shift,
                        hub.center.y + dir[1] * (-r) + perp[1] * shift,
                    );
                    if let Some(score) = score_rail_corridor(world, start, dir, SPAN_M)
                        && best.is_none_or(|(bs, _, _)| score > bs)
                    {
                        best = Some((score, start, dir));
                        if score >= 80 {
                            break 'search;
                        }
                    }
                }
            }
        }
        let (station_pt, dir) = best
            .map(|(_, pt, d)| (pt, d))
            .unwrap_or_else(|| (Point::new(hub.center.x - r0, hub.center.y + 48), [1, 0]));
        let end_pt = Point::new(
            station_pt.x + dir[0] * SPAN_M,
            station_pt.y + dir[1] * SPAN_M,
        );
        let (pmin, pmax) = if dir[0] != 0 {
            (
                Point::new(station_pt.x - 16, station_pt.y - 3),
                Point::new(station_pt.x + 17, station_pt.y + 4),
            )
        } else {
            (
                Point::new(station_pt.x - 3, station_pt.y - 16),
                Point::new(station_pt.x + 4, station_pt.y + 17),
            )
        };
        stations.push(RailStation {
            id: station_pt,
            settlement_id: hub.id,
            platform_min: pmin,
            platform_max: pmax,
        });
        segments.push(RailSegment {
            from: station_pt,
            to: end_pt,
            kind: RailLineKind::Mainline,
        });
    }
    (stations, segments)
}

pub(super) fn rect_overlaps_chunk(min: Point, max: Point, coord: ChunkCoord) -> bool {
    let o = coord.origin();
    min.x < o.x + CHUNK_SIZE && max.x >= o.x && min.y < o.y + CHUNK_SIZE && max.y >= o.y
}
