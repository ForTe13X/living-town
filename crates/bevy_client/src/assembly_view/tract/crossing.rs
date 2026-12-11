//! Chunk-owned road paint and flush ramps for signed crossings.

use bevy::prelude::*;

use super::{Batch, Grounds, Lod, PAVEMENT_HEIGHT, Point, color, tone, unit, visual_sample};

const PAINT_HEIGHT: f32 = 0.007;
const LANDING_EDGE: f32 = -0.36;

#[derive(Clone, Copy)]
struct Frame {
    base: Vec3,
    right: Vec3,
    forward: Vec3,
}

impl Frame {
    fn new(base: Vec3, [dx, dz]: [i32; 2]) -> Self {
        Self {
            base,
            right: Vec3::new(dz as f32, 0.0, -dx as f32),
            forward: Vec3::new(dx as f32, 0.0, dz as f32),
        }
    }

    fn at(self, u: f32, y: f32, v: f32) -> Vec3 {
        self.base + self.right * u + self.forward * v + Vec3::Y * y
    }

    fn ramp_face(self, [u0, u1]: [f32; 2], [v0, v1]: [f32; 2], lift: f32) -> [Vec3; 4] {
        let at = |u, v| self.at(u, ramp_height(v) + lift, v);
        [at(u0, v0), at(u0, v1), at(u1, v1), at(u1, v0)]
    }
}

pub(super) fn stripes(
    batch: &mut Batch,
    base: Vec3,
    point: Point,
    heading: [i32; 2],
    [first, last]: [bool; 2],
    seed: u64,
) {
    let frame = Frame::new(base, heading);
    let [dx, dz] = heading;
    let end = Point::new(point.x + dx, point.y + dz);
    let limits = [
        if first { -0.395 } else { -0.5 },
        if last { 0.395 } else { 0.5 },
    ];
    for (stripe, center) in [(0, -0.237), (1, 0.237)] {
        let key = |p| visual_sample(seed ^ 0x9e29_4f51_de80_c17d, p).rotate_left(stripe * 13);
        // Key both edges to signed grid positions to keep paint continuous across chunks.
        let [near, far] = [point, end].map(|p| {
            let sample = key(p);
            let middle = center + 0.027 * (unit(sample) - 0.5);
            let half_width = 0.134 + 0.024 * unit(sample.rotate_left(17));
            let wear = 0.78 + 0.22 * unit(sample.rotate_left(35));
            Vec3::new(middle - half_width, middle + half_width, wear)
        });
        let mut paint = |lo: f32, hi: f32| {
            let a = near.lerp(far, lo + 0.5);
            let b = near.lerp(far, hi + 0.5);
            let a_tint = color([0.78, 0.767, 0.716], a.z);
            let b_tint = color([0.78, 0.767, 0.716], b.z);
            batch.face_colors(
                [
                    frame.at(a.x, PAINT_HEIGHT, lo),
                    frame.at(b.x, PAINT_HEIGHT, hi),
                    frame.at(b.y, PAINT_HEIGHT, hi),
                    frame.at(a.y, PAINT_HEIGHT, lo),
                ],
                [a_tint, b_tint, b_tint, a_tint],
            );
        };
        let sample = key(point).rotate_left(46);
        if sample.is_multiple_of(6) {
            let chip = 0.52 * (unit(sample.rotate_left(19)) - 0.5);
            paint(limits[0], chip - 0.017);
            paint(chip + 0.017, limits[1]);
        } else {
            paint(limits[0], limits[1]);
        }
    }
}

pub(super) fn civic_bars(
    batch: &mut Batch,
    base: Vec3,
    heading: [i32; 2],
    [near_curb, far_curb]: [bool; 2],
) {
    let frame = Frame::new(base, heading);
    let [near, far] = [
        if near_curb { -0.12 } else { -0.23 },
        if far_curb { 0.12 } else { 0.23 },
    ];
    batch.face(
        [
            frame.at(-0.5, PAINT_HEIGHT, near),
            frame.at(-0.5, PAINT_HEIGHT, far),
            frame.at(0.5, PAINT_HEIGHT, far),
            frame.at(0.5, PAINT_HEIGHT, near),
        ],
        color([0.79, 0.77, 0.71], 0.95),
    );
}

fn ramp_height(v: f32) -> f32 {
    if v <= LANDING_EDGE {
        PAVEMENT_HEIGHT
    } else {
        PAVEMENT_HEIGHT * ((0.5 - v) / (0.5 - LANDING_EDGE))
    }
}

