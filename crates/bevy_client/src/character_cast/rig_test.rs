//! The shipped joint palette, seam splits and bind axes are part of the
//! animation contract. Sample them directly, without a window or a GLB copy.
use super::{Cc0BoneRole, Mesh, VertexAttributeValues as Attribute};
use bevy::{
    asset::RenderAssetUsages,
    gltf::gltf::Gltf,
    mesh::{Indices, PrimitiveTopology},
    prelude::{Mat4, Quat, Vec3},
};

pub(crate) struct Rig {
    source: Gltf,
    pub(super) names: Vec<String>,
    bind: Vec<Mat4>,
    parent: Vec<Option<usize>>,
}

impl Rig {
    pub(crate) fn load(stem: &str) -> Self {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/kits/characters")
            .join(format!("{stem}.glb"));
        let bytes = std::fs::read(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        let source = Gltf::from_slice(&bytes).expect("valid character asset");
        let skin = source.skins().next().expect("skinned character");
        let joints = skin.joints().collect::<Vec<_>>();
        let names = joints
            .iter()
            .map(|j| j.name().expect("named joint").to_owned())
            .collect();
        let mut parent = vec![None; joints.len()];
        for (i, j) in joints.iter().enumerate() {
            for c in j.children() {
                if let Some(k) = joints.iter().position(|b| b.index() == c.index()) {
                    assert!(i < k, "the export must be in parent order");
                    parent[k] = Some(i);
                }
            }
        }
        let bind = skin
            .reader(|_| source.blob.as_deref())
            .read_inverse_bind_matrices()
            .expect("joint inverse binds")
            .map(|a| Mat4::from_cols_array_2d(&a).inverse())
            .collect();
        Self {
            source,
            names,
            bind,
            parent,
        }
    }

    pub(crate) fn mesh(&self, index: usize) -> Mesh {
        let prim = self
            .source
            .meshes()
            .nth(index)
            .expect("wardrobe slot")
            .primitives()
            .next()
            .expect("mesh");
        let r = prim.reader(|_| self.source.blob.as_deref());
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD,
        );
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            r.read_positions().expect("positions").collect::<Vec<_>>(),
        );
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_NORMAL,
            r.read_normals().expect("normals").collect::<Vec<_>>(),
        );
        if let Some(tangents) = r.read_tangents() {
            mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, tangents.collect::<Vec<_>>());
        }
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_INDEX,
            Attribute::Uint16x4(r.read_joints(0).expect("joints").into_u16().collect()),
        );
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_WEIGHT,
            r.read_weights(0)
                .expect("weights")
                .into_f32()
                .collect::<Vec<_>>(),
        );
        if let Some(uv) = r.read_tex_coords(0) {
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv.into_f32().collect::<Vec<_>>());
        }
        if let Some(colors) = r.read_colors(0) {
            mesh.insert_attribute(
                Mesh::ATTRIBUTE_COLOR,
                colors.into_rgba_f32().collect::<Vec<_>>(),
            );
        }
        mesh.insert_indices(Indices::U32(
            r.read_indices()
                .expect("indexed surface")
                .into_u32()
                .collect(),
        ));
        mesh
    }

    pub(crate) fn id(&self, name: &str) -> usize {
        self.names
            .iter()
            .position(|s| s == name)
            .unwrap_or_else(|| panic!("missing joint {name}"))
    }

    pub(crate) fn point(&self, palette: &[Mat4], name: &str) -> Vec3 {
        self.frame(palette, name).w_axis.truncate()
    }

    pub(crate) fn frame(&self, palette: &[Mat4], name: &str) -> Mat4 {
        let i = self.id(name);
        palette[i] * self.bind[i]
    }

    /// Distal pad on the authored mesh, expressed in a moving wrist frame.
    pub(crate) fn pad(
        &self,
        mesh: &Mesh,
        skin: &[Mat4],
        posed: &[Vec3],
        hand: &str,
        tip: &str,
    ) -> Vec3 {
        let joint = self.id(tip);
        let wrist = self.id(hand);
        let (
            Some(Attribute::Float32x3(p)),
            Some(Attribute::Uint16x4(j)),
            Some(Attribute::Float32x4(w)),
        ) = (
            mesh.attribute(Mesh::ATTRIBUTE_POSITION),
            mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX),
            mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT),
        )
        else {
            panic!("missing hand streams")
        };
        let along = self.bind[joint].y_axis.truncate();
        let mut vertices: Vec<_> = (0..p.len())
            .filter(|&i| {
                j[i].iter()
                    .zip(w[i])
                    .any(|(&k, t)| k as usize == joint && t > 0.5)
            })
            .collect();
        let distance = |i: usize| Vec3::from_array(p[i]).dot(along);
        vertices.sort_unstable_by(|&i, &k| distance(k).total_cmp(&distance(i)));
        let edge = distance(vertices[0]);
        vertices.retain(|&i| distance(i) >= edge - 0.003);
        let mid: Vec3 = vertices.iter().map(|&i| posed[i]).sum::<Vec3>() / (vertices.len() as f32);
        (skin[wrist] * self.bind[wrist])
            .inverse()
            .transform_point3(mid)
    }

    pub(crate) fn evaluate(&self, pose: impl Fn(Cc0BoneRole) -> (Vec3, Quat, bool)) -> Vec<Mat4> {
        let mut skin = vec![Mat4::IDENTITY; self.bind.len()];
        for (i, (name, &mat)) in self.names.iter().zip(&self.bind).enumerate() {
            let inherited = self.parent[i].map_or(Mat4::IDENTITY, |p| skin[p]);
            skin[i] = if let Some(role) = Cc0BoneRole::from_name(name) {
                let short_back = role == Cc0BoneRole::ChestOrSpine2
                    && self.parent[i].is_some_and(|j| self.names[j] == "Spine");
                let (t, q, world) = super::skeleton::joint(role, short_back, &pose);
                let (_, axes, p) = mat.to_scale_rotation_translation();
                let delta = if world { q } else { axes * q * axes.inverse() };
                inherited
                    * Mat4::from_rotation_translation(delta.normalize(), t + p)
                    * Mat4::from_translation(-p)
            } else {
                inherited
            };
        }
        skin
    }
}

