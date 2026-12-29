//! Finish the bind-pose surfaces once, before caching each wardrobe mesh.
//! A garment may have several vertices at a single seam because fabric
//! grain, normals and UVs change there. Its position and skin must agree.
use super::{Mesh, VertexAttributeValues as Attribute};
use bevy::math::{Vec2, Vec3, Vec3Swizzles};
use rustc_hash::FxHashMap;
use std::f32::consts::TAU;

/// Keep the pinned base on the dense root band (v=0..0.12), away
/// from the repeating sampler's transparent tail. V also separates
/// the pinned scalp from the overlapping strands on both v3 meshes.
pub(super) fn line_roots(mesh: &mut Mesh) {
    let Some(Attribute::Float32x2(uv)) = mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0) else {
        return;
    };
    let mut strands = Vec::new();
    for (index, [_, v]) in uv.iter_mut().enumerate() {
        if *v >= 0.1 {
            strands.push((index, *v));
        }
        if (0.0..=0.08).contains(v) {
            *v = 0.018 + 0.30 * *v;
        } else if (0.08..0.18).contains(v) {
            *v = 0.042 + (*v - 0.08) * 1.38;
        }
    }
    let Some(Attribute::Float32x3(points)) = mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION) else {
        return;
    };
    // Match the bind-pose head in hair_base.py. A uniform inflation
    // would move the ponytail and collar too. Lift only the lengths
    // that run along the scalp and ease in from the start of the card.
    let center = Vec3::new(0., 1.626, 0.035);
    let radii = Vec3::new(0.081, 0.101, 0.109);
    let ramp = |t: f32| {
        let t = t.clamp(0., 1.);
        t * t * (3. - 2. * t)
    };
    for (i, v) in strands {
        let Some(point) = points.get_mut(i) else {
            continue;
        };
        let offset = Vec3::from_array(*point) - center;
        let r = (offset / radii).length().max(0.02);
        let lift = 0.127 * ramp((point[1] - 1.541) / 0.096) * ramp((1.24 - r) / 0.29);
        let weight = 0.55 + 0.45 * ramp((v - 0.165) / 0.16);
        *point = (Vec3::from_array(*point) + offset * (lift * weight / r)).to_array();
    }
}

const SECTORS: usize = 32;
const WAIST_Z: f32 = 0.02;

/// Trace the lower edge of a shirt around the hips. Its front can reach
/// the belt even when the sides are short, and simplified meshes need
/// not have a vertex at either hip.
fn hem_drop(source: &Mesh) -> [f32; SECTORS] {
    let Ok(triangles) = source.triangles() else {
        return [0.; SECTORS];
    };
    let edges: Vec<_> = triangles
        .flat_map(|tri| {
            let [a, b, c] = tri.vertices.map(|p| p - Vec3::Z * WAIST_Z);
            [(a, b), (b, c), (c, a)]
        })
        .filter(|(a, b)| a.x.abs().max(b.x.abs()) < 0.21 && a.y.min(b.y) < 1.12)
        .collect();
    const TAIL: f32 = super::WAISTBAND_TUCK_CULL_Y_M - 0.036;
    let profile: [f32; SECTORS] = std::array::from_fn(|i| {
        let ray = Vec2::from_angle(i as f32 * TAU / SECTORS as f32);
        let mut low = f32::INFINITY;
        for &(a, b) in &edges {
            let u = ray.perp_dot(a.xz());
            let v = ray.perp_dot(b.xz());
            if (u < 0.) != (v < 0.) {
                let hit = a.lerp(b, u / (u - v));
                if ray.dot(hit.xz()) > 0. {
                    low = low.min(hit.y);
                }
            }
        }
        low
    });
    // An open panel has no continuous tail to tuck. Leave it at its
    // authored height even if one of its short seams crosses a ray.
    if profile.iter().all(|&y| y < 1.12) {
        profile.map(|y| (y - TAIL).max(0.))
    } else {
        [0.; SECTORS]
    }
}

fn tuck([x, y, z]: &mut [f32; 3], rest: [f32; 3], drop: &[f32; SECTORS]) {
    // Fade out below the ribs. Cuffs sit outside the torso in bind pose.
    if rest[1] >= 1.205 || rest[0].abs() >= 0.21 {
        return;
    }
    let angle = (rest[2] - WAIST_Z).atan2(rest[0]).rem_euclid(TAU);
    let index = angle * SECTORS as f32 / TAU;
    let a = index as usize % SECTORS;
    let extension = drop[a] + (drop[(a + 1) % SECTORS] - drop[a]) * index.fract();
    let t = ((1.205 - rest[1]) / 0.125).clamp(0., 1.);
    *y -= extension * t * t * (3. - 2. * t);
    let u = ((1.085 - *y) / 0.10).clamp(0., 1.);
    let blend = u * u * (3. - 2. * u);
    *x *= 1. - 0.18 * blend;
    *z = WAIST_Z + (*z - WAIST_Z) * (1. - 0.22 * blend);
}

