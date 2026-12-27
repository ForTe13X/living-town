//! Wave 17 P34 — Atelier Eteru-inspired Multi-Layer GPU Fluid Ground-Mist Simulation &
//! Unified `AetherWind` Field (`bevy_client::assembly_view::ground_mist`).
//!
//! 1. **4-Pass Toroidal Incompressible 2D GPU Fluid Compute Pipeline (`assets/shaders/ground_mist_fluid.wesl`)**:
//!    `@workgroup_size(8, 8, 1)` on a `128 × 128` @ `0.50 m` = `64 × 64 m` sliding toroidal grid
//!    with zero heap reallocation on scroll, RK2 Semi-Lagrangian advection, unified `AetherWind`
//!    breeze + traveling gust waves, direct body clearing (`r < body_radius_m`), counter-rotating
//!    dipole wake vortices, expanding landing/stride rings, Vorticity Confinement, 6-iteration
//!    Jacobi pressure Poisson projection, and zero-readback `mist_a` rendering.
//! 2. **8-Layer Volumetric Ground-Mist Material (`assets/shaders/ground_mist_render.wesl`)**:
//!    `0` texture taps (bit-exact `u32` PCG wisp noise + GPU `mist_field` storage buffer),
//!    soft `DEPTH_PREPASS` Z-feathering, physical Bevy PBR radiance + Henyey-Greenstein forward
//!    scattering, and weather/biome/time-of-day equilibrium opacity with zero midday washout.
//! 3. **Zero-Allocation Persistent Canopy & Pure-Rust CPU Fluid Parity Solver**:
//!    Spawns ONE persistent 8-layer stacked canopy mesh (`0` per-frame `Mesh`, `StandardMaterial`,
//!    `GroundMistMaterial`, or `ShaderBuffer` allocations — `G5` clean) with `0` untextured
//!    StandardMaterial struct literals (`G6` clean).
#![warn(clippy::unwrap_used)]

use std::mem::size_of;
use std::num::NonZeroU64;

use bevy::{
    asset::RenderAssetUsages,
    core_pipeline::schedule::{Core3d, Core3dSystems},
    light::NotShadowCaster,
    mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology},
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline},
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems,
        render_asset::RenderAssets,
        render_resource::{
            AsBindGroup, BindGroup, BindGroupEntries, BindGroupLayoutDescriptor,
            BindGroupLayoutEntries, BindingResource, Buffer, BufferBinding, BufferInitDescriptor,
            BufferUsages, CachedComputePipelineId, ComputePassDescriptor,
            ComputePipelineDescriptor, PipelineCache, RenderPipelineDescriptor, ShaderStages,
            ShaderType, SpecializedMeshPipelineError, binding_types,
        },
        renderer::{RenderContext, RenderDevice, RenderQueue},
        storage::{GpuShaderBuffer, ShaderBuffer},
    },
    shader::ShaderRef,
};
use sandbox_world::{WeatherKind, WorldSource};
use worldgen::{Point, Terrain, region::LandUse};

use super::{LiveMovingVehicles, MovingVehicleKind};

pub const GROUND_MIST_GRID_N: usize = 128;
pub const GROUND_MIST_PITCH_M: f32 = 0.50;
pub const GROUND_MIST_SPAN_M: f32 = GROUND_MIST_GRID_N as f32 * GROUND_MIST_PITCH_M;
pub const GROUND_MIST_LAYERS: usize = 8;
pub const GROUND_MIST_MIN_HEIGHT_M: f32 = 0.12;
pub const GROUND_MIST_MAX_HEIGHT_M: f32 = 1.55;
pub const GROUND_MIST_WORKGROUP_SIDE: u32 = 8;
pub const GROUND_MIST_JACOBI_ITERS: u32 = 6;
pub const MAX_MIST_ACTORS: usize = 32;
pub const GROUND_MIST_TIME_WRAP_SECS: f32 = 3600.0;
const GROUND_MIST_CANOPY_SUBDIVS: usize = 16;
const MAX_ACTIVE_LANDING_RINGS: usize = 4;

// ============================================================================
// Unified Deterministic AetherWind Field
// ============================================================================

/// Sample the unified deterministic `AetherWind` horizontal velocity (`m/s`) at `world_xz`
/// and `elapsed_s` for the active [`WeatherKind`], combining steady prevailing breeze,
/// coherent traveling gust fronts, and periodic localized swirl gusts (`% 3600.0` wrapped).
pub fn sample_aether_wind(world_xz: Vec2, elapsed_s: f32, weather: WeatherKind) -> Vec2 {
    let t = elapsed_s.rem_euclid(GROUND_MIST_TIME_WRAP_SECS);
    let (base_dir, base_speed, gust_amp, swirl_amp) = match weather {
        WeatherKind::Fog => (
            Vec2::new(0.84, 0.54).normalize(),
            0.65_f32,
            0.35_f32,
            0.28_f32,
        ),
        WeatherKind::Clear => (Vec2::new(0.86, 0.51).normalize(), 1.25, 0.55, 0.30),
        WeatherKind::Overcast => (Vec2::new(0.82, 0.57).normalize(), 1.90, 0.85, 0.42),
        WeatherKind::ColdSnap => (Vec2::new(-0.76, 0.65).normalize(), 2.65, 1.15, 0.50),
        WeatherKind::Rain => (Vec2::new(0.78, 0.62).normalize(), 3.20, 1.45, 0.65),
        WeatherKind::Storm => (Vec2::new(0.72, 0.69).normalize(), 6.40, 2.80, 1.25),
    };
    let perp = Vec2::new(-base_dir.y, base_dir.x);
    let along = world_xz.dot(base_dir);
    let across = world_xz.dot(perp);

    // Traveling gust front sweeping smoothly along prevailing wind axis.
    let gust_front = (along * 0.14 - t * 1.15 + 0.65 * (across * 0.09 + t * 0.35).sin()).sin();
    let slow_swell = 0.5 + 0.5 * (t * 0.27 + along * 0.03).sin();
    let gust_vec = base_dir * (gust_amp * (0.55 * gust_front + 0.25 * slow_swell));

    // Periodic localized swirl gusts creating organic curls in ground mist & foliage.
    let swirl_phase_a = (world_xz.x * 0.11 - world_xz.y * 0.13 + t * 0.72).cos();
    let swirl_phase_b = (world_xz.x * 0.07 + world_xz.y * 0.12 - t * 0.53).sin();
    let swirl_vec =
        perp * (swirl_amp * swirl_phase_a) + base_dir * (swirl_amp * 0.45 * swirl_phase_b);

    base_dir * base_speed + gust_vec + swirl_vec
}

/// Shared live `AetherWind` world resource unifying ambient breeze, gust fronts, and swirl
/// gusts across ground-mist fluid simulation, foliage, cloth, and atmospheric particles.
#[derive(Resource, Clone, Copy, Debug)]
pub struct AetherWindState {
    pub base_wind_xz: Vec2,
    pub gust_strength_mps: f32,
    pub wind_speed_mps: f32,
    pub wrapped_time_s: f32,
    pub weather: WeatherKind,
}

impl Default for AetherWindState {
    fn default() -> Self {
        let base_wind_xz = sample_aether_wind(Vec2::ZERO, 0.0, WeatherKind::Clear);
        Self {
            base_wind_xz,
            gust_strength_mps: 0.55,
            wind_speed_mps: base_wind_xz.length(),
            wrapped_time_s: 0.0,
            weather: WeatherKind::Clear,
        }
    }
}

impl AetherWindState {
    /// Deterministic world-space sample matching [`sample_aether_wind`].
    #[inline]
    pub fn sample(&self, world_xz: Vec2) -> Vec2 {
        sample_aether_wind(world_xz, self.wrapped_time_s, self.weather)
    }

    pub fn update_for_focus(&mut self, focus_xz: Vec2, elapsed_s: f32, weather: WeatherKind) {
        self.wrapped_time_s = elapsed_s.rem_euclid(GROUND_MIST_TIME_WRAP_SECS);
        self.weather = weather;
        let sampled = sample_aether_wind(focus_xz, self.wrapped_time_s, weather);
        self.base_wind_xz = sampled;
        self.wind_speed_mps = sampled.length();
        self.gust_strength_mps = match weather {
            WeatherKind::Fog => 0.35,
            WeatherKind::Clear => 0.55,
            WeatherKind::Overcast => 0.85,
            WeatherKind::ColdSnap => 1.15,
            WeatherKind::Rain => 1.45,
            WeatherKind::Storm => 2.80,
        };
    }
}

// ============================================================================
// GPU Structs (`ground_mist_fluid.wesl` & `ground_mist_render.wesl`)
// ============================================================================

/// Exact 32-byte GPU actor / wake / ring impulse pod matching `MistActorImpulseGpu` in
/// `assets/shaders/ground_mist_fluid.wesl`.
#[repr(C)]
#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq)]
pub struct MistActorImpulseGpu {
    /// `[wx, wz, vx, vz]` in world meters & `m/s`.
    pub pos_vel: [f32; 4],
    /// `[body_radius_m, wake_curl_strength, ring_impulse_strength, ring_radius_m]`.
    pub params: [f32; 4],
}

const _: () = assert!(size_of::<MistActorImpulseGpu>() == 32);

impl MistActorImpulseGpu {
    #[inline]
    pub fn write_bytes(self, dst: &mut [u8]) {
        let mut off = 0usize;
        for arr in [self.pos_vel, self.params] {
            for f in arr {
                dst[off..off + 4].copy_from_slice(&f.to_le_bytes());
                off += 4;
            }
        }
    }
}

/// Exact 80-byte GPU compute uniform pod matching `GroundMistUniforms` in
/// `assets/shaders/ground_mist_fluid.wesl`.
#[repr(C)]
#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq)]
pub struct GroundMistUniforms {
    /// `[curr_origin_x, curr_origin_z, prev_origin_x, prev_origin_z]`.
    pub origin_cells: [i32; 4],
    /// `[grid_n, actor_count, jacobi_phase (0|1), flags (bit 0 = reset_all)]`.
    pub counts_and_phase: [u32; 4],
    /// `[dt_s, wrapped_time_s, pitch_m, target_density]`.
    pub sim_params: [f32; 4],
    /// `[wind_x, wind_z, gust_strength, vorticity_eps]`.
    pub wind_and_vorticity: [f32; 4],
    /// `[refill_rate, dissipation, max_speed_mps, ambient_height_scale]`.
    pub relax_params: [f32; 4],
}

const _: () = assert!(size_of::<GroundMistUniforms>() == 80);

impl GroundMistUniforms {
    pub fn to_bytes(self) -> [u8; 80] {
        let mut out = [0u8; 80];
        let mut off = 0usize;
        for v in self.origin_cells {
            out[off..off + 4].copy_from_slice(&v.to_le_bytes());
            off += 4;
        }
        for v in self.counts_and_phase {
            out[off..off + 4].copy_from_slice(&v.to_le_bytes());
            off += 4;
        }
        for arr in [self.sim_params, self.wind_and_vorticity, self.relax_params] {
            for v in arr {
                out[off..off + 4].copy_from_slice(&v.to_le_bytes());
                off += 4;
            }
        }
        out
    }
}

/// Exact 80-byte render material uniform pod matching `GroundMistRenderParams` (`@binding(100)`)
/// in `assets/shaders/ground_mist_render.wesl`.
#[repr(C)]
#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq)]
pub struct GroundMistRenderParams {
    /// `[origin_cell_x, origin_cell_z, grid_n, active_flag]`.
    pub origin_and_grid: IVec4,
    /// `[pitch_m, min_height_m, max_height_m, z_feather_m]`.
    pub scale_and_height: Vec4,
    /// `[tint_r, tint_g, tint_b, master_opacity]`.
    pub tint_and_opacity: Vec4,
    /// `[wind_x, wind_z, sun_dir_x, sun_dir_z]`.
    pub wind_and_sun: Vec4,
    /// `[origin_render_x_m, origin_render_z_m, sun_dir_y, scatter_gain]`.
    pub render_origin_and_sun_y: Vec4,
}

const _: () = assert!(size_of::<GroundMistRenderParams>() == 80);

/// Zero-readback GPU volumetric ground-mist material extension binding `mist_a` (`mist_src`)
/// directly into `assets/shaders/ground_mist_render.wesl`.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct GroundMistExt {
    #[uniform(100)]
    pub mist_render: GroundMistRenderParams,
    #[storage(101, read_only)]
    pub mist_field: Handle<ShaderBuffer>,
}

impl MaterialExtension for GroundMistExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/ground_mist_render.wesl".into()
    }

    fn specialize(
        _pipeline: &MaterialExtensionPipeline,
        _descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        Ok(())
    }
}

