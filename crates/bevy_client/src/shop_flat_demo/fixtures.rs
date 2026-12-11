//! Read the same material handles and inherited visibility used by live regional rendering.
use super::*;
use crate::scene_kit::Role;

#[derive(SystemParam)]
pub(crate) struct FixtureView<'w, 's> {
    kit: Res<'w, ActiveKit>,
    imported: Query<
        'w,
        's,
        (
            Entity,
            &'static ImportedProp,
            &'static GlobalTransform,
            &'static InheritedVisibility,
        ),
    >,
    fallback: Query<
        'w,
        's,
        (
            &'static assembly_view::ProceduralProp,
            &'static GlobalTransform,
            &'static InheritedVisibility,
        ),
    >,
    children: Query<'w, 's, &'static Children>,
    primitive: Query<'w, 's, &'static MeshMaterial3d<StandardMaterial>>,
    materials: Res<'w, Assets<StandardMaterial>>,
    images: Res<'w, Assets<Image>>,
}

impl FixtureView<'_, '_> {
    fn read(&self, role: Role, pivot: Vec3, render_origin: Point) -> Value {
        let expected = pivot - ground(render_origin);
        let matches = self.imported.iter().filter(|(_, r, p, _)| {
            r.0 == role && p.translation().distance_squared(expected) < 0.0225
        });
        let mut ready = 0;
        let mut visible = 0;
        let mut handles = std::collections::HashSet::new();
        let mut meshes = 0;
        for (root, _, _, visibility) in matches {
            ready += 1;
            visible += usize::from(visibility.get());
            for entity in self.children.iter_descendants(root) {
                if let Ok(h) = self.primitive.get(entity) {
                    meshes += 1;
                    handles.insert(h.0.id());
                }
            }
        }
        let mut textures = std::collections::BTreeSet::new();
        for handle in &handles {
            if let Some(m) = self.materials.get(*handle) {
                for (channel, texture) in [
                    ("baseColor", &m.base_color_texture),
                    ("normal", &m.normal_map_texture),
                    ("metallicRoughness", &m.metallic_roughness_texture),
                    ("occlusion", &m.occlusion_texture),
                ] {
                    if let Some(t) = texture
                        && let Some(image) = self.images.get(t)
                    {
                        textures.insert((channel, image.width(), image.height()));
                    }
                }
            }
        }
        let mut fallbacks = 0;
        let mut visible_fallbacks = 0;
        for (r, t, v) in &self.fallback {
            if r.0 == role && t.transform_point(r.1).distance_squared(expected) < 0.0225 {
                fallbacks += 1;
                visible_fallbacks += usize::from(v.get());
            }
        }
        json!({"role":format!("{role:?}"),"pivot":pivot.to_array(),"configuredScene0":self.kit.0.style(role).model,"readySceneRoots":ready,"inheritedVisibleSceneRoots":visible,"meshPrimitives":meshes,"distinctMaterials":handles.len(),"loadedImageChannelsAndSizes":textures,"proceduralInstances":fallbacks,"inheritedVisibleProceduralInstances":visible_fallbacks})
    }

    pub(super) fn stage(
        &self,
        label: &str,
        display: assembly_view::shop_service::ShopDisplay,
        render_origin: Point,
    ) -> Value {
        json!({"image":label,"condenser":self.read(Role::CourtyardCondenser,display.base(),render_origin),"stock":self.read(Role::MarketCrates,ground(display.goods)+Vec3::Y*assembly_view::FLOOR,render_origin)})
    }
}
