//! Building cutaway markers and orthographic actor-occlusion cue.
use super::*;

const CUE_CENTER_HEIGHT: f32 = 0.54;
const CUE_CAMERA_DEPTH: f32 = 2.0;

/// All pieces of one building share the same cutaway state, including across chunks.
#[derive(Component)]
pub struct Cutaway {
    pub building: Point,
    pub inside: bool,
}

impl Cutaway {
    pub fn visibility(&self, active: Option<Point>) -> Visibility {
        self.visibility_at(active, 0)
    }

    /// Compute cutaway visibility for an active building at storey `level`:
    /// - Inactive buildings always show their exterior shell (`!inside`) and hide interiors.
    /// - Active buildings always hide their full exterior shell (`!inside`) across ground,
    ///   upper storeys (`level > 0`), and below-grade cellars (`level < 0`).
    /// - Active interiors (`inside`) remain visible on ground and upper multi-storey cutaways
    ///   (`level >= 0`) and hide strictly on below-grade cellars (`level < 0`) so grade slabs
    ///   never roof over an excavated cellar.
    pub fn visibility_at(&self, active: Option<Point>, level: i8) -> Visibility {
        let is_active = active == Some(self.building);
        if self.inside {
            if is_active && level >= 0 {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            }
        } else if is_active {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        }
    }