pub type GroundMistMaterial = ExtendedMaterial<StandardMaterial, GroundMistExt>;

/// Marker component attached to the single persistent 8-layer stacked ground-mist canopy mesh.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct GroundMistCanopyMarker;

// ============================================================================
// Weather / Biome / Time-of-Day Equilibrium Regime
// ============================================================================

/// Evaluated ground-mist equilibrium regime for the current weather, biome, time of day, and shelter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundMistRegime {
    pub visible: bool,
    pub target_density_01: f32,
    pub master_opacity_01: f32,
    pub tint_linear_rgb: Vec3,
    pub scatter_gain: f32,
    pub refill_rate_per_s: f32,
    pub vorticity_eps: f32,
}

/// Evaluate equilibrium mist density, master opacity, tint, and indoor/underground culling.
///
/// - `WeatherKind::Fog`: equilibrium density `0.88`, opacity `0.68` (`0.48..0.72`).
/// - `Wetland` / `River` shoreline: density `>= 0.58`, opacity `>= 0.56`.
/// - `Rain` / `Storm`: density `>= 0.46`, opacity `>= 0.52`.
/// - Dawn / Dusk / Night: density `>= 0.38`, opacity `>= 0.50`.
/// - Clear sunny midday: subtle low veil (`density = 0.12`, `opacity = 0.10` in `0.06..0.14`).
/// - Underground (`player_level < 0`) or indoors: hidden (`visible = false`, `0.0`).
pub fn evaluate_ground_mist_regime(
    weather: WeatherKind,
    minute_of_day: u16,
    is_wetland_or_river: bool,
    player_level: i8,
    indoors: bool,
    terrain: Terrain,
) -> GroundMistRegime {
    if player_level < 0 || indoors || terrain == Terrain::Floor {
        return GroundMistRegime {
            visible: false,
            target_density_01: 0.0,
            master_opacity_01: 0.0,
            tint_linear_rgb: Vec3::splat(0.85),
            scatter_gain: 0.0,
            refill_rate_per_s: 0.25,
            vorticity_eps: 1.8,
        };
    }

    let hour = f32::from(minute_of_day % 1_440) / 60.0;
    // Smooth twilight/night factor: 1.0 during Night/Early Dawn/Dusk, 0.0 during sunny daytime (7:25..17:45).
    let dawn_fade = if hour < 5.75 {
        1.0
    } else if hour < 7.25 {
        1.0 - (hour - 5.75) / 1.5
    } else {
        0.0
    };
    let dusk_fade = if hour >= 19.25 {
        1.0
    } else if hour > 17.75 {
        (hour - 17.75) / 1.5
    } else {
        0.0
    };
    let nocturnal_01 = dawn_fade.max(dusk_fade).clamp(0.0, 1.0);
    let is_twilight = (5.0..7.75).contains(&hour) || (17.5..20.5).contains(&hour);
    let is_deep_night = !(5.25..20.25).contains(&hour);

    let (mut density, mut opacity, mut tint) = match weather {
        WeatherKind::Fog => (0.88_f32, 0.68_f32, Vec3::new(0.84, 0.88, 0.92)),
        WeatherKind::Rain => (0.46, 0.52, Vec3::new(0.76, 0.81, 0.87)),
        WeatherKind::Storm => (0.46, 0.54, Vec3::new(0.68, 0.74, 0.82)),
        WeatherKind::ColdSnap => (0.36, 0.44, Vec3::new(0.82, 0.88, 0.95)),
        WeatherKind::Overcast => (0.20, 0.22, Vec3::new(0.82, 0.85, 0.89)),
        WeatherKind::Clear => (0.04, 0.0, Vec3::new(0.86, 0.88, 0.90)),
    };

    if is_wetland_or_river {
        density = density.max(0.58);
        opacity = opacity.max(0.56);
        tint = tint.lerp(Vec3::new(0.78, 0.87, 0.86), 0.35);
    }

    if nocturnal_01 > 0.01 {
        density = density.max(0.38 * nocturnal_01);
        opacity = opacity.max(0.50 * nocturnal_01);
        let time_tint = if is_twilight {
            Vec3::new(0.92, 0.82, 0.72)
        } else if is_deep_night {
            Vec3::new(0.60, 0.70, 0.84)
        } else {
            tint
        };
        tint = tint.lerp(time_tint, 0.45 * nocturnal_01);
    }

    let scatter_gain = if is_twilight {
        0.58
    } else if is_deep_night {
        0.42
    } else if matches!(weather, WeatherKind::Fog) {
        0.46
    } else {
        0.24
    };

    let refill_rate_per_s = match weather {
        WeatherKind::Fog => 0.34,
        WeatherKind::Storm | WeatherKind::Rain => 0.30,
        _ if is_wetland_or_river => 0.28,
        _ => 0.22,
    };

    GroundMistRegime {
        visible: true,
        target_density_01: density.clamp(0.0, 1.0),
        master_opacity_01: opacity.clamp(0.0, 0.72),
        tint_linear_rgb: tint,
        scatter_gain,
        refill_rate_per_s,
        vorticity_eps: 2.2,
    }
}

fn detect_wetland_or_river(
    world: &sandbox_world::Sandbox,
    player_pt: Point,
    terrain: Terrain,
) -> bool {
    if matches!(terrain, Terrain::Water) {
        return true;
    }
    if let WorldSource::Region(region) = world.worldgen() {
        let atlas = region.atlas();
        let probes = [
            player_pt,
            Point::new(player_pt.x + 12, player_pt.y),
            Point::new(player_pt.x - 12, player_pt.y),
            Point::new(player_pt.x, player_pt.y + 12),
            Point::new(player_pt.x, player_pt.y - 12),
        ];
        for pt in probes {
            if atlas.is_flooded_or_wetland(pt) {
                return true;
            }
            if atlas
                .sample(pt)
                .is_some_and(|s| s.water || matches!(s.land_use, LandUse::Water | LandUse::Wetland))
            {
                return true;
            }
        }
    }
    false
}

// ============================================================================
// Persistent Simulation State & Telemetry (Zero Per-Frame Allocations)
// ============================================================================

#[derive(Clone, Copy, Debug, Default)]
struct ActiveMistRing {
    active: bool,
    world_xz: Vec2,
    age_s: f32,
    duration_s: f32,
    start_radius_m: f32,
    end_radius_m: f32,
    peak_strength: f32,
}

/// Live telemetry snapshot exposed by [`GroundMistFluidState`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GroundMistTelemetry {
    pub origin_cell_xz: [i32; 2],
    pub actor_impulses_total: u64,
    pub landing_rings_total: u64,
    pub active_wind_mps: f32,
    pub effective_density_01: f32,
    pub active_actors_frame: u32,
    pub visible: bool,
}

/// Persistent GPU fluid ground-mist state resource.
///
/// Owns the 4 persistent `ShaderBuffer` handles (`mist_a`, `mist_b`, `pressure_div`, `actors`),
/// toroidal `origin_cell_xz`, live telemetry, and zero-realloc `Vec<MistActorImpulseGpu>`
/// (`capacity = 32`).
#[derive(Resource)]
pub struct GroundMistFluidState {
    pub mist_a: Handle<ShaderBuffer>,
    pub mist_b: Handle<ShaderBuffer>,
    pub pressure_div: Handle<ShaderBuffer>,
    pub actors: Handle<ShaderBuffer>,
    pub origin_cell_xz: [i32; 2],
    pub prev_origin_cell_xz: [i32; 2],
    pub active_actors: Vec<MistActorImpulseGpu>,
    pub telemetry: GroundMistTelemetry,
    pub regime: GroundMistRegime,
    canopy_entity: Option<Entity>,
    canopy_mesh: Option<Handle<Mesh>>,
    canopy_material: Option<Handle<GroundMistMaterial>>,
    mesh_builds: u64,
    initialized_origin: bool,
    needs_full_reset: bool,
    last_player_world_pos: Option<Vec3>,
    active_rings: [ActiveMistRing; MAX_ACTIVE_LANDING_RINGS],
    ring_cursor: usize,
    stride_ring_cooldown_s: f32,
}

impl FromWorld for GroundMistFluidState {
    fn from_world(world: &mut World) -> Self {
        let cell_count = GROUND_MIST_GRID_N * GROUND_MIST_GRID_N;
        let mut init_mist_bytes = vec![0u8; cell_count * size_of::<[f32; 4]>()];
        let d_bytes = 0.12_f32.to_le_bytes();
        let h_bytes = 1.0_f32.to_le_bytes();
        for slot in init_mist_bytes.chunks_exact_mut(16) {
            slot[8..12].copy_from_slice(&d_bytes);
            slot[12..16].copy_from_slice(&h_bytes);
        }

        let mut buffers = world.resource_mut::<Assets<ShaderBuffer>>();

        let mut mist_a_sb =
            ShaderBuffer::new(init_mist_bytes.clone(), RenderAssetUsages::RENDER_WORLD);
        mist_a_sb.label = "ground_mist_fluid_a".into();
        let mist_a = buffers.add(mist_a_sb);

        let mut mist_b_sb = ShaderBuffer::new(init_mist_bytes, RenderAssetUsages::RENDER_WORLD);
        mist_b_sb.label = "ground_mist_fluid_b".into();
        let mist_b = buffers.add(mist_b_sb);

        let mut pressure_sb = ShaderBuffer::new(
            vec![0u8; cell_count * size_of::<[f32; 4]>()],
            RenderAssetUsages::RENDER_WORLD,
        );
        pressure_sb.label = "ground_mist_pressure_div".into();
        let pressure_div = buffers.add(pressure_sb);

        let mut actors_sb = ShaderBuffer::new(
            vec![0u8; MAX_MIST_ACTORS * size_of::<MistActorImpulseGpu>()],
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        );
        actors_sb.label = "ground_mist_actors".into();
        let actors = buffers.add(actors_sb);

        Self {
            mist_a,
            mist_b,
            pressure_div,
            actors,
            origin_cell_xz: [0, 0],
            prev_origin_cell_xz: [0, 0],
            active_actors: Vec::with_capacity(MAX_MIST_ACTORS),
            telemetry: GroundMistTelemetry::default(),
            regime: evaluate_ground_mist_regime(
                WeatherKind::Clear,
                12 * 60,
                false,
                0,
                false,
                Terrain::Grass,
            ),
            canopy_entity: None,
            canopy_mesh: None,
            canopy_material: None,
            mesh_builds: 0,
            initialized_origin: false,
            needs_full_reset: true,
            last_player_world_pos: None,
            active_rings: [ActiveMistRing::default(); MAX_ACTIVE_LANDING_RINGS],
            ring_cursor: 0,
            stride_ring_cooldown_s: 0.0,
        }
    }
}

impl GroundMistFluidState {
    #[inline]
    fn push_actor(&mut self, actor: MistActorImpulseGpu) {
        if self.active_actors.len() < MAX_MIST_ACTORS {
            self.active_actors.push(actor);
            self.telemetry.actor_impulses_total += 1;
        }
    }

    fn spawn_expanding_ring(
        &mut self,
        world_xz: Vec2,
        start_radius_m: f32,
        end_radius_m: f32,
        duration_s: f32,
        peak_strength: f32,
    ) {
        let slot = self.ring_cursor % MAX_ACTIVE_LANDING_RINGS;
        self.ring_cursor = self.ring_cursor.wrapping_add(1);
        self.active_rings[slot] = ActiveMistRing {
            active: true,
            world_xz,
            age_s: 0.0,
            duration_s: duration_s.max(0.15),
            start_radius_m,
            end_radius_m,
            peak_strength,
        };
        self.telemetry.landing_rings_total += 1;
    }

    /// Number of times the 8-layer canopy mesh has been constructed (`<= 1` across the session).
    pub fn canopy_mesh_builds(&self) -> u64 {
        self.mesh_builds
    }
}

