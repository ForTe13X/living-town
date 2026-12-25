//! Vertical Slice 1 & 2 (Reports 46–47): Bevy `0.20.1` Live GPU-Storage-Buffered Instanced
//! City-Block Streaming Plugin (`GpuIndirectFacadeMaterial` + `Handle<ShaderBuffer>`).
//!
//! Replaces tens of thousands of individual Bevy `PbrBundle` entities (`28.5–68.0 ms` CPU stall)
//! with a real GPU `ShaderBuffer` holding `64 B`-aligned `GpuFacadeInstanceGpu` records (`<= 20`
//! indirect draw buckets, `< 4.5 MB` for `65k+` city instances), bound directly into
//! `assets/shaders/gpu_indirect_facade_vs2.wesl`, paired with matched `L1` Parallax <-> `L2`
//! Glazed Storefront <-> `L3` Verifiable Interior LRU cache and live Konbini shelf sync!
#![warn(clippy::unwrap_used)]

use std::time::Instant;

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
        CompiledIndirectFrame, GpuFacadeInstancePod, HardwareStreamingProfile, IndirectDrawBucket,
        InteriorLruCache, RealCityBlockSlice, RegionalHorizonBuildingInput,
        evaluate_lod_transition,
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

/// Build a compact `256`-bay unit facade quad proxy mesh encoding per-bay SSBO slot index in
/// `ATTRIBUTE_UV_1.x`. The vertex shader (`gpu_indirect_facade_vs2.wesl`) reads each bay's
/// compacted [`GpuFacadeInstanceGpu`] record from the culled storage buffer, scales by
/// `(width, height) * scale`, rotates by `yaw`, places it at `inst.pos_scale.xyz`, and clip-culls
/// unused slots beyond the compacted visible count.
fn build_horizon_facade_proxy_mesh() -> Mesh {
    use bevy::mesh::{Indices, PrimitiveTopology};

    const BAYS: usize = 256;

    let mut positions = Vec::with_capacity(BAYS * 4);
    let mut normals = Vec::with_capacity(BAYS * 4);
    let mut uvs = Vec::with_capacity(BAYS * 4);
    let mut uv_slots = Vec::with_capacity(BAYS * 4);
    let mut indices = Vec::with_capacity(BAYS * 6);

    for i in 0..BAYS {
        let base = (i * 4) as u32;
        positions.extend([
            [-0.5, 0.0, 0.0],
            [0.5, 0.0, 0.0],
            [0.5, 1.0, 0.0],
            [-0.5, 1.0, 0.0],
        ]);
        normals.extend([[0.0, 0.0, 1.0]; 4]);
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

/// Extract real `(fov_y_rad, aspect, near_m, far_m)` frustum parameters from an active Bevy
/// `Projection` + optional `Camera` viewport (with safe fallback defaults in headless tests).
pub fn extract_camera_frustum_params(
    projection: Option<&Projection>,
    camera: Option<&Camera>,
) -> (f32, f32, f32, f32) {
    let viewport_aspect = camera
        .and_then(Camera::logical_viewport_size)
        .filter(|s| s.x > 1.0 && s.y > 1.0)
        .map_or(16.0 / 9.0, |s| (s.x / s.y).clamp(0.25, 4.0));
    match projection {
        Some(Projection::Perspective(p)) => {
            let fov = p.fov.clamp(0.1, 2.8);
            let aspect = if p.aspect_ratio.is_finite() && p.aspect_ratio > 0.05 {
                p.aspect_ratio.clamp(0.25, 4.0)
            } else {
                viewport_aspect
            };
            let near = p.near.max(0.05);
            let far = p.far.max(near + 1.0);
            (fov, aspect, near, far)
        }
        Some(Projection::Orthographic(o)) => {
            let ortho_aspect = if o.area.height().abs() > 1e-3 && o.area.width().abs() > 1e-3 {
                (o.area.width().abs() / o.area.height().abs()).clamp(0.25, 4.0)
            } else {
                viewport_aspect
            };
            let near = o.near.max(0.05);
            let far = o.far.max(near + 1.0);
            // Conservative wide vertical FOV so orthographic top-down horizons are never over-culled.
            (75_f32.to_radians(), ortho_aspect, near, far)
        }
        _ => (60_f32.to_radians(), viewport_aspect, 0.5, 16_000.0),
    }
}

fn culled_result_signature(cull: &HorizonCullResult) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    let mix = |h: &mut u64, v: u64| {
        *h ^= v;
        *h = h.wrapping_mul(0x0000_0100_0000_01b3);
    };
    mix(&mut h, cull.visible_count as u64);
    mix(&mut h, cull.frustum_culled as u64);
    mix(&mut h, cull.hiz_culled as u64);
    if let Some(first) = cull.visible_instances.first() {
        mix(&mut h, u64::from(first.packed_meta.x));
        mix(&mut h, u64::from(first.pos_scale.x.to_bits()));
    }
    if let Some(last) = cull.visible_instances.last() {
        mix(&mut h, u64::from(last.packed_meta.x));
        mix(&mut h, u64::from(last.pos_scale.z.to_bits()));
    }
    h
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

/// P15 (*PlanetSmith*): Base mip dimensions (`32×16` -> `1×1`, `6` mips = `683` texels, fits in L1 cache)
/// for conservative hierarchical depth-pyramid (Hi-Z) occlusion culling.
pub const HIZ_BASE_WIDTH: usize = 32;
pub const HIZ_BASE_HEIGHT: usize = 16;
pub const HIZ_MIP_COUNT: usize = 6;
const HIZ_MIP_OFFSETS: [usize; HIZ_MIP_COUNT] = [0, 512, 640, 672, 680, 682];
const HIZ_TOTAL_TEXELS: usize = 683;

/// Per-AABB culling classification returned by [`HorizonFrustumHiZCuller`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HorizonVisibility {
    Visible,
    FrustumCulled,
    HiZOccluded,
}

/// Compacted indirect draw list and timing metrics emitted by [`HorizonFrustumHiZCuller`].
#[derive(Clone, Debug, Default)]
pub struct HorizonCullResult {
    pub visible_instances: Vec<GpuFacadeInstanceGpu>,
    pub visible_buckets: Vec<IndirectDrawBucket>,
    pub total_tested: usize,
    pub frustum_culled: usize,
    pub hiz_culled: usize,
    pub visible_count: usize,
    pub elapsed_us: f64,
}

impl HorizonCullResult {
    /// Ratio of culled instances (`frustum + Hi-Z`) to total tested instances in `[0.0, 1.0]`.
    pub fn compaction_ratio(&self) -> f32 {
        if self.total_tested == 0 {
            return 0.0;
        }
        ((self.frustum_culled + self.hiz_culled) as f32 / self.total_tested as f32).clamp(0.0, 1.0)
    }
}

/// Pack a frustum/Hi-Z-compacted [`HorizonCullResult`] directly into a GPU `ShaderBuffer`.
pub fn build_culled_gpu_instance_shader_buffer(cull: &HorizonCullResult) -> ShaderBuffer {
    let mut raw = Vec::with_capacity(cull.visible_instances.len() * 64);
    for g in &cull.visible_instances {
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
    buf.label = "city_block_indirect_culled_instances".into();
    buf
}

/// P15 (*PlanetSmith*): CPU/GPU-ready 6-plane frustum + hierarchical depth-pyramid (Hi-Z)
/// occlusion culler compacting [`GpuFacadeInstanceGpu`] indirect draw buckets and Ring 3/4
/// packed horizon slots in `< 0.06 ms` with zero steady-state heap allocations.
#[derive(Clone, Debug)]
pub struct HorizonFrustumHiZCuller {
    pub camera_pos: Vec3,
    pub camera_fwd: Vec3,
    pub camera_right: Vec3,
    pub camera_up: Vec3,
    pub inv_tan_half_h: f32,
    pub inv_tan_half_v: f32,
    pub near_m: f32,
    pub far_m: f32,
    pub depth_bias_m: f32,
    /// Six inward-pointing unit frustum planes `(nx, ny, nz, d)` where `n.dot(p) + d >= 0` is inside.
    pub planes: [Vec4; 6],
    hiz_pyramid: [f32; HIZ_TOTAL_TEXELS],
    has_occluders: bool,
}

impl Default for HorizonFrustumHiZCuller {
    fn default() -> Self {
        Self::from_camera_view(
            Vec3::ZERO,
            Vec3::NEG_Z,
            Vec3::Y,
            60_f32.to_radians(),
            16.0 / 9.0,
            0.5,
            16_000.0,
        )
    }
}

impl HorizonFrustumHiZCuller {
    #[inline]
    const fn mip_layout(mip: usize) -> (usize, usize, usize) {
        let m = if mip >= HIZ_MIP_COUNT {
            HIZ_MIP_COUNT - 1
        } else {
            mip
        };
        let w = HIZ_BASE_WIDTH >> m;
        let h = HIZ_BASE_HEIGHT >> m;
        (
            if w == 0 { 1 } else { w },
            if h == 0 { 1 } else { h },
            HIZ_MIP_OFFSETS[m],
        )
    }

    #[inline]
    fn make_plane(normal: Vec3, point: Vec3) -> Vec4 {
        let n = normal.normalize_or(Vec3::Y);
        Vec4::new(n.x, n.y, n.z, -n.dot(point))
    }

    /// Construct a frustum + Hi-Z culler directly from camera basis, FOV, aspect, and `[near_m, far_m]`.
    pub fn from_camera_view(
        camera_pos: Vec3,
        camera_fwd: Vec3,
        camera_up: Vec3,
        fov_y_rad: f32,
        aspect: f32,
        near_m: f32,
        far_m: f32,
    ) -> Self {
        let fwd = camera_fwd.normalize_or(Vec3::NEG_Z);
        let right = fwd
            .cross(camera_up.normalize_or(Vec3::Y))
            .normalize_or(Vec3::X);
        let up = right.cross(fwd).normalize_or(Vec3::Y);
        let half_v = (fov_y_rad.clamp(0.1, 2.8) * 0.5).tan().max(1e-4);
        let half_h = (half_v * aspect.clamp(0.25, 4.0)).max(1e-4);
        let near = near_m.max(0.05);
        let far = far_m.max(near + 1.0);

        let planes = [
            Self::make_plane(fwd, camera_pos + fwd * near),
            Self::make_plane(-fwd, camera_pos + fwd * far),
            Self::make_plane(right + fwd * half_h, camera_pos),
            Self::make_plane(-right + fwd * half_h, camera_pos),
            Self::make_plane(up + fwd * half_v, camera_pos),
            Self::make_plane(-up + fwd * half_v, camera_pos),
        ];

        Self {
            camera_pos,
            camera_fwd: fwd,
            camera_right: right,
            camera_up: up,
            inv_tan_half_h: 1.0 / half_h,
            inv_tan_half_v: 1.0 / half_v,
            near_m: near,
            far_m: far,
            depth_bias_m: 0.35,
            planes,
            hiz_pyramid: [far; HIZ_TOTAL_TEXELS],
            has_occluders: false,
        }
    }

    /// Reset the frustum and clear the Hi-Z depth pyramid in-place with zero allocations.
    pub fn update_camera(
        &mut self,
        camera_pos: Vec3,
        camera_fwd: Vec3,
        camera_up: Vec3,
        fov_y_rad: f32,
        aspect: f32,
        near_m: f32,
        far_m: f32,
    ) {
        *self = Self::from_camera_view(
            camera_pos, camera_fwd, camera_up, fov_y_rad, aspect, near_m, far_m,
        );
    }

    /// Clear all Hi-Z occluders back to `far_m`.
    pub fn clear_hiz(&mut self) {
        self.hiz_pyramid.fill(self.far_m);
        self.has_occluders = false;
    }

    /// Conservatively rasterize an opaque foreground occluder AABB into Hi-Z mip 0
    /// (writing only texels strictly inside the box's back-face inner silhouette at depth `z_max`).
    pub fn rasterize_occluder_aabb(&mut self, aabb_min: Vec3, aabb_max: Vec3) {
        let center = (aabb_min + aabb_max) * 0.5;
        let extent = (aabb_max - aabb_min).max(Vec3::ZERO) * 0.5;
        let rel = center - self.camera_pos;
        let cz = rel.dot(self.camera_fwd);
        let rz = extent.x * self.camera_fwd.x.abs()
            + extent.y * self.camera_fwd.y.abs()
            + extent.z * self.camera_fwd.z.abs();
        let z_min = cz - rz;
        let z_max = cz + rz;
        if z_min <= self.near_m || z_max >= self.far_m {
            return;
        }
        let cx = rel.dot(self.camera_right);
        let cy = rel.dot(self.camera_up);
        let rx = extent.x * self.camera_right.x.abs()
            + extent.y * self.camera_right.y.abs()
            + extent.z * self.camera_right.z.abs();
        let ry = extent.x * self.camera_up.x.abs()
            + extent.y * self.camera_up.y.abs()
            + extent.z * self.camera_up.z.abs();

        // Conservative inner screen rectangle at back depth `z_max` so no edge leaks false occlusion.
        let inv_z = 1.0 / z_max;
        let u0 = (((cx - rx) * inv_z * self.inv_tan_half_h) * 0.5 + 0.5).clamp(0.0, 1.0);
        let u1 = (((cx + rx) * inv_z * self.inv_tan_half_h) * 0.5 + 0.5).clamp(0.0, 1.0);
        let v0 = (((cy - ry) * inv_z * self.inv_tan_half_v) * 0.5 + 0.5).clamp(0.0, 1.0);
        let v1 = (((cy + ry) * inv_z * self.inv_tan_half_v) * 0.5 + 0.5).clamp(0.0, 1.0);
        if u1 <= u0 || v1 <= v0 {
            return;
        }

        let x0 = (u0 * HIZ_BASE_WIDTH as f32).ceil() as isize;
        let x1 = (u1 * HIZ_BASE_WIDTH as f32).floor() as isize - 1;
        let y0 = (v0 * HIZ_BASE_HEIGHT as f32).ceil() as isize;
        let y1 = (v1 * HIZ_BASE_HEIGHT as f32).floor() as isize - 1;
        if x1 < x0 || y1 < y0 {
            return;
        }
        let x0 = x0.clamp(0, (HIZ_BASE_WIDTH - 1) as isize) as usize;
        let x1 = x1.clamp(0, (HIZ_BASE_WIDTH - 1) as isize) as usize;
        let y0 = y0.clamp(0, (HIZ_BASE_HEIGHT - 1) as isize) as usize;
        let y1 = y1.clamp(0, (HIZ_BASE_HEIGHT - 1) as isize) as usize;

        for y in y0..=y1 {
            let row = y * HIZ_BASE_WIDTH;
            for x in x0..=x1 {
                let slot = &mut self.hiz_pyramid[row + x];
                *slot = slot.min(z_max);
            }
        }
        self.has_occluders = true;
    }

    /// Build hierarchical conservative max-depth mips `1..HIZ_MIP_COUNT` from mip 0 (`< 2 µs`).
    pub fn rebuild_hiz_pyramid(&mut self) {
        if !self.has_occluders {
            return;
        }
        for mip in 1..HIZ_MIP_COUNT {
            let (sw, sh, src_off) = Self::mip_layout(mip - 1);
            let (dw, dh, dst_off) = Self::mip_layout(mip);
            for y in 0..dh {
                let sy0 = (y * 2).min(sh - 1);
                let sy1 = (y * 2 + 1).min(sh - 1);
                let srow0 = src_off + sy0 * sw;
                let srow1 = src_off + sy1 * sw;
                let drow = dst_off + y * dw;
                for x in 0..dw {
                    let sx0 = (x * 2).min(sw - 1);
                    let sx1 = (x * 2 + 1).min(sw - 1);
                    let d00 = self.hiz_pyramid[srow0 + sx0];
                    let d10 = self.hiz_pyramid[srow0 + sx1];
                    let d01 = self.hiz_pyramid[srow1 + sx0];
                    let d11 = self.hiz_pyramid[srow1 + sx1];
                    self.hiz_pyramid[drow + x] = d00.max(d10).max(d01).max(d11);
                }
            }
        }
    }

    /// Read conservative depth texel at `(mip, x, y)` for diagnostics and unit tests.
    pub fn sample_hiz_texel(&self, mip: usize, x: usize, y: usize) -> f32 {
        let (w, h, off) = Self::mip_layout(mip);
        let cx = x.min(w - 1);
        let cy = y.min(h - 1);
        self.hiz_pyramid[off + cy * w + cx]
    }

    /// Compute the conservative world-space AABB for a 64-byte [`GpuFacadeInstanceGpu`] pod.
    #[inline]
    pub fn instance_world_aabb(inst: &GpuFacadeInstanceGpu) -> (Vec3, Vec3) {
        let pos = inst.pos_scale.truncate();
        let scale = inst.pos_scale.w.max(0.25);
        let h = inst.yaw_height_width_fade.y.max(1.0) * scale;
        let w = inst.yaw_height_width_fade.z.max(1.0) * scale;
        let half_xz = 0.5 * w * std::f32::consts::SQRT_2;
        (
            Vec3::new(pos.x - half_xz, pos.y, pos.z - half_xz),
            Vec3::new(pos.x + half_xz, pos.y + h, pos.z + half_xz),
        )
    }

    /// Test an AABB against the 6 frustum planes and the hierarchical depth pyramid.
    #[inline]
    pub fn test_aabb(&self, aabb_min: Vec3, aabb_max: Vec3) -> HorizonVisibility {
        for plane in &self.planes {
            let px = if plane.x >= 0.0 {
                aabb_max.x
            } else {
                aabb_min.x
            };
            let py = if plane.y >= 0.0 {
                aabb_max.y
            } else {
                aabb_min.y
            };
            let pz = if plane.z >= 0.0 {
                aabb_max.z
            } else {
                aabb_min.z
            };
            if plane.x * px + plane.y * py + plane.z * pz + plane.w < 0.0 {
                return HorizonVisibility::FrustumCulled;
            }
        }

        if !self.has_occluders {
            return HorizonVisibility::Visible;
        }

        let center = (aabb_min + aabb_max) * 0.5;
        let extent = (aabb_max - aabb_min).max(Vec3::ZERO) * 0.5;
        let rel = center - self.camera_pos;
        let cz = rel.dot(self.camera_fwd);
        let rz = extent.x * self.camera_fwd.x.abs()
            + extent.y * self.camera_fwd.y.abs()
            + extent.z * self.camera_fwd.z.abs();
        let z_min = cz - rz;
        let z_max = cz + rz;
        if z_min <= self.near_m {
            return HorizonVisibility::Visible;
        }

        let cx = rel.dot(self.camera_right);
        let cy = rel.dot(self.camera_up);
        let rx = extent.x * self.camera_right.x.abs()
            + extent.y * self.camera_right.y.abs()
            + extent.z * self.camera_right.z.abs();
        let ry = extent.x * self.camera_up.x.abs()
            + extent.y * self.camera_up.y.abs()
            + extent.z * self.camera_up.z.abs();

        let xl = cx - rx;
        let xr = cx + rx;
        let yb = cy - ry;
        let yt = cy + ry;
        let ndc_x0 = (xl / if xl < 0.0 { z_min } else { z_max }) * self.inv_tan_half_h;
        let ndc_x1 = (xr / if xr > 0.0 { z_min } else { z_max }) * self.inv_tan_half_h;
        let ndc_y0 = (yb / if yb < 0.0 { z_min } else { z_max }) * self.inv_tan_half_v;
        let ndc_y1 = (yt / if yt > 0.0 { z_min } else { z_max }) * self.inv_tan_half_v;

        let u_min = (ndc_x0 * 0.5 + 0.5).clamp(0.0, 1.0);
        let u_max = (ndc_x1 * 0.5 + 0.5).clamp(0.0, 1.0);
        let v_min = (ndc_y0 * 0.5 + 0.5).clamp(0.0, 1.0);
        let v_max = (ndc_y1 * 0.5 + 0.5).clamp(0.0, 1.0);

        let span_px = ((u_max - u_min) * HIZ_BASE_WIDTH as f32)
            .max((v_max - v_min) * HIZ_BASE_HEIGHT as f32)
            .max(1.0);
        let mip = (span_px.log2().ceil().max(0.0) as usize).min(HIZ_MIP_COUNT - 1);
        let (mw, mh, off) = Self::mip_layout(mip);

        let x0 = ((u_min * mw as f32).floor() as usize).min(mw - 1);
        let x1 = ((u_max * mw as f32).floor() as usize).min(mw - 1);
        let y0 = ((v_min * mh as f32).floor() as usize).min(mh - 1);
        let y1 = ((v_max * mh as f32).floor() as usize).min(mh - 1);

        let mut pyramid_max = 0.0_f32;
        for y in y0..=y1 {
            let row = off + y * mw;
            for x in x0..=x1 {
                pyramid_max = pyramid_max.max(self.hiz_pyramid[row + x]);
            }
        }
        if z_min > pyramid_max + self.depth_bias_m {
            HorizonVisibility::HiZOccluded
        } else {
            HorizonVisibility::Visible
        }
    }

    /// Compact [`GpuFacadeInstanceGpu`] buckets in-place into pre-allocated `out` buffers (`0` steady-state allocs).
    pub fn compact_indirect_buckets_into(
        &self,
        instances: &[GpuFacadeInstanceGpu],
        buckets: &[IndirectDrawBucket],
        out: &mut HorizonCullResult,
    ) {
        let started = Instant::now();
        out.visible_instances.clear();
        out.visible_buckets.clear();
        out.total_tested = 0;
        out.frustum_culled = 0;
        out.hiz_culled = 0;

        for bucket in buckets {
            let start = bucket.first_instance as usize;
            let end = start
                .saturating_add(bucket.instance_count as usize)
                .min(instances.len());
            if start >= end {
                continue;
            }
            let new_first = out.visible_instances.len() as u32;
            for inst in &instances[start..end] {
                out.total_tested += 1;
                let (bmin, bmax) = Self::instance_world_aabb(inst);
                match self.test_aabb(bmin, bmax) {
                    HorizonVisibility::Visible => out.visible_instances.push(*inst),
                    HorizonVisibility::FrustumCulled => out.frustum_culled += 1,
                    HorizonVisibility::HiZOccluded => out.hiz_culled += 1,
                }
            }
            let kept = out.visible_instances.len() as u32 - new_first;
            if kept > 0 {
                out.visible_buckets.push(IndirectDrawBucket {
                    kit_mesh_id: bucket.kit_mesh_id,
                    tier: bucket.tier,
                    instance_count: kept,
                    first_instance: new_first,
                });
            }
        }
        out.visible_count = out.visible_instances.len();
        out.elapsed_us = started.elapsed().as_secs_f64() * 1_000_000.0;
    }

    /// Compact [`GpuFacadeInstanceGpu`] buckets into a newly allocated [`HorizonCullResult`].
    pub fn compact_indirect_buckets(
        &self,
        instances: &[GpuFacadeInstanceGpu],
        buckets: &[IndirectDrawBucket],
    ) -> HorizonCullResult {
        let mut out = HorizonCullResult {
            visible_instances: Vec::with_capacity(instances.len()),
            visible_buckets: Vec::with_capacity(buckets.len()),
            ..Default::default()
        };
        self.compact_indirect_buckets_into(instances, buckets, &mut out);
        out
    }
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
    pub last_render_origin: Option<worldgen::Point>,
    pub last_uploaded_cull_sig: Option<u64>,
    pub port_shock_active: bool,
    pub dirty: bool,
    pub horizon_culler: HorizonFrustumHiZCuller,
    pub culled_result: HorizonCullResult,
    gpu_instances_scratch: Vec<GpuFacadeInstanceGpu>,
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
            last_render_origin: None,
            last_uploaded_cull_sig: None,
            port_shock_active: false,
            dirty: false,
            horizon_culler: HorizonFrustumHiZCuller::default(),
            culled_result: HorizonCullResult {
                visible_instances: Vec::with_capacity(256),
                visible_buckets: Vec::with_capacity(24),
                ..Default::default()
            },
            gpu_instances_scratch: Vec::with_capacity(256),
        }
    }

    /// Execute P15 frustum + Hi-Z occlusion culling over the active `indirect_frame` buckets
    /// using the real active camera projection `(fov_y_rad, aspect, near_m, far_m)` and
    /// pre-allocated scratch storage (zero steady-state heap allocations).
    #[allow(clippy::too_many_arguments)]
    pub fn run_frustum_hiz_cull(
        &mut self,
        camera_pos: Vec3,
        camera_fwd: Vec3,
        camera_up: Vec3,
        fov_y_rad: f32,
        aspect: f32,
        near_m: f32,
        far_m: f32,
    ) {
        self.horizon_culler.update_camera(
            camera_pos, camera_fwd, camera_up, fov_y_rad, aspect, near_m, far_m,
        );
        self.gpu_instances_scratch.clear();
        self.gpu_instances_scratch.extend(
            self.indirect_frame
                .instances
                .iter()
                .copied()
                .map(GpuFacadeInstanceGpu::from),
        );
        // Seed conservative Hi-Z depth from opaque foreground buildings within 180 m.
        for inst in &self.gpu_instances_scratch {
            let dist_sq = (inst.pos_scale.truncate() - camera_pos).length_squared();
            if (100.0..=180.0 * 180.0).contains(&dist_sq) && inst.yaw_height_width_fade.y >= 8.0 {
                let (bmin, bmax) = HorizonFrustumHiZCuller::instance_world_aabb(inst);
                self.horizon_culler.rasterize_occluder_aabb(bmin, bmax);
            }
        }
        self.horizon_culler.rebuild_hiz_pyramid();
        self.horizon_culler.compact_indirect_buckets_into(
            &self.gpu_instances_scratch,
            &self.indirect_frame.buckets,
            &mut self.culled_result,
        );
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

    /// Compile the GPU indirect SSBO batch once (or when `dirty` after a supply/profile toggle)
    /// using a compact 20-bucket horizon buffer (`176` instances, `11.2 KB`) instead of rebuilding
    /// and uploading a `50,000`-instance (`3.2 MB`) `ShaderBuffer` every 24 m camera move.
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
        let cell_changed = cell != self.last_camera_cell;
        if !cell_changed && !self.dirty && !self.indirect_frame.instances.is_empty() {
            return false;
        }
        self.last_camera_cell = cell;

        let dist_m = camera_pos_xz.length();
        let blend = evaluate_lod_transition(dist_m, false, dist_m < 4.5);
        if blend.l2_to_l3_interior_alpha > 0.25 {
            self.interior_lru
                .get_or_synthesize(self.block.konbini_24h, true, true);
        }

        let was_dirty = self.dirty;
        self.dirty = false;
        if let Some(real_buildings) = regional_horizon.filter(|b| !b.is_empty()) {
            self.indirect_frame = CompiledIndirectFrame::compile_from_regional_horizon(
                self.profile,
                real_buildings,
                800,
                24,
                1_000,
            );
            return true;
        }

        let needs_compile = self.indirect_frame.instances.is_empty() || was_dirty;
        if !needs_compile {
            return false;
        }

        self.indirect_frame =
            CompiledIndirectFrame::compile_dense_metro_vista(self.profile, 64, 4, 8, 32);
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
    pub culled_visible_instances: usize,
    pub frustum_culled_instances: usize,
    pub hiz_culled_instances: usize,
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

/// Compute horizon-safe [`IndirectFacadeUniforms`] for the culled distant skyline bays.
///
/// The proxy renders via an unlit forward WGSL/WESL material that bypasses `DistanceFog` and
/// directional shadowing. Outside a dense metro skyline (`!near_metro_skyline`), `sky_tint.a` is
/// raised to `1.0` to cull urban proxy bays cleanly. Inside a metro skyline during Rain, Fog,
/// Storm, or Night, `sky_tint.a` encodes a smooth atmospheric distance haze factor in
/// `[0.0, 0.88]` (never 100% Bayer-discarding horizon silhouettes!) while clamping emissive glow
/// smoothly under low EV100 night exposure so distant skyline silhouettes blend physically into
/// the mist without floating bright-white strips.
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
        .clamp(0.05, 1.0);
    let sky_rgb = [
        (amb_lin[0] * 0.20 + fog_lin[0] * 0.80) * ev_atten,
        (amb_lin[1] * 0.20 + fog_lin[1] * 0.80) * ev_atten,
        (amb_lin[2] * 0.20 + fog_lin[2] * 0.80) * ev_atten,
    ];

    if !near_metro_skyline {
        return IndirectFacadeUniforms {
            frame_params: Vec4::new(0.0, 1.65, fresnel_f0, time_s),
            sky_tint: Vec4::new(sky_rgb[0], sky_rgb[1], sky_rgb[2], 1.0),
        };
    }

    // Smooth atmospheric haze factor in `[0.0, 0.88]` across Rain / Fog / Storm / Night so
    // distant skyline towers blend into weather mist rather than 100% Bayer-discarding.
    let vis_haze = (1.0 - ((l.fog_visibility_m - 60.0) / 280.0).clamp(0.0, 1.0)).clamp(0.0, 0.84);
    let weather_haze = match l.weather_kind {
        WeatherKind::Clear | WeatherKind::ColdSnap => 0.0,
        WeatherKind::Overcast => 0.22,
        WeatherKind::Rain => 0.45,
        WeatherKind::Storm => 0.62,
        WeatherKind::Fog => 0.72,
    };
    let night_haze = (1.0 - daylight) * 0.28;
    let atmo_fade = vis_haze.max(weather_haze).max(night_haze).clamp(0.0, 0.88);
    let lit_night_boost = if l.interior_lamps_on && l.power_on {
        (1.0 - daylight) * 0.24
    } else {
        0.0
    };
    let night_glow =
        ((0.35 + 0.25 * daylight) * ev_atten + lit_night_boost) * (1.0 - atmo_fade * 0.72);

    IndirectFacadeUniforms {
        frame_params: Vec4::new(night_glow.clamp(0.02, 0.65), 1.65, fresnel_f0, time_s),
        sky_tint: Vec4::new(sky_rgb[0], sky_rgb[1], sky_rgb[2], atmo_fade),
    }
}

#[allow(clippy::too_many_arguments)]
fn sync_city_block_metrics(
    mut commands: Commands,
    mut state: ResMut<CityBlockStreamingState>,
    mut metrics: ResMut<CityBlockIndirectMetrics>,
    cameras: Query<(&Transform, Option<&Projection>, Option<&Camera>), With<Camera3d>>,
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
    let current_render_origin = expedition.as_deref().map(|exp| exp.render_origin);
    if current_render_origin != state.last_render_origin {
        state.last_render_origin = current_render_origin;
        if current_render_origin.is_some() {
            state.dirty = true;
        }
    }
    if let Some((tf, proj, cam)) = cameras.iter().next() {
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
                                let rx = (b.obb.center[0] - ox) as f32;
                                let rz = (b.obb.center[1] - oz) as f32;
                                let ry = crate::assembly_view::terrain_y(
                                    &exp.world,
                                    exp.render_origin,
                                    rx,
                                    rz,
                                );
                                out.push(RegionalHorizonBuildingInput {
                                    rel_pos: [rx, ry, rz],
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
        if !state.indirect_frame.instances.is_empty() {
            let (fov_y_rad, aspect, near_m, far_m) = extract_camera_frustum_params(proj, cam);
            state.run_frustum_hiz_cull(
                tf.translation,
                tf.forward().as_vec3(),
                tf.up().as_vec3(),
                fov_y_rad,
                aspect,
                near_m,
                far_m,
            );
        }
    }

    // Never allocate or upload the GPU SSBO when entries are empty or in headless/no-material mode.
    let has_instances = !state.indirect_frame.instances.is_empty();
    let has_visible_culled = !state.culled_result.visible_instances.is_empty();
    let should_upload = state.upload_gpu_buffer && has_instances;
    let cull_sig = culled_result_signature(&state.culled_result);
    let cull_changed = state.last_uploaded_cull_sig != Some(cull_sig);

    if should_upload
        && let Some(ref mut buffers) = shader_buffers
        && (rebuilt || cull_changed || state.gpu_buffer_handle.is_none())
    {
        // Upload the frustum/Hi-Z-compacted SSBO (`build_culled_gpu_instance_shader_buffer`),
        // keeping a 1-element zero-fade sentinel only when 0 instances are currently in frustum
        // so wgpu never binds a 0-byte storage buffer while the proxy entity is hidden.
        let buf = if has_visible_culled {
            build_culled_gpu_instance_shader_buffer(&state.culled_result)
        } else {
            let sentinel = HorizonCullResult {
                visible_instances: vec![GpuFacadeInstanceGpu {
                    pos_scale: Vec4::ZERO,
                    yaw_height_width_fade: Vec4::ZERO,
                    interior_rgba: Vec4::ZERO,
                    packed_meta: UVec4::ZERO,
                }],
                ..Default::default()
            };
            build_culled_gpu_instance_shader_buffer(&sentinel)
        };
        if let Some(ref handle) = state.gpu_buffer_handle {
            let _ = buffers.insert(handle.id(), buf);
        } else {
            state.gpu_buffer_handle = Some(buffers.add(buf));
        }
        state.last_uploaded_cull_sig = Some(cull_sig);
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

        let proxy_vis = if has_visible_culled && near_metro_skyline {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if let Some(ref mut meshes) = meshes {
            let proxy_mesh = state
                .gpu_proxy_mesh
                .get_or_insert_with(|| meshes.add(build_horizon_facade_proxy_mesh()))
                .clone();
            state
                .gpu_proxy_entities
                .retain(|&ent| proxy_q.get(ent).is_ok());
            if let Some(&proxy_ent) = state.gpu_proxy_entities.first() {
                if let Ok((mut tf, mut vis)) = proxy_q.get_mut(proxy_ent) {
                    tf.translation = Vec3::ZERO;
                    vis.set_if_neq(proxy_vis);
                }
            } else {
                let proxy_ent = commands
                    .spawn((
                        HorizonIndirectFacadeProxy { bucket_index: 0 },
                        Mesh3d(proxy_mesh),
                        MeshMaterial3d(mat_handle),
                        bevy::camera::visibility::NoFrustumCulling,
                        bevy::light::NotShadowCaster,
                        bevy::light::NotShadowReceiver,
                        Transform::IDENTITY,
                        proxy_vis,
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

    metrics.draw_call_count = if has_visible_culled {
        state.culled_result.visible_buckets.len()
    } else {
        state.indirect_frame.draw_call_count
    };
    metrics.instance_count = state.indirect_frame.instances.len();
    metrics.ssbo_bytes = if has_visible_culled {
        state.culled_result.visible_instances.len() * std::mem::size_of::<GpuFacadeInstanceGpu>()
    } else if state.gpu_buffer_handle.is_some() && has_instances {
        std::mem::size_of::<GpuFacadeInstanceGpu>()
    } else {
        0
    };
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
    metrics.culled_visible_instances = state.culled_result.visible_count;
    metrics.frustum_culled_instances = state.culled_result.frustum_culled;
    metrics.hiz_culled_instances = state.culled_result.hiz_culled;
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
        app.world_mut().spawn((
            Camera3d::default(),
            Projection::Perspective(PerspectiveProjection {
                fov: 52_f32.to_radians(),
                aspect_ratio: 16.0 / 10.0,
                near: 0.25,
                far: 12_000.0,
                ..default()
            }),
            Transform::from_xyz(3.0, 1.7, 2.0),
        ));
        app.update();

        let metrics = app.world().resource::<CityBlockIndirectMetrics>();
        assert!(metrics.draw_call_count > 0 && metrics.draw_call_count <= 20);
        assert!(metrics.ssbo_bytes < 4_000_000);
        assert!(metrics.gpu_shader_buffer_uploaded);
        assert!(metrics.culled_visible_instances > 0);
        assert!(
            metrics.culled_visible_instances < metrics.instance_count,
            "frustum/Hi-Z culling must compact instances before GPU upload ({} vs {})",
            metrics.culled_visible_instances,
            metrics.instance_count
        );
        assert!(metrics.active_l3_interiors <= 3);
        assert_eq!(metrics.max_local_shadow_lights, 2);
        assert!(metrics.fresnel_glass_only);
        assert!(metrics.konbini_stocked_slots > 0);

        // Verify actual GPU ShaderBuffer byte payload matches 64 B * culled_visible_instances
        // and uses the real active camera Projection FOV/aspect!
        let state = app.world().resource::<CityBlockStreamingState>();
        let expected_inv_v = 1.0 / (52_f32.to_radians() * 0.5).tan();
        assert!(
            (state.horizon_culler.inv_tan_half_v - expected_inv_v).abs() < 1e-3,
            "horizon culler must consume real active Projection FOV (got {}, expected {expected_inv_v})",
            state.horizon_culler.inv_tan_half_v
        );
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
        assert_eq!(raw_len, metrics.culled_visible_instances * 64);
        assert_eq!(metrics.ssbo_bytes, raw_len);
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
        assert!(vs2.contains("inst.pos_scale"));
        assert!(vs2.contains("inst.yaw_height_width_fade"));
        assert!(vs2.contains("fn bayer4x4"));
        assert!(vs2.contains("fresnel"));

        // Verify WESL -> WGSL compilation through Bevy's ShaderCache against minimal `bevy_pbr` stubs!
        use bevy::asset::uuid::Uuid;
        use bevy::shader::{
            Shader, ShaderCache, ShaderCacheError, ShaderCacheSource, ShaderDefVal,
        };
        let pbr_stub = r#"
struct Vertex {
    @builtin(instance_index) instance_index: u32,
    position: vec3<f32>,
    normal: vec3<f32>,
    uv: vec2<f32>,
    uv_b: vec2<f32>,
};
struct ViewStub { world_position: vec3<f32> };
var<private> view: ViewStub;
fn decompress_vertex(v: Vertex, _idx: u32) -> Vertex { return v; }
fn get_world_from_local(_idx: u32) -> mat4x4<f32> { return mat4x4<f32>(); }
fn mesh_position_local_to_world(m: mat4x4<f32>, p: vec4<f32>) -> vec4<f32> { return m * p; }
fn mesh_normal_local_to_world(n: vec3<f32>, _idx: u32) -> vec3<f32> { return n; }
fn position_world_to_clip(p: vec3<f32>) -> vec4<f32> { return vec4<f32>(p, 1.0); }
"#;
        let body_idx = vs2
            .find("struct IndirectFacadeUniforms")
            .expect("IndirectFacadeUniforms struct in gpu_indirect_facade_vs2.wesl");
        let standalone = format!(
            "{pbr_stub}\n{}",
            vs2[body_idx..]
                .replace("constants::MATERIAL_BIND_GROUP", "3u")
                .replace("mesh_functions::", "")
        );
        let mut cache: ShaderCache<String, ()> =
            ShaderCache::new((), |_, source, _| match source {
                ShaderCacheSource::Wgsl(wgsl) => Ok(wgsl),
                _ => Err(ShaderCacheError::CreateShaderModule(
                    "expected wgsl output".into(),
                )),
            });
        let id = AssetId::Uuid {
            uuid: Uuid::from_u128(0x905b_0001),
        };
        cache.set_shader(
            id,
            Shader::from_wesl(standalone, GPU_INDIRECT_FACADE_SHADER_ASSET_PATH),
        );
        let defs = [
            ShaderDefVal::Bool("VERTEX_UVS_A".into(), true),
            ShaderDefVal::Bool("VERTEX_UVS_B".into(), true),
            ShaderDefVal::Bool("VERTEX_NORMALS".into(), true),
        ];
        let wgsl = cache
            .get(0, id, &defs)
            .expect("gpu_indirect_facade_vs2.wesl must compile cleanly to WGSL");
        assert!(wgsl.contains("inst_yaw"));
        assert!(wgsl.contains("atmo_blend"));
        let wgsl_fallback = cache
            .get(1, id, &[])
            .expect("gpu_indirect_facade_vs2.wesl fallback defs must compile cleanly to WGSL");
        assert!(wgsl_fallback.contains("inst_yaw"));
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
            (0.45..0.95).contains(&u_night.sky_tint.w),
            "night storm metro horizon must apply smooth atmospheric haze (0.45..0.95) instead of 100% Bayer discard (got {})",
            u_night.sky_tint.w
        );
        assert!(
            u_night.frame_params.x <= 0.25,
            "night storm horizon emissive glow must stay bounded and dark (got {})",
            u_night.frame_params.x
        );

        let rain_weather = WeatherState {
            kind: WeatherKind::Rain,
            ..storm_weather
        };
        let day_rain = compute_circadian_lighting(
            WorldClock::new(14 * 60, 90),
            rain_weather,
            QualityTier::Balanced,
            None,
            false,
            true,
        );
        let u_rain = compute_horizon_facade_uniforms(Some(&day_rain), true, false, 12.0);
        assert!(
            (0.35..0.90).contains(&u_rain.sky_tint.w),
            "daytime rain metro horizon must apply smooth distance mist rather than 100% discard (got {})",
            u_rain.sky_tint.w
        );

        let fog_weather = WeatherState {
            kind: WeatherKind::Fog,
            ..storm_weather
        };
        let night_fog = compute_circadian_lighting(
            WorldClock::new(21 * 60 + 14, 1),
            fog_weather,
            QualityTier::Balanced,
            None,
            false,
            true,
        );
        let u_fog = compute_horizon_facade_uniforms(Some(&night_fog), true, false, 12.0);
        assert!(
            (0.60..0.92).contains(&u_fog.sky_tint.w),
            "21:14 night fog metro horizon must smoothly fade into mist without 100% discard (got {})",
            u_fog.sky_tint.w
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

    #[test]
    fn camera_cell_crossings_do_not_rebuild_or_reupload_multi_megabyte_ssbo() {
        let mut state = CityBlockStreamingState::new(HardwareStreamingProfile::DesktopRtx4090);
        assert!(
            state.refresh_for_camera(Vec2::new(4.0, 4.0)),
            "first camera encounter compiles compact 20-bucket horizon buffer once"
        );
        assert_eq!(state.indirect_frame.draw_call_count, 20);
        assert!(
            state.indirect_frame.total_ssbo_bytes <= 16_384,
            "compact horizon proxy SSBO must stay tiny (< 16 KB), got {} B",
            state.indirect_frame.total_ssbo_bytes
        );

        // Cross 20 consecutive 24 m streaming cells -> zero SSBO recompilations/uploads!
        for step in 1..=20 {
            let rebuilt = state.refresh_for_camera(Vec2::new(step as f32 * 24.0 + 4.0, 8.0));
            assert!(
                !rebuilt,
                "24 m camera move #{step} must NOT recompile/upload indirect ShaderBuffer"
            );
        }

        // Explicit supply/port-shock state change sets dirty and triggers one clean refresh.
        state.set_port_shock(true);
        assert!(state.refresh_for_camera(Vec2::new(500.0, 8.0)));
        assert!(!state.refresh_for_camera(Vec2::new(548.0, 8.0)));
    }

    #[test]
    fn p15_horizon_frustum_hiz_culler_compacts_buckets_under_60us_budget() {
        let mut culler = HorizonFrustumHiZCuller::from_camera_view(
            Vec3::new(0.0, 6.0, 0.0),
            Vec3::NEG_Z,
            Vec3::Y,
            60_f32.to_radians(),
            16.0 / 9.0,
            0.5,
            16_000.0,
        );

        // Foreground Haussmann masonry wall spanning [-22..22] x [-2..14] x [-38..-28] occludes low rear
        // courtyard buildings while leaving tall skyline towers rising cleanly above it unoccluded.
        culler.rasterize_occluder_aabb(Vec3::new(-22.0, -2.0, -38.0), Vec3::new(22.0, 14.0, -28.0));
        culler.rebuild_hiz_pyramid();
        assert!(
            culler.sample_hiz_texel(0, HIZ_BASE_WIDTH / 2, HIZ_BASE_HEIGHT / 2) <= 38.5,
            "Hi-Z base center texel must capture foreground occluder depth"
        );

        // Build 4 indirect buckets totalling 256 facade pods across 4 visibility classes:
        // - 64 visible mid-ground / skyline towers (unoccluded)
        // - 64 behind-camera instances (frustum culled)
        // - 64 far off-axis lateral instances (frustum culled)
        // - 64 rear-courtyard low buildings strictly behind the foreground wall (Hi-Z occluded)
        let mut instances = Vec::with_capacity(256);
        let mut buckets = Vec::with_capacity(4);
        let mk_inst = |pos: Vec3, h: f32, w: f32, idx: u32| GpuFacadeInstanceGpu {
            pos_scale: Vec4::new(pos.x, pos.y, pos.z, 1.0),
            yaw_height_width_fade: Vec4::new(0.0, h, w, 1.0),
            interior_rgba: Vec4::new(0.8, 0.7, 0.5, 1.0),
            packed_meta: UVec4::new(idx, idx & 7, idx & 255, 0xFFFF_FFFF),
        };

        // Bucket 0: 64 clearly visible tall skyline towers above/beside the occluder.
        let b0_first = instances.len() as u32;
        for i in 0..64_u32 {
            let x = -80.0 + (i as f32) * 2.5;
            instances.push(mk_inst(Vec3::new(x, 0.0, -260.0), 140.0, 10.0, i));
        }
        buckets.push(IndirectDrawBucket {
            kit_mesh_id: 0,
            tier: sandbox_world::city_block_slice::BuildingStreamingTier::L0HorizonMassing,
            instance_count: 64,
            first_instance: b0_first,
        });

        // Bucket 1: 64 behind camera (+Z).
        let b1_first = instances.len() as u32;
        for i in 0..64_u32 {
            instances.push(mk_inst(
                Vec3::new((i as f32 - 32.0) * 4.0, 0.0, 45.0 + (i as f32) * 2.0),
                18.0,
                8.0,
                64 + i,
            ));
        }
        buckets.push(IndirectDrawBucket {
            kit_mesh_id: 1,
            tier: sandbox_world::city_block_slice::BuildingStreamingTier::L1ParallaxFacade,
            instance_count: 64,
            first_instance: b1_first,
        });

        // Bucket 2: 64 far off-frustum lateral (+X).
        let b2_first = instances.len() as u32;
        for i in 0..64_u32 {
            instances.push(mk_inst(
                Vec3::new(220.0 + (i as f32) * 4.0, 0.0, -30.0),
                16.0,
                6.0,
                128 + i,
            ));
        }
        buckets.push(IndirectDrawBucket {
            kit_mesh_id: 2,
            tier: sandbox_world::city_block_slice::BuildingStreamingTier::L1ParallaxFacade,
            instance_count: 64,
            first_instance: b2_first,
        });

        // Bucket 3: 64 rear courtyard buildings strictly behind the foreground masonry wall.
        let b3_first = instances.len() as u32;
        for i in 0..64_u32 {
            let x = -6.0 + ((i % 8) as f32) * 1.6;
            let z = -120.0 - ((i / 8) as f32) * 14.0;
            instances.push(mk_inst(Vec3::new(x, 1.0, z), 10.0, 4.0, 192 + i));
        }
        buckets.push(IndirectDrawBucket {
            kit_mesh_id: 3,
            tier: sandbox_world::city_block_slice::BuildingStreamingTier::L1ParallaxFacade,
            instance_count: 64,
            first_instance: b3_first,
        });

        let mut scratch = HorizonCullResult {
            visible_instances: Vec::with_capacity(256),
            visible_buckets: Vec::with_capacity(4),
            ..Default::default()
        };
        // Warm up + measure 64 steady-state zero-alloc passes so OS jitter doesn't distort micro-budget.
        culler.compact_indirect_buckets_into(&instances, &buckets, &mut scratch);
        let init_cap = scratch.visible_instances.capacity();
        let t0 = Instant::now();
        const ITERS: usize = 64;
        for _ in 0..ITERS {
            culler.compact_indirect_buckets_into(&instances, &buckets, &mut scratch);
        }
        let avg_ms = t0.elapsed().as_secs_f64() * 1_000.0 / (ITERS as f64);

        assert_eq!(scratch.total_tested, 256);
        assert_eq!(scratch.visible_count, 64);
        assert_eq!(scratch.frustum_culled, 128);
        assert_eq!(scratch.hiz_culled, 64);
        assert_eq!(scratch.visible_buckets.len(), 1);
        assert_eq!(scratch.visible_buckets[0].instance_count, 64);
        assert_eq!(scratch.visible_instances.capacity(), init_cap);
        assert!(
            scratch.compaction_ratio() >= 0.74,
            "expected >= 74% frustum+Hi-Z compaction ratio, got {:.3}",
            scratch.compaction_ratio()
        );
        assert!(
            avg_ms < 0.06,
            "P15 frustum/Hi-Z bucket compaction exceeded 0.06 ms micro-budget (avg={avg_ms:.4} ms)"
        );

        let culled_buf = build_culled_gpu_instance_shader_buffer(&scratch);
        let raw_len = match &culled_buf.data {
            ShaderBufferData::Initialized { data, .. } => data.len(),
            _ => 0,
        };
        assert_eq!(raw_len, scratch.visible_count * 64);
    }
}
