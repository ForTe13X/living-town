//! Wave 5A P9 — Live Ring-1 Toroidal Continuum Granular & Shallow-Water Wake Plugin
//! (`bevy_client::assembly_view::continuum_field`).
//!
//! Couples [`sandbox_world::physics_kinetics::ToroidalContinuumField`] (`128 × 128 m` Ring-1
//! sliding toroidal grid, zero heap reallocation on camera shift) with:
//! 1. **WGPU Compute Pipeline (`assets/shaders/ring1_continuum.wesl`):** `@workgroup_size(8, 8, 1)`
//!    two-pass race-free GPU solver stepping exponential granular track healing, pore-water
//!    relaxation, and 9-point isotropic 2D damped shallow-water wakes on persistent `ShaderBuffer`s.
//! 2. **Zero-Readback [`ContinuumWaterMaterial`] + Live `WaterMaterial` Wake Sync:** Binds the
//!    GPU `continuum_cells` storage buffer directly into `assets/shaders/water.wesl` under
//!    `RING1_CONTINUUM_WATER` (`<= 3` fragment texture taps, `0` unwrapped `globals.time`) while
//!    also feeding live Ring-1 wake energy into existing `surfaces::WaterMaterial` handles.
//! 3. **Live Player Footfall, Vehicle Tire & Two-Way Boat Coupling:** Stamps `FootwearSpecV12`
//!    footfalls, `Car`/`Rv`/`Bicycle` tire ruts, ferry/wading wakes, and two-way
//!    `ArchimedeanBoatBody` (`LakeBobbingProp`) hull displacement wakes with `0` per-frame
//!    `Assets<Mesh>` or `Assets<StandardMaterial>` allocations (`G5`) and `0` untextured
//!    `StandardMaterial` struct literals (`G6`).
#![warn(clippy::unwrap_used)]

use std::mem::size_of;
use std::num::NonZeroU64;

use bevy::{
    asset::RenderAssetUsages,
    core_pipeline::schedule::{Core3d, Core3dSystems},
    mesh::MeshVertexBufferLayoutRef,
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
use sandbox_world::{
    PrecipitationState, WeatherKind, WeatherState,
    biomech_v12::FootwearSpecV12,
    nav::VehicleKind,
    physics_kinetics::{
        GranularContactStamp, GranularMedium, RING1_CONTINUUM_GRID_N, RING1_CONTINUUM_PITCH_M,
        RING1_CONTINUUM_TIME_WRAP_SECS, RING1_WAVE_MAX_SUBSTEP_DT, ToroidalContinuumField,
    },
};
use worldgen::{Point, Terrain};

use super::alpine_sanctuary::LakeBobbingProp;
use super::surfaces::{
    ContinuumPatchyWetnessMaterial, FacadeWeatheringMaterial, PendingExtendedSurfaceUpgrade,
    WaterMaterial, ensure_extended_materials, sync_extended_weather_materials,
    sync_winter_snow_materials,
};
use super::{LiveMovingVehicles, MovingVehicleKind, ViewAssets};

pub const RING1_WORKGROUP_SIDE: u32 = 8;
pub const MAX_CONTINUUM_GPU_STAMPS: usize = 32;
pub const GRANULAR_SLUMP_RATE_PER_S: f32 = 6.0;
pub const CAPILLARY_DIFFUSION_M2_PER_S: f32 = 0.045;
pub const WAVE_BREAKING_SLOPE_THRESHOLD: f32 = 0.16;

/// Pure CPU parity mirror of `wet_sand_repose_slope` in `assets/shaders/ring1_continuum.wesl`.
/// Dry sand (`0.0`) ~ `0.625` (`tan 32 deg`), damp capillary cohesion peak (`0.35`) ~ `0.966`
/// (`tan 44 deg`), saturated liquefied sand (`1.0`) ~ `0.325` (`tan 18 deg`).
pub fn wet_sand_repose_slope(pore_wetness: f32) -> f32 {
    let w = pore_wetness.clamp(0.0, 1.0);
    let dry_slope = 0.625_f32;
    let damp_peak = 0.966_f32;
    let sat_slope = 0.325_f32;
    if w <= 0.35 {
        let t = w / 0.35;
        let s = t * t * (3.0 - 2.0 * t);
        dry_slope + (damp_peak - dry_slope) * s
    } else {
        let t = (w - 0.35) / 0.65;
        let s = t * t * (3.0 - 2.0 * t);
        damp_peak + (sat_slope - damp_peak) * s
    }
}

/// Pure CPU parity mirror of `wet_sand_heal_multiplier` in `assets/shaders/ring1_continuum.wesl`.
/// Damp sand heals slower (`~0.48x` capillary adhesion), while flooded sand washes faster (`~1.60x`).
pub fn wet_sand_heal_multiplier(pore_wetness: f32) -> f32 {
    let w = pore_wetness.clamp(0.0, 1.0);
    let dry_mult = 1.0_f32;
    let damp_mult = 0.48_f32;
    let flooded_mult = 1.60_f32;
    if w <= 0.35 {
        let t = w / 0.35;
        let s = t * t * (3.0 - 2.0 * t);
        dry_mult + (damp_mult - dry_mult) * s
    } else {
        let t = (w - 0.35) / 0.65;
        let s = t * t * (3.0 - 2.0 * t);
        damp_mult + (flooded_mult - damp_mult) * s
    }
}

/// Pure CPU parity mirror of one symmetric mass-conserving 4-neighbor granular avalanche +
/// lateral capillary moisture diffusion substep from `continuum_step_grid` on a `3 x 3` row-major
/// cell patch (zero-flux Neumann boundaries).
pub fn step_granular_avalanche_and_capillary_3x3(
    cells: &mut [ContinuumCellGpu; 9],
    pitch_m: f32,
    dt: f32,
) {
    let snap = *cells;
    let pitch = pitch_m.max(0.05);
    let clamped_dt = dt.clamp(1.0 / 960.0, 1.0 / 30.0);
    let slump_rate_dt = (GRANULAR_SLUMP_RATE_PER_S * clamped_dt).clamp(0.0, 0.22);
    let cap_rate_dt =
        (CAPILLARY_DIFFUSION_M2_PER_S * clamped_dt / (pitch * pitch)).clamp(0.0, 0.22);

    for z in 0..3usize {
        for x in 0..3usize {
            let idx = z * 3 + x;
            let h_c = snap[idx].granular_h;
            let w_c = snap[idx].pore_wetness.clamp(0.0, 1.0);
            let mut slump_flux = 0.0_f32;
            let mut cap_diff = 0.0_f32;

            let neighbors: [(bool, usize); 4] = [
                (x > 0, z * 3 + x.saturating_sub(1)),
                (x < 2, z * 3 + (x + 1).min(2)),
                (z > 0, z.saturating_sub(1) * 3 + x),
                (z < 2, (z + 1).min(2) * 3 + x),
            ];
            for (valid, n_idx) in neighbors {
                if !valid {
                    continue;
                }
                let h_n = snap[n_idx].granular_h;
                let w_n = snap[n_idx].pore_wetness.clamp(0.0, 1.0);
                let dh = h_n - h_c;
                let abs_dh = dh.abs();
                let crit = 0.5 * (wet_sand_repose_slope(w_c) + wet_sand_repose_slope(w_n)) * pitch;
                if abs_dh > crit {
                    slump_flux += slump_rate_dt * dh.signum() * (abs_dh - crit);
                }
                cap_diff += w_n - w_c;
            }

            cells[idx].granular_h = h_c + slump_flux;
            cells[idx].pore_wetness = (w_c + cap_rate_dt * cap_diff).clamp(0.0, 1.0);
        }
    }
}

/// P16 (*DOOM: The Dark Ages*) Variable-Rate Compute Shader (VRCS) `8 x 8` tile execution tier
/// matching `VRCS_RATE_*` constants in `assets/shaders/ring1_continuum.wesl`.
#[repr(u32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum VrcsTileRate {
    /// Completely dormant tile (`0u`): entire `8 x 8` wave retires immediately via `return`.
    #[default]
    Dormant0x0 = 0,
    /// Granular healing / pore relaxation only (`1u`): `2 x 2` quad leader evaluates & broadcasts.
    Healing2x2 = 1,
    /// Active shallow-water waves, steep avalanches, or halo waves (`2u`): full-rate `1 x 1`.
    Active1x1 = 2,
}

/// Pure CPU parity mirror of `continuum_classify_vrcs_tiles` shared reduction over an `8 x 8` tile.
pub fn classify_vrcs_tile_rate(
    tile_cells: &[ContinuumCellGpu],
    halo_wave_peak: f32,
    ambient_wetness_01: f32,
) -> VrcsTileRate {
    let ambient = ambient_wetness_01.clamp(0.0, 1.0);
    if halo_wave_peak.abs() > 1e-6 {
        return VrcsTileRate::Active1x1;
    }
    let mut rate = VrcsTileRate::Dormant0x0;
    for (idx, c) in tile_cells.iter().enumerate() {
        if c.wave_h.abs() > 1e-6 || c.wave_vel.abs() > 1e-6 {
            return VrcsTileRate::Active1x1;
        }
        if tile_cells.len() == 64 {
            let x = idx % 8;
            let z = idx / 8;
            let slope_c = wet_sand_repose_slope(c.pore_wetness);
            let dirs: [(bool, usize); 4] = [
                (x > 0, idx.saturating_sub(1)),
                (x < 7, (idx + 1).min(63)),
                (z > 0, idx.saturating_sub(8)),
                (z < 7, (idx + 8).min(63)),
            ];
            for (valid, n_idx) in dirs {
                if !valid {
                    continue;
                }
                let n = &tile_cells[n_idx];
                let crit = 0.5
                    * (slope_c + wet_sand_repose_slope(n.pore_wetness))
                    * RING1_CONTINUUM_PITCH_M;
                if (n.granular_h - c.granular_h).abs() > crit {
                    return VrcsTileRate::Active1x1;
                }
            }
        }
        if c.granular_h.abs() > 1e-6 || (c.pore_wetness - ambient).abs() > 1e-4 {
            rate = rate.max(VrcsTileRate::Healing2x2);
        }
    }
    rate
}

/// Exact 16-byte GPU continuum cell pod matching `ContinuumCellGpu` in `ring1_continuum.wesl`.
#[repr(C)]
#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq)]
pub struct ContinuumCellGpu {
    pub granular_h: f32,
    pub pore_wetness: f32,
    pub wave_h: f32,
    pub wave_vel: f32,
}

const _: () = assert!(size_of::<ContinuumCellGpu>() == 16);

/// Exact 64-byte GPU contact & wake stamp pod matching `ContinuumStampGpu` in `ring1_continuum.wesl`.
#[repr(C)]
#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq)]
pub struct ContinuumStampGpu {
    pub pose_trig: [f32; 4],
    pub footprint: [f32; 4],
    pub response: [f32; 4],
    pub rheology: [f32; 4],
}

const _: () = assert!(size_of::<ContinuumStampGpu>() == 64);

impl ContinuumStampGpu {
    pub fn write_bytes(self, dst: &mut [u8]) {
        let mut off = 0usize;
        for arr in [self.pose_trig, self.footprint, self.response, self.rheology] {
            for f in arr {
                dst[off..off + 4].copy_from_slice(&f.to_le_bytes());
                off += 4;
            }
        }
    }

