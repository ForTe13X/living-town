//! Optional Bevy Solari hardware path-tracing integration (`--quality path-traced`).

use bevy::{
    camera::CameraMainTextureUsages,
    prelude::*,
    render::render_resource::TextureUsages,
    solari::{
        prelude::{RaytracingMesh3d, SolariLighting, SolariPlugins},
        realtime::SolariLightingPlugin,
    },
};

use super::quality::QualityTier;

/// Plugin that enables Bevy Solari raytraced lighting when `QualityTier::PathTraced` is selected.
pub struct SolariQualityPlugin;

impl Plugin for SolariQualityPlugin {
    fn build(&self, app: &mut App) {
        let tier = app
            .world()
            .get_resource::<QualityTier>()
            .copied()
            .unwrap_or_default();
        if tier != QualityTier::PathTraced {
            return;
        }
        // Headless MinimalPlugins tests do not run RenderPlugin; only attach SolariPlugins when rendering.
        if app.is_plugin_added::<bevy::render::RenderPlugin>()
            && !app.is_plugin_added::<SolariLightingPlugin>()
        {
            app.add_plugins(SolariPlugins);
        }
        app.add_systems(PostUpdate, tag_raytracing_meshes);
    }
}

/// Configure camera components required by `SolariLighting`.
pub(crate) fn configure_camera(camera: &mut EntityCommands) {
    camera.insert((
        CameraMainTextureUsages::default().with(TextureUsages::STORAGE_BINDING),
        Msaa::Off,
        SolariLighting::default(),
    ));
}

/// Tag newly spawned opaque `StandardMaterial` meshes with `RaytracingMesh3d` for Solari BLAS.
fn tag_raytracing_meshes(
    mut commands: Commands,
    tier: Res<QualityTier>,
    meshes: Query<
        (Entity, &Mesh3d),
        (
            With<MeshMaterial3d<StandardMaterial>>,
            Without<RaytracingMesh3d>,
        ),
    >,
) {
    if *tier != QualityTier::PathTraced {
        return;
    }
    for (entity, mesh) in &meshes {
        commands
            .entity(entity)
            .insert(RaytracingMesh3d(mesh.0.clone()));
    }
}
