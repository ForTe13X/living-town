//! Fit the load and webbing once to the **finished** outer layer. A
//! fitting borrows the coat's joint palette, including the reduced rig.
//! No per-frame ray casts, separate bone sockets or duplicate cloth jobs.
use super::{Indices, Mesh, VertexAttributeValues as Stream, ensure_character_tangents};
use crate::explorer_figure::{
    EXPLORER_DAYPACK_DIMS, EXPLORER_DAYPACK_Z_OFFSET, build_chamfered_daypack_mesh,
};
use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology, prelude::*};

struct Shell<'a> {
    positions: &'a [[f32; 3]],
    joints: &'a [[u16; 4]],
    weights: &'a [[f32; 4]],
    faces: Vec<[usize; 3]>,
}

#[derive(Clone, Copy)]
struct Pin {
    point: Vec3,
    joints: [u16; 4],
    weights: [f32; 4],
}

impl Pin {
    fn lerp(self, other: Self, t: f32) -> Self {
        let (joints, weights) = super::tailoring::cut::blend_skin(
            &[self.joints, other.joints],
            &[self.weights, other.weights],
            [(0, 1. - t), (1, t)],
        );
        Self {
            point: self.point.lerp(other.point, t),
            joints,
            weights,
        }
    }
}

impl<'a> Shell<'a> {
    fn from_mesh(mesh: &'a Mesh) -> Option<Self> {
        let Stream::Float32x3(positions) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)? else {
            return None;
        };
        let Stream::Uint16x4(joints) = mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX)? else {
            return None;
        };
        let Stream::Float32x4(weights) = mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)? else {
            return None;
        };
        if positions.len() != joints.len() || positions.len() != weights.len() {
            return None;
        }
        let idx = mesh.indices()?.iter().collect::<Vec<_>>();
        let faces = idx
            .chunks_exact(3)
            .filter(|tri| {
                tri.iter()
                    .any(|&i| positions[i][1] > 1.03 && positions[i][0].abs() < 0.23)
            })
            .map(|t| [t[0], t[1], t[2]])
            .collect();
        Some(Self {
            positions,
            joints,
            weights,
            faces,
        })
    }

    // Shoot from inside the coat. Taking the first hit keeps the
    // underarm strap on the rib cage when a sleeve lies in the way.
    fn pin(&self, origin: Vec3, dir: Vec3) -> Option<Pin> {
        // Over the shoulder, ride the outside of a folded yoke.
        let above = dir.y > 0.72;
        let mut best = if above { 0. } else { 0.27 };
        let mut hit = None;
        for &ids in &self.faces {
            let [a, b, c] = ids.map(|i| Vec3::from(self.positions[i]));
            let e = b - a;
            let f = c - a;
            let h = dir.cross(f);
            let det = e.dot(h);
            if det.abs() < 1e-9 {
                continue;
            }
            let d = origin - a;
            let u = d.dot(h) / det;
            if !(-0.0001..=1.0001).contains(&u) {
                continue;
            }
            let q = d.cross(e);
            let v = dir.dot(q) / det;
            let t = f.dot(q) / det;
            if v >= -0.0001
                && u + v <= 1.0001
                && t > 0.
                && t < 0.27
                && if above { t > best } else { t < best }
            {
                best = t;
                hit = Some((ids, [1. - u - v, u, v]));
            }
        }
        let (ids, bary) = hit?;
        let (joints, weights) = super::tailoring::cut::blend_skin(
            self.joints,
            self.weights,
            std::array::from_fn::<_, 3, _>(|i| (ids[i], bary[i])),
        );
        Some(Pin {
            point: origin + dir * best,
            joints,
            weights,
        })
    }
}

const CANVAS: [f32; 4] = [0.110, 0.169, 0.125, 1.];
const FLAP: [f32; 4] = [0.176, 0.224, 0.139, 1.];
const BINDING: [f32; 4] = [0.033, 0.046, 0.036, 1.];
const LEATHER: [f32; 4] = [0.32, 0.160, 0.058, 1.];
const BRASS: [f32; 4] = [0.59, 0.37, 0.14, 1.];

const STEPS: usize = 44;
fn guide(row: usize, side: f32) -> (Vec3, Vec3) {
    let i = row as f32;
    if row <= 28 {
        // Up the back, over the shoulder and down to the adjuster.
        let angle = (std::f32::consts::PI + 0.52) * i / 28.;
        let x = 0.096
            + 0.018 * (0.64 * angle).sin()
            + 0.012 * angle.sin().max(0.).powi(2)
            + 0.022 * ((i - 24.) / 4.).max(0.);
        (
            Vec3::new(x * side, 1.307, 0.012),
            Vec3::new(0., angle.sin(), -angle.cos()),
        )
    } else {
        // Return under the arm to the lower corner of the load.
        let t = (i - 28.) / 16.;
        let angle = 0.80 + t * 1.7;
        (
            Vec3::new(0., 1.235 - 0.136 * t, 0.007),
            Vec3::new(side * angle.sin(), 0., angle.cos()),
        )
    }
}