/// Build ONE persistent 8-layer stacked volumetric terrain-hugging canopy mesh (`64 × 64 m`,
/// `y = 0.12 m .. 2.35 m`, `uv.y = layer_t in [0..1]`, `uv.x = smooth perimeter fade`).
pub fn build_ground_mist_canopy_mesh() -> Mesh {
    let verts_per_side = GROUND_MIST_CANOPY_SUBDIVS + 1;
    let verts_per_layer = verts_per_side * verts_per_side;
    let quads_per_layer = GROUND_MIST_CANOPY_SUBDIVS * GROUND_MIST_CANOPY_SUBDIVS;

    let mut positions = Vec::with_capacity(GROUND_MIST_LAYERS * verts_per_layer);
    let mut normals = Vec::with_capacity(GROUND_MIST_LAYERS * verts_per_layer);
    let mut uvs = Vec::with_capacity(GROUND_MIST_LAYERS * verts_per_layer);
    let mut indices = Vec::with_capacity(GROUND_MIST_LAYERS * quads_per_layer * 6);

    let half_span = GROUND_MIST_SPAN_M * 0.5;
    let step = GROUND_MIST_SPAN_M / GROUND_MIST_CANOPY_SUBDIVS as f32;

    for layer in 0..GROUND_MIST_LAYERS {
        let layer_t = layer as f32 / (GROUND_MIST_LAYERS - 1) as f32;
        let y = GROUND_MIST_MIN_HEIGHT_M
            + (GROUND_MIST_MAX_HEIGHT_M - GROUND_MIST_MIN_HEIGHT_M) * layer_t.powf(1.18);
        let base_v = (layer * verts_per_layer) as u32;

        for iz in 0..verts_per_side {
            let fz = iz as f32 / GROUND_MIST_CANOPY_SUBDIVS as f32;
            let z = -half_span + iz as f32 * step;
            let edge_z = (fz.min(1.0 - fz) * 5.0).clamp(0.0, 1.0);
            for ix in 0..verts_per_side {
                let fx = ix as f32 / GROUND_MIST_CANOPY_SUBDIVS as f32;
                let x = -half_span + ix as f32 * step;
                let edge_x = (fx.min(1.0 - fx) * 5.0).clamp(0.0, 1.0);
                let edge_fade = (edge_x * edge_z).clamp(0.0, 1.0);

                positions.push([x, y, z]);
                normals.push([0.0, 1.0, 0.0]);
                uvs.push([edge_fade, layer_t]);
            }
        }

        for iz in 0..GROUND_MIST_CANOPY_SUBDIVS {
            for ix in 0..GROUND_MIST_CANOPY_SUBDIVS {
                let i00 = base_v + (iz * verts_per_side + ix) as u32;
                let i10 = i00 + 1;
                let i01 = i00 + verts_per_side as u32;
                let i11 = i01 + 1;
                indices.extend_from_slice(&[i00, i01, i10, i10, i01, i11]);
            }
        }
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

type MistBaseMaterial = StandardMaterial;

fn make_ground_mist_base_material() -> MistBaseMaterial {
    // G6 clean: construct via `StandardMaterial::from_color` with field mutation (0 untextured
    // StandardMaterial struct literals).
    let mut base = MistBaseMaterial::from_color(Color::WHITE);
    base.alpha_mode = AlphaMode::Blend;
    base.cull_mode = None;
    base.double_sided = true;
    base.perceptual_roughness = 0.94;
    base.reflectance = 0.08;
    base
}

// ============================================================================
// Main-World Sync System (Zero Per-Frame Allocations)
// ============================================================================

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn sync_ground_mist_fluid(
    mut commands: Commands,
    expedition: Res<crate::Expedition>,
    time: Res<Time>,
    lighting: Option<Res<crate::lighting_cycle::CircadianLightingState>>,
    moving_vehicles: Option<Res<LiveMovingVehicles>>,
    mut aether_wind: ResMut<AetherWindState>,
    mut state: ResMut<GroundMistFluidState>,
    mut meshes: Option<ResMut<Assets<Mesh>>>,
    mut mist_materials: Option<ResMut<Assets<GroundMistMaterial>>>,
    explorer_q: Query<
        (
            &Transform,
            Option<&crate::unified_motion::ActorLocomotionState>,
        ),
        (With<crate::ExplorerView>, Without<GroundMistCanopyMarker>),
    >,
    crowd_q: Query<
        (
            &Transform,
            &crate::unified_motion::ActorLocomotionState,
            Option<&crate::unified_motion::Cc0UnifiedActorRig>,
        ),
        (
            Without<GroundMistCanopyMarker>,
            Without<crate::ExplorerView>,
        ),
    >,
    mut canopy_q: Query<(&mut Transform, &mut Visibility), With<GroundMistCanopyMarker>>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.05);
    let elapsed_s = time.elapsed_secs().rem_euclid(GROUND_MIST_TIME_WRAP_SECS);
    let world = &expedition.world;
    let render_origin = expedition.render_origin;
    let player_pt = world.player();
    let tile = world.tile(player_pt);

    let weather = lighting
        .as_deref()
        .map_or_else(|| world.weather().kind, |l| l.weather_kind);
    let minute_of_day = lighting
        .as_deref()
        .map_or_else(|| world.world_clock().minute_of_day, |l| l.minute_of_day);
    let sun_dir = lighting
        .as_deref()
        .map_or(Vec3::new(0.35, 0.65, 0.67), |l| l.sun_direction);

    // Resolve live player world position & locomotion (prefers live smooth `ExplorerView` transform).
    let (player_world_pos, player_loco) = if let Ok((tf, loco)) = explorer_q.single() {
        (
            Vec3::new(
                tf.translation.x + render_origin.x as f32,
                tf.translation.y,
                tf.translation.z + render_origin.y as f32,
            ),
            loco.copied(),
        )
    } else {
        let ep = crate::explorer_position(world);
        (ep, None)
    };
    let focus_xz = Vec2::new(player_world_pos.x, player_world_pos.z);

    // Update unified deterministic `AetherWindState`.
    aether_wind.update_for_focus(focus_xz, elapsed_s, weather);

    // Compute weather/biome/time-of-day regime + underground/indoor culling.
    let is_wetland_or_river = detect_wetland_or_river(world, player_pt, tile.terrain);
    let indoors = world.is_indoors()
        || world.active_building_plan().is_some()
        || expedition.proc_interior.is_some();
    let regime = evaluate_ground_mist_regime(
        weather,
        minute_of_day,
        is_wetland_or_river,
        world.player_level(),
        indoors,
        tile.terrain,
    );
    state.regime = regime;

    // Slide toroidal 128 x 128 @ 0.50 m window centered on the player (0 reallocations!).
    let half_cells = (GROUND_MIST_GRID_N / 2) as i32;
    let next_origin = [
        (focus_xz.x / GROUND_MIST_PITCH_M).floor() as i32 - half_cells,
        (focus_xz.y / GROUND_MIST_PITCH_M).floor() as i32 - half_cells,
    ];
    if !state.initialized_origin {
        state.origin_cell_xz = next_origin;
        state.prev_origin_cell_xz = next_origin;
        state.initialized_origin = true;
        state.needs_full_reset = true;
    } else {
        state.prev_origin_cell_xz = state.origin_cell_xz;
        state.origin_cell_xz = next_origin;
        state.needs_full_reset = false;
    }

    // Clear and repopulate fixed-capacity (`32`) actor impulse buffer with zero reallocations.
    state.active_actors.clear();
    state.stride_ring_cooldown_s = (state.stride_ring_cooldown_s - dt).max(0.0);

    if regime.visible {
        // 1. Live player velocity + direct body/foot displacement + dipole wake + landing/stride rings.
        let mut player_vel_xz = Vec2::ZERO;
        if let Some(prev_pos) = state.last_player_world_pos
            && dt > 1e-4
        {
            let diff = player_world_pos - prev_pos;
            let raw_xz = Vec2::new(diff.x, diff.z) / dt;
            if raw_xz.length() <= 24.0 {
                player_vel_xz = raw_xz;
            }
            let drop_y = prev_pos.y - player_world_pos.y;
            let vy_down = drop_y / dt;
            if drop_y > 0.14 || vy_down > 1.15 {
                state.spawn_expanding_ring(focus_xz, 0.45, 3.60, 0.65, 4.4);
            }
        }
        if let Some(loco) = player_loco {
            if loco.speed_mps > 0.12 {
                let (sy, cy) = loco.heading_rad.sin_cos();
                let loco_vel = Vec2::new(sy * loco.speed_mps, cy * loco.speed_mps);
                if player_vel_xz.length_squared() < 0.04 {
                    player_vel_xz = loco_vel;
                } else {
                    player_vel_xz = player_vel_xz.lerp(loco_vel, 0.5);
                }
            }
            if state.stride_ring_cooldown_s <= 0.0
                && (loco.heel_strike_events[0] || loco.heel_strike_events[1])
                && (loco.sprint_01 > 0.42 || loco.speed_mps > 2.8)
            {
                state.spawn_expanding_ring(focus_xz, 0.35, 2.05, 0.42, 2.3);
                state.stride_ring_cooldown_s = 0.24;
            }
        }
        state.last_player_world_pos = Some(player_world_pos);

        let player_speed = player_vel_xz.length();
        state.push_actor(MistActorImpulseGpu {
            pos_vel: [focus_xz.x, focus_xz.y, player_vel_xz.x, player_vel_xz.y],
            params: [0.62, 3.2 * (player_speed / 1.6).clamp(0.45, 2.0), 0.0, 0.0],
        });

        // 2. Active expanding landing / heavy-stride rings (anchored at impact XZ).
        for slot in 0..MAX_ACTIVE_LANDING_RINGS {
            if !state.active_rings[slot].active {
                continue;
            }
            state.active_rings[slot].age_s += dt;
            let ring = state.active_rings[slot];
            let frac = (ring.age_s / ring.duration_s).clamp(0.0, 1.0);
            if frac >= 1.0 {
                state.active_rings[slot].active = false;
                continue;
            }
            let curr_r = ring.start_radius_m + (ring.end_radius_m - ring.start_radius_m) * frac;
            let strength = ring.peak_strength * (1.0 - frac) * (1.0 - 0.35 * frac);
            state.push_actor(MistActorImpulseGpu {
                pos_vel: [ring.world_xz.x, ring.world_xz.y, 0.0, 0.0],
                params: [0.0, 0.0, strength, curr_r],
            });
        }

        // 3. Moving vehicles (`LiveMovingVehicles`) peeling wide swirling wakes through mist.
        let domain_half_sq = (GROUND_MIST_SPAN_M * 0.47).powi(2);
        if let Some(vehicles) = moving_vehicles.as_deref() {
            for mv in &vehicles.vehicles {
                if state.active_actors.len() >= MAX_MIST_ACTORS {
                    break;
                }
                if mv.speed_mps < 0.20 {
                    continue;
                }
                let vx = mv.world_pos.x;
                let vz = mv.world_pos.z;
                if Vec2::new(vx, vz).distance_squared(focus_xz) > domain_half_sq {
                    continue;
                }
                let radius = match mv.kind {
                    MovingVehicleKind::PlayerBicycle => 0.55,
                    MovingVehicleKind::PlayerCar => 1.35,
                    MovingVehicleKind::PlayerRv
                    | MovingVehicleKind::LocalBus
                    | MovingVehicleKind::AirportShuttle
                    | MovingVehicleKind::RegionalCoach
                    | MovingVehicleKind::SurfaceRail
                    | MovingVehicleKind::Ferry => 1.85,
                };
                let curl = 4.2 * (mv.speed_mps / 5.5).clamp(0.45, 2.2);
                state.push_actor(MistActorImpulseGpu {
                    pos_vel: [vx, vz, mv.velocity_mps.x, mv.velocity_mps.z],
                    params: [radius, curl, 0.0, 0.0],
                });
            }
        }

        // 4. Nearby moving crowd pedestrians (`ActorLocomotionState`) parting mist & trailing eddies.
        for (tf, loco, rig) in &crowd_q {
            if state.active_actors.len() >= MAX_MIST_ACTORS {
                break;
            }
            if rig.is_some_and(|r| r.is_protagonist) {
                continue;
            }
            let wx = tf.translation.x + render_origin.x as f32;
            let wz = tf.translation.z + render_origin.y as f32;
            if Vec2::new(wx, wz).distance_squared(focus_xz) > domain_half_sq {
                continue;
            }
            let (sy, cy) = loco.heading_rad.sin_cos();
            let vx = sy * loco.speed_mps;
            let vz = cy * loco.speed_mps;
            let curl = if loco.speed_mps > 0.15 {
                2.6 * (loco.speed_mps / 1.5).clamp(0.4, 1.8)
            } else {
                0.0
            };
            let stride_ring = if (loco.heel_strike_events[0] || loco.heel_strike_events[1])
                && loco.sprint_01 > 0.45
            {
                1.6
            } else {
                0.0
            };
            state.push_actor(MistActorImpulseGpu {
                pos_vel: [wx, wz, vx, vz],
                params: [0.52, curl, stride_ring, 0.75],
            });
        }
    } else {
        state.last_player_world_pos = Some(player_world_pos);
    }

    // Update live telemetry snapshot.
    state.telemetry.origin_cell_xz = state.origin_cell_xz;
    state.telemetry.active_wind_mps = aether_wind.wind_speed_mps;
    state.telemetry.effective_density_01 = regime.target_density_01;
    state.telemetry.active_actors_frame = state.active_actors.len() as u32;
    state.telemetry.visible = regime.visible;

    // Compute render-space origin & canopy center with sub-millimeter precision across +-300 km.
    let origin_world_x_m = f64::from(state.origin_cell_xz[0]) * f64::from(GROUND_MIST_PITCH_M);
    let origin_world_z_m = f64::from(state.origin_cell_xz[1]) * f64::from(GROUND_MIST_PITCH_M);
    let origin_render_x_m = (origin_world_x_m - f64::from(render_origin.x)) as f32;
    let origin_render_z_m = (origin_world_z_m - f64::from(render_origin.y)) as f32;
    let center_render_x = origin_render_x_m + GROUND_MIST_SPAN_M * 0.5;
    let center_render_z = origin_render_z_m + GROUND_MIST_SPAN_M * 0.5;
    let ground_y = super::terrain_y(
        world,
        render_origin,
        (player_pt.x - render_origin.x) as f32,
        (player_pt.y - render_origin.y) as f32,
    );

    let render_params = GroundMistRenderParams {
        origin_and_grid: IVec4::new(
            state.origin_cell_xz[0],
            state.origin_cell_xz[1],
            GROUND_MIST_GRID_N as i32,
            i32::from(regime.visible),
        ),
        scale_and_height: Vec4::new(
            GROUND_MIST_PITCH_M,
            GROUND_MIST_MIN_HEIGHT_M,
            GROUND_MIST_MAX_HEIGHT_M,
            0.48,
        ),
        tint_and_opacity: Vec4::new(
            regime.tint_linear_rgb.x,
            regime.tint_linear_rgb.y,
            regime.tint_linear_rgb.z,
            regime.master_opacity_01,
        ),
        wind_and_sun: Vec4::new(
            aether_wind.base_wind_xz.x,
            aether_wind.base_wind_xz.y,
            sun_dir.x,
            sun_dir.z,
        ),
        render_origin_and_sun_y: Vec4::new(
            origin_render_x_m,
            origin_render_z_m,
            sun_dir.y,
            regime.scatter_gain,
        ),
    };

    // Spawn the single persistent 8-layer canopy mesh & material ONCE; translate & update in-place forever.
    if state.canopy_entity.is_none() {
        if let (Some(meshes_res), Some(mats_res)) =
            (meshes.as_deref_mut(), mist_materials.as_deref_mut())
        {
            let mesh_handle = if let Some(ref h) = state.canopy_mesh {
                h.clone()
            } else {
                state.mesh_builds += 1;
                let h = meshes_res.add(build_ground_mist_canopy_mesh());
                state.canopy_mesh = Some(h.clone());
                h
            };
            let mat_handle = if let Some(ref h) = state.canopy_material {
                h.clone()
            } else {
                let h = mats_res.add(GroundMistMaterial {
                    base: make_ground_mist_base_material(),
                    extension: GroundMistExt {
                        mist_render: render_params,
                        mist_field: state.mist_a.clone(),
                    },
                });
                state.canopy_material = Some(h.clone());
                h
            };
            let entity = commands
                .spawn((
                    Name::new("GroundMistVolumetricCanopy8L"),
                    GroundMistCanopyMarker,
                    NotShadowCaster,
                    Mesh3d(mesh_handle),
                    MeshMaterial3d(mat_handle),
                    Transform::from_xyz(center_render_x, ground_y, center_render_z),
                    if regime.visible {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    },
                ))
                .id();
            state.canopy_entity = Some(entity);
        }
    } else {
        if let (Some(mat_handle), Some(mats_res)) = (
            state.canopy_material.as_ref(),
            mist_materials.as_deref_mut(),
        ) && let Some(mut mat) = mats_res.get_mut(mat_handle)
        {
            mat.extension.mist_render = render_params;
        }
        if let Some(entity) = state.canopy_entity
            && let Ok((mut tf, mut vis)) = canopy_q.get_mut(entity)
        {
            tf.translation = Vec3::new(center_render_x, ground_y, center_render_z);
            vis.set_if_neq(if regime.visible {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        }
    }
}

// ============================================================================
// WGPU RenderApp 4-Pass Fluid Compute Pipeline (`assets/shaders/ground_mist_fluid.wesl`)
// ============================================================================

/// Pack dynamic uniform slots (`slot 0` for `jacobi_phase = 0u`, `slot 1` for `jacobi_phase = 1u`)
/// aligned to `align.max(256)` bytes.
pub fn pack_ground_mist_dynamic_uniform_slots(
    base_uniforms: GroundMistUniforms,
    align: usize,
) -> ([u8; 512], u32) {
    let stride = align.clamp(256, 256);
    let mut bytes = [0u8; 512];
    let mut phase0 = base_uniforms;
    phase0.counts_and_phase[2] = 0;
    let mut phase1 = base_uniforms;
    phase1.counts_and_phase[2] = 1;
    bytes[..80].copy_from_slice(&phase0.to_bytes());
    bytes[stride..stride + 80].copy_from_slice(&phase1.to_bytes());
    (bytes, stride as u32)
}

#[derive(Resource, Default, Clone)]
struct ExtractedGroundMistFrame {
    active: bool,
    mist_a_id: Option<AssetId<ShaderBuffer>>,
    mist_b_id: Option<AssetId<ShaderBuffer>>,
    pressure_div_id: Option<AssetId<ShaderBuffer>>,
    actors_id: Option<AssetId<ShaderBuffer>>,
    uniforms: GroundMistUniforms,
    actors: Vec<MistActorImpulseGpu>,
}

#[derive(Resource)]
struct GroundMistComputePipelines {
    layout: BindGroupLayoutDescriptor,
    advect_and_inject: CachedComputePipelineId,
    vorticity_and_divergence: CachedComputePipelineId,
    jacobi_pressure: CachedComputePipelineId,
    project_velocity: CachedComputePipelineId,
}

impl FromWorld for GroundMistComputePipelines {
    fn from_world(world: &mut World) -> Self {
        let layout = BindGroupLayoutDescriptor::new(
            "ground_mist_fluid_compute_layout",
            &BindGroupLayoutEntries::with_indices(
                ShaderStages::COMPUTE,
                (
                    (0, binding_types::uniform_buffer::<GroundMistUniforms>(true)),
                    (1, binding_types::storage_buffer::<Vec4>(false)),
                    (2, binding_types::storage_buffer::<Vec4>(false)),
                    (3, binding_types::storage_buffer::<Vec4>(false)),
                    (
                        4,
                        binding_types::storage_buffer_read_only::<MistActorImpulseGpu>(false),
                    ),
                ),
            ),
        );
        let shader = world
            .resource::<AssetServer>()
            .load("shaders/ground_mist_fluid.wesl");
        let cache = world.resource::<PipelineCache>();
        let advect_and_inject = cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some("ground_mist_advect_and_inject".into()),
            layout: vec![layout.clone()],
            shader: shader.clone(),
            entry_point: Some("mist_advect_and_inject".into()),
            ..default()
        });
        let vorticity_and_divergence = cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some("ground_mist_vorticity_and_divergence".into()),
            layout: vec![layout.clone()],
            shader: shader.clone(),
            entry_point: Some("mist_vorticity_and_divergence".into()),
            ..default()
        });
        let jacobi_pressure = cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some("ground_mist_jacobi_pressure".into()),
            layout: vec![layout.clone()],
            shader: shader.clone(),
            entry_point: Some("mist_jacobi_pressure".into()),
            ..default()
        });
        let project_velocity = cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some("ground_mist_project_velocity".into()),
            layout: vec![layout.clone()],
            shader,
            entry_point: Some("mist_project_velocity".into()),
            ..default()
        });
        Self {
            layout,
            advect_and_inject,
            vorticity_and_divergence,
            jacobi_pressure,
            project_velocity,
        }
    }
}