    /// Encode a mass-conserving granular contact stamp for GPU execution (`ring1_continuum.wesl`).
    pub fn from_granular_stamp(
        stamp: &GranularContactStamp,
        medium: GranularMedium,
        pitch_m: f32,
        dep_delta_m: f32,
        rim_delta_m: f32,
    ) -> Self {
        let (sy, cy) = stamp.yaw_rad.sin_cos();
        let eff_hw = stamp.half_width_m.max(0.025).hypot(0.78 * pitch_m);
        let eff_hl = stamp.half_length_m.max(0.05).hypot(0.85 * pitch_m);
        let rim_span = (stamp.rim_width_m.max(0.85 * pitch_m) / eff_hw.max(1e-4)).clamp(0.85, 1.85);
        let phys_area =
            (4.0 * stamp.half_width_m.max(0.025) * stamp.half_length_m.max(0.05) * 0.78).max(1e-4);
        let pressure_kpa = (stamp.normal_load_n.max(0.0) / phys_area)
            * 1e-3
            * (1.0 + 0.55 * stamp.heel_concentration.max(0.0));
        let pore_gain = medium.pore_water_squeeze_gain() * (pressure_kpa / 45.0).clamp(0.20, 1.35);

        Self {
            pose_trig: [stamp.world_xz[0], stamp.world_xz[1], cy, sy],
            footprint: [eff_hw, eff_hl, rim_span, dep_delta_m],
            response: [rim_delta_m, pore_gain, 0.0, 0.0],
            rheology: [
                0.5 * (stamp.rim_lateral_bias + medium.rim_lateral_bias()),
                stamp.heel_concentration,
                0.0,
                medium.max_rut_depth_m(),
            ],
        }
    }

    /// Encode a radial zero-mean shallow-water wake velocity impulse for GPU execution.
    pub fn from_wake_impulse(world_xz: [f32; 2], radius_m: f32, impulse_mps: f32) -> Self {
        Self {
            pose_trig: [world_xz[0], world_xz[1], 1.0, 0.0],
            footprint: [0.0; 4],
            response: [0.0, 0.0, impulse_mps, radius_m],
            rheology: [0.0, 0.0, impulse_mps * 0.36, 0.0],
        }
    }
}

/// Exact 64-byte uniform buffer pod matching `Ring1ContinuumUniforms` in `ring1_continuum.wesl`.
#[repr(C)]
#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq)]
pub struct Ring1ContinuumUniforms {
    pub origin_cells: [i32; 4],
    pub counts: [u32; 4],
    pub timing_and_heal: [f32; 4],
    pub water_and_wetness: [f32; 4],
}

const _: () = assert!(size_of::<Ring1ContinuumUniforms>() == 64);

impl Ring1ContinuumUniforms {
    pub fn to_bytes(self) -> [u8; 64] {
        let mut out = [0u8; 64];
        let mut off = 0usize;
        for v in self.origin_cells {
            out[off..off + 4].copy_from_slice(&v.to_le_bytes());
            off += 4;
        }
        for v in self.counts {
            out[off..off + 4].copy_from_slice(&v.to_le_bytes());
            off += 4;
        }
        for v in self.timing_and_heal {
            out[off..off + 4].copy_from_slice(&v.to_le_bytes());
            off += 4;
        }
        for v in self.water_and_wetness {
            out[off..off + 4].copy_from_slice(&v.to_le_bytes());
            off += 4;
        }
        out
    }
}

/// Uniforms matching `WaterParams` (`@binding(100)`) in `assets/shaders/water.wesl`.
#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq)]
pub struct ContinuumWaterParams {
    pub deep_color: Vec4,
    pub shallow_color: Vec4,
    pub flow_params: Vec4,
    pub wave_params: Vec4,
}

/// Uniforms matching `ContinuumWaterMeta` (`@binding(104)`) in `assets/shaders/water.wesl`.
#[repr(C)]
#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq)]
pub struct ContinuumWaterMeta {
    pub origin_and_grid: IVec4,
    pub scale_params: Vec4,
}

const _: () = assert!(size_of::<ContinuumWaterMeta>() == 32);

/// Zero-readback GPU continuum water material extension binding `continuum_cells` directly into
/// `assets/shaders/water.wesl` under `@if(RING1_CONTINUUM_WATER)`.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct ContinuumWaterExt {
    #[uniform(100)]
    pub water: ContinuumWaterParams,
    #[texture(101)]
    #[sampler(102)]
    pub water_normal_map: Handle<Image>,
    #[storage(103, read_only)]
    pub continuum_cells: Handle<ShaderBuffer>,
    #[uniform(104)]
    pub continuum_meta: ContinuumWaterMeta,
}

impl MaterialExtension for ContinuumWaterExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/water.wesl".into()
    }

    fn specialize(
        _pipeline: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(fragment) = descriptor.fragment.as_mut() {
            fragment.shader_defs.push("RING1_CONTINUUM_WATER".into());
        }
        Ok(())
    }
}

pub type ContinuumWaterMaterial = ExtendedMaterial<StandardMaterial, ContinuumWaterExt>;

/// Live telemetry snapshot exposed by [`Ring1ContinuumState`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ring1ContinuumTelemetry {
    pub origin_cell_xz: [i32; 2],
    pub active_macro_tiles: u32,
    pub footfall_stamps_total: u64,
    pub crowd_footfall_stamps_total: u64,
    pub vehicle_tire_stamps_total: u64,
    pub wake_impulses_total: u64,
    pub net_granular_height_sum_m: f32,
    pub peak_wave_amplitude_m: f32,
}

/// Persistent Ring-1 continuum simulation resource (allocated once at startup; zero per-frame
/// `Assets<Mesh>`, `Assets<StandardMaterial>`, or `Vec` heap reallocations!).
#[derive(Resource)]
pub struct Ring1ContinuumState {
    pub field: ToroidalContinuumField,
    pub cells_buffer: Handle<ShaderBuffer>,
    pub wave_prev_buffer: Handle<ShaderBuffer>,
    pub stamps_buffer: Handle<ShaderBuffer>,
    pub tile_rates_buffer: Handle<ShaderBuffer>,
    pub prev_origin_cell_xz: [i32; 2],
    pub pending_gpu_stamps: Vec<ContinuumStampGpu>,
    pub telemetry: Ring1ContinuumTelemetry,
    last_player_tile: Option<Point>,
    foot_chirality_right: bool,
    vehicle_last_stamp_xz: [([u64; 1], [f32; 2]); 8],
    vehicle_slot_cursor: usize,
    crowd_last_stamp_xz: [(u64, [f32; 2], bool); 32],
    crowd_slot_cursor: usize,
    smoothed_wetness_01: f32,
    last_weather_sig: Option<(u64, WeatherKind, PrecipitationState)>,
}

impl FromWorld for Ring1ContinuumState {
    fn from_world(world: &mut World) -> Self {
        let field = ToroidalContinuumField::new_ring1([0.0, 0.0]);
        let n = field.grid_n();
        let ambient = field.ambient_wetness_01();
        let origin = field.origin_cell_xz();

        let mut init_cells_bytes = vec![0u8; n * n * size_of::<ContinuumCellGpu>()];
        let amb_bytes = ambient.to_le_bytes();
        for slot in init_cells_bytes.chunks_exact_mut(16) {
            slot[4..8].copy_from_slice(&amb_bytes);
        }

        let mut buffers = world.resource_mut::<Assets<ShaderBuffer>>();

        let mut cells_sb = ShaderBuffer::new(init_cells_bytes, RenderAssetUsages::RENDER_WORLD);
        cells_sb.label = "ring1_continuum_cells".into();
        let cells_buffer = buffers.add(cells_sb);

        let mut init_wave_prev_bytes = vec![0u8; n * n * size_of::<[f32; 4]>()];
        for slot in init_wave_prev_bytes.chunks_exact_mut(16) {
            // Snapshot layout: vec4(wave_h, granular_h, pore_wetness, wave_vel)
            slot[8..12].copy_from_slice(&amb_bytes);
        }
        let mut wave_sb = ShaderBuffer::new(init_wave_prev_bytes, RenderAssetUsages::RENDER_WORLD);
        wave_sb.label = "ring1_continuum_wave_prev".into();
        let wave_prev_buffer = buffers.add(wave_sb);

        let mut stamps_sb = ShaderBuffer::new(
            vec![0u8; MAX_CONTINUUM_GPU_STAMPS * size_of::<ContinuumStampGpu>()],
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        );
        stamps_sb.label = "ring1_continuum_stamps".into();
        let stamps_buffer = buffers.add(stamps_sb);

        let tiles_side = (n as u32).div_ceil(RING1_WORKGROUP_SIDE) as usize;
        let mut tile_rates_sb = ShaderBuffer::new(
            vec![0u8; tiles_side * tiles_side * size_of::<u32>()],
            RenderAssetUsages::RENDER_WORLD,
        );
        tile_rates_sb.label = "ring1_continuum_tile_rates".into();
        let tile_rates_buffer = buffers.add(tile_rates_sb);

        Self {
            field,
            cells_buffer,
            wave_prev_buffer,
            stamps_buffer,
            tile_rates_buffer,
            prev_origin_cell_xz: origin,
            pending_gpu_stamps: Vec::with_capacity(MAX_CONTINUUM_GPU_STAMPS),
            telemetry: Ring1ContinuumTelemetry {
                origin_cell_xz: origin,
                ..Default::default()
            },
            last_player_tile: None,
            foot_chirality_right: false,
            vehicle_last_stamp_xz: [([0], [f32::INFINITY; 2]); 8],
            vehicle_slot_cursor: 0,
            crowd_last_stamp_xz: [(0, [f32::INFINITY; 2], false); 32],
            crowd_slot_cursor: 0,
            smoothed_wetness_01: 0.0,
            last_weather_sig: None,
        }
    }
}

impl Ring1ContinuumState {
    #[inline]
    fn push_gpu_stamp(&mut self, stamp: ContinuumStampGpu) {
        if self.pending_gpu_stamps.len() < MAX_CONTINUUM_GPU_STAMPS {
            self.pending_gpu_stamps.push(stamp);
        }
    }
}

fn select_medium_and_weather(
    terrain: Terrain,
    weather: WeatherState,
) -> (GranularMedium, f32, f32, bool) {
    let base_precip = (f32::from(weather.precipitation) * 0.001).clamp(0.0, 1.0);
    let base_wind = (f32::from(weather.wind_exposure) * 0.016).clamp(0.8, 22.0);
    let (precip, wind) = match weather.kind {
        WeatherKind::Storm => (base_precip.max(0.88), base_wind.max(13.5)),
        WeatherKind::Rain => (base_precip.max(0.58), base_wind.max(5.8)),
        WeatherKind::Fog => (base_precip.max(0.16), base_wind.min(4.0)),
        WeatherKind::ColdSnap => (base_precip.max(0.22), base_wind.max(6.5)),
        WeatherKind::Overcast | WeatherKind::Clear => (base_precip, base_wind),
    };
    let snow_cover = weather.precipitation_state == PrecipitationState::Snow
        || weather.kind == WeatherKind::ColdSnap
        || weather.ambient_temp_c() <= 0.5;
    let deformable = snow_cover
        || matches!(
            terrain,
            Terrain::Sand | Terrain::Field | Terrain::Grass | Terrain::Forest
        );
    let medium = if snow_cover {
        if terrain == Terrain::Rock {
            GranularMedium::AlpineNeve
        } else {
            GranularMedium::FreshSnow
        }
    } else {
        match terrain {
            Terrain::Sand => {
                if precip > 0.20 {
                    GranularMedium::WetTidalSand
                } else {
                    GranularMedium::DryBeachSand
                }
            }
            Terrain::Field => {
                if precip > 0.15 {
                    GranularMedium::LoamMud
                } else {
                    GranularMedium::DryBeachSand
                }
            }
            Terrain::Grass | Terrain::Forest => {
                if precip > 0.35 {
                    GranularMedium::LoamMud
                } else {
                    GranularMedium::WetTidalSand
                }
            }
            _ => GranularMedium::WetTidalSand,
        }
    };
    (medium, precip, wind, deformable)
}

