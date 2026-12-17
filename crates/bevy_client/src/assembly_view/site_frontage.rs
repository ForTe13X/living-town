//! `v10a` unified street-frontage & entrance-to-road connector emitter.
//!
//! Automatically connects the primary entrance landing of every placed `ThirdPlaceSite`,
//! `PlacedVariantSite` (including open-air mobile plazas), and `NtsMicroUnit` owned in `coord`
//! straight to the nearest paved regional, county, or local road tile (within `64 m`) using a
//! bordered broom-concrete sidewalk, terracotta clay-brick center runner, flared doorstep apron,
//! white zebra crosswalk bars at the road curb, warm low brass bollards, and layered organic
//! flank shrubs — so entrances never terminate awkwardly into empty grass.

use std::collections::HashSet;

use bevy::prelude::*;
use sandbox_world::Sandbox;
use worldgen::{CHUNK_SIZE, ChunkCoord, Point, Terrain, regional::RegionalWorld};

use super::{Batch, FLOOR, Surface, Tint, color, ground};

const MAX_ROAD_SEARCH_M: i32 = 84;
const WALK_HALF_W: f32 = 1.32;
const RUNNER_HALF_W: f32 = 0.68;

/// Emits unified curbed entrance-to-road connectors for all `SiteLayer` showcase/regional buildings
/// anchored inside `coord`.
pub(super) fn emit_chunk_site_frontage_connectors(
    batch: &mut Batch,
    world: &Sandbox,
    region: &RegionalWorld,
    coord: ChunkCoord,
) {
    let origin = ground(coord.origin());
    let f = region.features();
    let pinned = world.pinned_legacy_building();

    if f.urban_planning_v1 {
        for site in region.third_places() {
            if site.min.chunk() != coord || region.is_legacy_building_suppressed(site.id, pinned) {
                continue;
            }
            let door = Point::new((site.min.x + site.max.x) / 2, site.max.y - 1);
            emit_site_connector(batch, world, region, origin, site.min, site.max, door, 0);
        }
    }
    if f.modular_variants_v1 {
        for site in region.modular_variants() {
            if site.min.chunk() != coord || region.is_legacy_building_suppressed(site.id, pinned) {
                continue;
            }
            emit_site_connector(
                batch,
                world,
                region,
                origin,
                site.min,
                site.max,
                site.plan.door,
                site.facing,
            );
        }
    }
    if f.nts_micro {
        for unit in region.nts_micro_units() {
            if unit.min.chunk() != coord || region.is_legacy_building_suppressed(unit.id, pinned) {
                continue;
            }
            let door = Point::new((unit.min.x + unit.max.x) / 2, unit.max.y - 1);
            emit_site_connector(batch, world, region, origin, unit.min, unit.max, door, 0);
        }
    }
}

/// World-space entrance walkway & crosswalk clearance points near `coord` so roadside streetlamps
/// and parked cars never stand inside a building's brick entrance promenade or zebra crosswalk.
pub(super) fn chunk_crosswalk_clear_points(
    world: &Sandbox,
    region: &RegionalWorld,
    coord: ChunkCoord,
) -> Vec<[f64; 2]> {
    let f = region.features();
    if !(f.urban_planning_v1 || f.modular_variants_v1 || f.nts_micro) {
        return Vec::new();
    }
    let pinned = world.pinned_legacy_building();
    let near = |c: ChunkCoord| (c.x - coord.x).abs() <= 2 && (c.y - coord.y).abs() <= 2;
    let mut out = Vec::new();
    if f.urban_planning_v1 {
        for site in region.third_places() {
            if near(site.min.chunk()) && !region.is_legacy_building_suppressed(site.id, pinned) {
                let door = Point::new((site.min.x + site.max.x) / 2, site.max.y - 1);
                out.extend(site_crosswalk_points_facing(
                    world, region, site.min, site.max, door, 0,
                ));
            }
        }
    }
    if f.modular_variants_v1 {
        for site in region.modular_variants() {
            if near(site.min.chunk()) && !region.is_legacy_building_suppressed(site.id, pinned) {
                out.extend(site_crosswalk_points_facing(
                    world,
                    region,
                    site.min,
                    site.max,
                    site.plan.door,
                    site.facing,
                ));
            }
        }
    }
    if f.nts_micro {
        for unit in region.nts_micro_units() {
            if near(unit.min.chunk()) && !region.is_legacy_building_suppressed(unit.id, pinned) {
                let door = Point::new((unit.min.x + unit.max.x) / 2, unit.max.y - 1);
                out.extend(site_crosswalk_points_facing(
                    world, region, unit.min, unit.max, door, 0,
                ));
            }
        }
    }
    out
}