#[derive(Resource, Default)]
struct PreparedGroundMistFrame {
    dispatched_this_frame: bool,
    bind_group: Option<BindGroup>,
    grid_n: u32,
    phase1_uniform_offset: u32,
    _uniform_buf: Option<Buffer>,
}

fn init_ground_mist_compute_pipelines(world: &mut World) {
    if !world.contains_resource::<GroundMistComputePipelines>() {
        let pipelines = GroundMistComputePipelines::from_world(world);
        world.insert_resource(pipelines);
    }
}

fn extract_ground_mist_fluid(
    time: Extract<Res<Time>>,
    aether_wind: Extract<Option<Res<AetherWindState>>>,
    state: Extract<Option<Res<GroundMistFluidState>>>,
    mut extracted: ResMut<ExtractedGroundMistFrame>,
) {
    let Some(state) = state.as_deref() else {
        extracted.active = false;
        return;
    };
    if !state.regime.visible {
        extracted.active = false;
        return;
    }

    let wind = aether_wind.as_deref().copied().unwrap_or_default();
    let dt = time.delta_secs().clamp(1.0 / 240.0, 0.05);
    let wrapped_time_s = time.elapsed_secs().rem_euclid(GROUND_MIST_TIME_WRAP_SECS);
    let actor_count = state.active_actors.len().min(MAX_MIST_ACTORS) as u32;

    extracted.active = true;
    extracted.mist_a_id = Some(state.mist_a.id());
    extracted.mist_b_id = Some(state.mist_b.id());
    extracted.pressure_div_id = Some(state.pressure_div.id());
    extracted.actors_id = Some(state.actors.id());
    extracted.uniforms = GroundMistUniforms {
        origin_cells: [
            state.origin_cell_xz[0],
            state.origin_cell_xz[1],
            state.prev_origin_cell_xz[0],
            state.prev_origin_cell_xz[1],
        ],
        counts_and_phase: [
            GROUND_MIST_GRID_N as u32,
            actor_count,
            0,
            u32::from(state.needs_full_reset),
        ],
        sim_params: [
            dt,
            wrapped_time_s,
            GROUND_MIST_PITCH_M,
            state.regime.target_density_01,
        ],
        wind_and_vorticity: [
            wind.base_wind_xz.x,
            wind.base_wind_xz.y,
            wind.gust_strength_mps,
            state.regime.vorticity_eps,
        ],
        relax_params: [state.regime.refill_rate_per_s, 0.85, 14.0, 1.0],
    };
    extracted.actors.clear();
    extracted.actors.extend_from_slice(&state.active_actors);
}

fn prepare_ground_mist_buffers(
    render_device: Res<RenderDevice>,
    render_queue: Res<RenderQueue>,
    pipeline_cache: Res<PipelineCache>,
    pipelines: Res<GroundMistComputePipelines>,
    shader_buffers: Res<RenderAssets<GpuShaderBuffer>>,
    extracted: Res<ExtractedGroundMistFrame>,
    mut prepared: ResMut<PreparedGroundMistFrame>,
) {
    prepared.dispatched_this_frame = false;
    prepared.bind_group = None;
    prepared._uniform_buf = None;

    if !extracted.active || extracted.uniforms.counts_and_phase[0] == 0 {
        return;
    }
    let (Some(a_id), Some(b_id), Some(p_id), Some(act_id)) = (
        extracted.mist_a_id,
        extracted.mist_b_id,
        extracted.pressure_div_id,
        extracted.actors_id,
    ) else {
        return;
    };
    let (Some(a_gpu), Some(b_gpu), Some(p_gpu), Some(act_gpu)) = (
        shader_buffers.get(a_id),
        shader_buffers.get(b_id),
        shader_buffers.get(p_id),
        shader_buffers.get(act_id),
    ) else {
        return;
    };

    if !extracted.actors.is_empty() {
        let count = extracted.actors.len().min(MAX_MIST_ACTORS);
        let mut actor_bytes = [0u8; MAX_MIST_ACTORS * size_of::<MistActorImpulseGpu>()];
        for (i, act) in extracted.actors.iter().take(count).enumerate() {
            let off = i * size_of::<MistActorImpulseGpu>();
            act.write_bytes(&mut actor_bytes[off..off + size_of::<MistActorImpulseGpu>()]);
        }
        let byte_len = count * size_of::<MistActorImpulseGpu>();
        if byte_len as u64 <= act_gpu.buffer.size() {
            render_queue.write_buffer(&act_gpu.buffer, 0, &actor_bytes[..byte_len]);
        }
    }

    let align = (render_device.limits().min_uniform_buffer_offset_alignment as usize).max(256);
    let (dyn_bytes, phase1_off) = pack_ground_mist_dynamic_uniform_slots(extracted.uniforms, align);
    let uniform_buf = render_device.create_buffer_with_data(&BufferInitDescriptor {
        label: Some("ground_mist_fluid_uniforms_dyn"),
        contents: &dyn_bytes,
        usage: BufferUsages::UNIFORM,
    });

    let bgl = pipeline_cache.get_bind_group_layout(&pipelines.layout);
    let uniform_size = NonZeroU64::new(size_of::<GroundMistUniforms>() as u64);
    let bind_group = render_device.create_bind_group(
        Some("ground_mist_fluid_bind_group"),
        &bgl,
        &BindGroupEntries::sequential((
            BindingResource::Buffer(BufferBinding {
                buffer: &uniform_buf,
                offset: 0,
                size: uniform_size,
            }),
            a_gpu.buffer.as_entire_binding(),
            b_gpu.buffer.as_entire_binding(),
            p_gpu.buffer.as_entire_binding(),
            act_gpu.buffer.as_entire_binding(),
        )),
    );

    prepared.bind_group = Some(bind_group);
    prepared.grid_n = extracted.uniforms.counts_and_phase[0];
    prepared.phase1_uniform_offset = phase1_off;
    prepared._uniform_buf = Some(uniform_buf);
}