fn map_moving_vehicle_kind(kind: MovingVehicleKind) -> Option<VehicleKind> {
    match kind {
        MovingVehicleKind::PlayerBicycle => Some(VehicleKind::Bicycle),
        MovingVehicleKind::PlayerCar => Some(VehicleKind::Car),
        MovingVehicleKind::PlayerRv
        | MovingVehicleKind::LocalBus
        | MovingVehicleKind::AirportShuttle
        | MovingVehicleKind::RegionalCoach => Some(VehicleKind::Rv),
        MovingVehicleKind::Ferry => Some(VehicleKind::Ferry),
        MovingVehicleKind::SurfaceRail => None,
    }
}

/// Pack dynamic uniform buffer slots (`slot 0` for first substep scroll+stamp, `slot 1` for
/// subsequent wave/heal substeps) aligned to `align.max(256)` bytes.
#[allow(clippy::too_many_arguments)]
pub fn pack_ring1_dynamic_uniform_slots(
    curr_origin: [i32; 2],
    prev_origin: [i32; 2],
    grid_n: u32,
    stamp_count: u32,
    substeps: u32,
    sub_dt: f32,
    elapsed_s: f32,
    pitch_m: f32,
    heal_rate: f32,
    wet_relax_rate: f32,
    ambient_wet: f32,
    wave_speed_mps: f32,
    wave_damping: f32,
    align: usize,
) -> ([u8; 512], u32) {
    let stride = align.clamp(256, 256);
    let mut bytes = [0u8; 512];
    let wrapped_elapsed = elapsed_s.max(0.0) % RING1_CONTINUUM_TIME_WRAP_SECS;
    let c_sq = wave_speed_mps * wave_speed_mps;

    let first_u = Ring1ContinuumUniforms {
        origin_cells: [
            curr_origin[0],
            curr_origin[1],
            prev_origin[0],
            prev_origin[1],
        ],
        counts: [grid_n, stamp_count, substeps, 1],
        timing_and_heal: [sub_dt, wrapped_elapsed, pitch_m, heal_rate],
        water_and_wetness: [wet_relax_rate, ambient_wet, c_sq, wave_damping],
    };
    let rest_u = Ring1ContinuumUniforms {
        counts: [grid_n, 0, substeps, 0],
        ..first_u
    };

    bytes[..64].copy_from_slice(&first_u.to_bytes());
    bytes[stride..stride + 64].copy_from_slice(&rest_u.to_bytes());
    (bytes, stride as u32)
}

fn compute_weather_wetness_and_daylight(
    world: &sandbox_world::Sandbox,
    weather: WeatherState,
    wet_profile: worldgen::WetWeatherPuddleProfile,
    precip: f32,
) -> (f32, f32, f32) {
    let target_wetness = match weather.precipitation_state {
        PrecipitationState::HeavyStorm => 0.98,
        PrecipitationState::Rain => (0.82 + 0.14 * precip).clamp(0.80, 0.96),
        PrecipitationState::LightRain => (0.64 + 0.24 * precip).clamp(0.62, 0.84),
        PrecipitationState::Snow => 0.0,
        PrecipitationState::None => match weather.kind {
            WeatherKind::Storm => 0.96,
            WeatherKind::Rain => 0.86,
            WeatherKind::Fog => 0.32,
            WeatherKind::ColdSnap => 0.0,
            _ => (wet_profile.coverage_01 * 0.90).clamp(0.0, 1.0),
        },
    };
    let effective_precip = if matches!(
        weather.precipitation_state,
        PrecipitationState::LightRain | PrecipitationState::Rain | PrecipitationState::HeavyStorm
    ) || matches!(weather.kind, WeatherKind::Rain | WeatherKind::Storm)
    {
        precip.max(0.45)
    } else {
        0.0
    };
    let minute = f32::from(world.world_clock().minute_of_day % 1_440);
    let hour = minute / 60.0;
    let daylight_01 = if (7.0..=17.5).contains(&hour) {
        1.0
    } else if (5.5..7.0).contains(&hour) {
        (hour - 5.5) / 1.5
    } else if (17.5..19.5).contains(&hour) {
        1.0 - (hour - 17.5) / 2.0
    } else {
        0.0
    };
    (target_wetness, effective_precip, daylight_01)
}

fn upgrade_pending_and_plaza_wet_surfaces(
    commands: &mut Commands,
    view: &ViewAssets,
    pending_surfaces: &Query<
        (Entity, &PendingExtendedSurfaceUpgrade),
        With<MeshMaterial3d<StandardMaterial>>,
    >,
    plaza_2k_surfaces: &Query<(Entity, &Name), With<MeshMaterial3d<StandardMaterial>>>,
) {
    let Some(ext) = view
        .live
        .as_ref()
        .and_then(|live| live.surfaces.extended.get())
    else {
        return;
    };
    for (entity, pending) in pending_surfaces {
        if let Some(wet_mat) = ext.paved_wet_handle(pending.0) {
            commands
                .entity(entity)
                .remove::<(
                    MeshMaterial3d<StandardMaterial>,
                    PendingExtendedSurfaceUpgrade,
                )>()
                .insert(MeshMaterial3d(wet_mat.clone()));
        } else if let Some(weath_mat) = ext.weathered_wall_handle(pending.0) {
            commands
                .entity(entity)
                .remove::<(
                    MeshMaterial3d<StandardMaterial>,
                    PendingExtendedSurfaceUpgrade,
                )>()
                .insert(MeshMaterial3d(weath_mat.clone()));
        }
    }
    for (entity, name) in plaza_2k_surfaces {
        let replacement = match name.as_str() {
            "CivicPlazaFlagstones2K" | "CafePatioFlagstones2K" => Some(&ext.flagstone_2k_wet),
            "TavernTerraceCobble2K" => Some(&ext.cobble_2k_wet),
            _ => None,
        };
        if let Some(wet_mat) = replacement {
            commands
                .entity(entity)
                .remove::<MeshMaterial3d<StandardMaterial>>()
                .insert(MeshMaterial3d(wet_mat.clone()));
        }
    }
}

