//! Repeating glTF cladding finishes on signed, metre-UV building geometry.
use super::*;
use bevy::{gltf::GltfMaterial, pbr::gltf::standard_material_from_gltf_material};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Cladding {
    points: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

impl Cladding {
    pub(super) fn quad(&mut self, corners: [Vec3; 4], uv: [[f32; 2]; 4]) {
        let i = self.points.len() as u32;
        let normal = (corners[1] - corners[0])
            .cross(corners[2] - corners[0])
            .normalize();
        self.points.extend(corners.map(|point| point.to_array()));
        self.normals.extend([normal.to_array(); 4]);
        self.uv.extend(uv);
        self.indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    }

    pub(super) fn spawn(
        self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        finish: (&'static str, usize),
        fallback: Handle<StandardMaterial>,
        parent: Entity,
    ) {
        if self.indices.is_empty() {
            return;
        }
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.points);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uv);
        mesh.insert_indices(Indices::U32(self.indices));
        if let Err(error) = mesh.generate_tangents() {
            warn!(?error, "Feed mill cladding tangents");
        }
        let mesh = meshes.add(mesh);
        commands.queue(move |world: &mut World| {
            if world.get_entity(parent).is_err() {
                return;
            }
            let Some(server) = world.get_resource::<AssetServer>() else {
                return;
            };
            let source = server.load::<GltfMaterial>(
                GltfAssetLabel::Material {
                    index: finish.1,
                    is_scale_inverted: false,
                }
                .from_asset(finish.0),
            );
            world.spawn((
                Mesh3d(mesh),
                MeshMaterial3d(fallback),
                BindFinish {
                    source,
                    finish: finish.1,
                },
                ChildOf(parent),
            ));
        });
    }
}

#[derive(Component)]
pub(crate) struct BindFinish {
    source: Handle<GltfMaterial>,
    finish: usize,
}

pub(crate) fn sync_finishes(
    mut commands: Commands,
    gltf: Res<Assets<GltfMaterial>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut cache: Local<HashMap<AssetId<GltfMaterial>, Handle<StandardMaterial>>>,
    mut pending: Query<(Entity, &BindFinish, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    for (entity, finish, mut material) in &mut pending {
        let current = cache.entry(finish.source.id());
        if let std::collections::hash_map::Entry::Vacant(slot) = current
            && let Some(source) = gltf.get(&finish.source)
        {
            slot.insert(materials.add(standard_material_from_gltf_material(source)));
            info!(finish = finish.finish, "Bound industrial cladding material");
        }
        if let Some(handle) = cache.get(&finish.source.id()) {
            material.0 = handle.clone();
            commands.entity(entity).remove::<BindFinish>();
        }
    }
}