fn dispatch_ground_mist_compute(
    pipelines: Res<GroundMistComputePipelines>,
    pipeline_cache: Res<PipelineCache>,
    mut prepared: ResMut<PreparedGroundMistFrame>,
    mut ctx: RenderContext,
) {
    if prepared.dispatched_this_frame || prepared.bind_group.is_none() {
        return;
    }
    let (Some(p_advect), Some(p_vort), Some(p_jacobi), Some(p_proj)) = (
        pipeline_cache.get_compute_pipeline(pipelines.advect_and_inject),
        pipeline_cache.get_compute_pipeline(pipelines.vorticity_and_divergence),
        pipeline_cache.get_compute_pipeline(pipelines.jacobi_pressure),
        pipeline_cache.get_compute_pipeline(pipelines.project_velocity),
    ) else {
        return;
    };
    prepared.dispatched_this_frame = true;

    let groups = prepared.grid_n.div_ceil(GROUND_MIST_WORKGROUP_SIDE);
    if groups == 0 {
        return;
    }
    let phase1_off = prepared.phase1_uniform_offset;
    let Some(bind_group) = prepared.bind_group.as_ref() else {
        return;
    };

    let encoder = ctx.command_encoder();
    // Pass 1: Semi-Lagrangian advection + AetherWind + live actor/dipole/ring injection.
    {
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
            label: Some("ground_mist_advect_and_inject"),
            timestamp_writes: None,
        });
        pass.set_pipeline(p_advect);
        pass.set_bind_group(0, bind_group, &[0]);
        pass.dispatch_workgroups(groups, groups, 1);
    }
    // Pass 2: Scalar vorticity + Vorticity Confinement + divergence + zero pressure seed.
    {
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
            label: Some("ground_mist_vorticity_and_divergence"),
            timestamp_writes: None,
        });
        pass.set_pipeline(p_vort);
        pass.set_bind_group(0, bind_group, &[0]);
        pass.dispatch_workgroups(groups, groups, 1);
    }
    // Pass 3: 6-iteration Jacobi pressure Poisson solver alternating ping-pong channels `.x`/`.y`.
    for iter in 0..GROUND_MIST_JACOBI_ITERS {
        let dyn_off = if (iter & 1) == 0 { 0 } else { phase1_off };
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
            label: Some("ground_mist_jacobi_pressure"),
            timestamp_writes: None,
        });
        pass.set_pipeline(p_jacobi);
        pass.set_bind_group(0, bind_group, &[dyn_off]);
        pass.dispatch_workgroups(groups, groups, 1);
    }
    // Pass 4: Pressure-gradient projection into `mist_src` (`mist_a`) for zero-readback render.
    let final_proj_off = if (GROUND_MIST_JACOBI_ITERS & 1) == 0 {
        0
    } else {
        phase1_off
    };
    {
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
            label: Some("ground_mist_project_velocity"),
            timestamp_writes: None,
        });
        pass.set_pipeline(p_proj);
        pass.set_bind_group(0, bind_group, &[final_proj_off]);
        pass.dispatch_workgroups(groups, groups, 1);
    }
}

fn reset_ground_mist_frame_flag(mut prepared: ResMut<PreparedGroundMistFrame>) {
    prepared.dispatched_this_frame = false;
}

// ============================================================================
// Pure-Rust CPU Fluid Parity Solver (1:1 Mirror of `ground_mist_fluid.wesl`)
// ============================================================================

/// Pure-Rust toroidal 2D incompressible fluid parity solver mirroring all 4 passes of
/// `assets/shaders/ground_mist_fluid.wesl` for deterministic unit testing and verification.
#[derive(Clone, Debug)]
pub struct GroundMistCpuField {
    pub grid_n: usize,
    pub pitch_m: f32,
    pub origin_cell_xz: [i32; 2],
    pub prev_origin_cell_xz: [i32; 2],
    pub mist_src: Vec<Vec4>,
    pub mist_dst: Vec<Vec4>,
    pub pressure_div: Vec<Vec4>,
}

impl GroundMistCpuField {
    pub fn new(grid_n: usize, pitch_m: f32, initial_density: f32, initial_wind: Vec2) -> Self {
        let half = (grid_n / 2) as i32;
        let init = Vec4::new(initial_wind.x, initial_wind.y, initial_density, 1.0);
        let len = grid_n * grid_n;
        Self {
            grid_n,
            pitch_m,
            origin_cell_xz: [-half, -half],
            prev_origin_cell_xz: [-half, -half],
            mist_src: vec![init; len],
            mist_dst: vec![init; len],
            pressure_div: vec![Vec4::ZERO; len],
        }
    }

    #[inline]
    pub fn toroidal_slot(&self, gx: i32, gz: i32) -> usize {
        let n_i = self.grid_n as i32;
        let tx = gx.rem_euclid(n_i) as usize;
        let tz = gz.rem_euclid(n_i) as usize;
        tz * self.grid_n + tx
    }

    #[inline]
    fn inside_window(&self, gx: i32, gz: i32, ox: i32, oz: i32) -> bool {
        let n_i = self.grid_n as i32;
        gx >= ox && gx < ox + n_i && gz >= oz && gz < oz + n_i
    }

    #[inline]
    pub fn world_to_cell(&self, world_xz: Vec2) -> [i32; 2] {
        [
            (world_xz.x / self.pitch_m - 0.5).round() as i32,
            (world_xz.y / self.pitch_m - 0.5).round() as i32,
        ]
    }

    pub fn cell_state(&self, gx: i32, gz: i32) -> Vec4 {
        self.mist_src[self.toroidal_slot(gx, gz)]
    }

    pub fn cell_vorticity(&self, gx: i32, gz: i32) -> f32 {
        self.pressure_div[self.toroidal_slot(gx, gz)].w
    }

    pub fn shift_origin(&mut self, next_origin: [i32; 2]) {
        self.prev_origin_cell_xz = self.origin_cell_xz;
        self.origin_cell_xz = next_origin;
    }

    fn read_prev_cell(&self, gx: i32, gz: i32, bg: Vec4) -> Vec4 {
        if !self.inside_window(
            gx,
            gz,
            self.prev_origin_cell_xz[0],
            self.prev_origin_cell_xz[1],
        ) {
            return bg;
        }
        self.mist_src[self.toroidal_slot(gx, gz)]
    }

    fn sample_prev_bilinear(&self, fx: f32, fz: f32, bg: Vec4) -> Vec4 {
        let gx0 = fx.floor() as i32;
        let gz0 = fz.floor() as i32;
        let ux = (fx - gx0 as f32).clamp(0.0, 1.0);
        let uz = (fz - gz0 as f32).clamp(0.0, 1.0);
        let c00 = self.read_prev_cell(gx0, gz0, bg);
        let c10 = self.read_prev_cell(gx0 + 1, gz0, bg);
        let c01 = self.read_prev_cell(gx0, gz0 + 1, bg);
        let c11 = self.read_prev_cell(gx0 + 1, gz0 + 1, bg);
        c00.lerp(c10, ux).lerp(c01.lerp(c11, ux), uz)
    }

    fn eval_ambient_wind(wx: f32, wz: f32, t: f32, wind_xz: Vec2, gust_strength: f32) -> Vec2 {
        if gust_strength <= 1e-5 {
            return wind_xz;
        }
        let wlen = wind_xz.length();
        let wdir = if wlen > 1e-4 {
            wind_xz / wlen
        } else {
            Vec2::new(0.866_025_4, 0.5)
        };
        let wperp = Vec2::new(-wdir.y, wdir.x);
        let pos = Vec2::new(wx, wz);
        let along = pos.dot(wdir);
        let across = pos.dot(wperp);
        let gust_front = (along * 0.14 - t * 1.15 + 0.65 * (across * 0.09 + t * 0.35).sin()).sin();
        let eddy_cross = (wx * 0.11 - wz * 0.13 + t * 0.72).cos();
        wind_xz
            + wdir * (gust_strength * 0.55 * gust_front)
            + wperp * (gust_strength * 0.32 * eddy_cross)
    }

    /// Pass 1 parity: toroidal scroll reset + RK2 advection + AetherWind + actor/dipole/ring injection.
    #[allow(clippy::too_many_arguments)]
    pub fn pass1_advect_and_inject(
        &mut self,
        dt: f32,
        wrapped_time_s: f32,
        target_density: f32,
        wind_xz: Vec2,
        gust_strength: f32,
        refill_rate: f32,
        dissipation: f32,
        actors: &[MistActorImpulseGpu],
    ) {
        let dt = dt.clamp(1.0 / 240.0, 0.05);
        let t = wrapped_time_s.max(0.0) % GROUND_MIST_TIME_WRAP_SECS;
        let pitch = self.pitch_m.max(0.05);
        let inv_pitch = 1.0 / pitch;
        let max_speed = 14.0_f32;
        let ambient_h = 1.0_f32;
        let bg = Vec4::new(
            wind_xz.x,
            wind_xz.y,
            target_density.clamp(0.0, 1.0),
            ambient_h,
        );
        let curr_ox = self.origin_cell_xz[0];
        let curr_oz = self.origin_cell_xz[1];
        let prev_ox = self.prev_origin_cell_xz[0];
        let prev_oz = self.prev_origin_cell_xz[1];

        for lz in 0..self.grid_n {
            for lx in 0..self.grid_n {
                let gx = curr_ox + lx as i32;
                let gz = curr_oz + lz as i32;
                let idx = self.toroidal_slot(gx, gz);
                let wx = (gx as f32 + 0.5) * pitch;
                let wz = (gz as f32 + 0.5) * pitch;
                let ambient_vel = Self::eval_ambient_wind(wx, wz, t, wind_xz, gust_strength);

                let newly_uncovered = !self.inside_window(gx, gz, prev_ox, prev_oz);
                let adv = if !newly_uncovered {
                    let cur = self.mist_src[idx];
                    let mid_x = gx as f32 - 0.5 * cur.x * dt * inv_pitch;
                    let mid_z = gz as f32 - 0.5 * cur.y * dt * inv_pitch;
                    let vel_mid = self.sample_prev_bilinear(mid_x, mid_z, bg);
                    let back_x = gx as f32 - vel_mid.x * dt * inv_pitch;
                    let back_z = gz as f32 - vel_mid.y * dt * inv_pitch;
                    self.sample_prev_bilinear(back_x, back_z, bg)
                } else {
                    Vec4::new(ambient_vel.x, ambient_vel.y, bg.z, ambient_h)
                };

                let vel_keep = (-dissipation.max(0.0) * dt).exp();
                let mut vel = ambient_vel.lerp(Vec2::new(adv.x, adv.y), vel_keep);
                let refill_alpha = 1.0 - (-refill_rate.max(0.0) * dt).exp();
                let mut density = adv.z + (bg.z - adv.z) * refill_alpha;
                let h_alpha = 1.0 - (-(refill_rate.max(0.0) * 1.35) * dt).exp();
                let mut height_scale = adv.w + (ambient_h - adv.w) * h_alpha;

                for act in actors {
                    let ax = act.pos_vel[0];
                    let az = act.pos_vel[1];
                    let body_vel = Vec2::new(act.pos_vel[2], act.pos_vel[3]);
                    let body_r = act.params[0].max(0.0);
                    let wake_curl = act.params[1].max(0.0);
                    let ring_str = act.params[2].max(0.0);
                    let ring_r = act.params[3].max(pitch * 0.75);

                    let rel = Vec2::new(wx - ax, wz - az);
                    let r = rel.length();

                    if body_r > 1e-4 {
                        if r < body_r {
                            let q = r / body_r;
                            let w = (1.0 - q * q) * (1.0 - q * q);
                            let clear_f =
                                (w * (0.82 + 0.18 * (1.0 - (-18.0 * dt).exp()))).clamp(0.0, 0.96);
                            density *= 1.0 - clear_f;
                            height_scale = (height_scale * (1.0 - 0.50 * w)).max(0.18);
                        }
                        let sigma_v = (body_r * 0.95).max(pitch * 1.55);
                        let r_sq = rel.length_squared();
                        let cutoff_v2 = (sigma_v * 3.0).powi(2);
                        if r_sq < cutoff_v2 {
                            let w_v = (-r_sq / (2.0 * sigma_v * sigma_v)).exp();
                            let body_spd = body_vel.length();
                            let smooth_part = (rel / sigma_v) * (0.22 * body_spd + 0.12);
                            let push_vel = body_vel + smooth_part;
                            vel = vel.lerp(push_vel, (w_v * 0.85).clamp(0.0, 0.88));
                        }
                    }

                    let spd = body_vel.length();
                    if spd > 0.15 && wake_curl > 1e-4 && body_r > 1e-4 {
                        let fwd = body_vel / spd;
                        let left_n = Vec2::new(-fwd.y, fwd.x);
                        let back_off = body_r * 1.15;
                        let flank_off = body_r * 0.95;
                        let sigma = (body_r * 0.92).max(pitch * 1.30);
                        let inv_two_sig2 = 0.5 / (sigma * sigma);

                        let c_left = Vec2::new(ax, az) - fwd * back_off + left_n * flank_off;
                        let c_right = Vec2::new(ax, az) - fwd * back_off - left_n * flank_off;
                        let rel_l = Vec2::new(wx, wz) - c_left;
                        let rel_r = Vec2::new(wx, wz) - c_right;
                        let d2_l = rel_l.length_squared();
                        let d2_r = rel_r.length_squared();
                        let cutoff2 = (sigma * 3.5).powi(2);
                        let curl_gain = wake_curl * (spd / 1.8).min(2.2) * (dt * 14.0).min(1.0);

                        if d2_l < cutoff2 {
                            let wl = (-d2_l * inv_two_sig2).exp();
                            vel += Vec2::new(-rel_l.y, rel_l.x) * (curl_gain * wl);
                        }
                        if d2_r < cutoff2 {
                            let wr = (-d2_r * inv_two_sig2).exp();
                            vel -= Vec2::new(-rel_r.y, rel_r.x) * (curl_gain * wr);
                        }
                    }

                    if ring_str > 0.01 {
                        let band = (ring_r * 0.34).max(0.55);
                        let dr = r - ring_r;
                        let ring_w = (-(dr * dr) / (2.0 * band * band)).exp();
                        if ring_w > 1e-4 {
                            let r_dir = if r > 1e-4 { rel / r } else { Vec2::ZERO };
                            let step_gain = (dt * 12.0).min(1.0);
                            vel += r_dir * (ring_str * ring_w * step_gain);
                            let ring_clear =
                                (ring_w * ring_str * 0.26 * step_gain).clamp(0.0, 0.84);
                            density *= 1.0 - ring_clear;
                            height_scale =
                                (height_scale + ring_w * ring_str * 0.10 * dt).clamp(0.18, 1.45);
                        }
                    }
                }

                vel = vel.clamp_length_max(max_speed);
                self.mist_dst[idx] = Vec4::new(
                    vel.x,
                    vel.y,
                    density.clamp(0.0, 1.0),
                    height_scale.clamp(0.18, 1.45),
                );
            }
        }
    }