#[derive(Default)]
struct Seam {
    first: usize,
    sum: [f32; 3],
    count: usize,
}

pub(super) fn fit(source: &Mesh, cloth: &mut Mesh, shirt: bool) {
    let Some(Attribute::Float32x3(original)) = source.attribute(Mesh::ATTRIBUTE_POSITION) else {
        return;
    };
    let Some(Attribute::Float32x3(points)) = cloth.attribute_mut(Mesh::ATTRIBUTE_POSITION) else {
        return;
    };
    if original.len() != points.len() {
        return;
    }
    // A 10 micron grid accommodates the duplicated vertices in both
    // exported levels of detail without welding the layers of a collar.
    let hem = shirt.then(|| hem_drop(source));
    let mut seams = FxHashMap::default();
    let mut shared = Vec::new();
    for (i, (rest, point)) in original.iter().zip(points.iter_mut()).enumerate() {
        if let Some(drop) = &hem {
            tuck(point, *rest, drop);
        }
        let key = rest.map(|v| (v * 100_000.).round() as i32);
        let seam = seams.entry(key).or_insert_with(|| Seam {
            first: i,
            ..Seam::default()
        });
        if seam.first != i {
            shared.push((i, seam.first));
        }
        for (sum, v) in seam.sum.iter_mut().zip(point) {
            *sum += *v;
        }
        seam.count += 1;
    }
    for s in seams.values().filter(|s| s.count > 1) {
        points[s.first] = s.sum.map(|v| v / s.count as f32);
    }
    copy_shared(points, &shared);
    // Preserve split normals, UVs, vertex colors and tangent spaces, but
    // deform both sides with one set of joint weights.
    match cloth.attribute_mut(Mesh::ATTRIBUTE_JOINT_INDEX) {
        Some(Attribute::Uint16x4(joints)) => copy_shared(joints, &shared),
        Some(Attribute::Uint8x4(joints)) => copy_shared(joints, &shared),
        _ => {}
    }
    if let Some(Attribute::Float32x4(weights)) = cloth.attribute_mut(Mesh::ATTRIBUTE_JOINT_WEIGHT) {
        copy_shared(weights, &shared);
    }
}