// Keep the padded center proud, turn the edges down, and narrow
// to a single length of webbing below the adjuster.
fn strap(shell: &Shell, side: f32, back: Pin) -> Option<Mesh> {
    const OFFSETS: [f32; 6] = [-1., -0.86, -0.74, 0.74, 0.86, 1.];
    let mut points = Vec::new();
    let mut weights = Vec::new();
    let mut joints = Vec::new();
    let mut colors = Vec::new();
    let mut uv = Vec::new();
    let mut indices = Vec::new();
    let mut centers = Vec::<Pin>::with_capacity(STEPS + 1);
    for row in 0..=STEPS {
        let (o, n) = guide(row, side);
        if let Some(next) = shell.pin(o, n) {
            // Bridge small holes left at a decimated seam by interpolating
            // along the webbing. Never stretch across an absent panel.
            let missed = row - centers.len();
            if missed > 0 {
                let prev = *centers.last()?;
                if missed > 3 {
                    return None;
                }
                for j in 1..=missed {
                    centers.push(prev.lerp(next, j as f32 / (missed + 1) as f32));
                }
            }
            centers.push(next);
        }
    }
    if centers.len() != STEPS + 1 {
        return None;
    }
    let mut across = Vec3::X;
    for row in 0..=STEPS {
        let (origin, normal) = guide(row, side);
        let center = centers[row];
        let tangent = centers[(row + 1).min(STEPS)].point - centers[row.saturating_sub(1)].point;
        let projected = normal.cross(tangent).normalize_or(across);
        across = across.lerp(projected, 0.68).normalize_or(projected);
        let half_width = if row <= 26 { 0.021 } else { 0.013 };
        // Cast the two edges and fit the trim between them. Constrain
        // the depth to avoid snagging a second panel at a seam.
        let edges = [-1., 1.].map(|x| {
            let shift = across * (x * half_width);
            let target = center.point + shift;
            shell
                .pin(origin + shift, normal)
                .filter(|pin| {
                    pin.point.distance_squared(target)
                        < if normal.y > 0.72 {
                            0.040 * 0.040
                        } else {
                            0.018 * 0.018
                        }
                })
                .unwrap_or(Pin {
                    point: target,
                    ..center
                })
        });
        let cols = OFFSETS.len() as u32;
        for (col, x) in OFFSETS.into_iter().enumerate() {
            let shift = across * (x * half_width);
            let mut pin = center.lerp(edges[usize::from(x > 0.)], x.abs());
            let pad = if row < 27 { 0.006 } else { 0.003 };
            let mut point = pin.point + normal * (0.004 + pad * (1. - x.abs().powi(6)));
            if row == 0 || row == STEPS {
                // Bridge back to the load using the same joint palette as the pack.
                point.z = back.point.z;
                point.x = 0.077 * side + shift.x;
                pin = back;
            }
            let color = match (row, col) {
                (25, _) => BRASS,
                (26, _) => BINDING,
                (_, 0 | 5) => BINDING,
                (_, 1 | 4) => FLAP,
                (23..=24, _) => LEATHER,
                (27.., _) => BINDING,
                _ => CANVAS,
            };
            let i = points.len() as u32;
            points.push(point.to_array());
            joints.push(pin.joints);
            weights.push(pin.weights);
            colors.push(color);
            uv.push([x * 0.09, row as f32 * 0.10]);
            if row > 0 && col > 0 {
                // dV cross dU is the outward direction.
                let a = i - cols - 1;
                indices.extend([a, i - 1, i, a, i, i - cols]);
            }
        }
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, points);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, Stream::Uint16x4(joints));
    mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, weights);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    mesh.insert_indices(Indices::U32(indices));
    mesh.compute_area_weighted_normals();
    Some(mesh)
}

pub(super) fn fit(coat: &Mesh) -> Option<Mesh> {
    let shell = Shell::from_mesh(coat)?;
    let y = 1.208;
    let mut back = shell.pin(Vec3::new(0., y, 0.), Vec3::NEG_Z)?;
    let [w, h, d] = EXPLORER_DAYPACK_DIMS;
    let center = Vec3::new(0., y, (back.point.z - 0.042).min(EXPLORER_DAYPACK_Z_OFFSET));
    back.point.z = center.z + d * 0.30;
    let mut pack = strap(&shell, 1., back)?;
    pack.merge(&strap(&shell, -1., back)?).ok()?;
    // All pieces ride the same small patch on the spine. The pack
    // stays rigid even as the shoulder straps flex independently.
    let mut sew = |dims: [f32; 3], offset: Vec3, bevel, tint: [f32; 4]| {
        let [w, h, d] = dims;
        let mut part = build_chamfered_daypack_mesh(w, h, d, bevel).translated_by(center + offset);
        let count = part.count_vertices();
        part.remove_attribute(Mesh::ATTRIBUTE_TANGENT);
        part.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![tint; count]);
        part.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_INDEX,
            Stream::Uint16x4(vec![back.joints; count]),
        );
        part.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, vec![back.weights; count]);
        pack.merge(&part).ok()
    };
    sew([w, h, d], Vec3::ZERO, 0.024, CANVAS)?;
    sew(
        [w + 0.002, 0.092, 0.068],
        Vec3::new(0., 0.109, -0.028),
        0.016,
        FLAP,
    )?;
    sew(
        [w - 0.022, 0.112, 0.065],
        Vec3::new(0., -0.060, -0.043),
        0.014,
        FLAP,
    )?;
    for x in [-0.059, 0.059] {
        sew(
            [0.023, 0.121, 0.030],
            Vec3::new(x, 0.085, -0.052),
            0.006,
            LEATHER,
        )?;
        sew(
            [0.034, 0.018, 0.033],
            Vec3::new(x, 0.050, -0.057),
            0.005,
            BRASS,
        )?;
    }
    ensure_character_tangents(&mut pack);
    pack.generate_skinned_mesh_bounds().ok()?;
    Some(pack)
}