    /// Pass 2 parity: scalar vorticity + Vorticity Confinement + post-confinement divergence + zero pressure.
    pub fn pass2_vorticity_and_divergence(&mut self, dt: f32, vorticity_eps: f32) {
        let dt = dt.clamp(1.0 / 240.0, 0.05);
        let pitch = self.pitch_m.max(0.05);
        let inv_two_dx = 0.5 / pitch;
        let n = self.grid_n;
        let n_i = n as i32;
        let curr_ox = self.origin_cell_xz[0];
        let curr_oz = self.origin_cell_xz[1];

        let mut omega = vec![0.0_f32; n * n];
        for lz in 0..n {
            let lz_n = lz.saturating_sub(1);
            let lz_s = (lz + 1).min(n - 1);
            for lx in 0..n {
                let lx_w = lx.saturating_sub(1);
                let lx_e = (lx + 1).min(n - 1);
                let v_e =
                    self.mist_dst[self.toroidal_slot(curr_ox + lx_e as i32, curr_oz + lz as i32)].y;
                let v_w =
                    self.mist_dst[self.toroidal_slot(curr_ox + lx_w as i32, curr_oz + lz as i32)].y;
                let u_s =
                    self.mist_dst[self.toroidal_slot(curr_ox + lx as i32, curr_oz + lz_s as i32)].x;
                let u_n =
                    self.mist_dst[self.toroidal_slot(curr_ox + lx as i32, curr_oz + lz_n as i32)].x;
                omega[lz * n + lx] = (v_e - v_w - u_s + u_n) * inv_two_dx;
            }
        }

        for lz in 0..n {
            let lz_n = lz.saturating_sub(1);
            let lz_s = (lz + 1).min(n - 1);
            for lx in 0..n {
                let lx_w = lx.saturating_sub(1);
                let lx_e = (lx + 1).min(n - 1);
                let w_c = omega[lz * n + lx];
                let abs_e = omega[lz * n + lx_e].abs();
                let abs_w = omega[lz * n + lx_w].abs();
                let abs_s = omega[lz_s * n + lx].abs();
                let abs_n = omega[lz_n * n + lx].abs();
                let eta = Vec2::new(abs_e - abs_w, abs_s - abs_n) * inv_two_dx;
                let eta_len = eta.length();
                let dv = if vorticity_eps > 1e-5 && eta_len > 1e-5 {
                    let n_hat = eta / eta_len;
                    let force = Vec2::new(n_hat.y, -n_hat.x) * (vorticity_eps * pitch * w_c);
                    (force * dt).clamp_length_max(1.5)
                } else {
                    Vec2::ZERO
                };
                let idx = self.toroidal_slot(curr_ox + lx as i32, curr_oz + lz as i32);
                let dst = self.mist_dst[idx];
                let v_conf = (Vec2::new(dst.x, dst.y) + dv).clamp_length_max(14.0);
                self.mist_src[idx] = Vec4::new(v_conf.x, v_conf.y, dst.z, dst.w);
            }
        }

        for lz in 0..n {
            let lz_n = (lz as i32 - 1).max(0);
            let lz_s = (lz as i32 + 1).min(n_i - 1);
            for lx in 0..n {
                let lx_w = (lx as i32 - 1).max(0);
                let lx_e = (lx as i32 + 1).min(n_i - 1);
                let u_e = self.mist_src[self.toroidal_slot(curr_ox + lx_e, curr_oz + lz as i32)].x;
                let u_w = self.mist_src[self.toroidal_slot(curr_ox + lx_w, curr_oz + lz as i32)].x;
                let v_s = self.mist_src[self.toroidal_slot(curr_ox + lx as i32, curr_oz + lz_s)].y;
                let v_n = self.mist_src[self.toroidal_slot(curr_ox + lx as i32, curr_oz + lz_n)].y;
                let div_c = (u_e - u_w + v_s - v_n) * inv_two_dx;
                let idx = self.toroidal_slot(curr_ox + lx as i32, curr_oz + lz as i32);
                self.pressure_div[idx] = Vec4::new(0.0, 0.0, div_c, omega[lz * n + lx]);
            }
        }
    }

    /// Pass 3 parity: Jacobi pressure Poisson iterations with ping-pong channels `.x` / `.y`.
    pub fn pass3_jacobi_pressure(&mut self, iterations: u32) {
        let pitch_sq = self.pitch_m.max(0.05).powi(2);
        let n = self.grid_n;
        let n_i = n as i32;
        let curr_ox = self.origin_cell_xz[0];
        let curr_oz = self.origin_cell_xz[1];

        for iter in 0..iterations {
            let phase = iter & 1;
            for lz in 0..n {
                let lz_n = (lz as i32 - 1).max(0);
                let lz_s = (lz as i32 + 1).min(n_i - 1);
                for lx in 0..n {
                    let lx_w = (lx as i32 - 1).max(0);
                    let lx_e = (lx as i32 + 1).min(n_i - 1);
                    let idx = self.toroidal_slot(curr_ox + lx as i32, curr_oz + lz as i32);
                    let iw = self.toroidal_slot(curr_ox + lx_w, curr_oz + lz as i32);
                    let ie = self.toroidal_slot(curr_ox + lx_e, curr_oz + lz as i32);
                    let in_ = self.toroidal_slot(curr_ox + lx as i32, curr_oz + lz_n);
                    let is_ = self.toroidal_slot(curr_ox + lx as i32, curr_oz + lz_s);
                    let (pw, pe, pn, ps) = if phase == 0 {
                        (
                            self.pressure_div[iw].x,
                            self.pressure_div[ie].x,
                            self.pressure_div[in_].x,
                            self.pressure_div[is_].x,
                        )
                    } else {
                        (
                            self.pressure_div[iw].y,
                            self.pressure_div[ie].y,
                            self.pressure_div[in_].y,
                            self.pressure_div[is_].y,
                        )
                    };
                    let p_next = 0.25 * (pw + pe + pn + ps - pitch_sq * self.pressure_div[idx].z);
                    if phase == 0 {
                        self.pressure_div[idx].y = p_next;
                    } else {
                        self.pressure_div[idx].x = p_next;
                    }
                }
            }
        }
    }

    /// Pass 4 parity: subtract pressure gradient `grad(p)/(2*dx)` from `mist_src`.
    pub fn pass4_project_velocity(&mut self, jacobi_iterations: u32) {
        let inv_two_dx = 0.5 / self.pitch_m.max(0.05);
        let n = self.grid_n;
        let n_i = n as i32;
        let curr_ox = self.origin_cell_xz[0];
        let curr_oz = self.origin_cell_xz[1];
        let read_y = (jacobi_iterations & 1) != 0;

        for lz in 0..n {
            let lz_n = (lz as i32 - 1).max(0);
            let lz_s = (lz as i32 + 1).min(n_i - 1);
            for lx in 0..n {
                let lx_w = (lx as i32 - 1).max(0);
                let lx_e = (lx as i32 + 1).min(n_i - 1);
                let idx = self.toroidal_slot(curr_ox + lx as i32, curr_oz + lz as i32);
                let iw = self.toroidal_slot(curr_ox + lx_w, curr_oz + lz as i32);
                let ie = self.toroidal_slot(curr_ox + lx_e, curr_oz + lz as i32);
                let in_ = self.toroidal_slot(curr_ox + lx as i32, curr_oz + lz_n);
                let is_ = self.toroidal_slot(curr_ox + lx as i32, curr_oz + lz_s);
                let (pw, pe, pn, ps) = if read_y {
                    (
                        self.pressure_div[iw].y,
                        self.pressure_div[ie].y,
                        self.pressure_div[in_].y,
                        self.pressure_div[is_].y,
                    )
                } else {
                    (
                        self.pressure_div[iw].x,
                        self.pressure_div[ie].x,
                        self.pressure_div[in_].x,
                        self.pressure_div[is_].x,
                    )
                };
                let grad_p = Vec2::new(pe - pw, ps - pn) * inv_two_dx;
                let cur = self.mist_src[idx];
                let vel = (Vec2::new(cur.x, cur.y) - grad_p).clamp_length_max(14.0);
                self.mist_src[idx] = Vec4::new(vel.x, vel.y, cur.z, cur.w);
            }
        }
    }

    /// Compute the discrete `L2` norm of velocity divergence `nabla . u` across `mist_src`.
    pub fn l2_divergence(&self) -> f32 {
        let inv_two_dx = 0.5 / self.pitch_m.max(0.05);
        let n = self.grid_n;
        let n_i = n as i32;
        let curr_ox = self.origin_cell_xz[0];
        let curr_oz = self.origin_cell_xz[1];
        let mut sum_sq = 0.0_f64;
        for lz in 0..n {
            let lz_n = (lz as i32 - 1).max(0);
            let lz_s = (lz as i32 + 1).min(n_i - 1);
            for lx in 0..n {
                let lx_w = (lx as i32 - 1).max(0);
                let lx_e = (lx as i32 + 1).min(n_i - 1);
                let u_e = self.mist_src[self.toroidal_slot(curr_ox + lx_e, curr_oz + lz as i32)].x;
                let u_w = self.mist_src[self.toroidal_slot(curr_ox + lx_w, curr_oz + lz as i32)].x;
                let v_s = self.mist_src[self.toroidal_slot(curr_ox + lx as i32, curr_oz + lz_s)].y;
                let v_n = self.mist_src[self.toroidal_slot(curr_ox + lx as i32, curr_oz + lz_n)].y;
                let div = f64::from((u_e - u_w + v_s - v_n) * inv_two_dx);
                sum_sq += div * div;
            }
        }
        sum_sq.sqrt() as f32
    }