pub(crate) fn deform(mesh: &Mesh, palette: &[Mat4]) -> Vec<Vec3> {
    let (
        Some(Attribute::Float32x3(points)),
        Some(Attribute::Uint16x4(indices)),
        Some(Attribute::Float32x4(weights)),
    ) = (
        mesh.attribute(Mesh::ATTRIBUTE_POSITION),
        mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX),
        mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT),
    )
    else {
        panic!("missing skin streams")
    };
    points
        .iter()
        .zip(indices)
        .zip(weights)
        .map(|((&p, j), w)| {
            assert!((w.iter().sum::<f32>() - 1.).abs() < 0.001);
            j.iter()
                .zip(w)
                .map(|(&bone, &weight)| palette[bone as usize].transform_point3(p.into()) * weight)
                .sum()
        })
        .collect()
}

/// Roll a wrist under a bent arm. The palm and a socket on its rim
/// must follow the solved rotation, while the skin keeps its thickness.
#[test]
fn rolling_the_hand_preserves_the_wrist_on_every_skin() {
    use super::Cc0BoneRole as Bone;
    for lod in 0..3 {
        let rig = Rig::load(&format!("cc0_human_v3_sculpt_lod{lod}"));
        let mesh = rig.mesh(0);
        let Some(Attribute::Float32x3(rest)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
            unreachable!()
        };
        for (side, right) in [("L", false), ("R", true)] {
            let name = |part: &str| format!("{side}_{part}");
            let upper = rig.bind[rig.id(&name("UpperArm"))];
            let elbow = rig.bind[rig.id(&name("Forearm"))];
            let wrist = rig.bind[rig.id(&name("Hand"))];
            let a = Quat::from_rotation_y(if right { -0.95 } else { 0.95 });
            let b = Quat::from_rotation_x(0.83);
            let wrist_bind = (elbow.inverse() * wrist).to_scale_rotation_translation().1;
            let roll = Quat::from_rotation_y(if right { -1.37 } else { 1.37 });
            let hand = wrist_bind.inverse() * roll * wrist_bind;
            let skin = rig.evaluate(|role| {
                let q = match role {
                    Bone::LUpperArm | Bone::RUpperArm => a,
                    Bone::LForearm | Bone::RForearm => b,
                    Bone::LHand | Bone::RHand => hand,
                    _ => Quat::IDENTITY,
                };
                (Vec3::ZERO, q, false)
            });
            let forearm = upper * Mat4::from_quat(a) * upper.inverse() * elbow * Mat4::from_quat(b);
            let expected = forearm * elbow.inverse() * wrist * Mat4::from_quat(hand);
            let got = rig.frame(&skin, &name("Hand"));
            for marker in [Vec3::ZERO, Vec3::X * 0.06, Vec3::Y * 0.12] {
                assert!(
                    got.transform_point3(marker)
                        .distance(expected.transform_point3(marker))
                        < 0.00001
                );
            }
            let radius = |p: Vec3| p.x.hypot(p.z);
            let mut count = 0;
            let to_rest = elbow.inverse();
            let to_posed = forearm.inverse();
            for (&p, q) in rest.iter().zip(deform(&mesh, &skin)) {
                let v = to_rest.transform_point3(p.into());
                if (0.204..0.267).contains(&v.y) && (0.008..0.056).contains(&radius(v)) {
                    let ratio = radius(to_posed.transform_point3(q)) / radius(v);
                    assert!(
                        ratio > if lod == 0 { 0.91 } else { 0.88 },
                        "LOD {lod} {side} cuff collapsed to {ratio} at {v}"
                    );
                    count += 1;
                }
            }
            assert!(count >= 20);
        }
    }
}