/// Ensure extended wet-puddle, facade-weathering, and winter snowpack materials are populated
/// BEFORE `SimSet::Stream` spawns any initial Frame-1 chunks (eliminating the Frame-1 dry-plaza
/// fallback race) and upgrade any pending or 2K plaza overlay entities in-place.
#[allow(clippy::too_many_arguments)]
pub(crate) fn prepare_extended_surface_materials(
    mut commands: Commands,
    expedition: Option<Res<crate::Expedition>>,
    view_assets: Option<Res<ViewAssets>>,
    server: Option<Res<AssetServer>>,
    mut state: ResMut<Ring1ContinuumState>,
    mut std_materials: Option<ResMut<Assets<StandardMaterial>>>,
    mut wet_puddle_materials: Option<ResMut<Assets<ContinuumPatchyWetnessMaterial>>>,
    mut facade_weath_materials: Option<ResMut<Assets<FacadeWeatheringMaterial>>>,
    pending_surfaces: Query<
        (Entity, &PendingExtendedSurfaceUpgrade),
        With<MeshMaterial3d<StandardMaterial>>,
    >,
    plaza_2k_surfaces: Query<(Entity, &Name), With<MeshMaterial3d<StandardMaterial>>>,
) {
    let Some(view) = view_assets.as_deref() else {
        return;
    };
    if let Some(srv) = server.as_deref() {
        ensure_extended_materials(
            view,
            srv,
            Some(&state),
            wet_puddle_materials.as_deref_mut(),
            facade_weath_materials.as_deref_mut(),
        );
    }
    if let Some(exp) = expedition.as_deref() {
        let world = &exp.world;
        let render_origin = exp.render_origin;
        let player_pt = world.player();
        let weather = world.weather();
        let tile = world.tile(player_pt);
        let (_, precip, _, _) = select_medium_and_weather(tile.terrain, weather);
        let wet_profile = super::non_grid::evaluate_active_wet_puddles(world);
        let (target_wetness, effective_precip, daylight_01) =
            compute_weather_wetness_and_daylight(world, weather, wet_profile, precip);
        let weather_sig = (world.seed(), weather.kind, weather.precipitation_state);
        if state.last_weather_sig != Some(weather_sig) {
            state.last_weather_sig = Some(weather_sig);
            state.smoothed_wetness_01 = target_wetness;
        }
        let local_ground_y = super::terrain_y(
            world,
            render_origin,
            (player_pt.x - render_origin.x) as f32,
            (player_pt.y - render_origin.y) as f32,
        );
        let curr_origin = state.field.origin_cell_xz();
        let grid_n_i = state.field.grid_n() as i32;
        let pitch = state.field.cell_pitch_m();
        sync_extended_weather_materials(
            view,
            wet_puddle_materials.as_deref_mut(),
            facade_weath_materials.as_deref_mut(),
            state.smoothed_wetness_01,
            effective_precip,
            wet_profile.coverage_01,
            daylight_01,
            local_ground_y,
            curr_origin,
            grid_n_i,
            pitch,
        );
        if let (Some(srv), Some(std_mats)) = (server.as_deref(), std_materials.as_deref_mut()) {
            let snow = super::non_grid::evaluate_active_winter_snow(world, 28.0, 0);
            sync_winter_snow_materials(view, srv, std_mats, snow);
        }
    }
    upgrade_pending_and_plaza_wet_surfaces(
        &mut commands,
        view,
        &pending_surfaces,
        &plaza_2k_surfaces,
    );
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn sync_ring1_continuum_field(
    mut commands: Commands,
    expedition: Res<crate::Expedition>,
    time: Res<Time>,
    server: Option<Res<AssetServer>>,
    moving_vehicles: Option<Res<LiveMovingVehicles>>,
    view_assets: Option<Res<ViewAssets>>,
    mut std_materials: Option<ResMut<Assets<StandardMaterial>>>,
    mut water_materials: Option<ResMut<Assets<WaterMaterial>>>,
    mut continuum_water_materials: Option<ResMut<Assets<ContinuumWaterMaterial>>>,
    mut wet_puddle_materials: Option<ResMut<Assets<ContinuumPatchyWetnessMaterial>>>,
    mut facade_weath_materials: Option<ResMut<Assets<FacadeWeatheringMaterial>>>,
    mut boats: Query<
        (&mut LakeBobbingProp, &mut Transform),
        Without<crate::unified_motion::ActorLocomotionState>,
    >,
    crowd_actors: Query<
        (
            Entity,
            &Transform,
            &crate::unified_motion::ActorLocomotionState,
            Option<&crate::unified_motion::Cc0UnifiedActorRig>,
        ),
        Without<LakeBobbingProp>,
    >,
    pending_surfaces: Query<
        (Entity, &PendingExtendedSurfaceUpgrade),
        With<MeshMaterial3d<StandardMaterial>>,
    >,
    plaza_2k_surfaces: Query<(Entity, &Name), With<MeshMaterial3d<StandardMaterial>>>,
    mut state: ResMut<Ring1ContinuumState>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.05);
    let elapsed_s = time
        .elapsed_secs()
        .rem_euclid(RING1_CONTINUUM_TIME_WRAP_SECS);
    state.prev_origin_cell_xz = state.field.origin_cell_xz();
    state.pending_gpu_stamps.clear();

    let world = &expedition.world;
    let render_origin = expedition.render_origin;
    let player_pt = world.player();
    let player_xz = [player_pt.x as f32, player_pt.y as f32];
    let _ = state.field.shift_window_center(player_xz);

    let tile = world.tile(player_pt);
    let weather = world.weather();
    let wet_profile = super::non_grid::evaluate_active_wet_puddles(world);
    let (medium, precip, wind, player_on_deformable) =
        select_medium_and_weather(tile.terrain, weather);
    state.field.set_weather_and_medium(medium, precip, wind);
    let pitch = state.field.cell_pitch_m();
    let puddles_active = precip >= 0.20 || wet_profile.coverage_01 > 0.08;
    let snow_active = weather.precipitation_state == PrecipitationState::Snow
        || weather.kind == WeatherKind::ColdSnap
        || weather.ambient_temp_c() <= 0.5;

    // 1. Player FootwearSpecV12 footfalls & wet shoreline / rain puddle wake splashes.
    if state.last_player_tile != Some(player_pt) {
        let prev_pt = state.last_player_tile.replace(player_pt);
        if let Some(prev) = prev_pt
            && world.player_level() == 0
            && world.driven_vehicle().is_none()
        {
            let step_dx = (player_pt.x - prev.x) as f32;
            let step_dz = (player_pt.y - prev.y) as f32;
            let step_dist = (step_dx * step_dx + step_dz * step_dz).sqrt();
            if (0.25..=4.5).contains(&step_dist) {
                let yaw = step_dx.atan2(step_dz);
                let side_sign = if state.foot_chirality_right {
                    1.0
                } else {
                    -1.0
                };
                state.foot_chirality_right = !state.foot_chirality_right;
                let (sy, cy) = yaw.sin_cos();
                let foot_xz = [
                    player_xz[0] + side_sign * 0.11 * cy,
                    player_xz[1] - side_sign * 0.11 * sy,
                ];

                if player_on_deformable {
                    let boot = &FootwearSpecV12::CATALOG_16[4];
                    let stamp = GranularContactStamp::from_footwear(boot, foot_xz, yaw, 76.0, 1.45);
                    let rep = state.field.stamp_granular_contact(&stamp);
                    if rep.cells_depressed > 0 {
                        state.telemetry.footfall_stamps_total += 1;
                        let gpu_stamp = ContinuumStampGpu::from_granular_stamp(
                            &stamp,
                            medium,
                            pitch,
                            rep.max_depression_m,
                            rep.max_rim_m,
                        );
                        state.push_gpu_stamp(gpu_stamp);
                    }
                }

                if tile.terrain == Terrain::Water || puddles_active {
                    let imp = if tile.terrain == Terrain::Water {
                        -0.42
                    } else {
                        -0.22
                    };
                    state.field.inject_wake_impulse(foot_xz, 0.55, imp);
                    state.telemetry.wake_impulses_total += 1;
                    state.push_gpu_stamp(ContinuumStampGpu::from_wake_impulse(foot_xz, 0.55, imp));
                }
            }
        }
    }

    // 1b. Nearby moving crowd pedestrian footfalls during rain/puddles/snow/mud so real puddles
    //     ripple and wet mud/snow retains live pedestrian tracks (`<= 8` crowd stamps/frame).
    if puddles_active || snow_active || precip >= 0.15 {
        const MAX_CROWD_STAMPS_PER_FRAME: usize = 8;
        const CROWD_STRIDE_DIST_SQ: f32 = 0.65 * 0.65;
        const CROWD_RANGE_SQ: f32 = 48.0 * 48.0;
        let mut crowd_stamped = 0usize;
        for (entity, tf, loco, rig) in &crowd_actors {
            if crowd_stamped >= MAX_CROWD_STAMPS_PER_FRAME {
                break;
            }
            if rig.is_some_and(|r| r.is_protagonist) || loco.speed_mps < 0.35 {
                continue;
            }
            let actor_xz = [
                tf.translation.x + render_origin.x as f32,
                tf.translation.z + render_origin.y as f32,
            ];
            let dx_p = actor_xz[0] - player_xz[0];
            let dz_p = actor_xz[1] - player_xz[1];
            if dx_p * dx_p + dz_p * dz_p > CROWD_RANGE_SQ {
                continue;
            }
            let actor_key = entity.to_bits();
            let mut slot_hit = None;
            for (idx, &(k, last_xz, right_foot)) in state.crowd_last_stamp_xz.iter().enumerate() {
                if k == actor_key {
                    let d2 =
                        (actor_xz[0] - last_xz[0]).powi(2) + (actor_xz[1] - last_xz[1]).powi(2);
                    slot_hit = Some((idx, d2 >= CROWD_STRIDE_DIST_SQ, right_foot));
                    break;
                }
            }
            let (should_stamp, right_foot) = match slot_hit {
                Some((_, false, _)) => (false, false),
                Some((idx, true, prev_right)) => {
                    state.crowd_last_stamp_xz[idx] = (actor_key, actor_xz, !prev_right);
                    (true, prev_right)
                }
                None => {
                    let idx = state.crowd_slot_cursor & 31;
                    state.crowd_slot_cursor = state.crowd_slot_cursor.wrapping_add(1);
                    state.crowd_last_stamp_xz[idx] = (actor_key, actor_xz, true);
                    (true, false)
                }
            };
            if !should_stamp {
                continue;
            }
            let yaw = loco.heading_rad;
            let (sy, cy) = yaw.sin_cos();
            let side_sign = if right_foot { 1.0 } else { -1.0 };
            let foot_xz = [
                actor_xz[0] + side_sign * 0.10 * cy,
                actor_xz[1] - side_sign * 0.10 * sy,
            ];
            let a_pt = Point::new(foot_xz[0].round() as i32, foot_xz[1].round() as i32);
            let a_terrain = world.tile(a_pt).terrain;
            let a_deformable = snow_active
                || matches!(
                    a_terrain,
                    Terrain::Sand | Terrain::Field | Terrain::Grass | Terrain::Forest
                );
            let mut did_emit = false;
            if a_deformable {
                let shoe = &FootwearSpecV12::CATALOG_16[2];
                let stamp = GranularContactStamp::from_footwear(shoe, foot_xz, yaw, 68.0, 1.35);
                let rep = state.field.stamp_granular_contact(&stamp);
                if rep.cells_depressed > 0 {
                    state.telemetry.crowd_footfall_stamps_total += 1;
                    let gpu_stamp = ContinuumStampGpu::from_granular_stamp(
                        &stamp,
                        medium,
                        pitch,
                        rep.max_depression_m,
                        rep.max_rim_m,
                    );
                    state.push_gpu_stamp(gpu_stamp);
                    did_emit = true;
                }
            }
            if puddles_active || a_terrain == Terrain::Water {
                let imp = if a_terrain == Terrain::Water {
                    -0.30
                } else {
                    -0.18
                };
                state.field.inject_wake_impulse(foot_xz, 0.48, imp);
                state.telemetry.wake_impulses_total += 1;
                state.push_gpu_stamp(ContinuumStampGpu::from_wake_impulse(foot_xz, 0.48, imp));
                did_emit = true;
            }
            if did_emit {
                crowd_stamped += 1;
            }
        }
    }

    // 2. Live moving vehicle tire ruts (`Car`, `Rv`, `Bicycle`) & ferry hull wakes.
    if let Some(vehicles) = moving_vehicles.as_deref() {
        for mv in &vehicles.vehicles {
            if mv.speed_mps < 0.35 {
                continue;
            }
            let Some(vkind) = map_moving_vehicle_kind(mv.kind) else {
                continue;
            };
            let v_xz = [mv.world_pos.x, mv.world_pos.z];
            let v_pt = Point::new(mv.world_pos.x.round() as i32, mv.world_pos.z.round() as i32);
            let v_terrain = world.tile(v_pt).terrain;

            // Rate-limit wheel stamps by travel distance (`>= 0.55 m`) per vehicle ID.
            let mut existing_slot = None;
            for (slot_idx, &(id_arr, last_xz)) in state.vehicle_last_stamp_xz.iter().enumerate() {
                if id_arr[0] == mv.id {
                    let d2 = (v_xz[0] - last_xz[0]).powi(2) + (v_xz[1] - last_xz[1]).powi(2);
                    if d2 < 0.30 {
                        existing_slot = Some((slot_idx, false));
                    } else {
                        existing_slot = Some((slot_idx, true));
                    }
                    break;
                }
            }
            let should_stamp = match existing_slot {
                Some((_, false)) => false,
                Some((idx, true)) => {
                    state.vehicle_last_stamp_xz[idx].1 = v_xz;
                    true
                }
                None => {
                    let idx = state.vehicle_slot_cursor & 7;
                    state.vehicle_slot_cursor = state.vehicle_slot_cursor.wrapping_add(1);
                    state.vehicle_last_stamp_xz[idx] = ([mv.id], v_xz);
                    true
                }
            };
            if !should_stamp {
                continue;
            }

            let yaw = mv.velocity_mps.x.atan2(mv.velocity_mps.z);
            if vkind == VehicleKind::Ferry || v_terrain == Terrain::Water {
                let imp = (-0.22 * (mv.speed_mps / 4.0).clamp(0.3, 1.8)).clamp(-0.65, -0.05);
                state.field.inject_wake_impulse(v_xz, 1.10, imp);
                state.telemetry.wake_impulses_total += 1;
                state.push_gpu_stamp(ContinuumStampGpu::from_wake_impulse(v_xz, 1.10, imp));
            } else if matches!(
                v_terrain,
                Terrain::Sand | Terrain::Field | Terrain::Grass | Terrain::Forest
            ) {
                for wheel in
                    GranularContactStamp::vehicle_wheel_stamps(vkind, v_xz, yaw, mv.speed_mps)
                {
                    let rep = state.field.stamp_granular_contact(&wheel);
                    if rep.cells_depressed > 0 {
                        state.telemetry.vehicle_tire_stamps_total += 1;
                        let gpu_stamp = ContinuumStampGpu::from_granular_stamp(
                            &wheel,
                            medium,
                            pitch,
                            rep.max_depression_m,
                            rep.max_rim_m,
                        );
                        state.push_gpu_stamp(gpu_stamp);
                    }
                }
            }
        }
    }

    // 3. Two-way ArchimedeanBoatBody (`LakeBobbingProp`) <-> Shallow-Water Wake Coupling.
    let mut active_boat_present = false;
    if dt > 1e-5 {
        for (mut bob, mut tf) in &mut boats {
            active_boat_present = true;
            let orig_anchor = bob.body.anchor_xz;
            bob.body.anchor_xz = [
                orig_anchor[0] + render_origin.x as f32,
                orig_anchor[1] + render_origin.y as f32,
            ];

            // Inject hull vertical heave/pitch/roll displacement wakes & sample local wave feedback.
            let hull_wake_r = (pitch * 1.45).max(0.45);
            if bob.body.vy.abs() > 1e-3
                || bob.body.v_pitch.abs() > 1e-3
                || bob.body.v_roll.abs() > 1e-3
            {
                let imp = (-bob.body.vy * 1.45 * dt).clamp(-0.16, 0.16);
                if imp.abs() > 1e-6 {
                    let b_xz = bob.body.anchor_xz;
                    state.field.inject_wake_impulse(b_xz, hull_wake_r, imp);
                    state.telemetry.wake_impulses_total += 1;
                    state.push_gpu_stamp(ContinuumStampGpu::from_wake_impulse(
                        b_xz,
                        hull_wake_r,
                        imp,
                    ));
                }
            }

            let wake_h = state
                .field
                .sample_wave_height(bob.body.anchor_xz[0], bob.body.anchor_xz[1]);
            let wake_grad = state
                .field
                .sample_wave_gradient(bob.body.anchor_xz[0], bob.body.anchor_xz[1]);
            bob.body.anchor_xz = orig_anchor;

            if wake_h.abs() > 1e-5 || wake_grad[0].abs() > 1e-5 || wake_grad[1].abs() > 1e-5 {
                let blend = 1.0 - (-6.0 * dt).exp();
                bob.body.y = (bob.body.y + wake_h * blend * 0.65).clamp(-0.35, 0.55);
                bob.body.roll_rad =
                    (bob.body.roll_rad - wake_grad[0] * blend * 0.35).clamp(-0.35, 0.35);
                bob.body.pitch_rad =
                    (bob.body.pitch_rad - wake_grad[1] * blend * 0.35).clamp(-0.35, 0.35);
                tf.translation.y = bob.body.y + bob.visual_y_offset;
                tf.rotation = Quat::from_rotation_y(bob.base_yaw)
                    * Quat::from_rotation_z(bob.body.roll_rad)
                    * Quat::from_rotation_x(bob.body.pitch_rad);
            }
        }
    }

    // 4. Step deterministic CPU Ring-1 continuum solver.
    if dt > 0.0 {
        state.field.step_continuum(dt);
    }

    let peak_wave = state.field.peak_wave_amplitude_m();
    let curr_origin = state.field.origin_cell_xz();
    state.telemetry.origin_cell_xz = curr_origin;
    state.telemetry.active_macro_tiles = state.field.active_macro_tile_count();
    state.telemetry.net_granular_height_sum_m = state.field.net_granular_height_sum();
    state.telemetry.peak_wave_amplitude_m = peak_wave;

    // 5. Update `ContinuumWaterMaterial` uniform metadata & existing `WaterMaterial` wake envelope
    //    in-place (ZERO material asset allocations!).
    if let Some(c_mats) = continuum_water_materials.as_deref_mut() {
        let grid_n_i = state.field.grid_n() as i32;
        for (_, mat) in c_mats.iter_mut() {
            let next_orig = IVec4::new(curr_origin[0], curr_origin[1], grid_n_i, 1);
            if mat.extension.continuum_meta.origin_and_grid != next_orig {
                mat.extension.continuum_meta.origin_and_grid = next_orig;
            }
            mat.extension.continuum_meta.scale_params = Vec4::new(pitch, 1.35, 0.65, 1.0);
        }
    }

    if let (Some(view), Some(w_mats)) = (view_assets.as_deref(), water_materials.as_deref_mut())
        && let Some(live) = &view.live
    {
        let wake_01 = (peak_wave / 0.08).clamp(0.0, 1.0);
        let desired_water_w = 0.35 + wake_01 * 0.55;
        if let Some(mut w_mat) = w_mats.get_mut(&live.surfaces.water)
            && (w_mat.extension.water.wave_params.w - desired_water_w).abs() > 1e-3
        {
            w_mat.extension.water.wave_params.w = desired_water_w;
        }
        let rain_ripple_boost =
            if matches!(
                weather.precipitation_state,
                PrecipitationState::LightRain
                    | PrecipitationState::Rain
                    | PrecipitationState::HeavyStorm
            ) || matches!(weather.kind, WeatherKind::Rain | WeatherKind::Storm)
            {
                (0.14 + 0.16 * precip).clamp(0.12, 0.30)
            } else {
                0.0
            };
        let pool_wake_01 = if active_boat_present {
            (wake_01 + 0.08 * (elapsed_s * 0.5).sin().abs()).clamp(0.0, 1.0)
        } else {
            wake_01
        };
        let desired_pool_w = 0.05 + pool_wake_01 * 0.25 + rain_ripple_boost;
        if let Some(mut p_mat) = w_mats.get_mut(&live.surfaces.pool_water)
            && (p_mat.extension.water.wave_params.w - desired_pool_w).abs() > 1e-3
        {
            p_mat.extension.water.wave_params.w = desired_pool_w;
        }
    }

    // 6. Drive live bimodal rain puddles, sky Fresnel mirror reflections, Ring-1 continuum cell
    //    metadata, winter snowpack materials, and rain-streak facade weathering in-place
    //    (`0` allocations, `0` chunk rebuilds!).
    let (target_wetness, effective_precip, daylight_01) =
        compute_weather_wetness_and_daylight(world, weather, wet_profile, precip);
    let weather_sig = (world.seed(), weather.kind, weather.precipitation_state);
    if state.last_weather_sig != Some(weather_sig) {
        state.last_weather_sig = Some(weather_sig);
        state.smoothed_wetness_01 = target_wetness;
    } else if dt > 0.0 {
        let rate = if target_wetness > state.smoothed_wetness_01 {
            0.22
        } else {
            0.04
        };
        let alpha = 1.0 - (-rate * dt).exp();
        state.smoothed_wetness_01 += (target_wetness - state.smoothed_wetness_01) * alpha;
    }
    if let Some(view) = view_assets.as_deref() {
        if let Some(srv) = server.as_deref() {
            ensure_extended_materials(
                view,
                srv,
                Some(&state),
                wet_puddle_materials.as_deref_mut(),
                facade_weath_materials.as_deref_mut(),
            );
            if let Some(std_mats) = std_materials.as_deref_mut() {
                let snow = super::non_grid::evaluate_active_winter_snow(world, 28.0, 0);
                sync_winter_snow_materials(view, srv, std_mats, snow);
            }
        }
        let local_ground_y = super::terrain_y(
            world,
            render_origin,
            (player_pt.x - render_origin.x) as f32,
            (player_pt.y - render_origin.y) as f32,
        );
        let grid_n_i = state.field.grid_n() as i32;
        sync_extended_weather_materials(
            view,
            wet_puddle_materials.as_deref_mut(),
            facade_weath_materials.as_deref_mut(),
            state.smoothed_wetness_01,
            effective_precip,
            wet_profile.coverage_01,
            daylight_01,
            local_ground_y,
            curr_origin,
            grid_n_i,
            pitch,
        );
        upgrade_pending_and_plaza_wet_surfaces(
            &mut commands,
            view,
            &pending_surfaces,
            &plaza_2k_surfaces,
        );
    }
}

