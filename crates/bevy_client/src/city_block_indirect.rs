//! Vertical Slice 1 & 2 (Reports 46–47): Bevy `0.20.1` Live GPU-Storage-Buffered Instanced
//! City-Block Streaming Plugin (`GpuIndirectFacadeMaterial` + `Handle<ShaderBuffer>`).
//!
//! Replaces tens of thousands of individual Bevy `PbrBundle` entities (`28.5–68.0 ms` CPU stall)
//! with a real GPU `ShaderBuffer` holding `64 B`-aligned `GpuFacadeInstanceGpu` records (`<= 20`
//! indirect draw buckets, `< 4.5 MB` for `65k+` city instances), bound directly into
//! `assets/shaders/gpu_indirect_facade_vs2.wesl`, paired with matched `L1` Parallax <-> `L2`
//! Glazed Storefront <-> `L3` Verifiable Interior LRU cache and live Konbini shelf sync!
#![warn(clippy::unwrap_used)]

use bevy::{
    asset::RenderAssetUsages,
    material::OpaqueRendererMethod,
    prelude::*,
    render::{
        RenderApp,
        render_resource::{AsBindGroup, ShaderType},
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
};
use sandbox_world::{
    WeatherKind, WorldSource,
    city_block_slice::{
        CompiledIndirectFrame, GpuFacadeInstancePod, HardwareStreamingProfile, InteriorLruCache,
        RealCityBlockSlice, RegionalHorizonBuildingInput, evaluate_lod_transition,
    },
    supply_network::{RegionalSupplyEngine, SupplyShockConfig, TradeGatewayKind},
};
use worldgen::region::SettlementKind;

/// Path to the matched ray-box interior parallax WGSL shader (Vertical Slice 1).
pub const PARALLAX_INTERIOR_SHADER_ASSET_PATH: &str = "shaders/parallax_interior_vs1.wgsl";
/// Path to the GPU-storage-buffered instanced WESL facade shader (Vertical Slice 2).
pub const GPU_INDIRECT_FACADE_SHADER_ASSET_PATH: &str = "shaders/gpu_indirect_facade_vs2.wesl";

/// Per-frame GPU uniform block bound to `@group(MATERIAL_BIND_GROUP) @binding(0)`.
#[derive(Clone, Copy, Debug, ShaderType)]
pub struct IndirectFacadeUniforms {
    /// `.x` = night_glow `[0..2]`, `.y` = room_depth (`1.65`), `.z` = Fresnel F0 (`0.04..0.10`), `.w` = time_s.
    pub frame_params: Vec4,
    /// `.rgb` = twilight/sky Fresnel tint, `.a` = global dither override `[0..1]`.
    pub sky_tint: Vec4,
}

impl Default for IndirectFacadeUniforms {
    fn default() -> Self {
        Self {
            frame_params: Vec4::new(1.15, 1.65, 0.05, 0.0),
            sky_tint: Vec4::new(0.18, 0.24, 0.38, 0.0),
        }
    }
}

/// GPU-side 64-byte `ShaderType` mirror of `sandbox_world::city_block_slice::GpuFacadeInstancePod`
/// uploaded directly into `ShaderBuffer` (`@storage(1, read_only)`).
#[derive(Clone, Copy, Debug, ShaderType)]
pub struct GpuFacadeInstanceGpu {
    pub pos_scale: Vec4,
    pub yaw_height_width_fade: Vec4,
    pub interior_rgba: Vec4,
    pub packed_meta: UVec4,
}

impl From<GpuFacadeInstancePod> for GpuFacadeInstanceGpu {
    fn from(p: GpuFacadeInstancePod) -> Self {
        Self {
            pos_scale: Vec4::from_array(p.pos_scale),
            yaw_height_width_fade: Vec4::from_array(p.yaw_height_width_fade),
            interior_rgba: Vec4::from_array(p.interior_rgba),
            packed_meta: UVec4::from_array(p.packed_meta),
        }
    }
}

/// Live Bevy `0.20.1` GPU-Storage-Buffered Instanced Facade Material (`AsBindGroup`).
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct GpuIndirectFacadeMaterial {
    #[uniform(0)]
    pub frame_cfg: IndirectFacadeUniforms,
    #[storage(1, read_only)]
    pub instances: Handle<ShaderBuffer>,
}

impl Material for GpuIndirectFacadeMaterial {
    fn vertex_shader() -> ShaderRef {
        GPU_INDIRECT_FACADE_SHADER_ASSET_PATH.into()
    }

    fn fragment_shader() -> ShaderRef {
        GPU_INDIRECT_FACADE_SHADER_ASSET_PATH.into()
    }

    fn opaque_render_method(&self) -> OpaqueRendererMethod {
        OpaqueRendererMethod::Forward
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }
}

/// Live ECS consumer entity marker binding `Mesh3d` + `MeshMaterial3d<GpuIndirectFacadeMaterial>`
/// to the uploaded [`ShaderBuffer`] for distant horizon city-block facades.
#[derive(Component, Clone, Copy, Debug)]
pub struct HorizonIndirectFacadeProxy {
    pub bucket_index: usize,
}

/// Build a single cached distant horizon facade ring mesh (16 skyline bays at `520 m` radius,
/// encoding per-bay SSBO slot index in `ATTRIBUTE_UV_1.x`) so `GpuIndirectFacadeMaterial` has
/// a live GPU consumer without ever intruding on foreground street/showcase geometry.
fn build_horizon_facade_proxy_mesh() -> Mesh {
    use bevy::mesh::{Indices, PrimitiveTopology};

    const BAYS: usize = 16;
    const RING_RADIUS_M: f32 = 520.0;
    const BAY_HALF_W: f32 = 14.0;
    const BAY_HEIGHT: f32 = 30.0;

    let mut positions = Vec::with_capacity(BAYS * 4);
    let mut normals = Vec::with_capacity(BAYS * 4);
    let mut uvs = Vec::with_capacity(BAYS * 4);
    let mut uv_slots = Vec::with_capacity(BAYS * 4);
    let mut indices = Vec::with_capacity(BAYS * 6);

    for i in 0..BAYS {
        let angle = (i as f32) * std::f32::consts::TAU / (BAYS as f32);
        let dir = Vec3::new(angle.cos(), 0.0, angle.sin());
        let inward = -dir;
        let tangent = Vec3::new(-dir.z, 0.0, dir.x);
        let center = dir * RING_RADIUS_M;
        let p0 = center - tangent * BAY_HALF_W;
        let p1 = center + tangent * BAY_HALF_W;
        let p2 = p1 + Vec3::Y * BAY_HEIGHT;
        let p3 = p0 + Vec3::Y * BAY_HEIGHT;

        let base = (i * 4) as u32;
        positions.extend([p0.to_array(), p1.to_array(), p2.to_array(), p3.to_array()]);
        normals.extend([inward.to_array(); 4]);
        uvs.extend([[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]);
        let slot = [i as f32, 0.0];
        uv_slots.extend([slot; 4]);
        indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, uv_slots);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

/// Pack a compiled CPU indirect frame straight into a Bevy GPU `ShaderBuffer` (zero-ECS upload!).
pub fn build_gpu_instance_shader_buffer(frame: &CompiledIndirectFrame) -> ShaderBuffer {
    let mut raw = Vec::with_capacity(frame.instances.len() * 64);
    for p in &frame.instances {
        let g = GpuFacadeInstanceGpu::from(*p);
        for v in g.pos_scale.to_array() {
            raw.extend_from_slice(&v.to_le_bytes());
        }
        for v in g.yaw_height_width_fade.to_array() {
            raw.extend_from_slice(&v.to_le_bytes());
        }
        for v in g.interior_rgba.to_array() {
            raw.extend_from_slice(&v.to_le_bytes());
        }
        for v in g.packed_meta.to_array() {
            raw.extend_from_slice(&v.to_le_bytes());
        }
    }
    let mut buf = ShaderBuffer::new(
        raw,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    buf.label = "city_block_indirect_instances".into();
    buf
}

/// Launch option inserted before `ClientPlugins` to activate a live Maritime Port Blockade
/// (`--port-shock`) immediately on start so Konbini shelves boot visibly depleted of imports.
#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct PortShockLaunch {
    pub active_on_start: bool,
}

/// Active runtime resource holding the Vertical Slice 1 & 2 living city block, GPU indirect batch
/// stream, hardware-bounded `L3` verifiable interior LRU cache, and live supply-chain bridge.
#[derive(Resource, Debug)]
pub struct CityBlockStreamingState {
    pub profile: HardwareStreamingProfile,
    pub block: RealCityBlockSlice,
    pub interior_lru: InteriorLruCache,
    pub supply_engine: RegionalSupplyEngine,
    pub indirect_frame: CompiledIndirectFrame,
    pub gpu_buffer_handle: Option<Handle<ShaderBuffer>>,
    pub gpu_material_handle: Option<Handle<GpuIndirectFacadeMaterial>>,
    pub gpu_proxy_mesh: Option<Handle<Mesh>>,
    pub gpu_proxy_entities: Vec<Entity>,
    pub upload_gpu_buffer: bool,
    pub last_camera_cell: IVec2,
    pub port_shock_active: bool,
    pub dirty: bool,
}

impl CityBlockStreamingState {
    pub fn new(profile: HardwareStreamingProfile) -> Self {
        let mut block = RealCityBlockSlice::canonical_rue_de_seine();
        let mut supply_engine = RegionalSupplyEngine::new_default();
        // Step 40 steady-state days so maritime container ships reach full equilibrium stock (~120/120 SKUs)!
        for _ in 0..40 {
            supply_engine.step_day(None);
        }
        block.sync_konbini_shelves_from_supply(&supply_engine);

        let mut interior_lru = InteriorLruCache::new(profile);
        let _ = block.verify_all_domain_codes(&mut interior_lru);

        Self {
            profile,
            block,
            interior_lru,
            supply_engine,
            indirect_frame: CompiledIndirectFrame::default(),
            gpu_buffer_handle: None,
            gpu_material_handle: None,
            gpu_proxy_mesh: None,
            gpu_proxy_entities: Vec::new(),
            upload_gpu_buffer: false,
            last_camera_cell: IVec2::new(i32::MIN, i32::MIN),
            port_shock_active: false,
            dirty: false,
        }
    }

    /// Toggle a live 38-day `98%` Maritime Container Port blockade shock (backquote in the F1 inspector or `--port-shock`),
    /// propagating real mass-conserving supply depletion straight to the Konbini's `120`-slot
    /// Virtual Atlas bitmask while keeping domestic bakery/orchard inventory stocked!
    pub fn set_port_shock(&mut self, active: bool) {
        self.port_shock_active = active;
        let mut engine = RegionalSupplyEngine::new_default();
        if active {
            let shock = SupplyShockConfig {
                start_day: 1,
                end_day: 42,
                affected_gateway: TradeGatewayKind::MaritimeContainerPort,
                extra_tariff_bps: 4800,
                throughput_multiplier: 0.02,
            };
            for _ in 0..38 {
                engine.step_day(Some(&shock));
            }
        } else {
            for _ in 0..40 {
                engine.step_day(None);
            }
        }
        self.supply_engine = engine;
        self.block
            .sync_konbini_shelves_from_supply(&self.supply_engine);
        self.dirty = true;
    }

    /// Recompile the GPU indirect SSBO batch when the camera crosses a streaming cell or the
    /// hardware profile changes (zero ECS entity churn!).
    pub fn refresh_for_camera(&mut self, camera_pos_xz: Vec2) -> bool {
        self.refresh_for_camera_with_region(camera_pos_xz, None)
    }

    /// Recompile the GPU indirect SSBO batch using real streamed Ring-2/3 `NonGridBuilding`
    /// envelopes when running over a regional world, falling back to `compile_dense_metro_vista`
    /// in standalone city-block slice mode.
    pub fn refresh_for_camera_with_region(
        &mut self,
        camera_pos_xz: Vec2,
        regional_horizon: Option<&[RegionalHorizonBuildingInput]>,
    ) -> bool {
        let cell = IVec2::new(
            (camera_pos_xz.x / 24.0).floor() as i32,
            (camera_pos_xz.y / 24.0).floor() as i32,
        );
        if cell == self.last_camera_cell && !self.dirty {
            return false;
        }
        self.last_camera_cell = cell;
        self.dirty = false;

        let dist_m = camera_pos_xz.length();
        let blend = evaluate_lod_transition(dist_m, false, dist_m < 4.5);
        if blend.l2_to_l3_interior_alpha > 0.25 {
            self.interior_lru
                .get_or_synthesize(self.block.konbini_24h, true, true);
        }

        self.indirect_frame = match regional_horizon.filter(|b| !b.is_empty()) {
            Some(real_buildings) => CompiledIndirectFrame::compile_from_regional_horizon(
                self.profile,
                real_buildings,
                800,
                24,
                1_000,
            ),
            None => CompiledIndirectFrame::compile_dense_metro_vista(
                self.profile,
                50_000,
                800,
                24,
                1_000,
            ),
        };
        true
    }
}

/// Compact HUD / telemetry snapshot emitted every refresh for performance verification.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct CityBlockIndirectMetrics {
    pub draw_call_count: usize,
    pub instance_count: usize,
    pub ssbo_bytes: usize,
    pub active_l3_interiors: usize,
    pub max_l3_interiors: usize,
    pub max_local_shadow_lights: usize,
    pub fresnel_glass_only: bool,
    pub konbini_stocked_slots: u8,
    pub konbini_fill_ratio_01: f32,
    pub konbini_imported_fill_01: f32,
    pub konbini_domestic_fill_01: f32,
    pub port_shock_active: bool,
    pub gpu_shader_buffer_uploaded: bool,
    pub active_gpu_proxy_entities: usize,
}

fn apply_port_shock_launch(
    launch: Option<Res<PortShockLaunch>>,
    mut state: ResMut<CityBlockStreamingState>,
    mut metrics: ResMut<CityBlockIndirectMetrics>,
) {
    if let Some(cfg) = launch
        && cfg.active_on_start
    {
        state.set_port_shock(true);
    }
    metrics.konbini_stocked_slots = state.block.konbini_shelves.stocked_slots;
    metrics.konbini_fill_ratio_01 = state.block.konbini_shelves.fill_ratio_01;
    metrics.konbini_imported_fill_01 = state.block.konbini_shelves.imported_fill_ratio_01;
    metrics.konbini_domestic_fill_01 = state.block.konbini_shelves.domestic_fill_ratio_01;
    metrics.port_shock_active = state.port_shock_active;
}

fn handle_port_shock_toggle(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut state: ResMut<CityBlockStreamingState>,
    inspector: Option<Res<crate::trajectory_hud::TrajectoryHudState>>,
    map: Option<Res<crate::region_map_ui::RegionMapState>>,
    expedition: Option<Res<crate::Expedition>>,
) {
    if !inspector.is_some_and(|s| s.visible)
        || crate::region_map_ui::is_open(map.as_deref())
        || expedition.is_some_and(|exp| exp.desk_draft.is_some())
    {
        return;
    }
    let Some(keys) = keys else {
        return;
    };
    if crate::shortcut(&keys) == Some(crate::Shortcut::PortScenario) {
        let next = !state.port_shock_active;
        state.set_port_shock(next);
    }
}

/// Compute horizon-safe [`IndirectFacadeUniforms`] for the `520 m` distant skyline proxy ring.
///
/// The proxy renders via an unlit forward WGSL/WESL material that bypasses `DistanceFog` and
/// directional shadowing. During twilight/night (`daylight_factor < 0.35`), low-visibility
/// storm/fog (`fog_visibility_m < 240 m`), or rural areas outside a dense metro skyline, clamp
/// emissive glow and raise `sky_tint.a` (the shader's 4x4 Bayer dither override) to `1.0` so
/// zero floating bright-white strips appear on the night horizon while the GPU consumer entity
/// remains live for `G3`.
pub fn compute_horizon_facade_uniforms(
    lighting: Option<&crate::lighting_cycle::CircadianLightingState>,
    near_metro_skyline: bool,
    force_fresnel_glass_only: bool,
    time_s: f32,
) -> IndirectFacadeUniforms {
    let fresnel_f0 = if force_fresnel_glass_only { 0.08 } else { 0.05 };
    let Some(l) = lighting else {
        let dither = if near_metro_skyline { 0.0 } else { 1.0 };
        return IndirectFacadeUniforms {
            frame_params: Vec4::new(0.45, 1.65, fresnel_f0, time_s),
            sky_tint: Vec4::new(0.18, 0.24, 0.38, dither),
        };
    };

    let daylight = l.daylight_factor.clamp(0.0, 1.0);
    let fog_lin = l.fog_color.to_linear().to_f32_array();
    let amb_lin = l.ambient_color.to_linear().to_f32_array();

    // Blend horizon glass reflection strongly toward atmospheric fog color and attenuate under
    // low EV100 night exposure so the unlit forward proxy never blooms into bright white bands.
    let ev_atten = 2.0_f32
        .powf((l.exposure_ev100 - 11.4).min(0.0))
        .clamp(0.04, 1.0);
    let sky_rgb = [
        (amb_lin[0] * 0.25 + fog_lin[0] * 0.75) * ev_atten,
        (amb_lin[1] * 0.25 + fog_lin[1] * 0.75) * ev_atten,
        (amb_lin[2] * 0.25 + fog_lin[2] * 0.75) * ev_atten,
    ];

    // Smooth Bayer fade-out when far from a metro skyline, obscured by fog/storm/rain (< 240 m),
    // or during twilight/night where unshadowed distant emissive strips would float in darkness.
    let vis_fade = (1.0 - ((l.fog_visibility_m - 170.0) / 110.0).clamp(0.0, 1.0)).clamp(0.0, 1.0);
    let night_fade = (1.0 - ((daylight - 0.22) / 0.28).clamp(0.0, 1.0)).clamp(0.0, 1.0);
    let weather_obscured = matches!(
        l.weather_kind,
        WeatherKind::Storm | WeatherKind::Fog | WeatherKind::Rain
    );
    let dither_override = if !near_metro_skyline || weather_obscured {
        1.0
    } else {
        vis_fade.max(night_fade)
    };
    let night_glow = (0.35 + 0.25 * daylight) * ev_atten * (1.0 - dither_override);

    IndirectFacadeUniforms {
        frame_params: Vec4::new(night_glow.clamp(0.0, 0.65), 1.65, fresnel_f0, time_s),
        sky_tint: Vec4::new(sky_rgb[0], sky_rgb[1], sky_rgb[2], dither_override),
    }
}

#[allow(clippy::too_many_arguments)]
fn sync_city_block_metrics(
    mut commands: Commands,
    mut state: ResMut<CityBlockStreamingState>,
    mut metrics: ResMut<CityBlockIndirectMetrics>,
    cameras: Query<&Transform, With<Camera3d>>,
    mut proxy_q: Query<
        (&mut Transform, &mut Visibility),
        (With<HorizonIndirectFacadeProxy>, Without<Camera3d>),
    >,
    mut meshes: Option<ResMut<Assets<Mesh>>>,
    mut shader_buffers: Option<ResMut<Assets<ShaderBuffer>>>,
    mut indirect_materials: Option<ResMut<Assets<GpuIndirectFacadeMaterial>>>,
    time: Option<Res<Time>>,
    lighting: Option<Res<crate::lighting_cycle::CircadianLightingState>>,
    expedition: Option<Res<crate::Expedition>>,
) {
    let mut rebuilt = false;
    if let Some(tf) = cameras.iter().next() {
        let cam_xz = Vec2::new(tf.translation.x, tf.translation.z);
        let next_cell = IVec2::new(
            (cam_xz.x / 24.0).floor() as i32,
            (cam_xz.y / 24.0).floor() as i32,
        );
        if next_cell != state.last_camera_cell || state.dirty {
            let regional_buildings: Option<Vec<RegionalHorizonBuildingInput>> =
                expedition.as_deref().and_then(|exp| {
                    let WorldSource::Region(region) = exp.world.worldgen() else {
                        return None;
                    };
                    let player = exp.world.player();
                    let p_chunk = player.chunk();
                    let ox = f64::from(exp.render_origin.x);
                    let oz = f64::from(exp.render_origin.y);
                    let mut out = Vec::with_capacity(256);
                    // Gather real Ring-2/3 NonGridBuilding envelopes (`120 m .. 480 m`, chunk ring 5..=16)
                    for cdz in -16..=16_i32 {
                        for cdx in -16..=16_i32 {
                            if cdx.abs().max(cdz.abs()) < 5 {
                                continue;
                            }
                            let c = worldgen::ChunkCoord::new(p_chunk.x + cdx, p_chunk.y + cdz);
                            for b in region.non_grid_buildings_in_chunk(c) {
                                if b.storeys == 0 {
                                    continue;
                                }
                                let genre_idx = b.identity.genre as u8;
                                let dist = ((b.obb.center[0] - f64::from(player.x))
                                    .hypot(b.obb.center[1] - f64::from(player.y)))
                                    as f32;
                                let fade = (1.0 - ((dist - 420.0) / 140.0).clamp(0.0, 1.0))
                                    .clamp(0.15, 1.0);
                                out.push(RegionalHorizonBuildingInput {
                                    rel_pos: [
                                        (b.obb.center[0] - ox) as f32,
                                        0.0,
                                        (b.obb.center[1] - oz) as f32,
                                    ],
                                    yaw_rad: -(b.obb.angle_rad as f32),
                                    height_m: f32::from(b.storeys.max(1)) * 3.1,
                                    width_m: (b.obb.half_extents[0] * 2.0) as f32,
                                    dither_fade_01: fade,
                                    genre_idx,
                                    storeys: b.storeys,
                                    style_hash: b.style_hash,
                                });
                                if out.len() >= 1_024 {
                                    return Some(out);
                                }
                            }
                        }
                    }
                    Some(out)
                });
            rebuilt = state.refresh_for_camera_with_region(cam_xz, regional_buildings.as_deref());
        }
    }

    // Never allocate or upload the ~4.5 MB GPU SSBO when entries are empty or in headless/no-material mode.
    let has_instances = !state.indirect_frame.instances.is_empty();
    let should_upload = state.upload_gpu_buffer && has_instances;

    if should_upload
        && let Some(ref mut buffers) = shader_buffers
        && (rebuilt || state.gpu_buffer_handle.is_none())
    {
        let buf = build_gpu_instance_shader_buffer(&state.indirect_frame);
        if let Some(ref handle) = state.gpu_buffer_handle {
            let _ = buffers.insert(handle.id(), buf);
        } else {
            state.gpu_buffer_handle = Some(buffers.add(buf));
        }
    }

    // Sync the GPU indirect facade material's uniform block and storage buffer handle,
    // and keep a live horizon facade proxy entity consuming the material + ShaderBuffer.
    if should_upload
        && let Some(buf_handle) = state.gpu_buffer_handle.clone()
        && let Some(ref mut materials) = indirect_materials
    {
        let time_s = time.as_deref().map_or(0.0, Time::elapsed_secs) % 3600.0;
        let near_metro_skyline = match expedition.as_deref() {
            Some(exp) => match exp.world.worldgen() {
                WorldSource::Region(region) => {
                    let p = exp.world.player();
                    region
                        .atlas()
                        .settlements()
                        .iter()
                        .filter(|s| s.kind == SettlementKind::Metro)
                        .any(|s| {
                            let dx = f64::from(s.center.x) - f64::from(p.x);
                            let dy = f64::from(s.center.y) - f64::from(p.y);
                            dx.hypot(dy) <= f64::from(s.radius.max(900)) + 600.0
                        })
                }
                WorldSource::Expedition(_) => false,
            },
            None => true,
        };
        let frame_cfg = compute_horizon_facade_uniforms(
            lighting.as_deref(),
            near_metro_skyline,
            state.profile.force_fresnel_glass_only(),
            time_s,
        );
        let mat_handle = if let Some(ref mat_handle) = state.gpu_material_handle
            && let Some(mut mat) = materials.get_mut(mat_handle)
        {
            mat.frame_cfg = frame_cfg;
            mat.instances = buf_handle;
            mat_handle.clone()
        } else {
            let handle = materials.add(GpuIndirectFacadeMaterial {
                frame_cfg,
                instances: buf_handle,
            });
            state.gpu_material_handle = Some(handle.clone());
            handle
        };

        if let Some(ref mut meshes) = meshes {
            let proxy_mesh = state
                .gpu_proxy_mesh
                .get_or_insert_with(|| meshes.add(build_horizon_facade_proxy_mesh()))
                .clone();
            let anchor = Vec3::new(
                state.last_camera_cell.x as f32 * 24.0,
                0.0,
                state.last_camera_cell.y as f32 * 24.0,
            );
            state
                .gpu_proxy_entities
                .retain(|&ent| proxy_q.get(ent).is_ok());
            if let Some(&proxy_ent) = state.gpu_proxy_entities.first() {
                if let Ok((mut tf, mut vis)) = proxy_q.get_mut(proxy_ent) {
                    tf.translation = anchor;
                    vis.set_if_neq(Visibility::Inherited);
                }
            } else {
                let proxy_ent = commands
                    .spawn((
                        HorizonIndirectFacadeProxy { bucket_index: 0 },
                        Mesh3d(proxy_mesh),
                        MeshMaterial3d(mat_handle),
                        bevy::light::NotShadowCaster,
                        bevy::light::NotShadowReceiver,
                        Transform::from_translation(anchor),
                        Visibility::Inherited,
                    ))
                    .id();
                state.gpu_proxy_entities.push(proxy_ent);
            }
        }
    } else {
        for (_, mut vis) in &mut proxy_q {
            vis.set_if_neq(Visibility::Hidden);
        }
    }

    metrics.draw_call_count = state.indirect_frame.draw_call_count;
    metrics.instance_count = state.indirect_frame.instances.len();
    metrics.ssbo_bytes = state.indirect_frame.total_ssbo_bytes;
    metrics.active_l3_interiors = state.interior_lru.active_count();
    metrics.max_l3_interiors = state.profile.max_l3_interiors();
    metrics.max_local_shadow_lights = state.profile.max_local_shadow_lights();
    metrics.fresnel_glass_only = state.profile.force_fresnel_glass_only();
    metrics.konbini_stocked_slots = state.block.konbini_shelves.stocked_slots;
    metrics.konbini_fill_ratio_01 = state.block.konbini_shelves.fill_ratio_01;
    metrics.konbini_imported_fill_01 = state.block.konbini_shelves.imported_fill_ratio_01;
    metrics.konbini_domestic_fill_01 = state.block.konbini_shelves.domestic_fill_ratio_01;
    metrics.port_shock_active = state.port_shock_active;
    metrics.gpu_shader_buffer_uploaded = state.gpu_buffer_handle.is_some() && has_instances;
    metrics.active_gpu_proxy_entities = state.gpu_proxy_entities.len();
}

/// Composable Bevy plugin activating Vertical Slice 1 & 2 GPU-driven indirect city-block streaming.
#[derive(Clone, Copy, Debug)]
pub struct CityBlockIndirectPlugin {
    pub profile: HardwareStreamingProfile,
    /// Enable `MaterialPlugin::<GpuIndirectFacadeMaterial>` when running with a full RenderPlugin app.
    pub register_gpu_material: bool,
}

impl CityBlockIndirectPlugin {
    /// Live rendered configuration: registers [`GpuIndirectFacadeMaterial`] and uploads the
    /// GPU [`ShaderBuffer`] whenever `AssetPlugin` / `RenderApp` are present (degrades safely in
    /// bare headless unit-test apps without `AssetPlugin`).
    pub fn live() -> Self {
        Self {
            profile: HardwareStreamingProfile::DesktopRtx4090,
            register_gpu_material: true,
        }
    }

    /// Live rendered configuration pinned to an explicit hardware streaming profile.
    pub fn live_with_profile(profile: HardwareStreamingProfile) -> Self {
        Self {
            profile,
            register_gpu_material: true,
        }
    }
}

impl Default for CityBlockIndirectPlugin {
    fn default() -> Self {
        Self {
            profile: HardwareStreamingProfile::DesktopRtx4090,
            register_gpu_material: false,
        }
    }
}

impl Plugin for CityBlockIndirectPlugin {
    fn build(&self, app: &mut App) {
        let has_render_app = app.get_sub_app(RenderApp).is_some();
        let has_asset_plugin = app.is_plugin_added::<AssetPlugin>();
        let enable_gpu_material =
            (self.register_gpu_material || has_render_app) && has_asset_plugin;
        if enable_gpu_material {
            if !app.world().contains_resource::<Assets<ShaderBuffer>>() {
                app.init_asset::<ShaderBuffer>();
            }
            if !app.is_plugin_added::<MaterialPlugin<GpuIndirectFacadeMaterial>>() {
                app.add_plugins(MaterialPlugin::<GpuIndirectFacadeMaterial>::default());
            }
            app.allow_ambiguous_resource::<Assets<GpuIndirectFacadeMaterial>>()
                .allow_ambiguous_resource::<Assets<ShaderBuffer>>();
        }
        let mut initial = CityBlockStreamingState::new(self.profile);
        initial.upload_gpu_buffer = enable_gpu_material
            || (self.register_gpu_material
                && app.world().contains_resource::<Assets<ShaderBuffer>>());
        app.insert_resource(initial)
            .init_resource::<CityBlockIndirectMetrics>()
            .add_systems(Startup, apply_port_shock_launch)
            .add_systems(
                PostUpdate,
                (handle_port_shock_toggle, sync_city_block_metrics)
                    .chain()
                    .before(bevy::transform::TransformSystems::Propagate),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::render::storage::ShaderBufferData;
    use std::path::Path;

    #[test]
    fn bevy_plugin_uploads_real_64byte_gpu_shader_buffer_under_mobile_and_desktop_budgets() {
        let mut app = App::new();
        app.init_resource::<Assets<ShaderBuffer>>();
        app.add_plugins(CityBlockIndirectPlugin {
            profile: HardwareStreamingProfile::AndroidSd8EliteSustained,
            register_gpu_material: false,
        });
        app.world_mut()
            .resource_mut::<CityBlockStreamingState>()
            .upload_gpu_buffer = true;
        app.world_mut()
            .spawn((Camera3d::default(), Transform::from_xyz(3.0, 1.7, 2.0)));
        app.update();

        let metrics = app.world().resource::<CityBlockIndirectMetrics>();
        assert_eq!(metrics.draw_call_count, 20);
        assert!(metrics.ssbo_bytes < 4_000_000);
        assert!(metrics.gpu_shader_buffer_uploaded);
        assert!(metrics.active_l3_interiors <= 3);
        assert_eq!(metrics.max_local_shadow_lights, 2);
        assert!(metrics.fresnel_glass_only);
        assert!(metrics.konbini_stocked_slots > 0);

        // Verify actual GPU ShaderBuffer byte payload matches 64 B * instance_count!
        let state = app.world().resource::<CityBlockStreamingState>();
        let handle = state
            .gpu_buffer_handle
            .as_ref()
            .expect("uploaded ShaderBuffer");
        let buffers = app.world().resource::<Assets<ShaderBuffer>>();
        let buf = buffers.get(handle).expect("buffer asset present");
        let raw_len = match &buf.data {
            ShaderBufferData::Initialized { data, .. } => data.len(),
            _ => 0,
        };
        assert_eq!(raw_len, metrics.instance_count * 64);
    }

    #[test]
    fn live_port_shock_launch_and_toggle_visibly_deplete_imported_shelves() {
        let mut app = App::new();
        app.insert_resource(PortShockLaunch {
            active_on_start: true,
        });
        app.add_plugins(CityBlockIndirectPlugin {
            profile: HardwareStreamingProfile::DesktopRtx4090,
            register_gpu_material: false,
        });
        app.update();

        let shock_m = *app.world().resource::<CityBlockIndirectMetrics>();
        assert!(shock_m.port_shock_active);
        assert!(
            shock_m.konbini_imported_fill_01 < 0.35,
            "34-day maritime port blockade must sharply deplete imported shelf slots (got {:.2})",
            shock_m.konbini_imported_fill_01
        );
        assert!(
            shock_m.konbini_domestic_fill_01 > 0.70,
            "Domestic bakery/orchard shelves must stay stocked under maritime blockade (got {:.2})",
            shock_m.konbini_domestic_fill_01
        );
        assert!(shock_m.konbini_stocked_slots < 90);

        // Toggle blockade off -> shelves recover to full normal supply!
        app.world_mut()
            .resource_mut::<CityBlockStreamingState>()
            .set_port_shock(false);
        app.update();
        let calm_m = *app.world().resource::<CityBlockIndirectMetrics>();
        assert!(!calm_m.port_shock_active);
        assert!(calm_m.konbini_stocked_slots > shock_m.konbini_stocked_slots);
    }

    #[test]
    fn both_vs1_wgsl_and_vs2_gpu_indirect_wesl_shaders_exist_with_storage_and_bayer_dither() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("assets");

        let vs1 = std::fs::read_to_string(assets.join(PARALLAX_INTERIOR_SHADER_ASSET_PATH))
            .expect("parallax_interior_vs1.wgsl");
        assert!(vs1.contains("fn bayer4x4") && vs1.contains("fresnel"));

        let vs2 = std::fs::read_to_string(assets.join(GPU_INDIRECT_FACADE_SHADER_ASSET_PATH))
            .expect("gpu_indirect_facade_vs2.wesl");
        assert!(vs2.contains("var<storage, read> instances: array<GpuFacadeInstancePod>"));
        assert!(vs2.contains("instance_index"));
        assert!(vs2.contains("fn bayer4x4"));
        assert!(vs2.contains("fresnel"));
    }

    #[test]
    fn live_plugin_registers_gpu_material_and_shader_buffer_safely_with_or_without_assets() {
        // 1. Bare App without AssetPlugin/RenderApp must never panic on ::live() or ::default().
        let mut bare = App::new();
        bare.add_plugins(CityBlockIndirectPlugin::live());
        bare.update();
        assert!(
            !bare
                .world()
                .resource::<CityBlockIndirectMetrics>()
                .gpu_shader_buffer_uploaded
        );

        // 2. App with MinimalPlugins + AssetPlugin enables MaterialPlugin::<GpuIndirectFacadeMaterial> + ShaderBuffer upload.
        let mut live = App::new();
        live.add_plugins((MinimalPlugins, AssetPlugin::default()));
        live.init_asset::<Mesh>();
        live.init_asset::<Image>();
        live.add_plugins(CityBlockIndirectPlugin::live());
        live.world_mut()
            .spawn((Camera3d::default(), Transform::from_xyz(12.0, 2.0, -8.0)));
        live.update();

        let state = live.world().resource::<CityBlockStreamingState>();
        assert!(state.upload_gpu_buffer);
        assert!(state.gpu_buffer_handle.is_some());
        assert!(state.gpu_material_handle.is_some());
        assert!(
            !state.gpu_proxy_entities.is_empty(),
            "live CityBlockIndirectPlugin must spawn a Mesh3d + GpuIndirectFacadeMaterial consumer"
        );
        assert!(
            live.world()
                .resource::<CityBlockIndirectMetrics>()
                .gpu_shader_buffer_uploaded
        );
        assert!(
            live.world()
                .resource::<CityBlockIndirectMetrics>()
                .active_gpu_proxy_entities
                >= 1
        );

        // Verify live consumer entity actually holds Mesh3d + MeshMaterial3d<GpuIndirectFacadeMaterial>.
        live.update();
        let mut q = live.world_mut().query_filtered::<(
            &Mesh3d,
            &MeshMaterial3d<GpuIndirectFacadeMaterial>,
        ), With<HorizonIndirectFacadeProxy>>();
        assert_eq!(q.iter(live.world()).count(), 1);
    }

    #[test]
    fn empty_instances_and_headless_mode_skip_orphan_ssbo_upload() {
        // 1. Even with live plugin + AssetPlugin, zero Camera3d -> empty instances -> 0 SSBO upload!
        let mut no_cam = App::new();
        no_cam.add_plugins((MinimalPlugins, AssetPlugin::default()));
        no_cam.init_asset::<Mesh>();
        no_cam.init_asset::<Image>();
        no_cam.add_plugins(CityBlockIndirectPlugin::live());
        no_cam.update();
        assert!(
            no_cam
                .world()
                .resource::<CityBlockStreamingState>()
                .gpu_buffer_handle
                .is_none(),
            "must skip allocating/uploading SSBO when indirect_frame.instances is empty"
        );
        assert!(
            !no_cam
                .world()
                .resource::<CityBlockIndirectMetrics>()
                .gpu_shader_buffer_uploaded
        );

        // 2. Headless default (register_gpu_material = false) skips GPU buffer allocation even with Camera3d.
        let mut headless = App::new();
        headless.init_resource::<Assets<ShaderBuffer>>();
        headless.add_plugins(CityBlockIndirectPlugin::default());
        headless
            .world_mut()
            .spawn((Camera3d::default(), Transform::from_xyz(5.0, 2.0, 5.0)));
        headless.update();
        assert!(
            headless
                .world()
                .resource::<CityBlockStreamingState>()
                .gpu_buffer_handle
                .is_none()
        );
        assert!(
            !headless
                .world()
                .resource::<CityBlockIndirectMetrics>()
                .gpu_shader_buffer_uploaded
        );
    }

    #[test]
    fn night_storm_and_rural_views_fade_out_distant_horizon_emissive_strips() {
        use crate::assembly_view::quality::QualityTier;
        use crate::lighting_cycle::compute_circadian_lighting;
        use sandbox_world::{PrecipitationState, Season, WeatherState, clock::WorldClock};

        let storm_weather = WeatherState {
            kind: WeatherKind::Storm,
            season: Season::Winter,
            season_day: 1,
            ambient_temp_c_tenths: 70,
            wind_exposure: 400,
            precipitation: 700,
            precipitation_state: PrecipitationState::Rain,
            solar_aspect_deg: 180,
            insolation: 160,
            lake_moderation: 0,
            runoff_factor: 600,
            moisture: 800,
        };
        let night_storm = compute_circadian_lighting(
            WorldClock::new(21 * 60 + 31, 1),
            storm_weather,
            QualityTier::Balanced,
            None,
            false,
            true,
        );
        let u_night = compute_horizon_facade_uniforms(Some(&night_storm), true, false, 12.0);
        assert!(
            u_night.sky_tint.w >= 0.999,
            "night storm must Bayer-fade out distant horizon proxy strips (dither={})",
            u_night.sky_tint.w
        );
        assert!(
            u_night.frame_params.x <= 0.05,
            "night storm horizon emissive glow must be clamped near zero (got {})",
            u_night.frame_params.x
        );

        let clear_weather = WeatherState {
            kind: WeatherKind::Clear,
            season: Season::Summer,
            season_day: 180,
            ambient_temp_c_tenths: 220,
            wind_exposure: 150,
            precipitation: 0,
            precipitation_state: PrecipitationState::None,
            solar_aspect_deg: 180,
            insolation: 900,
            lake_moderation: 0,
            runoff_factor: 300,
            moisture: 400,
        };
        let noon_clear = compute_circadian_lighting(
            WorldClock::new(13 * 60, 180),
            clear_weather,
            QualityTier::Balanced,
            None,
            false,
            true,
        );
        let u_rural_day = compute_horizon_facade_uniforms(Some(&noon_clear), false, false, 12.0);
        assert!(
            u_rural_day.sky_tint.w >= 0.999,
            "rural coastline without a metro skyline must fade out distant metro bays"
        );
        let u_metro_day = compute_horizon_facade_uniforms(Some(&noon_clear), true, false, 12.0);
        assert!(
            u_metro_day.sky_tint.w < 0.05 && u_metro_day.frame_params.x <= 0.65,
            "clear daytime metro skyline stays visible and bounded (fade={}, glow={})",
            u_metro_day.sky_tint.w,
            u_metro_day.frame_params.x
        );
    }
}
