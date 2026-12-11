//! The fitted court palette uses broad low leaves and taller flowering accents.

use super::{Batch, Lod, ParkPlant, ParkPlantKind, Quat, Vec2, Vec3, civic, color, unit};
use std::f32::consts::TAU;

const GOLDEN_ANGLE: f32 = 2.399_963;
const LEAF: [f32; 3] = [0.33, 0.50, 0.28];

pub(in crate::assembly_view) fn draw(
    batch: &mut Batch,
    base: Vec3,
    plant: &ParkPlant,
    lod: Lod,
    key: u64,
) {
    use ParkPlantKind::{Birch, Elm, Flowers, GroundCover, Oak, Shrub};

    let radius = f32::from(plant.radius_dm) * 0.1;
    let height = f32::from(plant.height_dm) * 0.1;
    let yaw = f32::from(plant.yaw) * TAU / 256.0;
    let crown = match plant.kind {
        Shrub => {
            civic::shrub(batch, base, plant, color([0.30, 0.43, 0.24], 1.0), lod, key);
            height * 0.32
        }
        Flowers => height * 0.43,
        GroundCover => height,
        Oak | Birch | Elm => return,
    };
    let blades = match lod {
        Lod::Near => 12,
        Lod::Mid => 8,
        Lod::Far => 5,
    };
    let greens = match plant.variant % 3 {
        0 => LEAF,
        1 => [0.37, 0.49, 0.31],
        _ => [0.29, 0.46, 0.29],
    };

    for blade in 0..blades {
        let forward = axis(yaw + blade as f32 * GOLDEN_ANGLE);
        let salt = key.rotate_right(blade * 5);
        // The inner growth stands upright while outer leaves shield the soil.
        let (spread, rise, width) = if blade % 3 == 0 {
            (0.53, 0.93, 0.14)
        } else {
            (0.91, 0.47, 0.21)
        };
        let reach = radius * spread * (0.84 + 0.16 * unit(salt));
        let rise = crown * rise * (0.80 + 0.20 * unit(salt >> 8));
        let root = base + forward * radius * 0.05;
        let shoulder = base + forward * (reach * 0.56) + Vec3::Y * (rise * 0.72);
        let tip = base + forward * reach + Vec3::Y * rise;
        let side = Vec3::Y.cross(forward) * radius * width;
        let light = 0.82 + 0.32 * unit(salt >> 16);
        leaf(
            batch,
            [root, shoulder, tip],
            side,
            rise * 0.13,
            greens,
            light,
        );
    }

    if plant.kind != Flowers {
        return;
    }
    let petals = match plant.variant % 3 {
        0 => [0.92, 0.78, 0.40],
        1 => [0.91, 0.88, 0.74],
        _ => [0.76, 0.65, 0.78],
    };
    let stems = match lod {
        Lod::Near => 4,
        Lod::Mid => 3,
        Lod::Far => 2,
    };
    for stem in 0..stems {
        let angle = yaw + 0.24 + stem as f32 * GOLDEN_ANGLE;
        let forward = axis(angle);
        let reach = radius * (0.30 + 0.087 * stem as f32);
        let top = base + forward * reach + Vec3::Y * height * (0.94 - 0.088 * stem as f32);
        let foot = base + forward * radius * 0.04 + Vec3::Y * height * 0.075;
        let stalk = top - foot;
        let turn = Quat::from_rotation_arc(Vec3::Y, stalk.normalize());
        batch.oriented_box(
            foot.lerp(top, 0.5),
            Vec3::new(radius * 0.041, stalk.length(), radius * 0.041),
            turn,
            color(greens, 0.79),
        );
        flower(batch, top, angle, radius, height, petals, lod);
    }
}

fn axis(angle: f32) -> Vec3 {
    Vec3::new(angle.cos(), 0.0, angle.sin())
}

fn leaf(
    batch: &mut Batch,
    [root, shoulder, tip]: [Vec3; 3],
    side: Vec3,
    fold: f32,
    rgb: [f32; 3],
    light: f32,
) {
    let ridge = shoulder + Vec3::Y * fold;
    batch.face(
        [root, shoulder - side, tip, ridge],
        color(rgb, light * 0.90),
    );
    batch.face(
        [root, ridge, tip, shoulder + side],
        color(rgb, light * 1.08),
    );
}

fn flower(
    batch: &mut Batch,
    top: Vec3,
    angle: f32,
    radius: f32,
    height: f32,
    petals: [f32; 3],
    lod: Lod,
) {
    let (petal_count, width) = if lod == Lod::Far {
        (4, 0.115)
    } else {
        (6, 0.078)
    };
    let center = top + Vec3::Y * height * 0.04;
    let hub = center - Vec3::Y * height * 0.02;
    for i in 0..petal_count {
        let forward = axis(angle + i as f32 * TAU / petal_count as f32);
        let side = Vec3::Y.cross(forward) * radius * width;
        let start = hub + forward * radius * 0.04;
        let shoulder = start + forward * radius * 0.13;
        let tip = start + forward * radius * 0.19 - Vec3::Y * height * 0.02;
        leaf(
            batch,
            [start, shoulder, tip],
            side,
            height * 0.014,
            petals,
            if i % 2 == 0 { 0.98 } else { 1.10 },
        );
    }
    batch.horizontal(
        center,
        Vec2::splat(radius * 0.13),
        color([0.69, 0.50, 0.24], 1.11),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembly_view::Point;

    #[test]
    fn plant_geometry_fits_the_same_signed_envelope_at_all_distances() {
        for kind in [
            ParkPlantKind::Shrub,
            ParkPlantKind::Flowers,
            ParkPlantKind::GroundCover,
        ] {
            for lod in [Lod::Near, Lod::Mid, Lod::Far] {
                for (radius_dm, height_dm) in [(2, 2), (3, 7)] {
                    for (variant, yaw) in [(0, 0), (1, 64), (2, 255)] {
                        let plant = ParkPlant {
                            at: Point::new(-97, 48),
                            kind,
                            variant,
                            yaw,
                            radius_dm,
                            height_dm,
                        };
                        let mut batch = Batch::default();
                        draw(&mut batch, Vec3::ZERO, &plant, lod, 0x37d8_566a_bc09_ef21);
                        assert!(!batch.indices.is_empty());
                        let radius = f32::from(radius_dm) * 0.1 + 0.0001;
                        let height = f32::from(height_dm) * 0.1 + 0.0001;
                        for [x, y, z] in batch.positions {
                            assert!(x * x + z * z < radius * radius);
                            assert!((-0.0001..height).contains(&y));
                        }
                    }
                }
            }
        }
    }
}
