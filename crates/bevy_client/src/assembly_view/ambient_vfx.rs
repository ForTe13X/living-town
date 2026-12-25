//! `v29f` Deterministic Real-Time CGI Atmospheric VFX Plugin (`AmbientVfxPlugin`).
//!
//! Adds cinema-grade yet ultra-lightweight pooled GPU-instanced atmosphere to interior &
//! extreme-biome showcases while preserving 100% `--capture-fixed` determinism, `0` `Update`
//! ambiguities, bounded `Assets<Mesh>`/`Assets<StandardMaterial>` budgets, wrapped f32 clock,
//! and real external KTX2 PBR textures:
//! - **Rising Steam & Geothermal Vapor Wisps** (`AmbientVfxKind::SteamWisp` / `GeothermalPlume`).
//! - **Drifting Sunbeam Dust & Glacial Frost Motes** (`AmbientVfxKind::SunbeamMote` / `FrostCrystal`).
//! - **Harmonic Hearth & Candlelight Flicker** (`AmbientFlickerLight`).
#![warn(clippy::unwrap_used)]

use std::f32::consts::TAU;

use bevy::prelude::*;

/// Periodic wrap period (1 hour) so long sessions never lose f32 clock precision.
pub const AMBIENT_VFX_TIME_WRAP_SECS: f32 = 3600.0;
/// Hard ceiling on pooled ambient VFX particle entities across all active emitters.
pub const MAX_AMBIENT_VFX_PARTICLES: usize = 128;

/// Category of lightweight atmospheric particle spawned by showcase builders.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum AmbientVfxKind {
    SteamWisp,
    GeothermalPlume,
    SunbeamMote,
    FrostCrystal,
}

impl AmbientVfxKind {
    const fn slot(self) -> usize {
        match self {
            Self::SteamWisp => 0,
            Self::GeothermalPlume => 1,
            Self::SunbeamMote => 2,
            Self::FrostCrystal => 3,
        }
    }
}

/// Declarative VFX particle component animated by [`AmbientVfxPlugin`].
#[derive(Component, Clone, Copy, Debug)]
pub struct AmbientVfxParticle {
    pub kind: AmbientVfxKind,
    pub base_local: Vec3,
    pub phase_offset: f32,
    pub rise_height: f32,
    pub cycle_seconds: f32,
    pub base_scale: f32,
}

/// Deterministic harmonic firelight / candlelight intensity modulation on `PointLight`.
#[derive(Component, Clone, Copy, Debug)]
pub struct AmbientFlickerLight {
    pub base_intensity: f32,
    pub amplitude_frac: f32,
    pub phase_offset: f32,
}

/// Shared asset cache and bounded entity pool preventing unbounded `Assets<Mesh>` /
/// `Assets<StandardMaterial>` growth and entity churn across ambient VFX clusters.
#[derive(Resource, Default, Debug)]
pub struct AmbientVfxPool {
    shared_unit_mesh: Option<Handle<Mesh>>,
    cached_materials: [Option<Handle<StandardMaterial>>; 4],
    active_entities: Vec<Entity>,
    recycled_count: u64,
}

impl AmbientVfxPool {
    /// Number of live pooled particle entities currently tracked (`<= MAX_AMBIENT_VFX_PARTICLES`).
    pub fn active_particle_count(&self) -> usize {
        self.active_entities.len()
    }

    /// Number of cached per-kind KTX2-textured `StandardMaterial` handles (`<= 4`).
    pub fn cached_material_count(&self) -> usize {
        self.cached_materials.iter().filter(|m| m.is_some()).count()
    }

    /// Whether the single shared unit-sphere VFX mesh has been initialized (`<= 1` mesh total).
    pub fn has_shared_mesh(&self) -> bool {
        self.shared_unit_mesh.is_some()
    }

    /// Total number of pooled particle entities recycled in place once the cap was reached.
    pub fn recycled_count(&self) -> u64 {
        self.recycled_count
    }

    /// Return the single cached unit ico-sphere VFX mesh handle, creating it once on first use.
    /// Shared across `AmbientVfxPool` and `SkuVfxPool` (`<= 1` sphere mesh total, `0 B` new VRAM).
    pub fn ensure_shared_unit_mesh(&mut self, meshes: &mut Assets<Mesh>) -> Handle<Mesh> {
        if let Some(handle) = self.shared_unit_mesh.clone() {
            return handle;
        }
        let handle = meshes.add(
            Sphere::new(1.0)
                .mesh()
                .ico(1)
                .unwrap_or_else(|_| Mesh::from(Cuboid::from_length(1.4))),
        );
        self.shared_unit_mesh = Some(handle.clone());
        handle
    }
}

