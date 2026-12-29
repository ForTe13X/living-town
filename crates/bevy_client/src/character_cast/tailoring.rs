//! Finish the bind-pose surfaces once, before caching each wardrobe mesh.
//! A garment may have several vertices at a single seam because fabric
//! grain, normals and UVs change there. Its position and skin must agree.
use super::{Mesh, VertexAttributeValues as Attribute};
use rustc_hash::FxHashMap;

/// The dense root band on the hair atlas goes from v=0 to v=.12.
/// Avoid both the repeating sampler's transparent tail and the fade at
/// the other end. Keep the free lengths and their cutout tips unchanged.
pub(super) fn line_roots(mesh: &mut Mesh) {
    let Some(Attribute::Float32x2(uv)) = mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0) else {
        return;
    };
    for [_, v] in uv {
        if (0.0..=0.08).contains(v) {
            *v = 0.018 + 0.30 * *v;
        } else if (0.08..0.18).contains(v) {
            *v = 0.042 + (*v - 0.08) * 1.38;
        }
    }
}

/// Preserve the full shirt hem inside the waistband. Clipping triangles
/// at the belt uncovers the hollow torso during a forward bend. In bind
/// pose both cuffs lie outside the torso even on the smallest rig.
fn tuck([x, y, z]: &mut [f32; 3]) {
    if *y >= 1.085 || x.abs() >= 0.21 {
        return;
    }
    let u = ((1.085 - *y) / 0.10).clamp(0., 1.);
    let blend = u * u * (3. - 2. * u);
    *x *= 1. - 0.18 * blend;
    *z = 0.02 + (*z - 0.02) * (1. - 0.22 * blend);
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
    let mut seams = FxHashMap::default();
    let mut shared = Vec::new();
    for (i, (rest, point)) in original.iter().zip(points.iter_mut()).enumerate() {
        if shirt {
            tuck(point);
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
        line_roots(&mut hair);
        let Some(Attribute::Float32x2(coords)) = hair.attribute(Mesh::ATTRIBUTE_UV_0) else {
            panic!("hair")
        };
        for &[u, v] in &coords[..=8] {
            assert_eq!(u, 0.37);
            assert!(v >= 0.016 && 1.0 - v / 0.12 > super::super::HAIR_ALPHA_MASK_CUTOFF);
        }
        assert_eq!(coords[19..], uv[19..]);
        assert!(coords.windows(2).all(|p| p[0][1] < p[1][1]));
    }
}