fn copy_shared<T: Copy>(values: &mut [T], shared: &[(usize, usize)]) {
    for &(i, first) in shared {
        if i < values.len() {
            values[i] = values[first];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{
        asset::RenderAssetUsages,
        mesh::{Indices, PrimitiveTopology},
    };

    #[test]
    fn curved_shirts_meet_the_waist_all_around_at_both_resolutions() {
        for sides in [12, 31] {
            let mut mesh = Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::default(),
            );
            let mut points = Vec::new();
            let mut indices = Vec::new();
            for i in 0..sides {
                let angle = (i as f32 + 0.13) * TAU / sides as f32;
                let (s, c) = angle.sin_cos();
                let side = c.abs().powi(2);
                for y in [0.965 + 0.106 * side, 1.11, 1.225] {
                    points.push([0.14 * c, y, WAIST_Z + 0.11 * s]);
                }
                for row in 0..2 {
                    let a = 3 * i + row;
                    let b = 3 * ((i + 1) % sides) + row;
                    indices.extend([a, a + 1, b, b, a + 1, b + 1]);
                }
            }
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, points.clone());
            mesh.insert_indices(Indices::U32(indices));
            let mut fitted = mesh.clone();
            fit(&mesh, &mut fitted, true);
            let p = fitted
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .and_then(Attribute::as_float3)
                .expect("fitted hem positions");
            for (before, after) in points.chunks_exact(3).zip(p.chunks_exact(3)) {
                assert!(after[0][1] < super::super::WAISTBAND_TUCK_CULL_Y_M - 0.016);
                assert!(after[0][1] <= before[0][1]);
                assert!(after[0][1] < after[1][1] && after[1][1] < after[2][1]);
                assert_eq!(after[2], before[2]);
                if before[0][1] < 0.97 {
                    assert!((before[0][1] - after[0][1]).abs() < 0.004);
                }
            }
        }
    }

    #[test]
    fn panels_share_position_and_skin_without_flattening_their_weave() {
        let mut base = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        let points = vec![
            [0., 0.967, -0.094],
            [0.13, 1.02, -0.06],
            [0.12, 1.12, 0.04],
            [0., 0.967, -0.094],
            [0.13, 1.02, -0.06],
            [0.46, 0.98, 0.09],
        ];
        let normals = vec![
            [0., 0., -1.],
            [1., 0., 0.],
            [1., 0., 0.],
            [-1., 0., 0.],
            [0., 0., -1.],
            [0., 0., 1.],
        ];
        let uv = vec![[0., 0.], [0., 1.], [0.3, 1.], [1., 0.], [1., 1.], [0.8, 1.]];
        base.insert_attribute(Mesh::ATTRIBUTE_POSITION, points.clone());
        base.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals.clone());
        base.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv.clone());
        base.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_INDEX,
            Attribute::Uint16x4(vec![
                [0, 1, 0, 0],
                [1, 2, 0, 0],
                [2, 3, 0, 0],
                [1, 2, 0, 0],
                [2, 1, 0, 0],
                [1, 3, 0, 0],
            ]),
        );
        base.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_WEIGHT,
            vec![
                [0.7, 0.3, 0., 0.],
                [1., 0., 0., 0.],
                [1., 0., 0., 0.],
                [0.8, 0.2, 0., 0.],
                [0.1, 0.9, 0., 0.],
                [1., 0., 0., 0.],
            ],
        );
        base.insert_indices(Indices::U16(vec![0, 1, 2, 3, 4, 5]));
        let mut cloth = base.clone();
        super::super::inflate_wardrobe_mesh_positions(&mut cloth, 0.007, (0.96, 1.52), 0.);
        let Some(Attribute::Float32x3(before)) = cloth.attribute(Mesh::ATTRIBUTE_POSITION) else {
            panic!("mesh")
        };
        let wrist = before[5];
        assert_ne!(before[1], before[4]);
        fit(&base, &mut cloth, true);
        let Some(Attribute::Float32x3(after)) = cloth.attribute(Mesh::ATTRIBUTE_POSITION) else {
            panic!("mesh")
        };
        assert_eq!(after[5], wrist);
        assert!(after[0][2] > points[0][2] + 0.016);
        assert!(after[1][0] < points[1][0] && after[1][1] == points[1][1]);
        assert_eq!(cloth.indices().expect("triangles").len(), 6);
        let Some(Attribute::Uint16x4(bones)) = cloth.attribute(Mesh::ATTRIBUTE_JOINT_INDEX) else {
            panic!("joints")
        };
        let Some(Attribute::Float32x4(w)) = cloth.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT) else {
            panic!("weights")
        };
        for i in 0..2 {
            assert_eq!(after[i], after[i + 3]);
            assert_eq!(bones[i], bones[i + 3]);
            assert_eq!(w[i], w[i + 3]);
        }
        let Some(Attribute::Float32x2(coords)) = cloth.attribute(Mesh::ATTRIBUTE_UV_0) else {
            panic!("grain")
        };
        let Some(Attribute::Float32x3(n)) = cloth.attribute(Mesh::ATTRIBUTE_NORMAL) else {
            panic!("smooth groups")
        };
        assert_eq!(coords, &uv);
        assert_eq!(n, &normals);
    }

    #[test]
    fn scalp_stays_in_the_dense_atlas_band_and_flyaway_tips_keep_their_cutout() {
        let mut hair = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        let uv: Vec<_> = (0..=100).map(|i| [0.37, i as f32 * 0.01]).collect();
        hair.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv.clone());
        let mut rest = vec![[0., 1.727, 0.035]; uv.len()];
        rest[80] = [0.10, 1.704, 0.074];
        rest[100] = [0., 1.41, -0.10];
        hair.insert_attribute(Mesh::ATTRIBUTE_POSITION, rest.clone());
        line_roots(&mut hair);
        let Some(Attribute::Float32x2(coords)) = hair.attribute(Mesh::ATTRIBUTE_UV_0) else {
            panic!("hair")
        };
        for &[u, v] in &coords[..=8] {
            assert_eq!(u, 0.37);
            assert!(v >= 0.016 && 1.0 - v / 0.12 > super::super::HAIR_ALPHA_MASK_CUTOFF);
        }
        let Some(Attribute::Float32x3(p)) = hair.attribute(Mesh::ATTRIBUTE_POSITION) else {
            panic!("hair positions")
        };
        assert_eq!(p[..=8], rest[..=8]);
        assert!(rest[16][1] < p[16][1] && p[16][1] < p[33][1]);
        assert!(p[33][1] < 1.744);
        assert_eq!(p[80], rest[80]);
        assert_eq!(p[100], rest[100]);
        assert_eq!(coords[19..], uv[19..]);
        assert!(coords.windows(2).all(|p| p[0][1] < p[1][1]));
    }
}