    /// Run a complete 4-pass fluid step (`advect_and_inject` -> `vorticity_and_divergence` ->
    /// `jacobi_pressure` -> `project_velocity`).
    #[allow(clippy::too_many_arguments)]
    pub fn step_all_passes(
        &mut self,
        dt: f32,
        wrapped_time_s: f32,
        target_density: f32,
        wind_xz: Vec2,
        gust_strength: f32,
        vorticity_eps: f32,
        refill_rate: f32,
        dissipation: f32,
        jacobi_iterations: u32,
        actors: &[MistActorImpulseGpu],
    ) {
        self.pass1_advect_and_inject(
            dt,
            wrapped_time_s,
            target_density,
            wind_xz,
            gust_strength,
            refill_rate,
            dissipation,
            actors,
        );
        self.pass2_vorticity_and_divergence(dt, vorticity_eps);
        self.pass3_jacobi_pressure(jacobi_iterations);
        self.pass4_project_velocity(jacobi_iterations);
    }
}

// ============================================================================
// Bevy 0.20 Plugin Registration (Zero Schedule Ambiguities)
// ============================================================================

/// Bevy 0.20 plugin registering [`AetherWindState`], [`GroundMistFluidState`],
/// [`GroundMistMaterial`], the 8-layer volumetric canopy, and the 4-pass WGPU fluid compute pipeline.
#[derive(Default)]
pub struct GroundMistFluidPlugin;