/// Build a zero-new-VRAM `StandardMaterial` for pooled atmospheric or SKU interaction VFX,
/// reusing the existing `kits/surfaces/kettle-vapour-Diffuse.ktx2` or
/// `kits/surfaces/alpine-neve-snow-{Diffuse,arm}.ktx2` textures.
pub fn build_shared_vfx_material(
    materials: &mut Assets<StandardMaterial>,
    server: Option<&AssetServer>,
    use_vapor_texture: bool,
    base_color: Color,
    emissive: LinearRgba,
    roughness: f32,
    unlit: bool,
) -> Handle<StandardMaterial> {
    let (diffuse_tex, arm_tex) = if let Some(server) = server {
        if use_vapor_texture {
            (
                Some(server.load("kits/surfaces/kettle-vapour-Diffuse.ktx2")),
                None,
            )
        } else {
            (
                Some(server.load("kits/surfaces/alpine-neve-snow-Diffuse.ktx2")),
                Some(server.load("kits/surfaces/alpine-neve-snow-arm.ktx2")),
            )
        }
    } else {
        (Some(Handle::default()), Some(Handle::default()))
    };
    materials.add(StandardMaterial {
        base_color,
        base_color_texture: diffuse_tex,
        metallic_roughness_texture: arm_tex,
        emissive,
        perceptual_roughness: roughness,
        alpha_mode: AlphaMode::Blend,
        unlit,
        double_sided: use_vapor_texture,
        cull_mode: if use_vapor_texture {
            None
        } else {
            Some(bevy::render::render_resource::Face::Back)
        },
        ..default()
    })
}

#[derive(Resource, Default)]
struct AmbientVfxClock(f32);

/// Inspect the wrapped ambient VFX clock seconds (`[0.0, AMBIENT_VFX_TIME_WRAP_SECS)`).
pub fn ambient_vfx_clock_secs(world: &World) -> f32 {
    world.get_resource::<AmbientVfxClock>().map_or(0.0, |c| c.0)
}

pub struct AmbientVfxPlugin;

impl Plugin for AmbientVfxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AmbientVfxClock>()
            .init_resource::<AmbientVfxPool>()
            .add_systems(PostUpdate, animate_ambient_vfx);
    }
}

fn ensure_pool_assets(
    world: &mut World,
    kind: AmbientVfxKind,
) -> Option<(Handle<Mesh>, Handle<StandardMaterial>)> {
    if !world.contains_resource::<AmbientVfxPool>() {
        world.init_resource::<AmbientVfxPool>();
    }
    let existing_mesh = world.resource::<AmbientVfxPool>().shared_unit_mesh.clone();
    let mesh = if let Some(handle) = existing_mesh {
        handle
    } else {
        let handle = world.get_resource_mut::<Assets<Mesh>>()?.add(
            Sphere::new(1.0)
                .mesh()
                .ico(1)
                .unwrap_or_else(|_| Mesh::from(Cuboid::from_length(1.4))),
        );
        world.resource_mut::<AmbientVfxPool>().shared_unit_mesh = Some(handle.clone());
        handle
    };

    let slot = kind.slot();
    let existing_mat = world.resource::<AmbientVfxPool>().cached_materials[slot].clone();
    let mat = if let Some(handle) = existing_mat {
        handle
    } else {
        let (base_color, emissive, roughness) = match kind {
            AmbientVfxKind::SteamWisp => (
                Color::srgba(0.95, 0.96, 0.98, 0.24),
                LinearRgba::rgb(0.18, 0.19, 0.21),
                0.95,
            ),
            AmbientVfxKind::GeothermalPlume => (
                Color::srgba(1.0, 0.88, 0.72, 0.28),
                LinearRgba::rgb(0.42, 0.24, 0.10),
                0.92,
            ),
            AmbientVfxKind::SunbeamMote => (
                Color::srgba(1.0, 0.92, 0.68, 0.45),
                LinearRgba::rgb(0.55, 0.44, 0.20),
                0.60,
            ),
            AmbientVfxKind::FrostCrystal => (
                Color::srgba(0.78, 0.94, 1.0, 0.48),
                LinearRgba::rgb(0.28, 0.48, 0.68),
                0.35,
            ),
        };
        let (diffuse_tex, arm_tex) = if let Some(server) = world.get_resource::<AssetServer>() {
            (
                server.load("kits/surfaces/alpine-neve-snow-Diffuse.ktx2"),
                server.load("kits/surfaces/alpine-neve-snow-arm.ktx2"),
            )
        } else {
            (Handle::default(), Handle::default())
        };
        let handle = world
            .get_resource_mut::<Assets<StandardMaterial>>()?
            .add(StandardMaterial {
                base_color,
                base_color_texture: Some(diffuse_tex),
                metallic_roughness_texture: Some(arm_tex),
                emissive,
                perceptual_roughness: roughness,
                alpha_mode: AlphaMode::Blend,
                unlit: matches!(
                    kind,
                    AmbientVfxKind::SunbeamMote | AmbientVfxKind::FrostCrystal
                ),
                ..default()
            });
        world.resource_mut::<AmbientVfxPool>().cached_materials[slot] = Some(handle.clone());
        handle
    };

    Some((mesh, mat))
}

