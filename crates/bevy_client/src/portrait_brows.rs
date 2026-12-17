//! Trace small groups of hairs over each brow. Work in the bind pose
//! once. An attachment follows the same three skin vertices through all
//! expressions, including a raised brow and asymmetric jaw proportions.
use super::super::skin::{arch, forehead};
use super::{Fit, Point};
use bevy::{mesh::morph::MorphAttributes, prelude::*};

#[derive(Clone, Copy)]
pub(super) struct Attachment {
    pub(super) indices: [usize; 3],
    pub(super) weights: Vec3,
}

impl Attachment {
    pub(super) fn offset(self, layer: &[MorphAttributes]) -> Vec3 {
        let [a, b, c] = self.indices.map(|i| layer[i].position);
        a * self.weights.x + b * self.weights.y + c * self.weights.z
    }
}

struct Patch {
    indices: [usize; 3],
    vertices: [Vec3; 3],
}

fn bind_at(tris: &[Patch], xy: Vec2) -> Option<(Attachment, f32)> {
    let mut best = None;
    for tri in tris {
        let [a, b, c] = tri.vertices;
        let p = xy - a.truncate();
        let u = (b - a).truncate();
        let v = (c - a).truncate();
        let d = u.perp_dot(v);
        if d.abs() < 0.0001 {
            continue;
        }
        let s = p.perp_dot(v) / d;
        let t = u.perp_dot(p) / d;
        let weights = Vec3::new(1. - s - t, s, t);
        if weights.min_element() < -0.0001 {
            continue;
        }
        let z = weights.dot(Vec3::new(a.z, b.z, c.z));
        if z.is_finite() && best.as_ref().is_none_or(|&(_, max)| z > max) {
            best = Some((
                Attachment {
                    indices: tri.indices,
                    weights,
                },
                z,
            ));
        }
    }
    best
}

pub(super) fn shape(
    fit: Fit,
    pos: &[[f32; 3]],
    uv: &[[f32; 2]],
    mut indices: impl Iterator<Item = usize>,
    points: &mut Vec<Point>,
    triangles: &mut Vec<u32>,
) {
    let origin = Vec3::new(0., fit.eye.y, fit.eye.z);
    let space = |i: usize| Vec3::from_array(pos[i]) * 1000. - origin;
    let mut patches = Vec::new();
    while let (Some(a), Some(b), Some(c)) = (indices.next(), indices.next(), indices.next()) {
        let ids = [a, b, c];
        if ids.iter().any(|i| *i >= fit.count) {
            return;
        }
        let p = ids.map(space);
        if p.iter()
            .any(|p| p.z > -24. && (7.0..=28.).contains(&p.y) && p.x.abs() < 62.)
        {
            patches.push(Patch {
                indices: ids,
                vertices: ids.map(|i| forehead(Vec2::from_array(uv[i])).extend(space(i).z)),
            });
        }
    }
    if patches.is_empty() {
        return;
    }
    let long = fit.closed > -2.5;
    for side in [-1., 1.] {
        // Project through the UV triangles, not a fixed distance from
        // the eye centre. The painted ridges differ by several mm.
        let ridge = |dx: f32| arch(side * dx);
        for i in 0..64 {
            let hash = (i as u32 + fit.count as u32 + if side > 0. { 137 } else { 0 })
                .wrapping_mul(0x9e3779b9);
            let jitter = ((hash ^ hash.rotate_right(11)) >> 16) as f32 / 65535. - 0.5;
            let noise = ((hash ^ hash.rotate_left(7)) & 255) as f32 / 255.;
            let t = (i as f32 + 0.6 * jitter) / 63.;
            let dx = 15.25 + t * 36.2;
            let run = 1.4 + 2.8 * t + noise;
            let width = (1. - 0.65 * t) * (if long { 0.69 } else { 0.83 });
            let rise = (if long { 4. } else { 5. }) * (1. - 0.7 * t);
            let y = ridge(dx) + jitter * rise * 0.92 - rise * 0.32;
            let dy = rise * (0.56 + 0.52 * noise) + ridge(dx + run) - ridge(dx);
            let direction = Vec2::new(side * run, dy);
            let edge = direction.normalize_or_zero().perp() * width;
            let root = Vec2::new(side * dx, y);
            let shade = 0.27 + 0.27 * noise + 0.23 * t * t * t;
            let pin = |xy: Vec2, lift: f32, tone: f32| -> Option<Point> {
                let (at, z) = bind_at(&patches, xy)?;
                if !(-16.0..32.).contains(&z) {
                    return None;
                }
                let source = at.indices[if at.weights.x >= at.weights.y.max(at.weights.z) {
                    0
                } else if at.weights.y >= at.weights.z {
                    1
                } else {
                    2
                }];
                let [a, b, c] = at.indices.map(space);
                let point = a * at.weights.x + b * at.weights.y + c * at.weights.z;
                let offset = (point + Vec3::Z * lift - space(source)) * 0.001;
                let color = (Vec3::new(1., 0.75, 0.56) * shade * tone)
                    .extend(1.)
                    .to_array();
                Some(Point {
                    source,
                    offset,
                    color,
                    droop: 0.,
                    oral: false,
                    skin: Some(at),
                })
            };
            if let (Some(a), Some(b), Some(c)) = (
                pin(root + edge * 0.5, 0.26, 1.25),
                pin(root - edge * 0.5, 0.28, 0.89),
                pin(root + direction, 0.54, 0.78),
            ) {
                let first = (fit.count + points.len()) as u32;
                points.extend([a, b, c]);
                triangles.extend([first, first + 1, first + 2]);
            }
        }
    }
}

#[test]
fn a_brow_sample_follows_the_outer_surface_across_a_triangle_edge() {
    let patch = |z, start| Patch {
        indices: [start, start + 1, start + 2],
        vertices: [
            Vec3::new(0., 0., z),
            Vec3::new(1., 0., z),
            Vec3::new(0., 1., z),
        ],
    };
    let tris = [patch(5., 3), patch(-3., 0)];
    let (p, z) =
        bind_at(&tris, Vec2::new(0.25, 0.75)).expect("the sample lies inside the UV triangle");
    assert_eq!(z, 5.);
    let mut layer = vec![MorphAttributes::default(); 6];
    layer[4].position = Vec3::Y * 0.004;
    assert!((p.offset(&layer).y - 0.001).abs() < 0.000001);
    assert!(bind_at(&tris, Vec2::ONE).is_none());
}