// ============================================================================
// WGPU RenderApp Compute Pipeline (`assets/shaders/ring1_continuum.wesl`)
// ============================================================================

#[derive(Resource, Default, Clone)]
struct ExtractedRing1ContinuumFrame {
    active: bool,
    cells_id: Option<AssetId<ShaderBuffer>>,
    wave_prev_id: Option<AssetId<ShaderBuffer>>,
    stamps_id: Option<AssetId<ShaderBuffer>>,
    tile_rates_id: Option<AssetId<ShaderBuffer>>,
    curr_origin: [i32; 2],
    prev_origin: [i32; 2],
    grid_n: u32,
    dt: f32,
    elapsed_s: f32,
    pitch_m: f32,
    heal_rate: f32,
    wet_relax_rate: f32,
    ambient_wet: f32,
    wave_speed_mps: f32,
    wave_damping: f32,
    stamps: Vec<ContinuumStampGpu>,
}

#[derive(Resource)]
struct Ring1ContinuumPipelines {
    layout: BindGroupLayoutDescriptor,
    prepare_and_stamp: CachedComputePipelineId,
    classify_vrcs_tiles: CachedComputePipelineId,
    step_grid: CachedComputePipelineId,
}

impl FromWorld for Ring1ContinuumPipelines {
    fn from_world(world: &mut World) -> Self {
        let layout = BindGroupLayoutDescriptor::new(
            "ring1_continuum_compute_layout",
            &BindGroupLayoutEntries::with_indices(
                ShaderStages::COMPUTE,
                (
                    (
                        0,
                        binding_types::uniform_buffer::<Ring1ContinuumUniforms>(true),
                    ),
                    (1, binding_types::storage_buffer::<ContinuumCellGpu>(false)),
                    (2, binding_types::storage_buffer::<Vec4>(false)),
                    (
                        3,
                        binding_types::storage_buffer_read_only::<ContinuumStampGpu>(false),
                    ),
                    (4, binding_types::storage_buffer::<u32>(false)),
                ),
            ),
        );
        let shader = world
            .resource::<AssetServer>()
            .load("shaders/ring1_continuum.wesl");
        let cache = world.resource::<PipelineCache>();
        let prepare_and_stamp = cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some("ring1_continuum_prepare_and_stamp".into()),
            layout: vec![layout.clone()],
            shader: shader.clone(),
            entry_point: Some("continuum_prepare_and_stamp".into()),
            ..default()
        });
        let classify_vrcs_tiles = cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some("ring1_continuum_classify_vrcs_tiles".into()),
            layout: vec![layout.clone()],
            shader: shader.clone(),
            entry_point: Some("continuum_classify_vrcs_tiles".into()),
            ..default()
        });
        let step_grid = cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some("ring1_continuum_step_grid".into()),
            layout: vec![layout.clone()],
            shader,
            entry_point: Some("continuum_step_grid".into()),
            ..default()
        });
        Self {
            layout,
            prepare_and_stamp,
            classify_vrcs_tiles,
            step_grid,
        }
    }
}

#[derive(Resource, Default)]
struct PreparedRing1ContinuumFrame {
    dispatched_this_frame: bool,
    bind_group: Option<BindGroup>,
    grid_n: u32,
    substeps: u32,
    rest_uniform_offset: u32,
    _uniform_buf: Option<Buffer>,
}

fn init_ring1_continuum_pipelines(world: &mut World) {
    if !world.contains_resource::<Ring1ContinuumPipelines>() {
        let pipelines = Ring1ContinuumPipelines::from_world(world);
        world.insert_resource(pipelines);
    }
}

fn extract_ring1_continuum(
    time: Extract<Res<Time>>,
    state: Extract<Option<Res<Ring1ContinuumState>>>,
    mut extracted: ResMut<ExtractedRing1ContinuumFrame>,
) {
    let Some(state) = state.as_deref() else {
        extracted.active = false;
        return;
    };
    let scrolled = state.field.origin_cell_xz() != state.prev_origin_cell_xz;
    let has_work =
        scrolled || !state.pending_gpu_stamps.is_empty() || state.telemetry.active_macro_tiles > 0;
    extracted.active = has_work;
    if !has_work {
        return;
    }

    extracted.cells_id = Some(state.cells_buffer.id());
    extracted.wave_prev_id = Some(state.wave_prev_buffer.id());
    extracted.stamps_id = Some(state.stamps_buffer.id());
    extracted.tile_rates_id = Some(state.tile_rates_buffer.id());
    extracted.curr_origin = state.field.origin_cell_xz();
    extracted.prev_origin = state.prev_origin_cell_xz;
    extracted.grid_n = state.field.grid_n() as u32;
    extracted.dt = time.delta_secs().clamp(1.0 / 240.0, 0.05);
    extracted.elapsed_s = time
        .elapsed_secs()
        .rem_euclid(RING1_CONTINUUM_TIME_WRAP_SECS);
    extracted.pitch_m = state.field.cell_pitch_m();
    extracted.heal_rate = state.field.heal_rate_per_s();
    extracted.wet_relax_rate = state.field.wetness_relax_rate_per_s();
    extracted.ambient_wet = state.field.ambient_wetness_01();
    extracted.wave_speed_mps = state.field.wave_speed_mps();
    extracted.wave_damping = state.field.wave_damping_per_s();
    extracted.stamps.clear();
    extracted
        .stamps
        .extend_from_slice(&state.pending_gpu_stamps);
}