pub(super) fn ramp(
    terrain: &mut Batch,
    decor: &mut Batch,
    base: Vec3,
    toward_road: [i32; 2],
    side_grade: [Option<f32>; 2],
    skin: &Grounds,
    lod: Lod,
) {
    let frame = Frame::new(base, toward_road);
    for span @ [v0, v1] in [[-0.5, LANDING_EDGE], [LANDING_EDGE, 0.5]] {
        terrain.face(
            frame.ramp_face([-0.5, 0.5], span, 0.0),
            tone(skin.walk, 1.06),
        );
        for (u, grade) in [-0.5, 0.5].into_iter().zip(side_grade) {
            let Some(grade) = grade else { continue };
            let [start, end] = span.map(ramp_height);
            if start == grade && end == grade {
                continue;
            }
            let mut wall = [
                frame.at(u, start, v0),
                frame.at(u, end, v1),
                frame.at(u, grade, v1),
                frame.at(u, grade, v0),
            ];
            if end == grade {
                wall.rotate_left(2);
            }
            if u < 0.0 {
                wall.reverse();
            }
            terrain.face(wall, skin.curb);
        }
    }

    // A muted tactile insert sits on the slope just before the asphalt lip.
    decor.face(
        frame.ramp_face([-0.47, 0.47], [0.06, 0.40], 0.003),
        color([0.64, 0.53, 0.31], 1.0),
    );
    if lod == Lod::Near {
        for row in 0..3 {
            let v = 0.115 + row as f32 * 0.112;
            for column in -3..=3 {
                let u = column as f32 * 0.124;
                decor.face(
                    frame.ramp_face([u - 0.022, u + 0.022], [v - 0.022, v + 0.022], 0.007),
                    color([0.72, 0.61, 0.38], 1.0),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene_kit::Kit;

    const DIRECTIONS: [[i32; 2]; 4] = [[-1, 0], [0, -1], [0, 1], [1, 0]];

    #[test]
    fn civic_crossing_bars_meet_across_both_lanes() {
        for heading in DIRECTIONS {
            let frame = Frame::new(Vec3::ZERO, heading);
            let mut first = Batch::default();
            let mut second = Batch::default();
            civic_bars(&mut first, Vec3::ZERO, heading, [true, false]);
            civic_bars(&mut second, frame.right, heading, [true, false]);
            let side = |batch: &Batch| {
                batch
                    .positions
                    .iter()
                    .copied()
                    .map(Vec3::from_array)
                    .filter(|point| point.dot(frame.right) == 0.5)
                    .map(|point| (point.dot(frame.forward).to_bits(), point.y.to_bits()))
                    .collect::<std::collections::BTreeSet<_>>()
            };
            assert_eq!(side(&first).len(), 2);
            assert_eq!(side(&first), side(&second));
            assert!(
                first
                    .normals
                    .iter()
                    .chain(&second.normals)
                    .all(|n| n[1] > 0.99)
            );
        }
    }

    #[test]
    fn signed_mouth_lands_flush_and_retains_only_its_outer_edge() {
        let skin = Grounds::new(&Kit::default());
        for toward_road in DIRECTIONS {
            let frame = Frame::new(Vec3::ZERO, toward_road);
            let mut terrain = Batch::default();
            let mut decor = Batch::default();
            ramp(
                &mut terrain,
                &mut decor,
                frame.base,
                toward_road,
                [Some(PAVEMENT_HEIGHT), None],
                &skin,
                Lod::Near,
            );
            assert_eq!(terrain.positions.len(), 12);
            assert_eq!(decor.positions.len(), 4 * 22);
            for (index, vertex) in terrain.positions[..8].iter().enumerate() {
                let p = Vec3::from_array(*vertex);
                let forward = p.dot(frame.forward);
                assert_eq!(p.y, ramp_height(forward));
                let normal = Vec3::from_array(terrain.normals[index]);
                assert!(normal.y > 0.99);
                if forward == 0.5 {
                    assert_eq!(p.y, 0.0);
                    assert!(normal.dot(frame.forward) > 0.07);
                }
            }
            for index in 8..12 {
                let p = Vec3::from_array(terrain.positions[index]);
                assert_eq!(p.dot(frame.right), -0.5);
                assert_eq!(Vec3::from_array(terrain.normals[index]), frame.right);
            }
            for &vertex in &decor.positions {
                let p = Vec3::from_array(vertex);
                assert!(p.dot(frame.right).abs() < 0.5);
                assert!(p.y > ramp_height(p.dot(frame.forward)));
            }

            let mut exposed = Batch::default();
            ramp(
                &mut exposed,
                &mut Batch::default(),
                frame.base,
                toward_road,
                [None, Some(0.0)],
                &skin,
                Lod::Near,
            );
            assert_eq!(exposed.positions.len(), 16);
            for normal in exposed.normals[4..8].iter().chain(&exposed.normals[12..16]) {
                assert!(Vec3::from_array(*normal).dot(frame.right) > 0.9999);
            }
        }
    }

    #[test]
    fn crossing_paint_shares_vertices_at_signed_chunk_seams() {
        for heading @ [dx, dz] in DIRECTIONS {
            let before = Point::new(if dx > 0 { -1 } else { 0 }, if dz > 0 { -1 } else { 0 });
            let after = Point::new(before.x + dx, before.y + dz);
            assert_ne!(before.chunk(), after.chunk());
            let boundary = |p: Point, edge| {
                let chunk = p.chunk().origin();
                let base = Vec3::new((p.x - chunk.x) as f32, 0.0, (p.y - chunk.y) as f32);
                let frame = Frame::new(base, heading);
                let mut batch = Batch::default();
                stripes(&mut batch, base, p, heading, [false; 2], 42);
                assert!(batch.normals.iter().all(|normal| normal[1] > 0.9999));
                let mut vertices: Vec<_> = batch
                    .positions
                    .iter()
                    .zip(batch.colors)
                    .filter_map(|(&position, tint)| {
                        let d = Vec3::from_array(position) - base;
                        (d.dot(frame.forward) == edge).then_some((d.dot(frame.right), tint))
                    })
                    .collect();
                vertices.sort_by(|a, b| a.0.total_cmp(&b.0));
                vertices
            };
            let entry = boundary(before, 0.5);
            let exit = boundary(after, -0.5);
            assert_eq!(entry.len(), 4);
            assert_eq!(entry, exit);
        }
    }
}
