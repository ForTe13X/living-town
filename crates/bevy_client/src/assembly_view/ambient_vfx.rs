//! `v29f` Deterministic Real-Time CGI Atmospheric VFX Plugin (`AmbientVfxPlugin`).
//!
//! Adds cinema-grade yet ultra-lightweight GPU-instanced atmosphere to interior & extreme-biome
//! showcases while preserving 100% `--capture-fixed` determinism and `0` `Update` ambiguities:
//! - **Rising Steam & Geothermal Vapor Wisps** (`AmbientVfxKind::SteamWisp`) over cauldrons,
//!   meteoric woks, tea samovars, and thermal plunge pools.
//! - **Drifting Sunbeam Dust & Glacial Frost Motes** (`AmbientVfxKind::SunbeamMote` / `FrostCrystal`).
//! - **Harmonic Hearth & Candlelight Flicker** (`AmbientFlickerLight`) modulating point light
//!   intensity smoothly with deterministic multi-frequency sine harmonics (zero random jitter!).

use std::f32::consts::TAU;

use bevy::prelude::*;

/// Category of lightweight atmospheric particle spawned by showcase builders.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum AmbientVfxKind {
    SteamWisp,
    GeothermalPlume,
    SunbeamMote,
    FrostCrystal,
}

/// Declarative VFX emitter marker attached to a showcase root entity.
#[derive(Component, Clone, Copy, Debug)]
pub struct AmbientVfxParticle {
    pub kind: AmbientVfxKind,
    pub base_local: Vec3,
    pub phase_offset: f32,
    pub rise_height: f32,
    pub cycle_seconds: f32,
}

/// Deterministic harmonic firelight / candlelight intensity modulation on `PointLight`.
#[derive(Component, Clone, Copy, Debug)]
pub struct AmbientFlickerLight {
    pub base_intensity: f32,
    pub amplitude_frac: f32,
    pub phase_offset: f32,
}

#[derive(Resource, Default)]
struct AmbientVfxClock(f32);

pub struct AmbientVfxPlugin;

impl Plugin for AmbientVfxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AmbientVfxClock>()
            .add_systems(PostUpdate, animate_ambient_vfx);
    }
}

/// Spawn a rising column of soft translucent steam / vapor wisps or drifting motes under `parent`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_vfx_cluster(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    parent: Entity,
    kind: AmbientVfxKind,
    emitter_local: Vec3,
    count: usize,
    rise_height: f32,
    base_scale: f32,
) {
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
    let mesh = meshes.add(
        Sphere::new(base_scale)
            .mesh()
            .ico(1)
            .unwrap_or_else(|_| Mesh::from(Cuboid::from_length(base_scale * 1.4))),
    );
    let mat = materials.add(StandardMaterial {
        base_color,
        emissive,
        perceptual_roughness: roughness,
        alpha_mode: AlphaMode::Blend,
        unlit: matches!(
            kind,
            AmbientVfxKind::SunbeamMote | AmbientVfxKind::FrostCrystal
        ),
        ..default()
    });

    for idx in 0..count {
        let frac = idx as f32 / count.max(1) as f32;
        let angle = frac * TAU * 1.618;
        let spread = match kind {
            AmbientVfxKind::SteamWisp | AmbientVfxKind::GeothermalPlume => 0.16,
            AmbientVfxKind::SunbeamMote | AmbientVfxKind::FrostCrystal => 1.85,
        };
        let offset = Vec3::new(
            angle.cos() * spread * (0.4 + 0.6 * ((idx * 7) % 5) as f32 / 4.0),
            0.0,
            angle.sin() * spread * (0.4 + 0.6 * ((idx * 11) % 5) as f32 / 4.0),
        );
        let cycle = match kind {
            AmbientVfxKind::SteamWisp => 4.2,
            AmbientVfxKind::GeothermalPlume => 3.4,
            AmbientVfxKind::SunbeamMote | AmbientVfxKind::FrostCrystal => 8.5,
        };
        commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_translation(emitter_local + offset),
            bevy::light::NotShadowCaster,
            bevy::light::NotShadowReceiver,
            AmbientVfxParticle {
                kind,
                base_local: emitter_local + offset,
                phase_offset: frac,
                rise_height,
                cycle_seconds: cycle,
            },
            ChildOf(parent),
        ));
    }
}

fn animate_ambient_vfx(
    time: Res<Time>,
    mut clock: ResMut<AmbientVfxClock>,
    mut particles: Query<(&AmbientVfxParticle, &mut Transform)>,
    mut lights: Query<(&AmbientFlickerLight, &mut PointLight)>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.1);
    clock.0 += dt;
    let t = clock.0;

    for (p, mut tf) in &mut particles {
        let u = ((t / p.cycle_seconds.max(0.5)) + p.phase_offset).fract();
        match p.kind {
            AmbientVfxKind::SteamWisp | AmbientVfxKind::GeothermalPlume => {
                let sway_x = (u * TAU + p.phase_offset * 9.0).sin() * 0.14 * u;
                let sway_z = (u * TAU * 0.8 + p.phase_offset * 5.0).cos() * 0.12 * u;
                let y = p.base_local.y + u * p.rise_height;
                // Smooth fade-in then expand-and-dissipate envelope (zero pop at wrap!)
                let env = (u * std::f32::consts::PI).sin().clamp(0.05, 1.0);
                let expand = 0.65 + u * 1.15;
                tf.translation = Vec3::new(p.base_local.x + sway_x, y, p.base_local.z + sway_z);
                tf.scale = Vec3::new(expand * env, (0.85 + 0.55 * u) * env, expand * env);
            }
            AmbientVfxKind::SunbeamMote | AmbientVfxKind::FrostCrystal => {
                let theta = u * TAU + p.phase_offset * TAU;
                let dx = theta.sin() * 0.24;
                let dy = (theta * 0.7).cos() * 0.18 + (u - 0.5) * p.rise_height * 0.35;
                let dz = (theta * 1.3).cos() * 0.22;
                let pulse = 0.65 + 0.35 * (theta * 2.0).sin().abs();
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