fn prepare_ring1_continuum_buffers(
    render_device: Res<RenderDevice>,
    render_queue: Res<RenderQueue>,
    pipeline_cache: Res<PipelineCache>,
    pipelines: Res<Ring1ContinuumPipelines>,
    shader_buffers: Res<RenderAssets<GpuShaderBuffer>>,
    extracted: Res<ExtractedRing1ContinuumFrame>,
    mut prepared: ResMut<PreparedRing1ContinuumFrame>,
) {
    prepared.dispatched_this_frame = false;
    prepared.bind_group = None;
    prepared._uniform_buf = None;

    if !extracted.active || extracted.grid_n == 0 {
        return;
    }
    let (Some(c_id), Some(w_id), Some(s_id), Some(t_id)) = (
        extracted.cells_id,
        extracted.wave_prev_id,
        extracted.stamps_id,
        extracted.tile_rates_id,
    ) else {
        return;
    };
    let (Some(c_gpu), Some(w_gpu), Some(s_gpu), Some(t_gpu)) = (
        shader_buffers.get(c_id),
        shader_buffers.get(w_id),
        shader_buffers.get(s_id),
        shader_buffers.get(t_id),
    ) else {
        return;
    };

    if !extracted.stamps.is_empty() {
        let count = extracted.stamps.len().min(MAX_CONTINUUM_GPU_STAMPS);
        let mut stamp_bytes = vec![0u8; count * size_of::<ContinuumStampGpu>()];
        for (i, st) in extracted.stamps.iter().take(count).enumerate() {
            let s = i * size_of::<ContinuumStampGpu>();
            st.write_bytes(&mut stamp_bytes[s..s + size_of::<ContinuumStampGpu>()]);
        }
        if stamp_bytes.len() as u64 <= s_gpu.buffer.size() {
            render_queue.write_buffer(&s_gpu.buffer, 0, &stamp_bytes);
        }
    }

    let substeps = ((extracted.dt / RING1_WAVE_MAX_SUBSTEP_DT).ceil() as u32).clamp(1, 24);
    let sub_dt = extracted.dt / substeps as f32;
    let align = (render_device.limits().min_uniform_buffer_offset_alignment as usize).max(256);

    let (dyn_bytes, rest_off) = pack_ring1_dynamic_uniform_slots(
        extracted.curr_origin,
        extracted.prev_origin,
        extracted.grid_n,
        extracted.stamps.len().min(MAX_CONTINUUM_GPU_STAMPS) as u32,
        substeps,
        sub_dt,
        extracted.elapsed_s,
        extracted.pitch_m,
        extracted.heal_rate,
        extracted.wet_relax_rate,
        extracted.ambient_wet,
        extracted.wave_speed_mps,
        extracted.wave_damping,
        align,
    );

    let uniform_buf = render_device.create_buffer_with_data(&BufferInitDescriptor {
        label: Some("ring1_continuum_uniforms_dyn"),
        contents: &dyn_bytes,
        usage: BufferUsages::UNIFORM,
    });

    let bgl = pipeline_cache.get_bind_group_layout(&pipelines.layout);
    let uniform_size = NonZeroU64::new(size_of::<Ring1ContinuumUniforms>() as u64);
    let bind_group = render_device.create_bind_group(
        Some("ring1_continuum_bind_group"),
        &bgl,
        &BindGroupEntries::sequential((
            BindingResource::Buffer(BufferBinding {
                buffer: &uniform_buf,
                offset: 0,
                size: uniform_size,
            }),
            c_gpu.buffer.as_entire_binding(),
            w_gpu.buffer.as_entire_binding(),
            s_gpu.buffer.as_entire_binding(),
            t_gpu.buffer.as_entire_binding(),
        )),
    );

    prepared.bind_group = Some(bind_group);
    prepared.grid_n = extracted.grid_n;
    prepared.substeps = substeps;
    prepared.rest_uniform_offset = rest_off;
    prepared._uniform_buf = Some(uniform_buf);
}

fn dispatch_ring1_continuum_compute(
    pipelines: Res<Ring1ContinuumPipelines>,
    pipeline_cache: Res<PipelineCache>,
    mut prepared: ResMut<PreparedRing1ContinuumFrame>,
    mut ctx: RenderContext,
) {
    if prepared.dispatched_this_frame || prepared.bind_group.is_none() {
        return;
    }
    let (Some(p_prep), Some(p_classify), Some(p_step)) = (
        pipeline_cache.get_compute_pipeline(pipelines.prepare_and_stamp),
        pipeline_cache.get_compute_pipeline(pipelines.classify_vrcs_tiles),
        pipeline_cache.get_compute_pipeline(pipelines.step_grid),
    ) else {
        return;
    };
    prepared.dispatched_this_frame = true;
    let grid_n = prepared.grid_n;
    let substeps = prepared.substeps.max(1);
    let rest_uniform_offset = prepared.rest_uniform_offset;
    let Some(bind_group) = prepared.bind_group.as_ref() else {
        return;
    };

    let groups = grid_n.div_ceil(RING1_WORKGROUP_SIDE);
    if groups == 0 {
        return;
    }
    let encoder = ctx.command_encoder();
    for sub in 0..substeps {
        let dyn_off = if sub == 0 { 0 } else { rest_uniform_offset };
        {
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
                label: Some("ring1_continuum_prepare_and_stamp"),
                timestamp_writes: None,
            });
            pass.set_pipeline(p_prep);
            pass.set_bind_group(0, bind_group, &[dyn_off]);
            pass.dispatch_workgroups(groups, groups, 1);
        }
        {
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
                label: Some("ring1_continuum_classify_vrcs_tiles"),
                timestamp_writes: None,
            });
            pass.set_pipeline(p_classify);
            pass.set_bind_group(0, bind_group, &[dyn_off]);
            pass.dispatch_workgroups(groups, groups, 1);
        }
        {
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
                label: Some("ring1_continuum_step_grid"),
                timestamp_writes: None,
            });
            pass.set_pipeline(p_step);
            pass.set_bind_group(0, bind_group, &[dyn_off]);
            pass.dispatch_workgroups(groups, groups, 1);
        }
    }
}

fn reset_ring1_continuum_frame_flag(mut prepared: ResMut<PreparedRing1ContinuumFrame>) {
    prepared.dispatched_this_frame = false;
}

/// Bevy plugin registering [`Ring1ContinuumState`], [`ContinuumWaterMaterial`], and the WGPU
/// `ring1_continuum.wesl` (`@workgroup_size(8, 8, 1)`) compute pipeline.
#[derive(Default)]
pub struct Ring1ContinuumPlugin;

