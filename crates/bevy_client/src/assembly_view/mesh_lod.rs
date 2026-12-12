//! Report 13 Stage 3 — Runtime `VisibilityRange` LOD attachment for imported multi-LOD GLBs.
//!
//! `art_baker` embeds sibling `*_lod1` and `*_lod2` meshes alongside base meshes inside the same
//! `.glb` file. When `assets::attach_imports` instantiates `Scene(0)`, this system lazily resolves
//! matching `AssetId<Mesh>` entries (budgeted to `MAX_ROOTS_PER_FRAME`), applies
//! `VisibilityRange::abrupt` to the active mesh entity, and inserts lightweight sibling `Mesh3d`
//! entities sharing the parent (`ChildOf`), `Transform`, and `MeshMaterial3d`. Skips `SkinnedMesh`
//! hierarchies and preserves ancestor `Visibility::Hidden` interior cutaways cleanly.

use std::collections::HashMap;

use bevy::{
    camera::visibility::VisibilityRange,
    gltf::{Gltf, GltfMesh},
    light::NotShadowCaster,
    mesh::skinning::SkinnedMesh,
    prelude::*,
};

const MAX_ROOTS_PER_FRAME: usize = 32;
const LOD0_MAX_M: f32 = 26.0;
const LOD1_MAX_M: f32 = 62.0;
const LOD2_MAX_M: f32 = 260.0;
const PROMOTED_LOD1_MAX_M: f32 = 48.0;

#[derive(Component, Clone, Copy)]
pub(super) struct ImportLodPath(pub(super) &'static str);

#[derive(Component)]
pub(super) struct ImportLodDone;

#[derive(Component)]
pub(super) struct ImportLodSibling;

pub(super) struct LodEntry {
    base_id: AssetId<Mesh>,
    base_max_m: f32,
    steps: Vec<(f32, f32, Handle<Mesh>)>,
}

pub(super) enum CachedLodAsset {
    Loading(Handle<Gltf>),
    None,
    Ready(Vec<LodEntry>),
}

fn resolve_entries(gltf: &Gltf, gltf_meshes: &Assets<GltfMesh>) -> Option<Vec<LodEntry>> {
    let mut entries = Vec::new();
    for (name, base_handle) in &gltf.named_meshes {
        let name_str: &str = name;
        if name_str.ends_with("_lod2") {
            continue;
        }
        let (cand_specs, base_max_m): ([Option<(String, f32, f32)>; 2], f32) =
            if let Some(stem) = name_str.strip_suffix("_lod1") {
                let l2 = format!("{stem}_lod2");
                if !gltf.named_meshes.contains_key(l2.as_str()) {
                    continue;
                }
                (
                    [Some((l2, PROMOTED_LOD1_MAX_M, LOD2_MAX_M)), None],
                    PROMOTED_LOD1_MAX_M,
                )
            } else {
                let l1 = format!("{name_str}_lod1");
                let l2 = format!("{name_str}_lod2");
                let has1 = gltf.named_meshes.contains_key(l1.as_str());
                let has2 = gltf.named_meshes.contains_key(l2.as_str());
                if !has1 && !has2 {
                    continue;
                }
                match (has1, has2) {
                    (true, true) => (
                        [
                            Some((l1, LOD0_MAX_M, LOD1_MAX_M)),
                            Some((l2, LOD1_MAX_M, LOD2_MAX_M)),
                        ],
                        LOD0_MAX_M,
                    ),
                    (true, false) => ([Some((l1, LOD0_MAX_M, LOD2_MAX_M)), None], LOD0_MAX_M),
                    (false, true) => ([Some((l2, LOD1_MAX_M, LOD2_MAX_M)), None], LOD1_MAX_M),
                    (false, false) => unreachable!(),
                }
            };
        let base_gm = gltf_meshes.get(base_handle)?;
        let mut resolved_targets = Vec::new();
        let mut count_ok = true;
        for spec in cand_specs.into_iter().flatten() {
            let Some(h) = gltf.named_meshes.get(spec.0.as_str()) else {
                continue;
            };
            let gm = gltf_meshes.get(h)?;
            if gm.primitives.len() != base_gm.primitives.len() {
                count_ok = false;
                break;
            }
            resolved_targets.push((spec.1, spec.2, gm));
        }
        if !count_ok || resolved_targets.is_empty() {
            continue;
        }
        for (prim_idx, prim) in base_gm.primitives.iter().enumerate() {
            let steps = resolved_targets
                .iter()
                .map(|(start, end, gm)| (*start, *end, gm.primitives[prim_idx].mesh.clone()))
                .collect();
            entries.push(LodEntry {
                base_id: prim.mesh.id(),
                base_max_m,
                steps,
            });
        }
    }
    Some(entries)
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn attach_import_lods(
    mut commands: Commands,
    server: Option<Res<AssetServer>>,
    gltfs: Option<Res<Assets<Gltf>>>,
    gltf_meshes: Option<Res<Assets<GltfMesh>>>,
    mut cache: Local<HashMap<&'static str, CachedLodAsset>>,
    roots: Query<(Entity, &ImportLodPath), Without<ImportLodDone>>,
    children_q: Query<&Children>,
    meshes_q: Query<
        (
            &ChildOf,
            &Mesh3d,
            &MeshMaterial3d<StandardMaterial>,
            &Transform,
            &Visibility,
            Has<NotShadowCaster>,
        ),
        (
            Without<SkinnedMesh>,
            Without<ImportLodSibling>,
            Without<VisibilityRange>,
        ),
    >,
) {
    let (Some(server), Some(gltfs), Some(gltf_meshes)) = (server, gltfs, gltf_meshes) else {
        return;
    };
    for (root, path) in (&roots).into_iter().take(MAX_ROOTS_PER_FRAME) {
        let state = cache
            .entry(path.0)
            .or_insert_with(|| CachedLodAsset::Loading(server.load::<Gltf>(path.0)));
        if let CachedLodAsset::Loading(handle) = state {
            let Some(gltf) = gltfs.get(handle) else {
                continue;
            };
            let Some(entries) = resolve_entries(gltf, &gltf_meshes) else {
                continue;
            };
            *state = if entries.is_empty() {
                CachedLodAsset::None
            } else {
                CachedLodAsset::Ready(entries)
            };
        }
        let entries = match state {
            CachedLodAsset::Ready(entries) => entries,
            CachedLodAsset::None => {
                commands.entity(root).insert(ImportLodDone);
                continue;
            }
            CachedLodAsset::Loading(_) => continue,
        };
        let mut saw_mesh = false;
        for desc in children_q.iter_descendants(root) {
            let Ok((parent, mesh3d, material, transform, visibility, no_shadow)) =
                meshes_q.get(desc)
            else {
                continue;
            };
            saw_mesh = true;
            let base_id = mesh3d.0.id();
            let Some(entry) = entries.iter().find(|e| e.base_id == base_id) else {
                continue;
            };
            commands
                .entity(desc)
                .insert(VisibilityRange::abrupt(0.0, entry.base_max_m));
            for (start, end, lod_mesh) in &entry.steps {
                let mut sibling = commands.spawn((
                    ChildOf(parent.0),
                    Mesh3d(lod_mesh.clone()),
                    material.clone(),
                    *transform,
                    *visibility,
                    VisibilityRange::abrupt(*start, *end),
                    ImportLodSibling,
                ));
                if no_shadow {
                    sibling.insert(NotShadowCaster);
                }
            }
        }
        if saw_mesh || children_q.get(root).is_ok_and(|c| !c.is_empty()) {
            commands.entity(root).insert(ImportLodDone);
        }
    }
}
