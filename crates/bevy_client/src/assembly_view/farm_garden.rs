//! Low cultivated beds and the mulch walks of a signed farm garden.

use super::{Batch, ChunkGeometry, FRAC_PI_2, Lod, Surface, Tint, color, unit};
use bevy::prelude::*;
use std::f32::consts::TAU;
use worldgen::regional::{FarmGardenCell, FarmGardenCrop};

#[path = "farm_garden/planting.rs"]
mod planting;

const BED_HEIGHT: f32 = 0.106;
const BED_WIDTH: f32 = 0.40;
const MULCH_HEIGHT: f32 = 0.004;

pub(super) fn draw(
    geometry: &mut ChunkGeometry,
    center: Vec3,
    cell: FarmGardenCell,
    seed: u64,
    lod: Lod,
) {
    let cultivated = cell.crop.is_some();
    let surface = if cultivated {
        Surface::FieldLoam
    } else {
        Surface::GardenMulch
    };
    let ground = if geometry.habitat_trees {
        geometry.ground_surfaces.with(surface)
    } else {
        &mut geometry.ground
    };
    let frame = Frame {
        center,
        bearing: cell.bearing,
    };
    let tint = if cultivated {
        color([0.62, 0.56, 0.48], 1.0)
    } else {
        color([0.83, 0.75, 0.62], 1.0)
    };
    ground.horizontal(center + Vec3::Y * MULCH_HEIGHT, Vec2::ONE, tint);
    if let Some(crop) = cell.crop {
        bed(ground, frame, cell);
        if lod != Lod::Far {
            if let Some(growth) = cell.growth {
                planting::draw(&mut geometry.decor, frame, crop, growth, seed, lod);
            } else {
                plant(&mut geometry.decor, frame, crop, seed, lod);
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Frame {
    center: Vec3,
    bearing: u8,
}

impl Frame {
    fn at(self, x: f32, y: f32, z: f32) -> Vec3 {
        let (x, z) = match self.bearing {
            0 => (x, z),
            1 => (-z, x),
            2 => (-x, -z),
            _ => (z, -x),
        };
        self.center + Vec3::new(x, y, z)
    }
}

fn bed(batch: &mut Batch, frame: Frame, cell: FarmGardenCell) {
    let start = if cell.column == 1 { -0.45 } else { -0.5 };
    let end = if cell.column == cell.width - 2 {
        0.45
    } else {
        0.5
    };
    let profile = [
        (-BED_WIDTH, 0.013, 0.88),
        (-0.29, BED_HEIGHT, 1.0),
        (0.29, BED_HEIGHT, 1.03),
        (BED_WIDTH, 0.013, 0.89),
    ];
    for profile in profile.windows(2) {
        let [(near, near_y, near_tint), (far, far_y, far_tint)] = [profile[0], profile[1]];
        let tint = |strength| color([0.53, 0.43, 0.35], strength);
        batch.face_colors(
            [
                frame.at(start, near_y, near),
                frame.at(start, far_y, far),
                frame.at(end, far_y, far),
                frame.at(end, near_y, near),
            ],
            [
                tint(near_tint),
                tint(far_tint),
                tint(far_tint),
                tint(near_tint),
            ],
        );
        // End caps stop at the raised soil and leave the transverse approach clear.
        if cell.column == 1 {
            batch.face(
                [
                    frame.at(start, MULCH_HEIGHT, near),
                    frame.at(start, MULCH_HEIGHT, far),
                    frame.at(start, far_y, far),
                    frame.at(start, near_y, near),
                ],
                tint(0.76),
            );
        }
        if cell.column == cell.width - 2 {
            batch.face(
                [
                    frame.at(end, MULCH_HEIGHT, far),
                    frame.at(end, MULCH_HEIGHT, near),
                    frame.at(end, near_y, near),
                    frame.at(end, far_y, far),
                ],
                tint(0.80),
            );
        }
    }
}

fn plant(batch: &mut Batch, frame: Frame, crop: FarmGardenCrop, seed: u64, lod: Lod) {
    let phase = unit(seed) * TAU + FRAC_PI_2 * f32::from(frame.bearing);
    let bright = 0.85 + 0.22 * unit(seed >> 8);
    match crop {
        FarmGardenCrop::Cabbage => {
            let base = frame.at(0.0, BED_HEIGHT, (unit(seed >> 16) - 0.5) * 0.09);
            let layers = [
                (0.32, 0.107, 0.076, [0.29, 0.47, 0.34]),
                (0.23, 0.075, 0.142, [0.44, 0.61, 0.41]),
                (0.11, 0.060, 0.164, [0.57, 0.69, 0.46]),
            ];
            let count = if lod == Lod::Near { 7 } else { 4 };
            for (layer, (reach, width, lift, green)) in layers.into_iter().enumerate() {
                for leaf in 0..count {
                    let angle = phase + leaf as f32 * TAU / count as f32 + 0.51 * layer as f32;
                    frond(
                        batch,
                        base,
                        angle,
                        Vec3::new(reach, lift, width),
                        color(green, bright),
                    );
                }
            }
        }
        FarmGardenCrop::Chard => {
            for (clump, x) in [-0.21, 0.21].into_iter().enumerate() {
                let base = frame.at(x, BED_HEIGHT, (clump as f32 - 0.5) * 0.17);
                let stalk = color([0.60, 0.26, 0.26], 1.0);
                let count = if lod == Lod::Near { 5 } else { 3 };
                for leaf in 0..count {
                    let angle = phase + leaf as f32 * TAU / count as f32 + clump as f32;
                    let d = Vec3::new(angle.cos(), 0.0, angle.sin());
                    let join = base + d * 0.074 + Vec3::Y * (0.16 + 0.024 * (leaf % 3) as f32);
                    stake(batch, base, join, 0.018, stalk);
                    frond(
                        batch,
                        join,
                        angle,
                        Vec3::new(0.115, 0.095, 0.055),
                        color([0.24, 0.44, 0.29], bright),
                    );
                }
            }
        }
        FarmGardenCrop::Beans | FarmGardenCrop::Tomato => {
            for side in [-1.0, 1.0] {
                let pole = color([0.67, 0.54, 0.37], bright);
                let foot = frame.at(-0.01, BED_HEIGHT, side * 0.25);
                let tip = frame.at(0.09, 0.805, -side * 0.062);
                stake(batch, foot, tip, 0.034, pole);
                let count = if lod == Lod::Near { 5 } else { 3 };
                for i in 0..count {
                    let fraction = 0.23 + 0.63 * i as f32 / (count - 1) as f32;
                    let vine = foot.lerp(tip, fraction);
                    let angle = phase + i as f32 * 2.40 + side * 1.41;
                    frond(
                        batch,
                        vine,
                        angle,
                        Vec3::new(0.16, 0.084, 0.073),
                        color([0.31, 0.49, 0.23], bright),
                    );
                    if lod == Lod::Near {
                        frond(
                            batch,
                            vine,
                            angle + 1.24,
                            Vec3::new(0.12, 0.092, 0.054),
                            color([0.39, 0.56, 0.26], bright),
                        );
                    }
                }
            }
        }
    }
}

fn stake(batch: &mut Batch, base: Vec3, top: Vec3, width: f32, tint: Tint) {
    let axis = top - base;
    batch.oriented_box(
        base.midpoint(top),
        Vec3::new(width, axis.length(), width),
        Quat::from_rotation_arc(Vec3::Y, axis.normalize()),
        tint,
    );
}

fn frond(batch: &mut Batch, base: Vec3, angle: f32, size: Vec3, shade: Tint) {
    let (sin, cos) = angle.sin_cos();
    let d = Vec3::new(cos, 0.0, sin);
    let across = Vec3::new(-sin, 0.0, cos);
    let waist = base + d * size.x * 0.54 + Vec3::Y * size.y * 0.57;
    let ridge = waist + Vec3::Y * size.z * 0.32;
    let tip = base + d * size.x + Vec3::Y * size.y;
    let left = waist + across * size.z;
    let right = waist - across * size.z;
    let light = [shade[0] * 1.14, shade[1] * 1.14, shade[2] * 1.14, 1.0];
    batch.face_colors([base, left, tip, ridge], [shade, shade, light, light]);
    batch.face_colors([base, ridge, tip, right], [shade, light, light, shade]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::Point;

    #[test]
    fn farm_garden_geometry_keeps_the_approaches_clear_on_every_bearing() {
        for bearing in 0..4 {
            for (i, crop) in [
                FarmGardenCrop::Cabbage,
                FarmGardenCrop::Chard,
                FarmGardenCrop::Beans,
            ]
            .into_iter()
            .enumerate()
            {
                for lod in [Lod::Near, Lod::Mid, Lod::Far] {
                    let mut geometry = ChunkGeometry::default();
                    let mut cell = FarmGardenCell {
                        farm: Point::new(-14, -25),
                        column: 1,
                        row: 0,
                        width: 7,
                        bearing,
                        crop: Some(crop),
                        growth: None,
                    };
                    draw(&mut geometry, Vec3::ZERO, cell, i as u64 * 91, lod);
                    assert_eq!(geometry.decor.positions.is_empty(), lod == Lod::Far);
                    for p in &geometry.decor.positions {
                        assert!(p[0].abs() <= 0.5 && p[2].abs() <= 0.5);
                        assert!(p[1] >= BED_HEIGHT - 0.02 && p[1] < 0.91);
                    }
                    assert!(geometry.ground.positions.iter().any(|p| p[1] == BED_HEIGHT));

                    let mut geometry = ChunkGeometry::default();
                    cell.row = 1;
                    cell.crop = None;
                    draw(&mut geometry, Vec3::ZERO, cell, 0, lod);
                    assert!(geometry.decor.positions.is_empty());
                    assert_eq!(geometry.ground.positions.len(), 4);
                    assert!(
                        geometry
                            .ground
                            .positions
                            .iter()
                            .all(|p| p[1] == MULCH_HEIGHT)
                    );
                }
            }
        }
    }
}
