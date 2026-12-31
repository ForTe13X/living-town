//! Low street planting drawn in one coloured batch per owning chunk.

use super::super::{Batch, Tint, color};
use super::{ChunkCoord, Mesh, Point, TAU, Vec3, ground};
use crate::scene_kit::FixtureTier;
use worldgen::regional::{HighStreetCover, HighStreetPlant, HighStreetPlantKind};

const TURN: f32 = 2.399_963;

pub(crate) fn mesh(
    cover: &HighStreetCover,
    coord: ChunkCoord,
    tier: FixtureTier,
    managed: impl Fn(Point) -> bool,
    terrain_height: impl Fn(f32, f32) -> f32,
) -> Option<Mesh> {
    let origin = ground(coord.origin());
    let mut batch = Batch::default();
    let mut wind = Vec::new();
    for plant in cover.plants.iter().filter(|plant| !managed(plant.at)) {
        let [east, south] = plant.offset_cm.map(|cm| f32::from(cm) * 0.01);
        let mut root = ground(plant.at) - origin + Vec3::new(east, 0.0, south);
        root.y = terrain_height(root.x, root.z);
        let start = batch.positions.len();
        add_plant(&mut batch, plant, root, tier);
        let h_denom = (f32::from(plant.height_dm) * 0.1).max(0.2);
        for pos in &batch.positions[start..] {
            // The wind shader uses metres above the actual root for snow
            // burial and range fading. Elevation must never change flex.
            let rise = (pos[1] - root.y).max(0.0);
            wind.push([(rise / h_denom).min(1.0), rise]);
        }
    }
    if batch.indices.is_empty() {
        return None;
    }
    Some(
        batch
            .into_mesh()
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, wind),
    )
}

struct Plant<'a> {
    faces: &'a mut Batch,
    base: Vec3,
    scale: Vec3,
    detailed: bool,
}

impl Plant<'_> {
    fn triangle(&mut self, corners: [Vec3; 3], tint: Tint) {
        let world_corners = corners.map(|p| self.base + p * self.scale);
        let face_normal = (world_corners[1] - world_corners[0])
            .cross(world_corners[2] - world_corners[0])
            .normalize_or_zero();
        let i = self.faces.positions.len() as u32;
        for (local, world_p) in corners.into_iter().zip(world_corners) {
            let height_t = local.y.clamp(0.0, 1.0);
            let normal = Vec3::Y
                .lerp(face_normal, height_t * 0.55)
                .normalize_or(Vec3::Y);
            let ao = 0.78 + 0.34 * (local.y / 0.28).clamp(0.0, 1.0);
            self.faces.positions.push(world_p.to_array());
            self.faces.normals.push(normal.to_array());
            self.faces.colors.push([
                (tint[0] * ao).min(1.0),
                (tint[1] * ao * 1.05).min(1.0),
                (tint[2] * ao).min(1.0),
                tint[3],
            ]);
        }
        self.faces.indices.extend([i, i + 1, i + 2]);
    }

    fn leaf(&mut self, root: Vec3, middle: Vec3, tip: Vec3, side: Vec3, tint: [f32; 3]) {
        let left = middle - side;
        let right = middle + side;
        if self.detailed {
            let fold = middle + Vec3::Y * (0.03 * (1.0 - middle.y));
            let lower_left = root.lerp(left, 0.58).lerp(middle, 0.18);
            let lower_right = root.lerp(right, 0.58).lerp(middle, 0.18);
            self.triangle([root, lower_left, fold], color(tint, 0.54));
            self.triangle([lower_left, left, fold], color(tint, 0.75));
            self.triangle([left, tip, fold], color(tint, 0.96));
            self.triangle([root, fold, lower_right], color(tint, 0.69));
            self.triangle([lower_right, fold, right], color(tint, 0.87));
            self.triangle([fold, tip, right], color(tint, 1.12));
        } else {
            self.triangle([root, left, right], color(tint, 0.86));
            self.triangle([left, tip, right], color(tint, 1.06));
        }
    }
}