fn spawn_vfx_cluster_in_world(
    world: &mut World,
    parent: Entity,
    kind: AmbientVfxKind,
    emitter_local: Vec3,
    count: usize,
    rise_height: f32,
    base_scale: f32,
) {
    if count == 0 || world.get_entity(parent).is_err() {
        return;
    }
    let Some((mesh, mat)) = ensure_pool_assets(world, kind) else {
        return;
    };

    // Prune any despawned entities from previous showcases before drawing from the bounded pool.
    let live_ids: Vec<Entity> = world
        .resource::<AmbientVfxPool>()
        .active_entities
        .iter()
        .copied()
        .filter(|&ent| world.get_entity(ent).is_ok())
        .collect();
    world.resource_mut::<AmbientVfxPool>().active_entities = live_ids;

    let spread = match kind {
        AmbientVfxKind::SteamWisp | AmbientVfxKind::GeothermalPlume => 0.16,
        AmbientVfxKind::SunbeamMote | AmbientVfxKind::FrostCrystal => 1.85,
    };
    let cycle = match kind {
        AmbientVfxKind::SteamWisp => 4.2,
        AmbientVfxKind::GeothermalPlume => 3.4,
        AmbientVfxKind::SunbeamMote | AmbientVfxKind::FrostCrystal => 8.5,
    };
    let clamped_scale = base_scale.max(0.004);
    let capped_count = count.min(MAX_AMBIENT_VFX_PARTICLES);

    for idx in 0..capped_count {
        let frac = idx as f32 / capped_count.max(1) as f32;
        let angle = frac * TAU * 1.618;
        let offset = Vec3::new(
            angle.cos() * spread * (0.4 + 0.6 * ((idx * 7) % 5) as f32 / 4.0),
            0.0,
            angle.sin() * spread * (0.4 + 0.6 * ((idx * 11) % 5) as f32 / 4.0),
        );
        let particle = AmbientVfxParticle {
            kind,
            base_local: emitter_local + offset,
            phase_offset: frac,
            rise_height,
            cycle_seconds: cycle,
            base_scale: clamped_scale,
        };
        let transform = Transform::from_translation(emitter_local + offset)
            .with_scale(Vec3::splat(clamped_scale));

        let recycle = {
            let mut pool = world.resource_mut::<AmbientVfxPool>();
            if pool.active_entities.len() >= MAX_AMBIENT_VFX_PARTICLES {
                let oldest = pool.active_entities.remove(0);
                pool.recycled_count += 1;
                Some(oldest)
            } else {
                None
            }
        };

        if let Some(ent) = recycle
            && let Ok(mut entity_mut) = world.get_entity_mut(ent)
        {
            entity_mut.insert((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(mat.clone()),
                transform,
                particle,
                ChildOf(parent),
            ));
            world
                .resource_mut::<AmbientVfxPool>()
                .active_entities
                .push(ent);
            continue;
        }

        let ent = world
            .spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(mat.clone()),
                transform,
                bevy::light::NotShadowCaster,
                bevy::light::NotShadowReceiver,
                particle,
                ChildOf(parent),
            ))
            .id();
        world
            .resource_mut::<AmbientVfxPool>()
            .active_entities
            .push(ent);
    }
}

/// Spawn a rising column of pooled soft translucent steam / vapor wisps or drifting motes under `parent`.
/// Shares ONE cached unit mesh and at most `4` KTX2-textured `StandardMaterial` handles across all clusters.
#[allow(clippy::too_many_arguments)]
pub fn spawn_vfx_cluster(
    commands: &mut Commands,
    _meshes: &mut Assets<Mesh>,
    _materials: &mut Assets<StandardMaterial>,
    parent: Entity,
    kind: AmbientVfxKind,
    emitter_local: Vec3,
    count: usize,
    rise_height: f32,
    base_scale: f32,
) {
    commands.queue(move |world: &mut World| {
        spawn_vfx_cluster_in_world(
            world,
            parent,
            kind,
            emitter_local,
            count,
            rise_height,
            base_scale,
        );
    });
}

