//! Emit the aprons, pavements and crossings resolved by the regional street plan.
use crate::Lod;
use bevy::prelude::*;
use sandbox_world::Sandbox;
use worldgen::{
    ChunkCoord, Point,
    regional::{
        RegionalWorld,
        streets::{Entrance, FrontagePlan, facing_dir},
    },
};

use super::{Batch, FLOOR, Surface, Tint, color};

const WALK_HALF_W: f32 = 1.32;
const RUNNER_HALF_W: f32 = 0.68;

pub(super) fn emit_chunk_site_frontage_connectors(
    batch: &mut Batch,
    world: &Sandbox,
    region: &RegionalWorld,
    coord: ChunkCoord,
) {
    let plan = region.street_plan(coord, world.pinned_legacy_building());
    for site in &plan.frontages {
        emit_site_connector(batch, coord.origin(), site);
    }
}

fn emit_site_connector(batch: &mut Batch, origin: Point, plan: &FrontagePlan) {
    let Entrance {
        min,
        max,
        door,
        facing,
        ..
    } = plan.entrance;
    let (fx, fz) = facing_dir(facing);
    let relative = |p: Point| Point::new(p.x - origin.x, p.y - origin.y);
    let [min, max, door] = [min, max, door].map(relative);
    let local_y = FLOOR + 0.04;
    let to_local = |x: f32, z: f32| Vec3::new(x, local_y, z);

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
        emit_layered_shrub(batch, to_local(sx, sz), 0.56);
    }

    let waypoints: Vec<_> = plan
        .path
        .iter()
        .map(|p| {
            Vec2::new(
                (p[0] - f64::from(origin.x)) as f32,
                (p[1] - f64::from(origin.y)) as f32,
            )
        })
        .collect();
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
            emit_bollard(batch, Vec3::new(p.x + off.x, local_y, p.y + off.y));
            emit_bollard(batch, Vec3::new(p.x - off.x, local_y, p.y - off.y));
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

/// Compact stone-rimmed planter with muted multi-tone botanical leaf cards (`v53`).
pub(super) fn emit_layered_shrub(batch: &mut Batch, base: Vec3, r: f32) {
    let rim = color([0.52, 0.49, 0.44], 1.0);
    let soil = color([0.23, 0.17, 0.12], 1.0);
    batch.surface_box(
        base + Vec3::Y * 0.08,
        Vec3::new(r * 1.78, 0.16, r * 1.78),
        rim,
        Surface::TowerDressedStone,
    );
    batch.surface_box(
        base + Vec3::Y * 0.155,
        Vec3::new(r * 1.48, 0.05, r * 1.48),
        soil,
        Surface::Soil,
    );
    let key = (base.x.to_bits() as u64)
        .wrapping_mul(0x9e37_79b9_7f4a_7c15)
        .wrapping_add(base.z.to_bits() as u64);
    super::civic::emit_botanical_shrub(
        batch,
        base + Vec3::Y * 0.17,
        r * 0.96,
        (r * 0.68).max(0.42),
        color([0.22, 0.42, 0.21], 1.0),
        Lod::Mid,
        key,
    );
}
