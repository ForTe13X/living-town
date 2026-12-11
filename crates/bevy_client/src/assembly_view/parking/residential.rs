//! Flush sidewalk crossings and private drive finishes from the signed parcel.

use super::*;
use worldgen::regional::{ResidentialDrive, ResidentialDriveFinish};

const STREET_ROW: i32 = -5;
const FIRST_YARD_ROW: i32 = -3;
const LAST_YARD_ROW: i32 = 2;

pub(in crate::assembly_view) fn draw_tile(
    geom: &mut ChunkGeometry,
    drive: ResidentialDrive,
    point: Point,
    origin: Point,
    lod: Lod,
    seed: u64,
) {
    let (across, along) = drive.local(point);
    let [dx, dz] = drive.bay.forward;
    let forward = Vec3::new(dx as f32, 0.0, dz as f32);
    let right = Vec3::new(forward.z, 0.0, -forward.x);
    let base = ground(point) - ground(origin) + Vec3::Y * PAVEMENT_HEIGHT;
    let crossing = along < FIRST_YARD_ROW;
    let (surface, tint) = match (crossing, drive.finish) {
        (true, _) => (Surface::Concrete, [0.72, 0.69, 0.62]),
        (false, ResidentialDriveFinish::Concrete) => (Surface::Concrete, [0.68, 0.65, 0.59]),
        (false, ResidentialDriveFinish::Aggregate) => (Surface::Gravel, [0.63, 0.55, 0.46]),
    };
    let age = unit(visual_sample(seed ^ 0x7fe8_523c, drive.bay.center));
    let surface_batch = if geom.habitat_trees {
        geom.ground_surfaces.with(surface)
    } else {
        &mut geom.ground
    };
    surface_batch.horizontal(base, Vec2::ONE, color(tint, 0.96 + 0.08 * age));

    if surface == Surface::Gravel && across != 0 && lod != Lod::Far {
        // The narrow worn track follows the wheels through the aggregate.
        let local_right = Vec2::new(right.x.abs(), right.z.abs());
        surface_batch.horizontal(
            base - right * (across.signum() as f32 * 0.20) + Vec3::Y * 0.002,
            Vec2::ONE - local_right * 0.71,
            color(tint, 0.86 + 0.07 * age),
        );
    }

    let edge = color(tint, 0.85);
    if along == STREET_ROW {
        edge_face(&mut geom.decor, base, -forward, edge);
    }
    if !crossing {
        if across != 0 {
            edge_face(&mut geom.decor, base, right * across.signum() as f32, edge);
        }
        if along == LAST_YARD_ROW {
            edge_face(&mut geom.decor, base, forward, edge);
        }
    }

    if lod != Lod::Far && (along == FIRST_YARD_ROW || (surface == Surface::Concrete && along == 0))
    {
        let width = if lod == Lod::Near { 0.025 } else { 0.034 };
        let size = Vec2::ONE - Vec2::new(forward.x.abs(), forward.z.abs()) * (1.0 - width);
        geom.decor.horizontal(
            base - forward * (0.5 - width * 0.5) + Vec3::Y * 0.004,
            size,
            color([0.39, 0.36, 0.31], 1.0),
        );
    }
}

fn edge_face(batch: &mut Batch, base: Vec3, outward: Vec3, tint: Tint) {
    let center = base + outward * 0.5;
    let half = Vec3::new(outward.z, 0.0, -outward.x) * 0.5;
    let bottom = center - Vec3::Y * PAVEMENT_HEIGHT;
    batch.face(
        [bottom - half, bottom + half, center + half, center - half],
        tint,
    );
}