fn animate_ambient_vfx(
    time: Res<Time>,
    mut clock: ResMut<AmbientVfxClock>,
    mut particles: Query<(&AmbientVfxParticle, &mut Transform)>,
    mut lights: Query<(&AmbientFlickerLight, &mut PointLight)>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.1);
    clock.0 = (clock.0 + dt).rem_euclid(AMBIENT_VFX_TIME_WRAP_SECS);
    let t = clock.0;

    for (p, mut tf) in &mut particles {
        let u = ((t / p.cycle_seconds.max(0.5)) + p.phase_offset).fract();
        let s = p.base_scale.max(0.004);
        match p.kind {
            AmbientVfxKind::SteamWisp | AmbientVfxKind::GeothermalPlume => {
                let sway_x = (u * TAU + p.phase_offset * 9.0).sin() * 0.14 * u;
                let sway_z = (u * TAU * 0.8 + p.phase_offset * 5.0).cos() * 0.12 * u;
                let y = p.base_local.y + u * p.rise_height;
                // Smooth fade-in then expand-and-dissipate envelope (zero pop at wrap!)
                let env = (u * std::f32::consts::PI).sin().clamp(0.05, 1.0);
                let expand = 0.65 + u * 1.15;
                tf.translation = Vec3::new(p.base_local.x + sway_x, y, p.base_local.z + sway_z);
                tf.scale = Vec3::new(
                    expand * env * s,
                    (0.85 + 0.55 * u) * env * s,
                    expand * env * s,
                );
            }
            AmbientVfxKind::SunbeamMote | AmbientVfxKind::FrostCrystal => {
                let theta = u * TAU + p.phase_offset * TAU;
                let dx = theta.sin() * 0.24;
                let dy = (theta * 0.7).cos() * 0.18 + (u - 0.5) * p.rise_height * 0.35;
                let dz = (theta * 1.3).cos() * 0.22;
                let pulse = (0.65 + 0.35 * (theta * 2.0).sin().abs()) * s;
                tf.translation = p.base_local + Vec3::new(dx, dy, dz);
                tf.scale = Vec3::splat(pulse);
            }
        }
    }

    for (fl, mut pl) in &mut lights {
        let wave = (t * 4.3 + fl.phase_offset).sin() * 0.55
            + (t * 7.9 + fl.phase_offset * 2.3).sin() * 0.30
            + (t * 13.1 + fl.phase_offset * 0.7).cos() * 0.15;
        pl.intensity = fl.base_intensity * (1.0 + fl.amplitude_frac * wave);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambient_vfx_pool_caps_entities_and_reuses_shared_mesh_and_textured_materials() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .add_plugins(AmbientVfxPlugin);

        let root = app.world_mut().spawn(Transform::default()).id();
        // Spawn 20 clusters across all 4 kinds (200 requested particles -> capped & recycled at 128).
        let kinds = [
            AmbientVfxKind::SteamWisp,
            AmbientVfxKind::GeothermalPlume,
            AmbientVfxKind::SunbeamMote,
            AmbientVfxKind::FrostCrystal,
        ];
        for i in 0..20 {
            let kind = kinds[i % kinds.len()];
            spawn_vfx_cluster_in_world(
                app.world_mut(),
                root,
                kind,
                Vec3::new(i as f32 * 0.5, 1.0, 0.0),
                10,
                1.5,
                0.08 + (i as f32) * 0.01,
            );
        }

        let pool = app.world().resource::<AmbientVfxPool>();
        assert!(pool.has_shared_mesh());
        assert_eq!(pool.cached_material_count(), 4);
        assert_eq!(pool.active_particle_count(), MAX_AMBIENT_VFX_PARTICLES);
        assert_eq!(
            pool.recycled_count(),
            200 - MAX_AMBIENT_VFX_PARTICLES as u64
        );
        assert_eq!(
            app.world().resource::<Assets<Mesh>>().len(),
            1,
            "all ambient VFX clusters must share ONE unit sphere mesh"
        );
        assert_eq!(
            app.world().resource::<Assets<StandardMaterial>>().len(),
            4,
            "all ambient VFX clusters must reuse at most 4 cached KTX2-textured materials"
        );

        // Verify clock wraps safely below AMBIENT_VFX_TIME_WRAP_SECS after long sessions.
        app.world_mut().resource_mut::<AmbientVfxClock>().0 = AMBIENT_VFX_TIME_WRAP_SECS - 0.02;
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(0.05));
        app.update();
        let t = ambient_vfx_clock_secs(app.world());
        assert!(
            (0.0..AMBIENT_VFX_TIME_WRAP_SECS).contains(&t) && t < 1.0,
            "expected wrapped clock near 0.03s, got {t}"
        );
        assert_eq!(app.world().resource::<Assets<Mesh>>().len(), 1);
        assert_eq!(app.world().resource::<Assets<StandardMaterial>>().len(), 4);
    }
}