    /// Per-storey cutaway visibility for multi-storey buildings (`level >= 0`) and below-grade
    /// cellars (`level < 0`): slices away the active storey's exterior walls, upper floors, and
    /// roof while retaining supporting exterior walls strictly below `active_level`.
    pub fn visibility_for_storey(
        &self,
        active: Option<Point>,
        active_level: i8,
        piece_level: i8,
    ) -> Visibility {
        let is_active = active == Some(self.building);
        if !is_active {
            return if self.inside {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            };
        }
        if self.inside {
            if piece_level == active_level || (active_level >= 0 && piece_level == 0) {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            }
        } else if active_level > 0 && piece_level >= 0 && piece_level < active_level {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    }
}

/// The second owner of a common wall. Its knee-height section is visible from within either home.
#[derive(Component)]
pub struct PartyWall(pub Point);

/// The actor whose position the orthographic camera follows.
#[derive(Component)]
pub struct OcclusionViewer;

/// A small silhouette rendered at the actor's screen position when a facade covers them.
#[derive(Component)]
pub struct OcclusionCue;

/// One exterior level of a regional building, in the parent chunk's coordinates.
#[derive(Component)]
pub struct RegionalOccluder {
    pub level: i8,
    pub storeys: u8,
}

/// Monotonically bumped when cutaway visibility changes so `update_occlusion_cue` can dirty-check.
#[derive(Resource, Default)]
pub struct CutawayEpoch(pub u64);

impl CutawayEpoch {
    pub fn bump(&mut self) {
        self.0 = self.0.wrapping_add(1);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct OcclusionDirtyKey {
    player_tile: Option<(Point, i8, Point)>,
    viewer_bits: [u32; 3],
    camera_affine_bits: [u32; 12],
    cutaway_epoch: u64,
}

#[derive(Resource, Default)]
pub struct OcclusionCache {
    last_key: Option<OcclusionDirtyKey>,
}

fn affine_bits(affine: Affine3A) -> [u32; 12] {
    let cols = affine.matrix3.to_cols_array();
    let tr = affine.translation.to_array();
    [
        cols[0].to_bits(),
        cols[1].to_bits(),
        cols[2].to_bits(),
        cols[3].to_bits(),
        cols[4].to_bits(),
        cols[5].to_bits(),
        cols[6].to_bits(),
        cols[7].to_bits(),
        cols[8].to_bits(),
        tr[0].to_bits(),
        tr[1].to_bits(),
        tr[2].to_bits(),
    ]
}

pub fn spawn_occlusion_cue(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    commands.spawn((
        OcclusionCue,
        Mesh3d(meshes.add(occlusion_cue_mesh())),
        MeshMaterial3d(materials.add(StandardMaterial {
            unlit: true,
            ..default()
        })),
        NotShadowCaster,
        Transform::IDENTITY,
        Visibility::Hidden,
    ));
}

type CueScope = (
    With<OcclusionCue>,
    Without<OcclusionViewer>,
    Without<Camera3d>,
    Without<RegionalOccluder>,
);

/// Run after rebasing and applying cutaways, while chunk roots still have their
/// current local transforms. Orthographic sight lines share the camera's direction.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn update_occlusion_cue(
    expedition: Option<Res<crate::Expedition>>,
    hud_vis: Option<Res<crate::hud::HudVisibility>>,
    cutaway_epoch: Option<Res<CutawayEpoch>>,
    viewer: Query<&Transform, With<OcclusionViewer>>,
    camera: Query<(&Transform, Option<&GlobalTransform>, Ref<Transform>), With<Camera3d>>,
    chunks: Query<&Transform, Without<OcclusionCue>>,
    exteriors: Query<(&Visibility, &ChildOf, &Aabb, &Mesh3d), With<RegionalOccluder>>,
    changed_exteriors: Query<(), (With<RegionalOccluder>, Changed<Visibility>)>,
    changed_chunks: Query<(), (Without<OcclusionCue>, Changed<Transform>)>,
    meshes: Res<Assets<Mesh>>,
    mut cue: Query<(&mut Visibility, &mut Transform), CueScope>,
    mut cache: Local<OcclusionCache>,
) {
    let (
        Ok(viewer),
        Ok((camera, camera_global, camera_ref)),
        Ok((mut visibility, mut cue_transform)),
    ) = (viewer.single(), camera.single(), cue.single_mut())
    else {
        return;
    };
    let camera_affine = match camera_global {
        Some(global) if !camera_ref.is_changed() => global.affine(),
        _ => camera.compute_affine(),
    };
    let viewer_pos = expedition
        .as_ref()
        .and_then(|e| crate::vehicle_rider_position(&e.world, e.render_origin))
        .unwrap_or(viewer.translation);
    let key = OcclusionDirtyKey {
        player_tile: expedition
            .as_ref()
            .map(|e| (e.world.player(), e.world.player_level(), e.render_origin)),
        viewer_bits: viewer_pos.to_array().map(f32::to_bits),
        camera_affine_bits: affine_bits(camera_affine),
        cutaway_epoch: cutaway_epoch.as_ref().map_or(0, |epoch| epoch.0),
    };
    if cache.last_key == Some(key) && changed_exteriors.is_empty() && changed_chunks.is_empty() {
        return;
    }
    cache.last_key = Some(key);

    let hide_for_exterior = std::env::var_os("HIDE_ARCHVIZ_PLAYER").is_some()
        || hud_vis.as_ref().is_some_and(|h| h.0 == Visibility::Hidden)
        || expedition.as_ref().is_some_and(|e| {
            e.is_archviz()
                || (e.force_exterior
                    && (e.world.active_building_plan().is_some()
                        || e.world.active_non_grid_building().is_some()))
        });
    let (ray, distance, transform) = orthographic_occlusion_view(viewer_pos, camera);
    let blocked = !hide_for_exterior
        && distance > CUE_CAMERA_DEPTH
        && exteriors.iter().any(|(visibility, root, bounds, mesh)| {
            if *visibility == Visibility::Hidden {
                return false;
            }
            let Ok(chunk) = chunks.get(root.parent()) else {
                return false;
            };
            let world_from_mesh = chunk.compute_affine();
            ray_aabb_intersection_3d(ray, &(*bounds).into(), &world_from_mesh)
                .is_some_and(|entry| entry < distance)
                && meshes.get(&mesh.0).is_some_and(|mesh| {
                    exterior_blocks_actor(mesh, &world_from_mesh, ray, distance)
                })
        });
    let next = if blocked {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    visibility.set_if_neq(next);
    if blocked {
        cue_transform.set_if_neq(transform);
    }
}

pub(super) fn orthographic_occlusion_view(
    actor_position: Vec3,
    camera: &Transform,
) -> (Ray3d, f32, Transform) {
    let subject = actor_position + Vec3::Y * CUE_CENTER_HEIGHT;
    let back = camera.back();
    let distance = (camera.translation - subject).dot(*back);
    let ray = Ray3d::new(subject + distance * *back, -back);
    let transform =
        Transform::from_translation(ray.get_point(CUE_CAMERA_DEPTH)).with_rotation(camera.rotation);
    (ray, distance, transform)
}

pub(super) fn exterior_blocks_actor(
    mesh: &Mesh,
    world_from_mesh: &Affine3A,
    ray: Ray3d,
    distance: f32,
) -> bool {
    // Assembly batches always have explicit triangle indices and float positions.
    let Ok(Indices::U32(indices)) = mesh.try_indices() else {
        return false;
    };
    let Some(positions) = mesh
        .try_attribute(Mesh::ATTRIBUTE_POSITION)
        .ok()
        .and_then(|v| v.as_float3())
    else {
        return false;
    };
    ray_mesh_intersection(
        ray,
        world_from_mesh,
        positions,
        None,
        Some(indices),
        None,
        Backfaces::Cull,
    )
    .is_some_and(|hit| hit.distance < distance - 0.025)
}

fn occlusion_cue_mesh() -> Mesh {
    let mut batch = Batch::default();
    let mut panel = |min: Vec2, max: Vec2, depth, tint| {
        batch.face(
            [
                min.extend(depth),
                Vec3::new(max.x, min.y, depth),
                max.extend(depth),
                Vec3::new(min.x, max.y, depth),
            ],
            color(tint, 1.0),
        );
    };
    let rim = [0.09, 0.12, 0.12];
    panel(Vec2::new(-0.16, 0.12), Vec2::new(0.16, 0.39), 0.0, rim);
    panel(Vec2::new(-0.25, -0.19), Vec2::new(0.25, 0.16), 0.0, rim);
    panel(Vec2::new(-0.18, -0.42), Vec2::new(0.18, -0.16), 0.0, rim);
    panel(
        Vec2::new(-0.11, 0.17),
        Vec2::new(0.11, 0.34),
        0.002,
        [1.0, 0.90, 0.62],
    );
    panel(
        Vec2::new(-0.20, -0.14),
        Vec2::new(0.20, 0.11),
        0.002,
        [0.97, 0.60, 0.31],
    );
    for x in [-0.12, 0.03] {
        panel(
            Vec2::new(x, -0.37),
            Vec3::new(x + 0.09, -0.14, 0.0).truncate(),
            0.002,
            [0.96, 0.80, 0.60],
        );
    }
    batch.into_mesh()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cutaway_visibility_supports_multi_storey_and_below_grade_cellars() {
        let active_id = Point::new(42, -18);
        let neighbor_id = Point::new(50, -18);
        let ext = Cutaway {
            building: active_id,
            inside: false,
        };
        let inside = Cutaway {
            building: active_id,
            inside: true,
        };
        let neighbor_ext = Cutaway {
            building: neighbor_id,
            inside: false,
        };
        let neighbor_in = Cutaway {
            building: neighbor_id,
            inside: true,
        };

        // Ground floor (level 0): active exterior hides, active inside shows.
        assert_eq!(ext.visibility_at(Some(active_id), 0), Visibility::Hidden);
        assert_eq!(
            inside.visibility_at(Some(active_id), 0),
            Visibility::Inherited
        );

        // Multi-storey upper floors (Floor +1 and Floor +3): active exterior stays hidden and
        // active interior remains enabled (`level >= 0`) instead of hiding when `level != 0`.
        for level in [1_i8, 3] {
            assert_eq!(
                ext.visibility_at(Some(active_id), level),
                Visibility::Hidden
            );
            assert_eq!(
                inside.visibility_at(Some(active_id), level),
                Visibility::Inherited
            );
        }

        // Below-grade cellar (level -1): both above-grade exterior and grade interior hide
        // so the excavated cellar cutaway is completely unobstructed.
        assert_eq!(ext.visibility_at(Some(active_id), -1), Visibility::Hidden);
        assert_eq!(
            inside.visibility_at(Some(active_id), -1),
            Visibility::Hidden
        );

        // Neighbors remain closed shells regardless of active building storey level.
        for level in [-1_i8, 0, 1, 3] {
            assert_eq!(
                neighbor_ext.visibility_at(Some(active_id), level),
                Visibility::Inherited
            );
            assert_eq!(
                neighbor_in.visibility_at(Some(active_id), level),
                Visibility::Hidden
            );
        }

        // Per-storey slicing keeps supporting walls strictly below active Floor +3 while
        // cutting Floor +3 walls, upper storeys, and roof cleanly.
        assert_eq!(
            ext.visibility_for_storey(Some(active_id), 3, 0),
            Visibility::Inherited
        );
        assert_eq!(
            ext.visibility_for_storey(Some(active_id), 3, 2),
            Visibility::Inherited
        );
        assert_eq!(
            ext.visibility_for_storey(Some(active_id), 3, 3),
            Visibility::Hidden
        );
        assert_eq!(
            ext.visibility_for_storey(Some(active_id), 3, 4),
            Visibility::Hidden
        );
        assert_eq!(
            inside.visibility_for_storey(Some(active_id), 3, 3),
            Visibility::Inherited
        );
        assert_eq!(
            inside.visibility_for_storey(Some(active_id), -1, -1),
            Visibility::Inherited
        );
        assert_eq!(
            inside.visibility_for_storey(Some(active_id), -1, 0),
            Visibility::Hidden
        );
        assert_eq!(
            ext.visibility_for_storey(Some(active_id), -1, 0),
            Visibility::Hidden
        );
    }
}