impl Plugin for Ring1ContinuumPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<Assets<ShaderBuffer>>() {
            app.init_asset::<ShaderBuffer>();
        }
        if !app.is_plugin_added::<MaterialPlugin<ContinuumWaterMaterial>>() {
            app.add_plugins(MaterialPlugin::<ContinuumWaterMaterial>::default());
        }
        if !app.is_plugin_added::<MaterialPlugin<ContinuumPatchyWetnessMaterial>>() {
            app.add_plugins(MaterialPlugin::<ContinuumPatchyWetnessMaterial>::default());
        }
        app.init_resource::<Ring1ContinuumState>()
            .allow_ambiguous_resource::<Assets<ContinuumWaterMaterial>>()
            .allow_ambiguous_resource::<Assets<ContinuumPatchyWetnessMaterial>>()
            .allow_ambiguous_resource::<Assets<FacadeWeatheringMaterial>>()
            .allow_ambiguous_resource::<Assets<super::substrate::NaturalSoil>>()
            .allow_ambiguous_resource::<Assets<WaterMaterial>>()
            .allow_ambiguous_resource::<Assets<ShaderBuffer>>()
            .allow_ambiguous_resource::<LiveMovingVehicles>()
            .allow_ambiguous_component::<LakeBobbingProp>()
            .allow_ambiguous_component::<MeshMaterial3d<ContinuumPatchyWetnessMaterial>>()
            .allow_ambiguous_component::<MeshMaterial3d<FacadeWeatheringMaterial>>()
            .allow_ambiguous_component::<PendingExtendedSurfaceUpgrade>()
            .add_systems(
                PostStartup,
                prepare_extended_surface_materials
                    .after(super::inhabited::enable)
                    .run_if(resource_exists::<ViewAssets>),
            )
            .add_systems(
                PreUpdate,
                prepare_extended_surface_materials.run_if(resource_exists::<ViewAssets>),
            )
            .add_systems(
                Update,
                prepare_extended_surface_materials
                    .in_set(crate::SimSet::Stream)
                    .after(super::substrate::prepare)
                    .before(crate::streaming::stream_view)
                    .run_if(resource_exists::<ViewAssets>),
            )
            .add_systems(
                PostUpdate,
                sync_ring1_continuum_field
                    .before(bevy::transform::TransformSystems::Propagate)
                    .run_if(resource_exists::<crate::Expedition>),
            );

        let _ = (RING1_CONTINUUM_GRID_N, RING1_CONTINUUM_PITCH_M);

        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app
                .init_resource::<ExtractedRing1ContinuumFrame>()
                .init_resource::<PreparedRing1ContinuumFrame>()
                .add_systems(RenderStartup, init_ring1_continuum_pipelines)
                .add_systems(ExtractSchedule, extract_ring1_continuum)
                .add_systems(
                    Render,
                    prepare_ring1_continuum_buffers.in_set(RenderSystems::PrepareResources),
                )
                .add_systems(
                    Render,
                    reset_ring1_continuum_frame_flag.in_set(RenderSystems::Cleanup),
                )
                .add_systems(
                    Core3d,
                    dispatch_ring1_continuum_compute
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
    fn ring1_continuum_and_water_wesl_shaders_compile_cleanly_in_both_modes() {
        let root = repo_root();
        let compute_src = fs::read_to_string(root.join("assets/shaders/ring1_continuum.wesl"))
            .expect("read ring1_continuum.wesl");
        let water_src =
            fs::read_to_string(root.join("assets/shaders/water.wesl")).expect("read water.wesl");

        let mut cache: ShaderCache<String, ()> =
            ShaderCache::new((), |_, source, _| match source {
                ShaderCacheSource::Wgsl(wgsl) => Ok(wgsl),
                _ => Err(ShaderCacheError::CreateShaderModule(
                    "expected wgsl output".into(),
                )),
            });

        let compute_id = AssetId::Uuid {
            uuid: Uuid::from_u128(0x905a_0001),
        };
        cache.set_shader(
            compute_id,
            Shader::from_wesl(compute_src.clone(), "shaders/ring1_continuum.wesl"),
        );
        let compute_wgsl = cache
            .get(0, compute_id, &[])
            .expect("ring1_continuum.wesl must compile cleanly");
        assert!(compute_wgsl.contains("continuum_prepare_and_stamp"));
        assert!(compute_wgsl.contains("continuum_classify_vrcs_tiles"));
        assert!(compute_wgsl.contains("continuum_step_grid"));
        assert!(compute_wgsl.contains("wet_sand_repose_slope"));
        assert!(compute_wgsl.contains("wet_sand_heal_multiplier"));
        assert!(compute_wgsl.contains("tile_rates"));
        assert!(compute_wgsl.contains("var<workgroup>"));

        let (compute_taps, compute_time_viols) =
            sandbox_world::frontier_critic_engine::audit_shader_source_g4(
                "ring1_continuum.wesl",
                &compute_src,
            );
        assert_eq!(compute_taps, 0);
        assert!(compute_time_viols.is_empty());

        let (water_taps, water_time_viols) =
            sandbox_world::frontier_critic_engine::audit_shader_source_g4("water.wesl", &water_src);
        assert!(
            water_taps <= 3,
            "water.wesl must stay at <= 3 taps (<= 20 budget), got {water_taps}"
        );
        assert!(water_time_viols.is_empty());

        // Compile `water.wesl` in BOTH `WaterMaterial` (default) and `ContinuumWaterMaterial`
        // (`RING1_CONTINUUM_WATER`) modes against minimal `bevy_pbr` type stubs in `ShaderCache`.
        let pbr_stub = r#"
struct VertexOutput { position: vec4<f32>, world_position: vec4<f32> };
struct FragmentOutput { @location(0) color: vec4<f32> };
struct StdMat { base_color: vec4<f32>, perceptual_roughness: f32, reflectance: vec3<f32>, clearcoat: f32, clearcoat_perceptual_roughness: f32 };
struct PbrInput { material: StdMat, world_normal: vec3<f32>, N: vec3<f32>, V: vec3<f32> };
struct ViewStub { viewport: vec4<f32> };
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
"#;
        let body_idx = water_src
            .find("struct WaterParams")
            .expect("WaterParams struct in water.wesl");
        let standalone_water_wesl = format!(
            "{pbr_stub}\n{}",
            water_src[body_idx..].replace("constants::MATERIAL_BIND_GROUP", "3u")
        );

        let water_id = AssetId::Uuid {
            uuid: Uuid::from_u128(0x905a_0002),
        };
        cache.set_shader(
            water_id,
            Shader::from_wesl(standalone_water_wesl, "shaders/water.wesl"),
        );
        let base_wgsl = cache
            .get(0, water_id, &[])
            .expect("water.wesl default WaterMaterial variant must compile");
        assert!(!base_wgsl.contains("continuum_cells"));
        assert!(base_wgsl.contains("dual_lobe_water_inscatter"));
        assert!(base_wgsl.contains("chromatic_water_caustics"));
        assert!(base_wgsl.contains("cellular_bubble_foam"));
        assert!(base_wgsl.contains("0.065"));

        let continuum_defs = [ShaderDefVal::Bool("RING1_CONTINUUM_WATER".into(), true)];
        let continuum_wgsl = cache
            .get(0, water_id, &continuum_defs)
            .expect("water.wesl RING1_CONTINUUM_WATER variant must compile");
        assert!(continuum_wgsl.contains("continuum_cells"));
        assert!(continuum_wgsl.contains("dual_lobe_water_inscatter"));
        assert!(continuum_wgsl.contains("chromatic_water_caustics"));
        assert!(continuum_wgsl.contains("cellular_bubble_foam"));
    }

    #[test]
    fn wet_sand_repose_slope_and_heal_multiplier_capture_capillary_cohesion_peak() {
        let dry = wet_sand_repose_slope(0.0);
        let damp = wet_sand_repose_slope(0.35);
        let sat = wet_sand_repose_slope(1.0);
        assert!((dry - 0.625).abs() < 1e-4, "dry repose ~0.625, got {dry}");
        assert!(
            (damp - 0.966).abs() < 1e-4,
            "damp repose ~0.966, got {damp}"
        );
        assert!((sat - 0.325).abs() < 1e-4, "sat repose ~0.325, got {sat}");
        assert!(
            damp > dry && dry > sat,
            "damp ({damp}) must peak above dry ({dry}) above saturated ({sat})"
        );

        // Verify strict peak at w = 0.35 across dense sweep.
        for step in 0..=100 {
            let w = step as f32 * 0.01;
            let s = wet_sand_repose_slope(w);
            assert!(
                s <= damp + 1e-6,
                "repose slope at w={w} ({s}) must not exceed damp cohesion peak ({damp})"
            );
        }

        // Damp cohesive sand heals slower than dry; flooded sand washes faster.
        let heal_dry = wet_sand_heal_multiplier(0.0);
        let heal_damp = wet_sand_heal_multiplier(0.35);
        let heal_flooded = wet_sand_heal_multiplier(1.0);
        assert!(heal_damp < heal_dry && heal_dry < heal_flooded);
        assert!((heal_damp - 0.48).abs() < 1e-4);
        assert!((heal_flooded - 1.60).abs() < 1e-4);
    }

    #[test]
    fn granular_avalanche_conserves_mass_respects_wet_adhesion_and_diffuses_capillary_moisture() {
        let pitch = 0.50_f32;
        let dt = 1.0_f32 / 60.0;

        // 1. Dry spike (`0.45 m`) exceeds dry critical height (`0.625 * 0.50 = 0.3125 m`) -> slumps
        //    symmetrically while strictly conserving total granular mass (`|sum_after - sum_before| < 1e-5`).
        let mut dry_grid = [ContinuumCellGpu::default(); 9];
        dry_grid[4].granular_h = 0.45;
        let dry_sum_before: f32 = dry_grid.iter().map(|c| c.granular_h).sum();
        for _ in 0..24 {
            step_granular_avalanche_and_capillary_3x3(&mut dry_grid, pitch, dt);
        }
        let dry_sum_after: f32 = dry_grid.iter().map(|c| c.granular_h).sum();
        assert!(
            (dry_sum_after - dry_sum_before).abs() < 1e-5,
            "dry avalanche must conserve mass: before={dry_sum_before}, after={dry_sum_after}"
        );
        assert!(
            dry_grid[4].granular_h < 0.40,
            "steep dry spike must slump downward, got {}",
            dry_grid[4].granular_h
        );
        for &n_idx in &[1usize, 3, 5, 7] {
            assert!(
                dry_grid[n_idx].granular_h > 0.01,
                "orthogonal neighbor {n_idx} must receive slumped mass, got {}",
                dry_grid[n_idx].granular_h
            );
        }

        // 2. Identical `0.45 m` spike in damp cohesive sand (`w = 0.35`, crit = `0.966 * 0.50 = 0.483 m`)
        //    holds its steeper slope cleanly without slumping.
        let mut damp_grid = [ContinuumCellGpu {
            pore_wetness: 0.35,
            ..Default::default()
        }; 9];
        damp_grid[4].granular_h = 0.45;
        let damp_sum_before: f32 = damp_grid.iter().map(|c| c.granular_h).sum();
        for _ in 0..24 {
            step_granular_avalanche_and_capillary_3x3(&mut damp_grid, pitch, dt);
        }
        let damp_sum_after: f32 = damp_grid.iter().map(|c| c.granular_h).sum();
        assert!((damp_sum_after - damp_sum_before).abs() < 1e-5);
        assert!(
            damp_grid[4].granular_h > dry_grid[4].granular_h + 0.05,
            "damp cohesive spike ({}) must hold steeper slope than dry spike ({})",
            damp_grid[4].granular_h,
            dry_grid[4].granular_h
        );

        // 3. Even steeper `0.65 m` spike slumps in both dry & damp sand while strictly conserving
        //    mass and keeping damp spike steeper than dry > saturated.
        let mut steep_damp = [ContinuumCellGpu {
            pore_wetness: 0.35,
            ..Default::default()
        }; 9];
        let mut steep_sat = [ContinuumCellGpu {
            pore_wetness: 1.0,
            ..Default::default()
        }; 9];
        steep_damp[4].granular_h = 0.65;
        steep_sat[4].granular_h = 0.65;
        for _ in 0..24 {
            step_granular_avalanche_and_capillary_3x3(&mut steep_damp, pitch, dt);
            step_granular_avalanche_and_capillary_3x3(&mut steep_sat, pitch, dt);
        }
        let steep_damp_sum: f32 = steep_damp.iter().map(|c| c.granular_h).sum();
        let steep_sat_sum: f32 = steep_sat.iter().map(|c| c.granular_h).sum();
        assert!((steep_damp_sum - 0.65).abs() < 1e-5);
        assert!((steep_sat_sum - 0.65).abs() < 1e-5);
        assert!(
            steep_damp[4].granular_h > steep_sat[4].granular_h + 0.12,
            "damp cohesive pile ({}) must stay steeper than liquefied saturated sand ({})",
            steep_damp[4].granular_h,
            steep_sat[4].granular_h
        );

        // 4. Lateral capillary moisture diffuses organically outward into dry neighbors while
        //    conserving total moisture.
        let mut cap_grid = [ContinuumCellGpu::default(); 9];
        cap_grid[4].pore_wetness = 0.90;
        let wet_before: f32 = cap_grid.iter().map(|c| c.pore_wetness).sum();
        for _ in 0..30 {
            step_granular_avalanche_and_capillary_3x3(&mut cap_grid, pitch, dt);
        }
        let wet_after: f32 = cap_grid.iter().map(|c| c.pore_wetness).sum();
        assert!(
            (wet_after - wet_before).abs() < 1e-5,
            "capillary diffusion must conserve moisture: before={wet_before}, after={wet_after}"
        );
        assert!(cap_grid[4].pore_wetness < 0.85);
        for &n_idx in &[1usize, 3, 5, 7] {
            assert!(
                cap_grid[n_idx].pore_wetness > 0.02,
                "dry orthogonal neighbor {n_idx} must absorb capillary moisture, got {}",
                cap_grid[n_idx].pore_wetness
            );
        }
        for &c_idx in &[0usize, 2, 6, 8] {
            assert!(
                cap_grid[c_idx].pore_wetness > 0.001,
                "dry corner neighbor {c_idx} must absorb diffused moisture, got {}",
                cap_grid[c_idx].pore_wetness
            );
        }
    }

    #[test]
    fn vrcs_tile_rate_classification_retires_dormant_and_promotes_healing_and_halo_waves() {
        let dormant_tile = [ContinuumCellGpu {
            granular_h: 0.0,
            pore_wetness: 0.25,
            wave_h: 0.0,
            wave_vel: 0.0,
        }; 64];
        assert_eq!(
            classify_vrcs_tile_rate(&dormant_tile, 0.0, 0.25),
            VrcsTileRate::Dormant0x0
        );

        let mut healing_tile = dormant_tile;
        healing_tile[17].granular_h = -0.025;
        assert_eq!(
            classify_vrcs_tile_rate(&healing_tile, 0.0, 0.25),
            VrcsTileRate::Healing2x2
        );

        // Approaching halo wave wakes a dormant/healing tile to Active1x1 cleanly.
        assert_eq!(
            classify_vrcs_tile_rate(&healing_tile, 0.004, 0.25),
            VrcsTileRate::Active1x1
        );

        let mut active_tile = dormant_tile;
        active_tile[42].wave_vel = -0.18;
        assert_eq!(
            classify_vrcs_tile_rate(&active_tile, 0.0, 0.25),
            VrcsTileRate::Active1x1
        );

        // Steep dry granular spike exceeding angle of repose promotes tile to Active1x1.
        let mut avalanche_tile = [ContinuumCellGpu::default(); 64];
        avalanche_tile[27].granular_h = 0.45;
        assert_eq!(
            classify_vrcs_tile_rate(&avalanche_tile, 0.0, 0.0),
            VrcsTileRate::Active1x1
        );
    }

    #[test]
    fn ring1_continuum_plugin_allocates_zero_meshes_or_standard_materials_across_ticks() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        crate::ensure_headless_primitives(&mut app);
        let exp = crate::Expedition::test_instance(sandbox_world::Sandbox::new(42));
        app.insert_resource(exp);
        app.add_plugins(Ring1ContinuumPlugin);

        app.update();
        let meshes_0 = app.world().resource::<Assets<Mesh>>().len();
        let mats_0 = app.world().resource::<Assets<StandardMaterial>>().len();
        let bufs_0 = app.world().resource::<Assets<ShaderBuffer>>().len();
        assert_eq!(
            bufs_0, 4,
            "expected 4 persistent continuum ShaderBuffers (cells, wave_prev, stamps, tile_rates)"
        );
        let state = app.world().resource::<Ring1ContinuumState>();
        let n = state.field.grid_n();
        let wave_prev_bytes = app
            .world()
            .resource::<Assets<ShaderBuffer>>()
            .get(&state.wave_prev_buffer)
            .map(|sb| match &sb.data {
                bevy::render::storage::ShaderBufferData::Initialized { data, .. } => data.len(),
                _ => 0,
            })
            .expect("wave_prev_buffer data");
        assert_eq!(
            wave_prev_bytes,
            n * n * size_of::<[f32; 4]>(),
            "wave_prev_buffer must store vec4<f32> snapshots per cell"
        );

        for _ in 0..16 {
            app.update();
        }

        assert_eq!(app.world().resource::<Assets<Mesh>>().len(), meshes_0);
        assert_eq!(
            app.world().resource::<Assets<StandardMaterial>>().len(),
            mats_0
        );
        assert_eq!(app.world().resource::<Assets<ShaderBuffer>>().len(), bufs_0);
    }

    #[test]
    fn patchy_wetness_and_natural_soil_wesl_pass_g4_and_continuum_binding_checks() {
        let root = repo_root();
        let wet_src = fs::read_to_string(root.join("assets/shaders/patchy_wetness.wesl"))
            .expect("read patchy_wetness.wesl");
        let soil_src = fs::read_to_string(root.join("assets/shaders/natural_soil.wesl"))
            .expect("read natural_soil.wesl");

        assert!(!wet_src.contains("fract(sin("));
        assert!(!soil_src.contains("fract(sin("));
        assert!(wet_src.contains("RING1_CONTINUUM_PUDDLES"));
        assert!(wet_src.contains("continuum_cells"));
        assert!(soil_src.contains("continuum_cells"));
        assert!(soil_src.contains("seasonal_turf_tint"));
        assert!(soil_src.contains("soil_weather_season"));

        let (wet_taps, wet_time_viols) =
            sandbox_world::frontier_critic_engine::audit_shader_source_g4(
                "patchy_wetness.wesl",
                &wet_src,
            );
        assert!(
            wet_taps <= 4,
            "patchy_wetness.wesl must stay <= 4 taps, got {wet_taps}"
        );
        assert!(wet_time_viols.is_empty());

        let (_, soil_time_viols) = sandbox_world::frontier_critic_engine::audit_shader_source_g4(
            "natural_soil.wesl",
            &soil_src,
        );
        assert!(soil_time_viols.is_empty());

        // Compile `patchy_wetness.wesl` in BOTH default and `RING1_CONTINUUM_PUDDLES` modes.
        let mut cache: ShaderCache<String, ()> =
            ShaderCache::new((), |_, source, _| match source {
                ShaderCacheSource::Wgsl(wgsl) => Ok(wgsl),
                _ => Err(ShaderCacheError::CreateShaderModule(
                    "expected wgsl output".into(),
                )),
            });
        let pbr_stub = r#"
struct VertexOutput { position: vec4<f32>, world_position: vec4<f32>, uv: vec2<f32> };
struct FragmentOutput { @location(0) color: vec4<f32> };
struct StdMat { base_color: vec4<f32>, perceptual_roughness: f32, reflectance: vec3<f32> };
struct PbrInput { material: StdMat, world_normal: vec3<f32>, N: vec3<f32>, V: vec3<f32> };
struct GlobalsStub { time: f32 };
var<private> globals: GlobalsStub;
fn pbr_input_from_standard_material(_in: VertexOutput, _front: bool) -> PbrInput {
    var p: PbrInput;
    return p;
}
fn apply_pbr_lighting(p: PbrInput) -> vec4<f32> { return p.material.base_color; }
fn main_pass_post_lighting_processing(_p: PbrInput, c: vec4<f32>) -> vec4<f32> { return c; }
"#;
        let body_idx = wet_src
            .find("struct PatchyWetnessParams")
            .expect("PatchyWetnessParams in patchy_wetness.wesl");
        let standalone_wet = format!(
            "{pbr_stub}\n{}",
            wet_src[body_idx..].replace("constants::MATERIAL_BIND_GROUP", "3u")
        );
        let wet_id = AssetId::Uuid {
            uuid: Uuid::from_u128(0x905a_0009),
        };
        cache.set_shader(
            wet_id,
            Shader::from_wesl(standalone_wet, "shaders/patchy_wetness.wesl"),
        );
        let default_wgsl = cache
            .get(0, wet_id, &[])
            .expect("patchy_wetness.wesl default mode must compile");
        assert!(!default_wgsl.contains("continuum_cells"));

        let cont_defs = [ShaderDefVal::Bool("RING1_CONTINUUM_PUDDLES".into(), true)];
        let cont_wgsl = cache
            .get(0, wet_id, &cont_defs)
            .expect("patchy_wetness.wesl RING1_CONTINUUM_PUDDLES mode must compile");
        assert!(cont_wgsl.contains("continuum_cells"));
        assert!(cont_wgsl.contains("continuum_wake_grad"));
    }

    #[test]
    fn crowd_pedestrian_footfalls_stamp_rain_puddle_wakes_into_ring1_continuum() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        crate::ensure_headless_primitives(&mut app);
        let mut world = sandbox_world::Sandbox::new(42);
        world.set_season_day(196);
        world.set_weather_override(Some(WeatherKind::Rain));
        let player = world.player();
        let exp = crate::Expedition::test_instance(world);
        let origin = exp.render_origin;
        app.insert_resource(exp);
        app.add_plugins(Ring1ContinuumPlugin);

        let mut loco = crate::unified_motion::ActorLocomotionState::default();
        loco.speed_mps = 1.45;
        loco.heading_rad = 0.5;
        let walker = app
            .world_mut()
            .spawn((
                Transform::from_xyz(
                    (player.x - origin.x) as f32 + 2.0,
                    0.0,
                    (player.y - origin.y) as f32 + 1.5,
                ),
                loco,
            ))
            .id();

        app.update();
        let wakes_after_step_1 = app
            .world()
            .resource::<Ring1ContinuumState>()
            .telemetry
            .wake_impulses_total;
        assert!(
            wakes_after_step_1 >= 1,
            "moving pedestrian in Rain must inject at least one puddle wake impulse"
        );

        // Advance pedestrian by one stride (`0.85 m`) -> second wake impulse fires.
        app.world_mut()
            .get_mut::<Transform>(walker)
            .expect("walker transform")
            .translation
            .x += 0.85;
        app.update();
        let wakes_after_step_2 = app
            .world()
            .resource::<Ring1ContinuumState>()
            .telemetry
            .wake_impulses_total;
        assert!(
            wakes_after_step_2 > wakes_after_step_1,
            "advancing pedestrian by one stride must inject a fresh puddle ripple"
        );
    }

    #[test]
    fn frame1_extended_wet_materials_initialize_before_stream_and_upgrade_plaza_overlays() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        crate::ensure_headless_primitives(&mut app);
        crate::configure_sim_sets(&mut app);

        let mut world = sandbox_world::Sandbox::new(42);
        world.set_season_day(196);
        world.set_weather_override(Some(WeatherKind::Rain));
        let exp = crate::Expedition::test_instance(world);
        let kit = crate::scene_kit::Kit::default();
        app.insert_resource(exp)
            .init_asset::<WaterMaterial>()
            .init_asset::<super::super::surfaces::FacadeGlassMaterial>()
            .init_asset::<FacadeWeatheringMaterial>()
            .add_plugins(Ring1ContinuumPlugin)
            .add_systems(PostStartup, super::super::inhabited::enable);

        let view_assets = {
            let w = app.world_mut();
            let server = w.resource::<AssetServer>().clone();
            let mut mats = w
                .remove_resource::<Assets<StandardMaterial>>()
                .expect("StandardMaterial asset store");
            let va = ViewAssets::new(&kit, &mut mats, &server);
            w.insert_resource(mats);
            va
        };
        app.insert_resource(view_assets);

        // Spawn a pending fallback surface AND an ArchViz `CivicPlazaFlagstones2K` dry overlay
        // before the first `Update` tick so both upgrade paths are verified on Frame 1.
        let dummy_std = app
            .world_mut()
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial::default());
        let pending_ent = app
            .world_mut()
            .spawn((
                MeshMaterial3d(dummy_std.clone()),
                PendingExtendedSurfaceUpgrade(super::super::surfaces::Surface::ParkSetts),
            ))
            .id();
        let plaza_ent = app
            .world_mut()
            .spawn((
                Name::new("CivicPlazaFlagstones2K"),
                MeshMaterial3d(dummy_std),
            ))
            .id();

        app.finish();
        app.cleanup();
        app.update();

        // Extended materials must be populated immediately on Frame 1 with live rain wetness > 0.75.
        let view = app.world().resource::<ViewAssets>();
        let live = view
            .live
            .as_ref()
            .expect("LiveAssets enabled at PostStartup");
        let ext = live
            .surfaces
            .extended
            .get()
            .expect("extended wet materials must be populated before Frame-1 SimSet::Stream");
        let wet_mats = app
            .world()
            .resource::<Assets<ContinuumPatchyWetnessMaterial>>();
        let flagstone_mat = wet_mats
            .get(&ext.flagstone_2k_wet)
            .expect("flagstone_2k_wet material");
        assert!(
            flagstone_mat.extension.wet.wet_params.x >= 0.75,
            "Frame-1 Rain wetness must be >= 0.75, got {}",
            flagstone_mat.extension.wet.wet_params.x
        );

        // Both the fallback surface and `CivicPlazaFlagstones2K` must have been upgraded in-place.
        assert!(
            app.world()
                .get::<MeshMaterial3d<ContinuumPatchyWetnessMaterial>>(pending_ent)
                .is_some(),
            "PendingExtendedSurfaceUpgrade entity must upgrade to ContinuumPatchyWetnessMaterial"
        );
        assert!(
            app.world()
                .get::<PendingExtendedSurfaceUpgrade>(pending_ent)
                .is_none()
        );
        assert!(
            app.world()
                .get::<MeshMaterial3d<ContinuumPatchyWetnessMaterial>>(plaza_ent)
                .is_some(),
            "CivicPlazaFlagstones2K must upgrade to ContinuumPatchyWetnessMaterial"
        );
    }
}