fn is_road_tile(world: &Sandbox, region: &RegionalWorld, p: Point) -> bool {
    let atlas = region.atlas();
    atlas.has_road_at(p) || atlas.county_road(p) || world.tile(p).terrain == Terrain::Road
}

fn facing_dir(facing: u8) -> (i32, i32) {
    match facing % 4 {
        0 => (0, 1),  // South (+Z)
        1 => (-1, 0), // West (-X)
        2 => (0, -1), // North (-Z)
        _ => (1, 0),  // East (+X)
    }
}

fn find_nearest_road_edge(
    world: &Sandbox,
    region: &RegionalWorld,
    start: Point,
    facing: u8,
) -> Option<Point> {
    let sc = start.chunk();
    let rad = (MAX_ROAD_SEARCH_M + CHUNK_SIZE - 1) / CHUNK_SIZE;
    let ng_enabled = region.features().non_grid_towns;
    let mut ng_active_chunks = HashSet::new();
    let mut ng_segs: Vec<([f64; 2], [f64; 2], f64)> = Vec::new();
    if ng_enabled {
        let mut seen = HashSet::new();
        for cy in (sc.y - rad)..=(sc.y + rad) {
            for cx in (sc.x - rad)..=(sc.x + rad) {
                let cc = ChunkCoord::new(cx, cy);
                let edges = region.non_grid_road_edges_in_chunk(cc);
                let parcels = region.non_grid_parcels_in_chunk(cc);
                if region.chunk_inside_non_grid_town_core(cc)
                    && (!edges.is_empty() || !parcels.is_empty())
                {
                    ng_active_chunks.insert(cc);
                }
                for edge in edges {
                    if !seen.insert(edge.id) {
                        continue;
                    }
                    let lim = f64::from(edge.tier.half_width_m()) + 1.05;
                    let lim2 = lim * lim;
                    for w in edge.points.windows(2) {
                        ng_segs.push((w[0], w[1], lim2));
                    }
                }
            }
        }
    }
    let hits_road = |p: Point| -> bool {
        if !ng_segs.is_empty() {
            let wx = f64::from(p.x);
            let wz = f64::from(p.y);
            if ng_segs.iter().any(|&(a, b, lim2)| {
                let vx = b[0] - a[0];
                let vz = b[1] - a[1];
                let l2 = vx * vx + vz * vz;
                let t = if l2 > 1e-6 {
                    (((wx - a[0]) * vx + (wz - a[1]) * vz) / l2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let px = a[0] + vx * t;
                let pz = a[1] + vz * t;
                (wx - px) * (wx - px) + (wz - pz) * (wz - pz) <= lim2
            }) {
                return true;
            }
        }
        // Only treat legacy grid/county tiles as rendered roads on chunks where non-grid streets
        // have NOT replaced them (matching `chunk.rs` exactly so connectors always meet real asphalt).
        !ng_active_chunks.contains(&p.chunk()) && is_road_tile(world, region, p)
    };
    let mut best: Option<(i32, Point)> = None;
    for dist in 1..=MAX_ROAD_SEARCH_M {
        if let Some((bd, _)) = best
            && dist * 10 > bd
        {
            break;
        }
        // Scan perimeter ring favoring roads directly south (+Y) ahead of the building facade.
        for dy in -dist..=dist {
            for dx in -dist..=dist {
                if dx.abs() != dist && dy.abs() != dist {
                    continue;
                }
                let p = Point::new(start.x + dx, start.y + dy);
                if !hits_road(p) {
                    continue;
                }
                // Bias cleanly straight ahead along the building's true `facing` direction.
                let (fx, fz) = facing_dir(facing);
                let forward = dx * fx + dy * fz;
                let lateral = (dx * fz - dy * fx).abs();
                let manhattan = dx.abs() + dy.abs();
                let side_pen = if forward >= 0 {
                    lateral * 2
                } else {
                    lateral * 3 + 120
                };
                let score = manhattan * 10 + side_pen;
                if best.is_none_or(|(bd, _)| score < bd) {
                    best = Some((score, p));
                }
            }
        }
    }
    best.map(|(_, p)| p)
}

fn leg_clear_of_buildings(
    region: &RegionalWorld,
    a: Point,
    b: Point,
    min: Point,
    max: Point,
) -> bool {
    let steps = (b.x - a.x).abs().max((b.y - a.y).abs()).max(1);
    for s in 0..=steps {
        let px = a.x + (b.x - a.x) * s / steps;
        let py = a.y + (b.y - a.y) * s / steps;
        if px >= min.x && px < max.x && py >= min.y && py < max.y {
            return false;
        }
        let p = Point::new(px, py);
        if region.building_id_at(p).is_some()
            && !(px >= min.x - 1 && px <= max.x && py >= min.y - 1 && py <= max.y + 1)
        {
            return false;
        }
        if region.features().non_grid_towns
            && region
                .non_grid_buildings_in_chunk(p.chunk())
                .iter()
                .any(|b| b.contains_padded(f64::from(px), f64::from(py), 0.35))
        {
            return false;
        }
    }
    true
}

/// Returns world-space clearance anchors for a kept venue's front apron AND its actual
/// street-edge zebra crosswalk so curbside parked vehicles and streetlamps never overlap it.
pub(super) fn site_crosswalk_points(
    world: &Sandbox,
    region: &RegionalWorld,
    min: Point,
    max: Point,
    door_x: i32,
) -> Vec<[f64; 2]> {
    site_crosswalk_points_facing(world, region, min, max, Point::new(door_x, max.y - 1), 0)
}

fn route_connector_waypoints(
    region: &RegionalWorld,
    min: Point,
    max: Point,
    door: Point,
    facing: u8,
    road_pt: Point,
) -> Vec<Vec2> {
    let (fx, fz) = facing_dir(facing);
    let edge_pt = match facing % 4 {
        0 => Vec2::new(door.x as f32, max.y as f32 + 1.2),
        1 => Vec2::new(min.x as f32 - 1.2, door.y as f32),
        2 => Vec2::new(door.x as f32, min.y as f32 - 1.2),
        _ => Vec2::new(max.x as f32 + 1.2, door.y as f32),
    };
    let landing = Point::new(door.x + fx * 3, door.y + fz * 3);
    let ahead = (road_pt.x - door.x) * fx + (road_pt.y - door.y) * fz >= 0;
    if ahead {
        let elbow_fwd_first = if fx == 0 {
            Point::new(landing.x, road_pt.y)
        } else {
            Point::new(road_pt.x, landing.y)
        };
        let elbow_lat_first = if fx == 0 {
            Point::new(road_pt.x, landing.y)
        } else {
            Point::new(landing.x, road_pt.y)
        };
        let use_lat = !leg_clear_of_buildings(region, landing, elbow_fwd_first, min, max)
            && leg_clear_of_buildings(region, landing, elbow_lat_first, min, max);
        let elbow = if use_lat {
            elbow_lat_first
        } else {
            elbow_fwd_first
        };
        vec![
            edge_pt,
            Vec2::new(landing.x as f32, landing.y as f32),
            Vec2::new(elbow.x as f32, elbow.y as f32),
            Vec2::new(road_pt.x as f32, road_pt.y as f32),
        ]
    } else if fx == 0 {
        let skirt_x = if (road_pt.x - min.x).abs() < (road_pt.x - max.x).abs() {
            (min.x - 3) as f32
        } else {
            (max.x + 2) as f32
        };
        vec![
            edge_pt,
            Vec2::new(landing.x as f32, landing.y as f32),
            Vec2::new(skirt_x, landing.y as f32),
            Vec2::new(skirt_x, road_pt.y as f32),
            Vec2::new(road_pt.x as f32, road_pt.y as f32),
        ]
    } else {
        let skirt_y = if (road_pt.y - min.y).abs() < (road_pt.y - max.y).abs() {
            (min.y - 3) as f32
        } else {
            (max.y + 2) as f32
        };
        vec![
            edge_pt,
            Vec2::new(landing.x as f32, landing.y as f32),
            Vec2::new(landing.x as f32, skirt_y),
            Vec2::new(road_pt.x as f32, skirt_y),
            Vec2::new(road_pt.x as f32, road_pt.y as f32),
        ]
    }
}

pub(super) fn site_crosswalk_points_facing(
    world: &Sandbox,
    region: &RegionalWorld,
    min: Point,
    max: Point,
    door: Point,
    facing: u8,
) -> Vec<[f64; 2]> {
    let (fx, fz) = facing_dir(facing);
    let landing = Point::new(door.x + fx * 3, door.y + fz * 3);
    let mut pts = vec![
        [f64::from(door.x + fx * 2), f64::from(door.y + fz * 2)],
        [f64::from(door.x + fx * 5), f64::from(door.y + fz * 5)],
    ];
    let Some(road_pt) = find_nearest_road_edge(world, region, landing, facing) else {
        return pts;
    };
    let waypoints = route_connector_waypoints(region, min, max, door, facing, road_pt);
    for seg in waypoints.windows(2) {
        let a = seg[0];
        let b = seg[1];
        let steps = ((b - a).length() / 2.5).ceil().max(1.0) as usize;
        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let p = a.lerp(b, t);
            pts.push([f64::from(p.x), f64::from(p.y)]);
        }
    }
    if let (Some(&prev), Some(&end)) = (
        waypoints.get(waypoints.len().saturating_sub(2)),
        waypoints.last(),
    ) {
        let d = (end - prev).normalize_or(Vec2::new(fx as f32, fz as f32));
        pts.push([f64::from(end.x + d.x * 2.4), f64::from(end.y + d.y * 2.4)]);
        pts.push([f64::from(end.x + d.x * 5.2), f64::from(end.y + d.y * 5.2)]);
    }
    pts
}

#[allow(clippy::too_many_arguments)]
fn emit_site_connector(
    batch: &mut Batch,
    world: &Sandbox,
    region: &RegionalWorld,
    origin: Vec3,
    min: Point,
    max: Point,
    door: Point,
    facing: u8,
) {
    let (fx, fz) = facing_dir(facing);
    let landing = Point::new(door.x + fx * 3, door.y + fz * 3);
    let local_y = FLOOR + 0.04;
    let to_local = |wx: f32, wz: f32| Vec3::new(wx - origin.x, local_y, wz - origin.z);

    let conc = color([0.78, 0.76, 0.72], 1.0);
    let curb = color([0.87, 0.85, 0.80], 1.0);
    let runner = color([0.66, 0.45, 0.34], 1.0);
    let stripe = color([0.94, 0.93, 0.89], 1.0);

    // Welcoming flared threshold apron oriented cleanly outside the building's true front portico.
    let (lx, lz, ew_c, ed_c, ew_r, ed_r) = match facing % 4 {
        0 => (door.x as f32, max.y as f32 + 0.95, 4.6, 2.3, 2.1, 2.2),
        1 => (min.x as f32 - 0.95, door.y as f32, 2.3, 4.6, 2.2, 2.1),
        2 => (door.x as f32, min.y as f32 - 0.95, 4.6, 2.3, 2.1, 2.2),
        _ => (max.x as f32 + 0.95, door.y as f32, 2.3, 4.6, 2.2, 2.1),
    };
    emit_flat_strip(
        batch,
        to_local(lx, lz),
        ew_c,
        ed_c,
        conc,
        Surface::FrontageBroomConcrete,
    );
    emit_flat_strip(
        batch,
        to_local(lx, lz),
        ew_r,
        ed_r,
        runner,
        Surface::CornerClaySetts,
    );

    // Flank organic low garden shrubs framing the entrance landing without blocking sightlines.
    for side in [-1.0_f32, 1.0] {
        let (sx, sz) = if fx == 0 {
            (lx + side * 3.15, lz + fz as f32 * 0.10)
        } else {
            (lx + fx as f32 * 0.10, lz + side * 3.15)
        };
        emit_layered_shrub(
            batch,
            Vec3::new(sx - origin.x, local_y, sz - origin.z),
            0.56,
        );
    }

    let Some(road_pt) = find_nearest_road_edge(world, region, landing, facing) else {
        return;
    };

    let waypoints = route_connector_waypoints(region, min, max, door, facing, road_pt);

    for seg in waypoints.windows(2) {
        let a = seg[0];
        let b = seg[1];
        let delta = b - a;
        let len = delta.length();
        if len < 0.25 {
            continue;
        }
        let mid = (a + b) * 0.5;
        let horiz = delta.x.abs() >= delta.y.abs();
        let (sx, sz, cx, cz) = if horiz {
            (
                len + WALK_HALF_W * 2.0,
                WALK_HALF_W * 2.0,
                len + WALK_HALF_W * 2.0,
                0.16,
            )
        } else {
            (
                WALK_HALF_W * 2.0,
                len + WALK_HALF_W * 2.0,
                0.16,
                len + WALK_HALF_W * 2.0,
            )
        };
        let (rx, rz) = if horiz {
            (len + RUNNER_HALF_W * 1.4, RUNNER_HALF_W * 2.0)
        } else {
            (RUNNER_HALF_W * 2.0, len + RUNNER_HALF_W * 1.4)
        };
        emit_flat_strip(
            batch,
            to_local(mid.x, mid.y),
            sx,
            sz,
            conc,
            Surface::FrontageBroomConcrete,
        );
        emit_flat_strip(
            batch,
            to_local(mid.x, mid.y) + Vec3::Y * 0.014,
            rx,
            rz,
            runner,
            Surface::CornerClaySetts,
        );
        for side in [-1.0_f32, 1.0] {
            let off = if horiz {
                Vec3::new(0.0, 0.025, side * (WALK_HALF_W + 0.06))
            } else {
                Vec3::new(side * (WALK_HALF_W + 0.06), 0.025, 0.0)
            };
            batch.surface_box(
                to_local(mid.x, mid.y) + off,
                Vec3::new(cx, 0.06, cz),
                curb,
                Surface::Terrazzo,
            );
        }
        // Subtle warm low architectural bollards flanking longer entry walks every ~7 m.
        let n_posts = (len / 7.5).floor() as usize;
        for pi in 1..=n_posts {
            let t = pi as f32 / (n_posts + 1) as f32;
            let p = a + delta * t;
            let off = if horiz {
                Vec2::new(0.0, WALK_HALF_W + 0.24)
            } else {
                Vec2::new(WALK_HALF_W + 0.24, 0.0)
            };
            emit_bollard(
                batch,
                Vec3::new(p.x + off.x - origin.x, local_y, p.y + off.y - origin.z),
            );
            emit_bollard(
                batch,
                Vec3::new(p.x - off.x - origin.x, local_y, p.y - off.y - origin.z),
            );
        }
    }

    // Road-curb junction apron + crisp thermoplastic zebra crosswalk bars where walk meets asphalt.
    if let (Some(&prev), Some(&end)) = (
        waypoints.get(waypoints.len().saturating_sub(2)),
        waypoints.last(),
    ) {
        let dir = (end - prev).normalize_or(Vec2::Y);
        let horiz = dir.x.abs() >= dir.y.abs();
        // Flared concrete curb-cut apron sealing the transition from walkway into road edge.
        let apron_c = to_local(end.x + dir.x * 0.25, end.y + dir.y * 0.25);
        let (ax, az) = if horiz { (2.4, 3.6) } else { (3.6, 2.4) };
        emit_flat_strip(batch, apron_c, ax, az, conc, Surface::FrontageBroomConcrete);
        let base_c = to_local(end.x + dir.x * 0.85, end.y + dir.y * 0.85) + Vec3::Y * 0.026;
        for bi in -2..=2 {
            let k = bi as f32 * 0.56;
            let (off, sz) = if horiz {
                (Vec3::new(0.0, 0.0, k), Vec3::new(1.55, 0.018, 0.28))
            } else {
                (Vec3::new(k, 0.0, 0.0), Vec3::new(0.28, 0.018, 1.55))
            };
            batch.surface_box(base_c + off, sz, stripe, Surface::UpperLimewash);
        }
    }
}

fn emit_flat_strip(
    batch: &mut Batch,
    center: Vec3,
    sx: f32,
    sz: f32,
    tint: Tint,
    surface: Surface,
) {
    let hx = sx * 0.5;
    let hz = sz * 0.5;
    let y = center.y + 0.02;
    batch.surface_box(center, Vec3::new(sx, 0.04, sz), tint, Surface::Concrete);
    batch.surface_face(
        [
            Vec3::new(center.x - hx, y + 0.004, center.z - hz),
            Vec3::new(center.x - hx, y + 0.004, center.z + hz),
            Vec3::new(center.x + hx, y + 0.004, center.z + hz),
            Vec3::new(center.x + hx, y + 0.004, center.z - hz),
        ],
        tint,
        surface,
    );
}

fn emit_bollard(batch: &mut Batch, base: Vec3) {
    let iron = color([0.16, 0.18, 0.21], 1.0);
    let lamp = color([1.0, 0.88, 0.58], 1.0);
    batch.surface_box(
        base + Vec3::Y * 0.04,
        Vec3::new(0.20, 0.08, 0.20),
        iron,
        Surface::Sheet,
    );
    batch.surface_box(
        base + Vec3::Y * 0.34,
        Vec3::new(0.11, 0.56, 0.11),
        iron,
        Surface::Sheet,
    );
    batch.surface_box(
        base + Vec3::Y * 0.65,
        Vec3::new(0.12, 0.10, 0.12),
        lamp,
        Surface::Concrete,
    );
    batch.surface_box(
        base + Vec3::Y * 0.72,
        Vec3::new(0.16, 0.05, 0.16),
        iron,
        Surface::Sheet,
    );
}

/// Compact stone-rimmed planter with muted multi-tone botanical clusters (`v12b`).
pub(super) fn emit_layered_shrub(batch: &mut Batch, base: Vec3, r: f32) {
    let rim = color([0.52, 0.49, 0.44], 1.0);
    let soil = color([0.23, 0.17, 0.12], 1.0);
    batch.surface_box(
        base + Vec3::Y * 0.08,
        Vec3::new(r * 1.78, 0.16, r * 1.78),
        rim,
        Surface::Concrete,
    );
    batch.surface_box(
        base + Vec3::Y * 0.155,
        Vec3::new(r * 1.48, 0.05, r * 1.48),
        soil,
        Surface::Soil,
    );
    for &(ox, oy, oz, sx, sy, yaw, col) in &[
        (
            0.0_f32,
            0.27_f32,
            0.0_f32,
            1.24_f32,
            0.28_f32,
            0.18_f32,
            color([0.13, 0.27, 0.13], 1.0),
        ),
        (
            -0.34,
            0.30,
            0.22,
            0.78,
            0.26,
            0.62,
            color([0.16, 0.33, 0.15], 1.0),
        ),
        (
            0.32,
            0.29,
            -0.24,
            0.76,
            0.25,
            -0.52,
            color([0.15, 0.31, 0.14], 1.0),
        ),
        (
            0.28,
            0.31,
            0.28,
            0.70,
            0.24,
            1.05,
            color([0.19, 0.36, 0.17], 1.0),
        ),
        (
            -0.28,
            0.29,
            -0.28,
            0.72,
            0.24,
            -1.12,
            color([0.14, 0.29, 0.14], 1.0),
        ),
        (
            0.04,
            0.43,
            0.02,
            0.84,
            0.25,
            0.85,
            color([0.21, 0.39, 0.18], 1.0),
        ),
        (
            -0.18,
            0.40,
            0.14,
            0.56,
            0.22,
            1.38,
            color([0.24, 0.42, 0.20], 1.0),
        ),
        (
            0.18,
            0.39,
            -0.14,
            0.54,
            0.22,
            -0.34,
            color([0.22, 0.40, 0.19], 1.0),
        ),
        (
            0.0,
            0.52,
            0.0,
            0.44,
            0.17,
            0.42,
            color([0.26, 0.45, 0.21], 1.0),
        ),
    ] {
        batch.surface_oriented_box(
            base + Vec3::new(ox * r, oy * r, oz * r),
            Vec3::new(sx * r, sy * r, sx * r * 0.90),
            Quat::from_rotation_y(yaw),
            col,
            Surface::Concrete,
        );
    }
}