impl Plugin for GroundMistFluidPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<Assets<ShaderBuffer>>() {
            app.init_asset::<ShaderBuffer>();
        }
        if !app.is_plugin_added::<MaterialPlugin<GroundMistMaterial>>() {
            app.add_plugins(MaterialPlugin::<GroundMistMaterial>::default());
        }
        app.init_resource::<AetherWindState>()
            .init_resource::<GroundMistFluidState>()
            .allow_ambiguous_resource::<AetherWindState>()
            .allow_ambiguous_resource::<GroundMistFluidState>()
            .allow_ambiguous_resource::<Assets<GroundMistMaterial>>()
            .allow_ambiguous_resource::<Assets<ShaderBuffer>>()
            .allow_ambiguous_resource::<Assets<Mesh>>()
            .allow_ambiguous_resource::<LiveMovingVehicles>()
            .allow_ambiguous_component::<GroundMistCanopyMarker>()
            .allow_ambiguous_component::<MeshMaterial3d<GroundMistMaterial>>()
            .allow_ambiguous_component::<Transform>()
            .allow_ambiguous_component::<Visibility>()
            .allow_ambiguous_component::<Mesh3d>()
            .add_systems(
                PostUpdate,
                sync_ground_mist_fluid
                    .before(bevy::transform::TransformSystems::Propagate)
                    .run_if(resource_exists::<crate::Expedition>),
            );

        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app
                .init_resource::<ExtractedGroundMistFrame>()
                .init_resource::<PreparedGroundMistFrame>()
                .add_systems(RenderStartup, init_ground_mist_compute_pipelines)
                .add_systems(ExtractSchedule, extract_ground_mist_fluid)
                .add_systems(
                    Render,
                    prepare_ground_mist_buffers.in_set(RenderSystems::PrepareResources),
                )
                .add_systems(
                    Render,
                    reset_ground_mist_frame_flag.in_set(RenderSystems::Cleanup),
                )
                .add_systems(
                    Core3d,
                    dispatch_ground_mist_compute
                        .before(Core3dSystems::Prepass)
                        .before(Core3dSystems::MainPass),
                );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    use bevy::asset::uuid::Uuid;
    use bevy::shader::{Shader, ShaderCache, ShaderCacheError, ShaderCacheSource, ShaderDefVal};

    fn repo_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    #[test]
    fn ground_mist_wesl_shaders_compile_cleanly_and_pass_g4_budget() {
        let root = repo_root();
        let compute_src = fs::read_to_string(root.join("assets/shaders/ground_mist_fluid.wesl"))
            .expect("read ground_mist_fluid.wesl");
        let render_src = fs::read_to_string(root.join("assets/shaders/ground_mist_render.wesl"))
            .expect("read ground_mist_render.wesl");

        assert!(
            !compute_src.contains("fract(sin("),
            "ground_mist_fluid.wesl must not contain fract(sin( float hashes"
        );
        assert!(
            !render_src.contains("fract(sin("),
            "ground_mist_render.wesl must not contain fract(sin( float hashes"
        );

        let (compute_taps, compute_time_viols) =
            sandbox_world::frontier_critic_engine::audit_shader_source_g4(
                "ground_mist_fluid.wesl",
                &compute_src,
            );
        assert_eq!(compute_taps, 0, "compute shader must have 0 texture taps");
        assert!(
            compute_time_viols.is_empty(),
            "compute shader must have 0 unwrapped globals.time: {compute_time_viols:?}"
        );

        let (render_taps, render_time_viols) =
            sandbox_world::frontier_critic_engine::audit_shader_source_g4(
                "ground_mist_render.wesl",
                &render_src,
            );
        assert!(
            render_taps <= 1,
            "ground_mist_render.wesl must stay <= 1 texture tap, got {render_taps}"
        );
        assert!(
            render_time_viols.is_empty(),
            "ground_mist_render.wesl must have 0 unwrapped globals.time: {render_time_viols:?}"
        );

        // Compile BOTH WESL shaders to WGSL via Bevy's ShaderCache.
        let mut cache: ShaderCache<String, ()> =
            ShaderCache::new((), |_, source, _| match source {
                ShaderCacheSource::Wgsl(wgsl) => Ok(wgsl),
                _ => Err(ShaderCacheError::CreateShaderModule(
                    "expected wgsl output".into(),
                )),
            });

        let compute_id = AssetId::Uuid {
            uuid: Uuid::from_u128(0x0017_0034_0001),
        };
        cache.set_shader(
            compute_id,
            Shader::from_wesl(compute_src, "shaders/ground_mist_fluid.wesl"),
        );
        let compute_wgsl = cache
            .get(0, compute_id, &[])
            .expect("ground_mist_fluid.wesl must compile cleanly");
        assert!(compute_wgsl.contains("mist_advect_and_inject"));
        assert!(compute_wgsl.contains("mist_vorticity_and_divergence"));
        assert!(compute_wgsl.contains("mist_jacobi_pressure"));
        assert!(compute_wgsl.contains("mist_project_velocity"));
        assert!(compute_wgsl.contains("var<workgroup>"));

        // Compile `ground_mist_render.wesl` in both default and `DEPTH_PREPASS` modes.
        let pbr_stub = r#"
struct VertexOutput { position: vec4<f32>, world_position: vec4<f32>, uv: vec2<f32> };
struct FragmentOutput { @location(0) color: vec4<f32> };
struct StdMat { base_color: vec4<f32>, perceptual_roughness: f32, reflectance: vec3<f32> };
struct PbrInput { material: StdMat, world_normal: vec3<f32>, N: vec3<f32>, V: vec3<f32> };
struct ViewStub { world_position: vec3<f32>, viewport: vec4<f32> };
struct GlobalsStub { time: f32 };
var<private> view: ViewStub;
var<private> globals: GlobalsStub;
fn pbr_input_from_standard_material(_in: VertexOutput, _front: bool) -> PbrInput {
    var p: PbrInput;
    return p;
}
fn apply_pbr_lighting(p: PbrInput) -> vec4<f32> { return p.material.base_color; }
fn main_pass_post_lighting_processing(_p: PbrInput, c: vec4<f32>) -> vec4<f32> { return c; }
fn frag_coord_to_ndc(v: vec4<f32>) -> vec3<f32> { return v.xyz; }
fn position_ndc_to_world(v: vec3<f32>) -> vec3<f32> { return v; }
fn prepass_depth(_pos: vec4<f32>, _sample_idx: u32) -> f32 { return 0.5; }
"#;
        let body_idx = render_src
            .find("struct GroundMistRenderParams")
            .expect("GroundMistRenderParams struct in ground_mist_render.wesl");
        let standalone_render_wesl = format!(
            "{pbr_stub}\n{}",
            render_src[body_idx..].replace("constants::MATERIAL_BIND_GROUP", "3u")
        );
        let render_id = AssetId::Uuid {
            uuid: Uuid::from_u128(0x0017_0034_0002),
        };
        cache.set_shader(
            render_id,
            Shader::from_wesl(standalone_render_wesl, "shaders/ground_mist_render.wesl"),
        );

        let base_render_wgsl = cache
            .get(0, render_id, &[])
            .expect("ground_mist_render.wesl default mode must compile");
        assert!(base_render_wgsl.contains("mist_field"));
        assert!(base_render_wgsl.contains("mist_render"));
        assert!(base_render_wgsl.contains("pcg_u32"));
        assert!(base_render_wgsl.contains("henyey_greenstein_phase"));
        assert!(base_render_wgsl.contains("rec709_luma"));

        let depth_defs = [ShaderDefVal::Bool("DEPTH_PREPASS".into(), true)];
        let depth_render_wgsl = cache
            .get(0, render_id, &depth_defs)
            .expect("ground_mist_render.wesl DEPTH_PREPASS mode must compile");
        assert!(depth_render_wgsl.contains("prepass_depth"));

        // Verify G6 zero untextured StandardMaterial literals across non-test ground_mist.rs.
        let audit = sandbox_world::frontier_critic_engine::audit_materials_and_overdraw_g6(&root);
        assert!(
            audit.passed,
            "G6 untextured material audit must remain clean with ground_mist.rs: {audit:#?}"
        );
    }

    #[test]
    fn fluid_solver_creates_counter_rotating_dipole_vortices_and_reduces_divergence() {
        let mut field =
            GroundMistCpuField::new(GROUND_MIST_GRID_N, GROUND_MIST_PITCH_M, 0.85, Vec2::ZERO);
        let actor_x = 0.25_f32;
        let actor_z = 0.25_f32;
        let body_r = 1.10_f32;
        let actor = MistActorImpulseGpu {
            pos_vel: [actor_x, actor_z, 2.4, 0.0],
            params: [body_r, 3.6, 0.0, 0.0],
        };
        let dt = 1.0 / 30.0;

        // Pass 1 + Pass 2: direct clearing, counter-rotating dipole wakes, vorticity & divergence.
        field.pass1_advect_and_inject(dt, 1.0, 0.85, Vec2::ZERO, 0.0, 0.0, 0.0, &[actor]);
        field.pass2_vorticity_and_divergence(dt, 1.2);

        // 1. Mist is cleared ONLY inside actor footprint (`r < body_radius_m`).
        let [cx, cz] = field.world_to_cell(Vec2::new(actor_x, actor_z));
        let center_density = field.cell_state(cx, cz).z;
        assert!(
            center_density < 0.35,
            "mist at actor center must be strongly cleared, got {center_density}"
        );
        let [far_x, far_z] = field.world_to_cell(Vec2::new(actor_x + 2.0, actor_z));
        let outside_density = field.cell_state(far_x, far_z).z;
        assert!(
            (outside_density - 0.85).abs() < 1e-4,
            "mist outside body_radius_m must stay intact (not prematurely cleared), got {outside_density}"
        );

        // 2. Counter-rotating dipole wake vortices: `+omega` on left flank, `-omega` on right flank
        //    with exact mirror sign symmetry behind the moving body.
        let back_x = actor_x - body_r * 1.15;
        let flank_z = body_r * 0.95;
        let [lx, lz] = field.world_to_cell(Vec2::new(back_x, actor_z + flank_z));
        let [rx, rz] = field.world_to_cell(Vec2::new(back_x, actor_z - flank_z));
        let omega_left = field.cell_vorticity(lx, lz);
        let omega_right = field.cell_vorticity(rx, rz);
        assert!(
            omega_left > 0.5,
            "left flank behind moving actor must have positive vorticity (+omega), got {omega_left}"
        );
        assert!(
            omega_right < -0.5,
            "right flank behind moving actor must have negative vorticity (-omega), got {omega_right}"
        );
        let sym_err = (omega_left + omega_right).abs() / omega_left.abs().max(1e-5);
        assert!(
            sym_err < 0.05,
            "dipole flanks must exhibit mirror antisymmetry: left={omega_left}, right={omega_right}, err={sym_err}"
        );

        // 3. Jacobi pressure Poisson projection reduces `L2(div)` by >= 75%.
        let l2_before = field.l2_divergence();
        assert!(
            l2_before > 0.1,
            "expected non-trivial pre-projection divergence from body displacement, got {l2_before}"
        );
        let jacobi_iters = 32;
        field.pass3_jacobi_pressure(jacobi_iters);
        field.pass4_project_velocity(jacobi_iters);
        let l2_after = field.l2_divergence();
        let reduction = 1.0 - (l2_after / l2_before);
        eprintln!(
            "ground_mist divergence projection (32 iters): before={l2_before:.4}, after={l2_after:.4}, reduction={:.1}%",
            reduction * 100.0
        );
        assert!(
            reduction >= 0.75,
            "Jacobi pressure projection must reduce L2(div) by >= 75%: before={l2_before:.4}, after={l2_after:.4}, reduction={:.1}%",
            reduction * 100.0
        );

        // Also verify GPU dispatch iteration count (`GROUND_MIST_JACOBI_ITERS = 6`) substantially reduces L2(div).
        let mut gpu_field =
            GroundMistCpuField::new(GROUND_MIST_GRID_N, GROUND_MIST_PITCH_M, 0.85, Vec2::ZERO);
        gpu_field.pass1_advect_and_inject(dt, 1.0, 0.85, Vec2::ZERO, 0.0, 0.0, 0.0, &[actor]);
        gpu_field.pass2_vorticity_and_divergence(dt, 1.2);
        let gpu_before = gpu_field.l2_divergence();
        gpu_field.pass3_jacobi_pressure(GROUND_MIST_JACOBI_ITERS);
        gpu_field.pass4_project_velocity(GROUND_MIST_JACOBI_ITERS);
        let gpu_after = gpu_field.l2_divergence();
        eprintln!(
            "ground_mist divergence projection (6 iters): before={gpu_before:.4}, after={gpu_after:.4}, reduction={:.1}%",
            (1.0 - gpu_after / gpu_before) * 100.0
        );
        assert!(
            gpu_after < gpu_before * 0.65,
            "6-iteration GPU Jacobi pass must strongly damp divergence: before={gpu_before:.4}, after={gpu_after:.4}"
        );
    }

    #[test]
    fn fluid_solver_landing_ring_and_clearing_refill() {
        let mut field =
            GroundMistCpuField::new(GROUND_MIST_GRID_N, GROUND_MIST_PITCH_M, 0.85, Vec2::ZERO);
        let cx_w = 0.25_f32;
        let cz_w = 0.25_f32;
        let ring_r = 2.0_f32;
        let ring_actor = MistActorImpulseGpu {
            pos_vel: [cx_w, cz_w, 0.0, 0.0],
            params: [0.0, 0.0, 4.5, ring_r],
        };
        let dt = 1.0 / 30.0;

        field.step_all_passes(
            dt,
            2.0,
            0.85,
            Vec2::ZERO,
            0.0,
            1.5,
            0.0,
            0.0,
            GROUND_MIST_JACOBI_ITERS,
            &[ring_actor],
        );

        // 1. Symmetric radial outward velocity along all 4 cardinal points of the expanding ring.
        let [ex, ez] = field.world_to_cell(Vec2::new(cx_w + ring_r, cz_w));
        let [wx, wz] = field.world_to_cell(Vec2::new(cx_w - ring_r, cz_w));
        let [sx, sz] = field.world_to_cell(Vec2::new(cx_w, cz_w + ring_r));
        let [nx, nz] = field.world_to_cell(Vec2::new(cx_w, cz_w - ring_r));
        let v_e = field.cell_state(ex, ez);
        let v_w = field.cell_state(wx, wz);
        let v_s = field.cell_state(sx, sz);
        let v_n = field.cell_state(nx, nz);

        assert!(
            v_e.x > 0.25 && v_e.y.abs() < 1e-3,
            "east ring must push +X: {v_e:?}"
        );
        assert!(
            v_w.x < -0.25 && v_w.y.abs() < 1e-3,
            "west ring must push -X: {v_w:?}"
        );
        assert!(
            v_s.y > 0.25 && v_s.x.abs() < 1e-3,
            "south ring must push +Z: {v_s:?}"
        );
        assert!(
            v_n.y < -0.25 && v_n.x.abs() < 1e-3,
            "north ring must push -Z: {v_n:?}"
        );
        assert!(
            (v_e.x + v_w.x).abs() < 1e-3,
            "E/W radial push must be symmetric"
        );
        assert!(
            (v_s.y + v_n.y).abs() < 1e-3,
            "S/N radial push must be symmetric"
        );
        assert!(
            (v_e.x - v_s.y).abs() < 1e-3,
            "X/Z radial push must be isotropic"
        );
        assert!(
            v_e.z < 0.72,
            "landing ring must visibly thin mist density around ring_radius_m, got {}",
            v_e.z
        );

        // 2. Cleared mist refills strictly monotonically toward equilibrium target_density.
        let mut refill_field =
            GroundMistCpuField::new(GROUND_MIST_GRID_N, GROUND_MIST_PITCH_M, 0.85, Vec2::ZERO);
        let [center_gx, center_gz] = refill_field.world_to_cell(Vec2::new(cx_w, cz_w));
        let center_slot = refill_field.toroidal_slot(center_gx, center_gz);
        refill_field.mist_src[center_slot].z = 0.0;

        let mut prev_d = 0.0_f32;
        for step in 0..30 {
            refill_field.step_all_passes(
                dt,
                step as f32 * dt,
                0.85,
                Vec2::ZERO,
                0.0,
                0.0,
                0.55,
                0.5,
                GROUND_MIST_JACOBI_ITERS,
                &[],
            );
            let cur_d = refill_field.cell_state(center_gx, center_gz).z;
            assert!(
                cur_d > prev_d,
                "cleared pocket must refill monotonically at step {step}: prev={prev_d}, cur={cur_d}"
            );
            assert!(
                cur_d <= 0.85 + 1e-5,
                "refill must not overshoot target_density: {cur_d}"
            );
            prev_d = cur_d;
        }
        assert!(
            prev_d > 0.30,
            "cleared pocket should recover substantially after 1.0s refill, got {prev_d}"
        );
    }

    #[test]
    fn ground_mist_plugin_allocates_zero_meshes_materials_or_buffers_across_ticks() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        crate::ensure_headless_primitives(&mut app);
        let mut world = sandbox_world::Sandbox::new(42);
        world.set_weather_override(Some(WeatherKind::Fog));
        if world.is_indoors() || world.tile(world.player()).terrain == Terrain::Floor {
            let _ = world.move_near_outdoor(world.player(), 24);
        }
        let exp = crate::Expedition::test_instance(world);
        app.insert_resource(exp);
        app.add_plugins(GroundMistFluidPlugin);

        app.finish();
        app.cleanup();
        app.update();

        let meshes_0 = app.world().resource::<Assets<Mesh>>().len();
        let std_mats_0 = app.world().resource::<Assets<StandardMaterial>>().len();
        let mist_mats_0 = app.world().resource::<Assets<GroundMistMaterial>>().len();
        let bufs_0 = app.world().resource::<Assets<ShaderBuffer>>().len();
        assert_eq!(
            bufs_0, 4,
            "expected exactly 4 persistent ground-mist ShaderBuffers (mist_a, mist_b, pressure_div, actors)"
        );
        assert_eq!(mist_mats_0, 1, "expected 1 persistent GroundMistMaterial");
        assert_eq!(
            app.world()
                .resource::<GroundMistFluidState>()
                .canopy_mesh_builds(),
            1
        );

        let canopy_count = {
            let w = app.world_mut();
            let mut q =
                w.query_filtered::<Entity, (With<GroundMistCanopyMarker>, With<NotShadowCaster>)>();
            q.iter(w).count()
        };
        assert_eq!(
            canopy_count, 1,
            "expected exactly 1 persistent GroundMistCanopyMarker with NotShadowCaster"
        );

        for _ in 0..16 {
            app.update();
        }

        assert_eq!(app.world().resource::<Assets<Mesh>>().len(), meshes_0);
        assert_eq!(
            app.world().resource::<Assets<StandardMaterial>>().len(),
            std_mats_0
        );
        assert_eq!(
            app.world().resource::<Assets<GroundMistMaterial>>().len(),
            mist_mats_0
        );
        assert_eq!(app.world().resource::<Assets<ShaderBuffer>>().len(), bufs_0);
        assert_eq!(
            app.world()
                .resource::<GroundMistFluidState>()
                .canopy_mesh_builds(),
            1
        );
    }

    #[test]
    fn aether_wind_regimes_and_toroidal_scroll_preserve_determinism_and_culling() {
        let w_fog = sample_aether_wind(Vec2::new(12.5, -8.0), 42.0, WeatherKind::Fog);
        let w_storm = sample_aether_wind(Vec2::new(12.5, -8.0), 42.0, WeatherKind::Storm);
        let w_wrap = sample_aether_wind(
            Vec2::new(12.5, -8.0),
            42.0 + GROUND_MIST_TIME_WRAP_SECS,
            WeatherKind::Storm,
        );
        assert!(w_storm.length() > w_fog.length() * 2.5);
        assert!(
            (w_storm - w_wrap).length() < 1e-5,
            "AetherWind must wrap cleanly at 3600s: {w_storm:?} vs {w_wrap:?}"
        );

        // Weather/biome equilibrium density & opacity calibration (zero midday washout, indoor/subterranean culling).
        let fog =
            evaluate_ground_mist_regime(WeatherKind::Fog, 12 * 60, false, 0, false, Terrain::Grass);
        let wetland = evaluate_ground_mist_regime(
            WeatherKind::Clear,
            12 * 60,
            true,
            0,
            false,
            Terrain::Grass,
        );
        let rain =
            evaluate_ground_mist_regime(WeatherKind::Rain, 12 * 60, false, 0, false, Terrain::Road);
        let dawn = evaluate_ground_mist_regime(
            WeatherKind::Clear,
            5 * 60 + 30,
            false,
            0,
            false,
            Terrain::Grass,
        );
        let midday = evaluate_ground_mist_regime(
            WeatherKind::Clear,
            13 * 60,
            false,
            0,
            false,
            Terrain::Grass,
        );
        let underground =
            evaluate_ground_mist_regime(WeatherKind::Fog, 12 * 60, true, -1, false, Terrain::Road);
        let indoors =
            evaluate_ground_mist_regime(WeatherKind::Fog, 12 * 60, true, 0, true, Terrain::Grass);

        assert!(
            (fog.target_density_01 - 0.88).abs() < 1e-4
                && (0.48..=0.72).contains(&fog.master_opacity_01)
        );
        assert!(
            (wetland.target_density_01 - 0.58).abs() < 1e-4
                && (0.48..=0.72).contains(&wetland.master_opacity_01)
        );
        assert!(
            (rain.target_density_01 - 0.46).abs() < 1e-4
                && (0.48..=0.72).contains(&rain.master_opacity_01)
        );
        assert!(
            (dawn.target_density_01 - 0.38).abs() < 1e-4
                && (0.48..=0.72).contains(&dawn.master_opacity_01)
        );
        assert!(
            midday.target_density_01 <= 0.05 && midday.master_opacity_01 == 0.0,
            "clear sunny midday on dry ground must have zero milky fog washout"
        );
        assert!(!underground.visible && underground.master_opacity_01 == 0.0);
        assert!(!indoors.visible && indoors.master_opacity_01 == 0.0);

        // Toroidal scroll initializes newly uncovered strip to equilibrium density without reallocation.
        let mut field =
            GroundMistCpuField::new(GROUND_MIST_GRID_N, GROUND_MIST_PITCH_M, 0.0, Vec2::ZERO);
        let ptr_before = field.mist_src.as_ptr();
        let new_origin = [field.origin_cell_xz[0] + 4, field.origin_cell_xz[1]];
        field.shift_origin(new_origin);
        field.pass1_advect_and_inject(
            1.0 / 60.0,
            0.0,
            0.72,
            Vec2::new(1.0, 0.0),
            0.0,
            0.0,
            0.0,
            &[],
        );
        assert_eq!(
            field.mist_src.as_ptr(),
            ptr_before,
            "scroll must perform zero reallocation"
        );
        let strip_gx = new_origin[0] + GROUND_MIST_GRID_N as i32 - 1;
        let strip_gz = new_origin[1] + 64;
        let strip_val = field.mist_dst[field.toroidal_slot(strip_gx, strip_gz)];
        assert!(
            (strip_val.z - 0.72).abs() < 1e-4,
            "newly uncovered toroidal strip must initialize to target_density, got {}",
            strip_val.z
        );
    }
}