fn add_plant(batch: &mut Batch, signed: &HighStreetPlant, base: Vec3, tier: FixtureTier) {
    use HighStreetPlantKind::{Flowers, Forbs, Grass};

    let radius = f32::from(signed.radius_dm) * 0.1;
    let height = f32::from(signed.height_dm) * 0.1;
    let yaw = f32::from(signed.yaw) * TAU / 256.0;
    let mut plant = Plant {
        faces: batch,
        base,
        scale: Vec3::new(radius, height, radius),
        detailed: tier == FixtureTier::Detailed,
    };
    let palette = match (signed.kind, plant.detailed) {
        (Grass, true) => [[0.48, 0.64, 0.35], [0.57, 0.72, 0.39], [0.68, 0.75, 0.44]],
        (Forbs, true) => [[0.44, 0.62, 0.36], [0.53, 0.69, 0.40], [0.63, 0.72, 0.44]],
        (Grass, false) => [[0.52, 0.67, 0.38], [0.60, 0.74, 0.42], [0.68, 0.76, 0.45]],
        (Forbs, false) => [[0.46, 0.65, 0.40], [0.54, 0.71, 0.44], [0.61, 0.73, 0.46]],
        (Flowers, _) => [[0.48, 0.65, 0.40], [0.55, 0.70, 0.43], [0.61, 0.73, 0.46]],
    };
    for blade in 0..7 {
        let forward = axis(yaw + blade as f32 * TURN);
        let key = signed.variant.rotate_left(blade);
        let variation = f32::from(key % 11) * 0.01;
        let (reach, rise, width) = match signed.kind {
            Grass => (0.69 + variation, 0.71 + variation, 0.13),
            Forbs => (0.90 - variation, 0.54 + variation, 0.29),
            Flowers => (0.74 + variation, 0.42 + variation, 0.24),
        };
        let side = Vec3::Y.cross(forward) * width;
        let root = forward * 0.04;
        let middle = forward * (reach * 0.54) + Vec3::Y * (rise * 0.48);
        let rise = if blade == 0 && signed.kind != Flowers {
            1.0
        } else {
            rise
        };
        let tip = forward * reach + Vec3::Y * rise;
        plant.leaf(root, middle, tip, side, palette[usize::from(key % 3)]);
    }
    if plant.detailed && signed.kind != Flowers {
        let width = if signed.kind == Grass { 0.06 } else { 0.18 };
        // Fill the shorter growth inside the outer leaves with a rotated layer.
        for blade in 0..3 {
            let key = signed.variant.rotate_right(blade + 3);
            let forward = axis(yaw + 0.82 + blade as f32 * TURN);
            let side = Vec3::Y.cross(forward) * width;
            let reach = 0.33 + f32::from(key % 9) * 0.015;
            let rise = 0.24 + f32::from(key % 7) * 0.032;
            let root = forward * 0.08;
            let middle = forward * (reach * 0.55) + Vec3::Y * (rise * 0.66);
            let tip = forward * reach + Vec3::Y * rise;
            plant.leaf(root, middle, tip, side, palette[usize::from(key % 3)]);
        }
    }
    if signed.kind == Flowers {
        let petals = match signed.variant % 3 {
            0 => [0.91, 0.76, 0.34],
            1 => [0.87, 0.84, 0.66],
            _ => [0.79, 0.64, 0.74],
        };
        for stem in 0..3 {
            let angle = yaw + stem as f32 * TAU / 3.0;
            let direction = axis(angle);
            let side = Vec3::Y.cross(direction);
            let head = direction * (0.30 + 0.055 * stem as f32);
            let end = head + Vec3::Y * (1.0 - 0.095 * stem as f32);
            plant.leaf(direction * 0.045, end * 0.50, end, side * 0.034, palette[0]);
            blossom(&mut plant, end, angle, petals);
        }
    }
}

fn axis(angle: f32) -> Vec3 {
    Vec3::new(angle.cos(), 0.0, angle.sin())
}

fn blossom(plant: &mut Plant, top: Vec3, angle: f32, petals: [f32; 3]) {
    let hub = top - Vec3::Y * 0.025;
    let ring = |i| axis(angle + i as f32 * TAU / 6.0);
    for i in 0..6 {
        let a = ring(i);
        let b = ring((i + 1) % 6);
        let edge_a = hub + a * 0.216;
        let edge_b = hub + b * 0.216;
        if plant.detailed {
            let center_a = hub + a * 0.077;
            let center_b = hub + b * 0.077;
            plant.triangle([top, center_b, center_a], color([0.74, 0.55, 0.21], 0.98));
            plant.triangle([center_a, center_b, edge_a], color(petals, 0.91));
            plant.triangle([edge_a, center_b, edge_b], color(petals, 1.09));
        } else {
            plant.triangle(
                [top, edge_b, edge_a],
                color(petals, if i % 2 == 0 { 1.0 } else { 0.91 }),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    #[test]
    fn street_plants_follow_subtile_relief_without_changing_wind_or_burial_depth() {
        let at = Point::new(-29, 17);
        let coord = at.chunk();
        let base = ground(at) - ground(coord.origin()) + Vec3::new(0.31, 0.0, -0.24);
        let mut cover = HighStreetCover::default();
        for kind in [
            HighStreetPlantKind::Grass,
            HighStreetPlantKind::Forbs,
            HighStreetPlantKind::Flowers,
        ] {
            cover.plants.push(HighStreetPlant {
                at,
                owner: at,
                offset_cm: [31, -24],
                kind,
                variant: 61,
                yaw: 12,
                radius_dm: 3,
                height_dm: 5,
            });
        }
        for tier in [FixtureTier::Base, FixtureTier::Detailed] {
            for altitude in [-15., 128.] {
                let slope = |x: f32, z: f32| altitude + 0.3 * x - 0.15 * z;
                let m = mesh(&cover, coord, tier, |_| false, slope).unwrap();
                let Some(VertexAttributeValues::Float32x3(pos)) =
                    m.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    panic!("positions")
                };
                let Some(VertexAttributeValues::Float32x2(wind)) =
                    m.attribute(Mesh::ATTRIBUTE_UV_0)
                else {
                    panic!("blade data")
                };
                let root = slope(base.x, base.z);
                assert_eq!(pos.len(), wind.len());
                assert!(wind.contains(&[0., 0.]));
                assert!(wind.iter().any(|&[bend, rise]| bend > 0.95 && rise > 0.48));
                for (p, &[bend, rise]) in pos.iter().zip(wind) {
                    assert!((p[1] - root - rise).abs() < 0.0001);
                    assert!((bend - (rise / 0.5).min(1.)).abs() < 0.0001);
                }
            }
        }
    }
}
