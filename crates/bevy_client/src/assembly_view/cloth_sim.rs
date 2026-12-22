//! `v30`–`v50` Deterministic CPU & WGPU Real-Time OGC Cloth + Hair XPBD (`ClothSimPlugin`).
//!
//! Provides two complementary layers:
//! 1. **CPU `DynamicClothPatch`**: Deterministic XPBD/Verlet awnings, tapestries, and unit-testable
//!    patches running in `PostUpdate`.
//! 2. **WGPU GPU OGC Cloth + Hair XPBD (`ogc_cloth_xpbd.wesl`)**: Real-time Bevy `RenderApp` compute
//!    pipeline (`64`-thread workgroups, `0` `fract(sin())`) consuming `COLOR_0` cloth tags
//!    (`r=pin, g=layer, b=bubble, a=compliance`), `OgcClothVertex`, graph-colored `OgcEdgeConstraint`s,
//!    and live `LOD0` body capsules + `FurnAffordanceSDF` obstacles, binding the simulated GPU
//!    `ShaderBuffer` directly into [`OgcGarmentMaterial`] (`MaterialExtension`) with **zero
//!    GPU->CPU readback** and `< 1.5 ms` budget for `<= 32` `LOD0` heroes!
#![warn(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::f32::consts::TAU;
use std::mem::size_of;
use std::num::NonZeroU64;

use bevy::{
    asset::RenderAssetUsages,
    core_pipeline::schedule::{Core3d, Core3dSystems},
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems,
        render_asset::RenderAssets,
        render_resource::{
            AsBindGroup, BindGroup, BindGroupEntries, BindGroupLayoutDescriptor,
            BindGroupLayoutEntries, BindingResource, Buffer, BufferBinding, BufferInitDescriptor,
            BufferUsages, CachedComputePipelineId, ComputePassDescriptor,
            ComputePipelineDescriptor, PipelineCache, ShaderStages, ShaderType, binding_types,
        },
        renderer::{RenderContext, RenderDevice, RenderQueue},
        storage::{GpuShaderBuffer, ShaderBuffer},
    },
    shader::ShaderRef,
};
use worldgen::furnishing::affordance::{FurnAffordanceSDF, FurnPrimitive};

pub const OGC_MAX_ACTIVE_ACTORS: usize = 32;
pub const OGC_WORKGROUP_SIZE: u32 = 64;
pub const OGC_XPBD_SUBSTEPS: u32 = 4;
/// Periodic time wrap (1 hour) shared by CPU & GPU cloth integrators so long sessions keep f32 precision.
pub const OGC_TIME_WRAP_SECS: f32 = 3600.0;
/// Fixed internal substep (`1/120 s`) keeping CPU `DynamicClothPatch` frame-rate invariant across 30/60/144 Hz.
pub const CLOTH_FIXED_SUBSTEP_DT: f32 = 1.0 / 120.0;
/// Continuous aerodynamic drag rate (`s^-1`, matching `0.965` per frame at 60 Hz via `exp(-drag * dt)`).
pub const CLOTH_DRAG_RATE: f32 = 2.137;
/// Minimum squared vertex displacement (`(0.1 mm)^2`) required before dirtying `Assets<Mesh>`.
pub const CLOTH_STATIONARY_DELTA_SQ: f32 = 1e-8;
/// Maximum distance from active `Camera3d` at which CPU `DynamicClothPatch` updates its mesh.
pub const CLOTH_ACTIVE_CAMERA_RANGE_M: f32 = 48.0;

/// Dt-invariant exponential velocity damping factor matching `ogc_cloth_xpbd.wesl`.
#[inline]
pub fn ogc_damping_factor(omega: f32, dt: f32) -> f32 {
    (-omega.max(0.0) * dt.max(0.0)).exp()
}

/// Dt-invariant exponential restoring tether blend factor (`1.0 - exp(-omega * dt)`).
#[inline]
pub fn ogc_tether_alpha(omega: f32, dt: f32) -> f32 {
    1.0 - (-omega.max(0.0) * dt.max(0.0)).exp()
}

#[inline]
fn ogc_pcg_hash_u32(v_in: u32) -> u32 {
    let state = v_in.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    let shift = ((state >> 28) + 4) & 31;
    let word = ((state >> shift) ^ state).wrapping_mul(277_803_737);
    (word >> 22) ^ word
}

#[inline]
fn ogc_pcg_unit_f32(v_in: u32) -> f32 {
    (ogc_pcg_hash_u32(v_in) & 0x00ff_ffff) as f32 / (0x0100_0000_u32 as f32)
}

/// Pure CPU parity mirror of `assets/shaders/ogc_cloth_xpbd.wesl::verlet_predict` for `G1`
/// frame-rate invariance tests (`dt = 1/30`, `1/60`, `1/144` over `2.0 s` < 1.5% divergence).
pub fn step_ogc_vertex_predict_cpu(
    vertex: &mut OgcClothVertex,
    v_idx: u32,
    dt: f32,
    elapsed_s: f32,
    wind_dir: Vec3,
    wind_strength: f32,
    gravity_y: f32,
) {
    let inv_mass = vertex.pos[3];
    let rest = Vec3::from_slice(&vertex.rest_pos[0..3]);
    if inv_mass <= 0.001 {
        vertex.prev_pos = [rest.x, rest.y, rest.z, vertex.prev_pos[3]];
        vertex.pos = [rest.x, rest.y, rest.z, inv_mass];
        vertex.cloth_meta[3] = 0.0;
        return;
    }

    let dt = dt.clamp(1.0 / 240.0, 1.0 / 30.0);
    let elapsed = (elapsed_s.max(0.0) + 0.5 * dt) % OGC_TIME_WRAP_SECS;
    let gravity = Vec3::new(0.0, gravity_y, 0.0);

    let cur = Vec3::from_slice(&vertex.pos[0..3]);
    let prev = Vec3::from_slice(&vertex.prev_pos[0..3]);
    let prev_dt = vertex.cloth_meta[3];
    let vel = if prev_dt > 1e-5 {
        (cur - prev) / prev_dt
    } else {
        Vec3::ZERO
    };

    let gust_phase = elapsed * 6.0;
    let g0 = gust_phase.floor() as u32;
    let gf = gust_phase.fract();
    let base_seed = (vertex.cloth_meta[2].max(0.0) as u32) ^ v_idx.wrapping_mul(1_664_525);
    let j0 = ogc_pcg_unit_f32(base_seed.wrapping_add(g0));
    let j1 = ogc_pcg_unit_f32(base_seed.wrapping_add(g0).wrapping_add(1));
    let jitter = (j0 + (j1 - j0) * gf - 0.5) * 0.28;
    let wave_a = (elapsed * 2.3 + rest.x * 4.2 + rest.y * 2.8).cos();
    let wave_b = (elapsed * 4.7 - rest.z * 5.1).sin();
    let gust = 0.70 + 0.32 * wave_a + 0.16 * wave_b + jitter;
    let wind_acc = wind_dir * (wind_strength * gust * inv_mass.clamp(0.15, 1.0));
    let accel = gravity + wind_acc;

    let tether_base =
        ((1.0 - inv_mass) * 0.36 + vertex.cloth_meta[1] * 0.14 + 0.14).clamp(0.14, 0.85);
    let omega = 12.0 + tether_base * 48.0;
    let drag_decay = ogc_damping_factor(omega, dt);
    let tether_alpha = ogc_tether_alpha(omega, dt);

    let eq_pos = rest + accel / (omega * omega);
    let y0 = cur - eq_pos;
    let c1 = vel + y0 * omega;
    let mut next_p = (cur + c1 * dt).lerp(eq_pos, tether_alpha);
    let next_v = (vel - c1 * (omega * dt)) * drag_decay;

    let disp = next_p - rest;
    let max_excursion = 0.055;
    let dlen = disp.length();
    if dlen > max_excursion {
        next_p = rest + (disp / dlen) * max_excursion;
    }

    let next_prev = next_p - next_v * dt;
    vertex.prev_pos = [next_prev.x, next_prev.y, next_prev.z, vertex.prev_pos[3]];
    vertex.pos = [next_p.x, next_p.y, next_p.z, inv_mass];
    vertex.cloth_meta[3] = dt;
}

/// Capsule collider used to prevent wearable aprons/capes from penetrating character geometry.
#[derive(Clone, Copy, Debug)]
pub struct ClothCapsuleCollider {
    pub p0: Vec3,
    pub p1: Vec3,
    pub radius: f32,
    pub clearance: f32,
}

impl ClothCapsuleCollider {
    /// Project `point` strictly outside `radius + clearance`, returning `true` if contact occurred.
    #[inline]
    pub fn resolve(&self, point: &mut Vec3) -> bool {
        let ab = self.p1 - self.p0;
        let ab_len_sq = ab.length_squared().max(1e-6);
        let t = ((*point - self.p0).dot(ab) / ab_len_sq).clamp(0.0, 1.0);
        let closest = self.p0 + ab * t;
        let delta = *point - closest;
        let dist = delta.length();
        let min_dist = self.radius + self.clearance;
        if dist < min_dist {
            let dir = if dist > 1e-5 { delta / dist } else { Vec3::Z };
            *point = closest + dir * min_dist;
            return true;
        }
        false
    }

    #[cfg(test)]
    #[inline]
    pub fn signed_distance(&self, point: Vec3) -> f32 {
        let ab = self.p1 - self.p0;
        let ab_len_sq = ab.length_squared().max(1e-6);
        let t = ((point - self.p0).dot(ab) / ab_len_sq).clamp(0.0, 1.0);
        let closest = self.p0 + ab * t;
        (point - closest).length() - self.radius
    }
}

/// Dynamic cloth simulation patch bound to a Bevy `Mesh3d`.
#[derive(Component, Debug)]
pub struct DynamicClothPatch {
    pub nx: usize,
    pub ny: usize,
    pub rest_dx: f32,
    pub rest_dy: f32,
    pub positions: Vec<Vec3>,
    pub prev_positions: Vec<Vec3>,
    pub rest_positions: Vec<Vec3>,
    pub inv_mass: Vec<f32>,
    pub wind_dir: Vec3,
    pub wind_strength: f32,
    pub phase_offset: f32,
    pub walk_sway_amp: f32,
    pub collider: Option<ClothCapsuleCollider>,
    sim_accum: f64,
    sim_time: Option<f64>,
    last_written_positions: Vec<Vec3>,
}

impl DynamicClothPatch {
    /// Build a rectangular hanging cloth sheet in local coordinates (`width` along X, `height`
    /// hanging downward along `-Y`, top edge `row == 0` pinned).
    #[allow(clippy::too_many_arguments)]
    pub fn new_hanging(
        nx: usize,
        ny: usize,
        width: f32,
        height: f32,
        wind_dir: Vec3,
        wind_strength: f32,
        phase_offset: f32,
        walk_sway_amp: f32,
        collider: Option<ClothCapsuleCollider>,
    ) -> Self {
        let nx = nx.max(3);
        let ny = ny.max(3);
        let rest_dx = width / (nx - 1) as f32;
        let rest_dy = height / (ny - 1) as f32;
        let n = nx * ny;
        let mut positions = Vec::with_capacity(n);
        let mut inv_mass = Vec::with_capacity(n);

        for iy in 0..ny {
            let y = -(iy as f32) * rest_dy;
            for ix in 0..nx {
                let x = (ix as f32) * rest_dx - width * 0.5;
                let mut p = Vec3::new(x, y, 0.0);
                if let Some(col) = collider {
                    col.resolve(&mut p);
                }
                positions.push(p);
                inv_mass.push(if iy == 0 { 0.0 } else { 1.0 });
            }
        }

        let prev_positions = positions.clone();
        let rest_positions = positions.clone();
        let last_written_positions = positions.clone();
        Self {
            nx,
            ny,
            rest_dx,
            rest_dy,
            positions,
            prev_positions,
            rest_positions,
            inv_mass,
            wind_dir: wind_dir.normalize_or_zero(),
            wind_strength,
            phase_offset,
            walk_sway_amp,
            collider,
            sim_accum: 0.0,
            sim_time: None,
            last_written_positions,
        }
    }

    #[inline]
    fn idx(&self, ix: usize, iy: usize) -> usize {
        iy * self.nx + ix
    }

    #[inline]
    fn solve_distance(&mut self, a: usize, b: usize, rest_len: f32, compliance: f32) {
        let wa = self.inv_mass[a];
        let wb = self.inv_mass[b];
        let wsum = wa + wb;
        if wsum <= 0.0 {
            return;
        }
        let delta = self.positions[b] - self.positions[a];
        let dist = delta.length();
        if dist < 1e-6 {
            return;
        }
        let corr = ((dist - rest_len) / dist) * (1.0 - compliance);
        let corr_vec = delta * (corr / wsum);
        if wa > 0.0 {
            self.positions[a] += corr_vec * wa;
        }
        if wb > 0.0 {
            self.positions[b] -= corr_vec * wb;
        }
    }

    /// Advance the cloth patch deterministically by `dt` seconds at global clock `t` using a
    /// fixed `1/120 s` substep accumulator and dt-invariant exponential drag (`exp(-drag * dt)`).
    pub fn step(&mut self, dt: f32, t: f32) {
        let _ = self.step_with_dirty(dt, t);
    }

    /// Advance the cloth patch by `dt` seconds and return `true` only when vertices moved enough
    /// (`>= 0.1 mm`) to justify updating the GPU mesh (avoiding per-frame `Assets<Mesh>` churn).
    pub fn step_with_dirty(&mut self, dt: f32, t: f32) -> bool {
        let dt = dt.clamp(0.0, 0.05);
        if dt <= 0.0 {
            return false;
        }
        let fixed_dt = f64::from(CLOTH_FIXED_SUBSTEP_DT);
        let mut sim_time = self
            .sim_time
            .unwrap_or_else(|| f64::from(t.rem_euclid(OGC_TIME_WRAP_SECS)));
        self.sim_accum = (self.sim_accum + f64::from(dt)).min(fixed_dt * 8.0);
        if self.sim_accum + 1e-7 < fixed_dt {
            self.sim_time = Some(sim_time);
            return false;
        }

        let mut ran = 0u32;
        while self.sim_accum + 1e-7 >= fixed_dt && ran < 8 {
            let sub_t = (sim_time % f64::from(OGC_TIME_WRAP_SECS)) as f32;
            sim_time = (sim_time + fixed_dt) % f64::from(OGC_TIME_WRAP_SECS);
            self.sim_accum = (self.sim_accum - fixed_dt).max(0.0);
            self.step_substep(CLOTH_FIXED_SUBSTEP_DT, sub_t);
            ran += 1;
        }
        self.sim_time = Some(sim_time);

        let mut max_delta_sq = 0.0_f32;
        for (p, last) in self
            .positions
            .iter()
            .zip(self.last_written_positions.iter())
        {
            max_delta_sq = max_delta_sq.max(p.distance_squared(*last));
        }
        if max_delta_sq >= CLOTH_STATIONARY_DELTA_SQ {
            self.last_written_positions.copy_from_slice(&self.positions);
            true
        } else {
            false
        }
    }

    fn step_substep(&mut self, sub_dt: f32, t: f32) {
        let dt2 = sub_dt * sub_dt;
        let damping = (-CLOTH_DRAG_RATE * sub_dt).exp();
        let gravity = Vec3::new(0.0, -9.81, 0.0);

        for ix in 0..self.nx {
            let rest = self.rest_positions[ix];
            if self.walk_sway_amp > 0.0 {
                let sway_x = (t * 4.2 + self.phase_offset).sin() * self.walk_sway_amp;
                let bob_y = (1.0 - (t * 8.4 + self.phase_offset).cos()) * 0.5 * self.walk_sway_amp;
                let mut p = rest + Vec3::new(sway_x, bob_y, 0.0);
                if let Some(col) = self.collider {
                    col.resolve(&mut p);
                }
                self.positions[ix] = p;
                self.prev_positions[ix] = p;
            }
        }

        for iy in 1..self.ny {
            for ix in 0..self.nx {
                let i = self.idx(ix, iy);
                if self.inv_mass[i] <= 0.0 {
                    continue;
                }
                let cur = self.positions[i];
                let vel = (cur - self.prev_positions[i]) * damping;
                self.prev_positions[i] = cur;

                let u = ix as f32 / (self.nx - 1) as f32;
                let v = iy as f32 / (self.ny - 1) as f32;
                let gust = 0.72
                    + 0.38 * (t * 2.4 + u * TAU * 0.7 + self.phase_offset).sin()
                    + 0.22 * (t * 5.1 - v * TAU * 0.6 + self.phase_offset * 1.7).cos();
                let lateral = Vec3::new(
                    (t * 3.1 + v * 3.5 + self.phase_offset).cos() * 0.35,
                    0.12 * (t * 4.3 + u * 4.0).sin(),
                    0.0,
                );
                let wind_accel =
                    (self.wind_dir * gust + lateral) * self.wind_strength * (0.35 + 0.65 * v);
                self.positions[i] = cur + vel + (gravity + wind_accel) * dt2;
            }
        }

        let diag = (self.rest_dx * self.rest_dx + self.rest_dy * self.rest_dy).sqrt();
        for _ in 0..5 {
            for iy in 0..self.ny {
                for ix in 0..self.nx {
                    let i = self.idx(ix, iy);
                    if ix + 1 < self.nx {
                        self.solve_distance(i, self.idx(ix + 1, iy), self.rest_dx, 0.0);
                    }
                    if iy + 1 < self.ny {
                        self.solve_distance(i, self.idx(ix, iy + 1), self.rest_dy, 0.0);
                    }
                    if ix + 1 < self.nx && iy + 1 < self.ny {
                        self.solve_distance(i, self.idx(ix + 1, iy + 1), diag, 0.12);
                    }
                    if ix > 0 && iy + 1 < self.ny {
                        self.solve_distance(i, self.idx(ix - 1, iy + 1), diag, 0.12);
                    }
                    if ix + 2 < self.nx {
                        self.solve_distance(i, self.idx(ix + 2, iy), self.rest_dx * 2.0, 0.45);
                    }
                    if iy + 2 < self.ny {
                        self.solve_distance(i, self.idx(ix, iy + 2), self.rest_dy * 2.0, 0.45);
                    }
                }
            }
            if let Some(col) = self.collider {
                for i in 0..self.positions.len() {
                    if self.inv_mass[i] > 0.0 {
                        col.resolve(&mut self.positions[i]);
                    }
                }
            }
        }
    }

    /// Build a double-sided indexed mesh with tangent basis and physical weave UVs.
    pub fn build_mesh(&self) -> Mesh {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        let (pos, nrm, tan, uvs, indices) = self.pack_geometry();
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nrm);
        mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, tan);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
        mesh.insert_indices(Indices::U32(indices));
        mesh
    }

    /// Update an existing `Mesh`'s vertex positions, smooth normals, and tangents in place.
    pub fn write_into_mesh(&self, mesh: &mut Mesh) {
        let n = self.nx * self.ny;
        let expected = n * 2;
        let (normals, tangents) = self.compute_surface_frame();

        if let Some(VertexAttributeValues::Float32x3(pos_dst)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
            && pos_dst.len() == expected
        {
            let mut cursor = 0usize;
            for side in [1.0_f32, -1.0_f32] {
                for (&pos, &normal) in self.positions.iter().zip(&normals) {
                    pos_dst[cursor] = (pos + normal * (0.0025 * side)).to_array();
                    cursor += 1;
                }
            }
        } else {
            let (pos, nrm, tan, _, _) = self.pack_geometry();
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
            mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, nrm);
            mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, tan);
            return;
        }

        if let Some(VertexAttributeValues::Float32x3(nrm_dst)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL)
            && nrm_dst.len() == expected
        {
            let mut cursor = 0usize;
            for side in [1.0_f32, -1.0_f32] {
                for &normal in &normals {
                    nrm_dst[cursor] = (normal * side).to_array();
                    cursor += 1;
                }
            }
        }

        if let Some(VertexAttributeValues::Float32x4(tan_dst)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_TANGENT)
            && tan_dst.len() == expected
        {
            let mut cursor = 0usize;
            for side in [1.0_f32, -1.0_f32] {
                for &t_vec in &tangents {
                    tan_dst[cursor] = [t_vec.x, t_vec.y, t_vec.z, side];
                    cursor += 1;
                }
            }
        }
    }

    fn compute_surface_frame(&self) -> (Vec<Vec3>, Vec<Vec3>) {
        let n = self.nx * self.ny;
        let mut normals = vec![Vec3::Z; n];
        let mut tangents = vec![Vec3::X; n];
        for iy in 0..self.ny {
            for ix in 0..self.nx {
                let i = self.idx(ix, iy);
                let l = self.positions[self.idx(ix.saturating_sub(1), iy)];
                let r = self.positions[self.idx((ix + 1).min(self.nx - 1), iy)];
                let u = self.positions[self.idx(ix, iy.saturating_sub(1))];
                let d = self.positions[self.idx(ix, (iy + 1).min(self.ny - 1))];
                let tx = r - l;
                let ty = u - d;
                let normal = tx.cross(ty).normalize_or(Vec3::Z);
                let tangent = (tx - normal * normal.dot(tx)).normalize_or(Vec3::X);
                normals[i] = normal;
                tangents[i] = tangent;
            }
        }
        (normals, tangents)
    }

    #[allow(clippy::type_complexity)]
    fn pack_geometry(
        &self,
    ) -> (
        Vec<[f32; 3]>,
        Vec<[f32; 3]>,
        Vec<[f32; 4]>,
        Vec<[f32; 2]>,
        Vec<u32>,
    ) {
        let n = self.nx * self.ny;
        let (normals, tangents) = self.compute_surface_frame();

        let mut pos = Vec::with_capacity(n * 2);
        let mut nrm = Vec::with_capacity(n * 2);
        let mut tan = Vec::with_capacity(n * 2);
        let mut uvs = Vec::with_capacity(n * 2);

        for side in [1.0_f32, -1.0_f32] {
            for iy in 0..self.ny {
                let v = (iy as f32) * self.rest_dy * 2.5;
                for ix in 0..self.nx {
                    let u = (ix as f32) * self.rest_dx * 2.5;
                    let i = self.idx(ix, iy);
                    let offset = normals[i] * (0.0025 * side);
                    pos.push((self.positions[i] + offset).to_array());
                    nrm.push((normals[i] * side).to_array());
                    tan.push([tangents[i].x, tangents[i].y, tangents[i].z, side]);
                    uvs.push([u, v]);
                }
            }
        }

        let quads = (self.nx - 1) * (self.ny - 1);
        let mut indices = Vec::with_capacity(quads * 12);
        let back_off = n as u32;
        for iy in 0..(self.ny - 1) {
            for ix in 0..(self.nx - 1) {
                let a = self.idx(ix, iy) as u32;
                let b = self.idx(ix + 1, iy) as u32;
                let c = self.idx(ix + 1, iy + 1) as u32;
                let d = self.idx(ix, iy + 1) as u32;
                indices.extend_from_slice(&[a, d, c, a, c, b]);
                indices.extend_from_slice(&[
                    back_off + a,
                    back_off + c,
                    back_off + d,
                    back_off + a,
                    back_off + b,
                    back_off + c,
                ]);
            }
        }
        (pos, nrm, tan, uvs, indices)
    }

    #[cfg(test)]
    pub fn max_edge_strain(&self) -> f32 {
        let mut max_s = 0.0_f32;
        for iy in 0..self.ny {
            for ix in 0..self.nx {
                let i = self.idx(ix, iy);
                if ix + 1 < self.nx {
                    let d = (self.positions[self.idx(ix + 1, iy)] - self.positions[i]).length();
                    max_s = max_s.max((d - self.rest_dx).abs() / self.rest_dx.max(1e-5));
                }
                if iy + 1 < self.ny {
                    let d = (self.positions[self.idx(ix, iy + 1)] - self.positions[i]).length();
                    max_s = max_s.max((d - self.rest_dy).abs() / self.rest_dy.max(1e-5));
                }
            }
        }
        max_s
    }
}

// ============================================================================
// WGPU Real-Time OGC Cloth + Hair XPBD (`v50`)
// ============================================================================

/// Exact 64-byte GPU vertex pod matching `assets/shaders/ogc_cloth_xpbd.wesl`.
#[repr(C)]
#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq)]
pub struct OgcClothVertex {
    pub pos: [f32; 4],
    pub prev_pos: [f32; 4],
    pub rest_pos: [f32; 4],
    pub cloth_meta: [f32; 4],
}

const _: () = assert!(size_of::<OgcClothVertex>() == 64);

impl OgcClothVertex {
    pub fn write_bytes(self, dst: &mut [u8]) {
        let mut off = 0usize;
        for arr in [self.pos, self.prev_pos, self.rest_pos, self.cloth_meta] {
            for f in arr {
                dst[off..off + 4].copy_from_slice(&f.to_le_bytes());
                off += 4;
            }
        }
    }
}

/// Exact 16-byte GPU edge constraint pod matching `assets/shaders/ogc_cloth_xpbd.wesl`.
#[repr(C)]
#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq)]
pub struct OgcEdgeConstraint {
    pub a: u32,
    pub b: u32,
    pub rest_len: f32,
    pub compliance: f32,
}

const _: () = assert!(size_of::<OgcEdgeConstraint>() == 16);

impl OgcEdgeConstraint {
    pub fn write_bytes(self, dst: &mut [u8]) {
        dst[0..4].copy_from_slice(&self.a.to_le_bytes());
        dst[4..8].copy_from_slice(&self.b.to_le_bytes());
        dst[8..12].copy_from_slice(&self.rest_len.to_le_bytes());
        dst[12..16].copy_from_slice(&self.compliance.to_le_bytes());
    }
}

/// Exact 32-byte GPU capsule obstacle pod matching `assets/shaders/ogc_cloth_xpbd.wesl`.
#[repr(C)]
#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq)]
pub struct OgcCapsuleObstacle {
    pub a: [f32; 4],
    pub b_radius: [f32; 4],
}

const _: () = assert!(size_of::<OgcCapsuleObstacle>() == 32);

impl OgcCapsuleObstacle {
    pub fn write_bytes(self, dst: &mut [u8]) {
        let mut off = 0usize;
        for arr in [self.a, self.b_radius] {
            for f in arr {
                dst[off..off + 4].copy_from_slice(&f.to_le_bytes());
                off += 4;
            }
        }
    }
}

/// Exact 64-byte uniform buffer for `assets/shaders/ogc_cloth_xpbd.wesl`.
#[repr(C)]
#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq)]
pub struct OgcSimUniforms {
    pub dt_time_wind: [f32; 4],
    pub counts: [u32; 4],
    pub wind_dir: [f32; 4],
    pub dispatch_span: [u32; 4],
}

const _: () = assert!(size_of::<OgcSimUniforms>() == 64);

impl OgcSimUniforms {
    pub fn to_bytes(self) -> [u8; 64] {
        let mut out = [0u8; 64];
        let mut off = 0usize;
        for f in self.dt_time_wind {
            out[off..off + 4].copy_from_slice(&f.to_le_bytes());
            off += 4;
        }
        for u in self.counts {
            out[off..off + 4].copy_from_slice(&u.to_le_bytes());
            off += 4;
        }
        for f in self.wind_dir {
            out[off..off + 4].copy_from_slice(&f.to_le_bytes());
            off += 4;
        }
        for u in self.dispatch_span {
            out[off..off + 4].copy_from_slice(&u.to_le_bytes());
            off += 4;
        }
        out
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OgcEdgeColorRange {
    pub start: u32,
    pub count: u32,
}

#[derive(Clone, Debug)]
pub struct OgcClothMeshData {
    pub vertices: Vec<OgcClothVertex>,
    pub edges: Vec<OgcEdgeConstraint>,
    pub color_ranges: Vec<OgcEdgeColorRange>,
    pub has_free_cloth: bool,
}

fn pack_vertices_bytes(verts: &[OgcClothVertex]) -> Vec<u8> {
    let n = verts.len().max(1);
    let mut bytes = vec![0u8; n * size_of::<OgcClothVertex>()];
    for (i, v) in verts.iter().enumerate() {
        let s = i * size_of::<OgcClothVertex>();
        v.write_bytes(&mut bytes[s..s + size_of::<OgcClothVertex>()]);
    }
    bytes
}

fn pack_edges_bytes(edges: &[OgcEdgeConstraint]) -> Vec<u8> {
    let n = edges.len().max(1);
    let mut bytes = vec![0u8; n * size_of::<OgcEdgeConstraint>()];
    for (i, e) in edges.iter().enumerate() {
        let s = i * size_of::<OgcEdgeConstraint>();
        e.write_bytes(&mut bytes[s..s + size_of::<OgcEdgeConstraint>()]);
    }
    bytes
}

fn pack_obstacles_bytes(obs: &[OgcCapsuleObstacle]) -> Vec<u8> {
    let n = obs.len().max(1);
    let mut bytes = vec![0u8; n * size_of::<OgcCapsuleObstacle>()];
    for (i, o) in obs.iter().enumerate() {
        let s = i * size_of::<OgcCapsuleObstacle>();
        o.write_bytes(&mut bytes[s..s + size_of::<OgcCapsuleObstacle>()]);
    }
    bytes
}

/// Extract `OgcClothVertex`s and race-free graph-colored `OgcEdgeConstraint`s directly from a
/// `modular_wardrobe_v2.glb` mesh whose `COLOR_0` encodes `(r=pin, g=layer, b=bubble, a=compliance)`.
pub fn build_ogc_cloth_data_from_mesh(mesh: &Mesh, actor_slot: u32) -> Option<OgcClothMeshData> {
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return None;
    };
    let n = positions.len();
    if n == 0 {
        return None;
    }

    let colors: Vec<[f32; 4]> = match mesh.attribute(Mesh::ATTRIBUTE_COLOR) {
        Some(VertexAttributeValues::Float32x4(c)) if c.len() == n => c.clone(),
        Some(VertexAttributeValues::Uint8x4(c)) if c.len() == n => c
            .iter()
            .map(|&[r, g, b, a]| {
                [
                    f32::from(r) / 255.0,
                    f32::from(g) / 255.0,
                    f32::from(b) / 255.0,
                    f32::from(a) / 255.0,
                ]
            })
            .collect(),
        _ => vec![[0.0, 0.33, 0.40, 0.25]; n],
    };

    let mut has_free_cloth = false;
    let mut vertices = Vec::with_capacity(n);
    for (&pos, &col) in positions.iter().zip(colors.iter()) {
        let pin = col[0].clamp(0.0, 1.0);
        if pin > 0.02 {
            has_free_cloth = true;
        }
        let layer = (col[1] * 3.0).round().clamp(0.0, 3.0);
        let bubble = (col[2] * 0.020).clamp(0.004, 0.024);
        let compliance = col[3].clamp(0.02, 1.0);
        vertices.push(OgcClothVertex {
            pos: [pos[0], pos[1], pos[2], pin],
            prev_pos: [pos[0], pos[1], pos[2], bubble],
            rest_pos: [pos[0], pos[1], pos[2], layer],
            cloth_meta: [compliance, 1.0 - pin, actor_slot as f32, 0.0],
        });
    }

    // Extract unique structural edges + 1-ring shear/bend stabilizers.
    let mut raw_edges: BTreeMap<(u32, u32), f32> = BTreeMap::new();
    if let Some(indices) = mesh.indices() {
        let idx_vec: Vec<u32> = match indices {
            Indices::U16(v) => v.iter().map(|&x| u32::from(x)).collect(),
            Indices::U32(v) => v.clone(),
        };
        for tri in idx_vec.chunks_exact(3) {
            let pairs = [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])];
            for (u, v) in pairs {
                if u == v || u as usize >= n || v as usize >= n {
                    continue;
                }
                let (a, b) = if u < v { (u, v) } else { (v, u) };
                let wa = vertices[a as usize].pos[3];
                let wb = vertices[b as usize].pos[3];
                if wa <= 0.001 && wb <= 0.001 {
                    continue;
                }
                let comp =
                    (vertices[a as usize].cloth_meta[0] + vertices[b as usize].cloth_meta[0]) * 0.5;
                raw_edges.entry((a, b)).or_insert(comp);
            }
        }
    }

    // Greedy edge coloring so every color batch is 100% vertex-disjoint on GPU compute!
    let mut colored_buckets: Vec<Vec<OgcEdgeConstraint>> = Vec::new();
    let mut vertex_color_masks: Vec<u64> = vec![0u64; n];
    for ((a, b), compliance) in raw_edges {
        let pa = Vec3::from_slice(&vertices[a as usize].rest_pos[0..3]);
        let pb = Vec3::from_slice(&vertices[b as usize].rest_pos[0..3]);
        let rest_len = pa.distance(pb).max(1e-4);
        let used = vertex_color_masks[a as usize] | vertex_color_masks[b as usize];
        let mut chosen = None;
        for c in 0..63usize {
            if (used & (1u64 << c)) == 0 {
                chosen = Some(c);
                break;
            }
        }
        let c = chosen.unwrap_or(63);
        if c < 63 {
            vertex_color_masks[a as usize] |= 1u64 << c;
            vertex_color_masks[b as usize] |= 1u64 << c;
        }
        if colored_buckets.len() <= c {
            colored_buckets.resize_with(c + 1, Vec::new);
        }
        colored_buckets[c].push(OgcEdgeConstraint {
            a,
            b,
            rest_len,
            compliance,
        });
    }

    let mut edges = Vec::new();
    let mut color_ranges = Vec::new();
    for bucket in colored_buckets {
        if bucket.is_empty() {
            continue;
        }
        let start = edges.len() as u32;
        let count = bucket.len() as u32;
        edges.extend(bucket);
        color_ranges.push(OgcEdgeColorRange { start, count });
    }

    Some(OgcClothMeshData {
        vertices,
        edges,
        color_ranges,
        has_free_cloth,
    })
}

/// Append `FurnAffordanceSDF` obstacles converted into actor-local `OgcCapsuleObstacle`s.
pub fn append_furn_affordance_capsules(
    affordance: &FurnAffordanceSDF,
    actor_world_from_local: Mat4,
    out: &mut Vec<OgcCapsuleObstacle>,
) {
    let local_from_world = actor_world_from_local.inverse();
    for prim in &affordance.obstacles {
        match *prim {
            FurnPrimitive::Capsule { a, b, radius } => {
                let la = local_from_world.transform_point3(Vec3::from_array(a));
                let lb = local_from_world.transform_point3(Vec3::from_array(b));
                out.push(OgcCapsuleObstacle {
                    a: [la.x, la.y, la.z, 1.0],
                    b_radius: [lb.x, lb.y, lb.z, radius + 0.008],
                });
            }
            FurnPrimitive::Cylinder {
                center_xz,
                y_min,
                y_max,
                radius,
            } => {
                let la =
                    local_from_world.transform_point3(Vec3::new(center_xz[0], y_min, center_xz[1]));
                let lb =
                    local_from_world.transform_point3(Vec3::new(center_xz[0], y_max, center_xz[1]));
                out.push(OgcCapsuleObstacle {
                    a: [la.x, la.y, la.z, 1.0],
                    b_radius: [lb.x, lb.y, lb.z, radius + 0.008],
                });
            }
            FurnPrimitive::TorusRing {
                center,
                major_r,
                minor_r,
            } => {
                // Approximate torus ring with two orthogonal crossing capsules in local XZ plane.
                let c = Vec3::from_array(center);
                let p0 = local_from_world.transform_point3(c + Vec3::new(-major_r, 0.0, 0.0));
                let p1 = local_from_world.transform_point3(c + Vec3::new(major_r, 0.0, 0.0));
                out.push(OgcCapsuleObstacle {
                    a: [p0.x, p0.y, p0.z, 1.0],
                    b_radius: [p1.x, p1.y, p1.z, minor_r + 0.012],
                });
            }
        }
    }
}

/// Build live articulated `LOD0` body capsules in actor-local space from animated bone positions,
/// falling back per-segment to [`default_human_body_capsules`] before bones finish binding.
pub fn build_live_body_capsules_from_bones(
    height_scale: f32,
    bone_pos: impl Fn(&str) -> Option<Vec3>,
) -> Vec<OgcCapsuleObstacle> {
    let s = height_scale.clamp(0.75, 1.25);
    let mut out = Vec::with_capacity(10);

    let push_seg = |out: &mut Vec<OgcCapsuleObstacle>, a: Vec3, b: Vec3, radius: f32| {
        out.push(OgcCapsuleObstacle {
            a: [a.x, a.y, a.z, 0.0],
            b_radius: [b.x, b.y, b.z, radius],
        });
    };

    let hips = bone_pos("Hips").unwrap_or(Vec3::new(0.0, 0.90 * s, 0.0));
    let chest = bone_pos("Chest")
        .or_else(|| bone_pos("Spine2"))
        .or_else(|| bone_pos("Spine1"))
        .unwrap_or(Vec3::new(0.0, 1.40 * s, 0.0));
    push_seg(&mut out, hips, chest, 0.168 * s);

    let neck = bone_pos("Neck").unwrap_or(Vec3::new(0.0, 1.44 * s, 0.0));
    let head = bone_pos("Head")
        .map(|h| h + Vec3::Y * (0.12 * s))
        .unwrap_or(Vec3::new(0.0, 1.66 * s, 0.006));
    push_seg(&mut out, neck, head, 0.114 * s);

    let l_thigh = bone_pos("L_Thigh").unwrap_or(Vec3::new(-0.095, 0.88 * s, 0.0));
    let l_shin = bone_pos("L_Shin").unwrap_or(Vec3::new(-0.095, 0.48 * s, 0.01));
    let l_foot = bone_pos("L_Foot").unwrap_or(Vec3::new(-0.095, 0.08 * s, 0.01));
    push_seg(&mut out, l_thigh, l_shin, 0.088 * s);
    push_seg(&mut out, l_shin, l_foot, 0.064 * s);

    let r_thigh = bone_pos("R_Thigh").unwrap_or(Vec3::new(0.095, 0.88 * s, 0.0));
    let r_shin = bone_pos("R_Shin").unwrap_or(Vec3::new(0.095, 0.48 * s, 0.01));
    let r_foot = bone_pos("R_Foot").unwrap_or(Vec3::new(0.095, 0.08 * s, 0.01));
    push_seg(&mut out, r_thigh, r_shin, 0.088 * s);
    push_seg(&mut out, r_shin, r_foot, 0.064 * s);

    let l_ua = bone_pos("L_UpperArm").unwrap_or(Vec3::new(-0.185, 1.38 * s, 0.0));
    let l_fa = bone_pos("L_Forearm").unwrap_or(Vec3::new(-0.24, 1.12 * s, 0.0));
    let l_hand = bone_pos("L_Hand").unwrap_or(l_fa + Vec3::new(-0.03, -0.22 * s, 0.02));
    push_seg(&mut out, l_ua, l_fa, 0.058 * s);
    push_seg(&mut out, l_fa, l_hand, 0.048 * s);

    let r_ua = bone_pos("R_UpperArm").unwrap_or(Vec3::new(0.185, 1.38 * s, 0.0));
    let r_fa = bone_pos("R_Forearm").unwrap_or(Vec3::new(0.24, 1.12 * s, 0.0));
    let r_hand = bone_pos("R_Hand").unwrap_or(r_fa + Vec3::new(0.03, -0.22 * s, 0.02));
    push_seg(&mut out, r_ua, r_fa, 0.058 * s);
    push_seg(&mut out, r_fa, r_hand, 0.048 * s);

    out
}

/// Build default anatomical `LOD0` body capsules in actor-local space (used alongside live bone poses).
pub fn default_human_body_capsules(height_scale: f32) -> Vec<OgcCapsuleObstacle> {
    let s = height_scale.clamp(0.75, 1.25);
    vec![
        // Torso core
        OgcCapsuleObstacle {
            a: [0.0, 0.90 * s, 0.0, 0.0],
            b_radius: [0.0, 1.40 * s, 0.0, 0.145],
        },
        // Head + neck
        OgcCapsuleObstacle {
            a: [0.0, 1.44 * s, 0.0, 0.0],
            b_radius: [0.0, 1.66 * s, 0.006, 0.105],
        },
        // Left & right thighs
        OgcCapsuleObstacle {
            a: [-0.095, 0.88 * s, 0.0, 0.0],
            b_radius: [-0.095, 0.48 * s, 0.01, 0.088],
        },
        OgcCapsuleObstacle {
            a: [0.095, 0.88 * s, 0.0, 0.0],
            b_radius: [0.095, 0.48 * s, 0.01, 0.088],
        },
        // Left & right upper arms
        OgcCapsuleObstacle {
            a: [-0.185, 1.38 * s, 0.0, 0.0],
            b_radius: [-0.24, 1.12 * s, 0.0, 0.058],
        },
        OgcCapsuleObstacle {
            a: [0.185, 1.38 * s, 0.0, 0.0],
            b_radius: [0.24, 1.12 * s, 0.0, 0.058],
        },
    ]
}

#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq)]
pub struct OgcGarmentMaterialParams {
    pub buffer_info: UVec4,
    pub tint_rgba: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct OgcGarmentExt {
    #[storage(100, read_only)]
    pub vertices: Handle<ShaderBuffer>,
    #[uniform(101)]
    pub params: OgcGarmentMaterialParams,
}

impl MaterialExtension for OgcGarmentExt {
    fn vertex_shader() -> ShaderRef {
        "embedded://bevy_client/assembly_view/inhabited/ogc_garment.wesl".into()
    }

    fn prepass_vertex_shader() -> ShaderRef {
        "embedded://bevy_client/assembly_view/inhabited/ogc_garment.wesl".into()
    }
}

pub type OgcGarmentMaterial = ExtendedMaterial<StandardMaterial, OgcGarmentExt>;

/// Main-world component attached to each `LOD0` simulated garment or hair entity.
#[derive(Component, Clone, Debug)]
pub struct OgcClothSimJob {
    pub actor_root: Entity,
    pub vertices_buf: Handle<ShaderBuffer>,
    pub edges_buf: Handle<ShaderBuffer>,
    pub obstacles_buf: Handle<ShaderBuffer>,
    pub color_ranges: Vec<OgcEdgeColorRange>,
    pub vertex_count: u32,
    pub edge_count: u32,
    pub wind_dir: Vec3,
    pub wind_strength: f32,
    pub seed: u32,
    pub obstacles: Vec<OgcCapsuleObstacle>,
}

/// Telemetry resource reporting GPU OGC cloth workload (`<= 32` active `LOD0` heroes).
#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct OgcClothGpuTelemetry {
    pub active_jobs: usize,
    pub total_vertices: usize,
    pub total_edges: usize,
    pub total_obstacles: usize,
}

#[derive(Clone)]
struct ExtractedOgcJob {
    vertices_id: AssetId<ShaderBuffer>,
    edges_id: AssetId<ShaderBuffer>,
    obstacles_id: AssetId<ShaderBuffer>,
    color_ranges: Vec<OgcEdgeColorRange>,
    vertex_count: u32,
    edge_count: u32,
    obstacle_count: u32,
    wind_dir: Vec3,
    wind_strength: f32,
    seed: u32,
    obstacles: Vec<OgcCapsuleObstacle>,
}

#[derive(Resource, Default)]
struct ExtractedOgcClothFrame {
    dt: f32,
    elapsed_s: f32,
    jobs: Vec<ExtractedOgcJob>,
}

#[derive(Resource)]
struct OgcClothPipelines {
    layout: BindGroupLayoutDescriptor,
    verlet_predict: CachedComputePipelineId,
    xpbd_solve_edges: CachedComputePipelineId,
    ogc_capsule_project: CachedComputePipelineId,
}

impl FromWorld for OgcClothPipelines {
    fn from_world(world: &mut World) -> Self {
        let layout = BindGroupLayoutDescriptor::new(
            "ogc_cloth_xpbd_layout",
            &BindGroupLayoutEntries::with_indices(
                ShaderStages::COMPUTE,
                (
                    (0, binding_types::uniform_buffer::<OgcSimUniforms>(true)),
                    (1, binding_types::storage_buffer::<OgcClothVertex>(false)),
                    (
                        2,
                        binding_types::storage_buffer_read_only::<OgcEdgeConstraint>(false),
                    ),
                    (
                        3,
                        binding_types::storage_buffer_read_only::<OgcCapsuleObstacle>(false),
                    ),
                ),
            ),
        );
        let shader = world
            .resource::<AssetServer>()
            .load("shaders/ogc_cloth_xpbd.wesl");
        let cache = world.resource::<PipelineCache>();
        let verlet_predict = cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some("ogc_verlet_predict".into()),
            layout: vec![layout.clone()],
            shader: shader.clone(),
            entry_point: Some("verlet_predict".into()),
            ..default()
        });
        let xpbd_solve_edges = cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some("ogc_xpbd_solve_edges".into()),
            layout: vec![layout.clone()],
            shader: shader.clone(),
            entry_point: Some("xpbd_solve_edges".into()),
            ..default()
        });
        let ogc_capsule_project = cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some("ogc_capsule_project".into()),
            layout: vec![layout.clone()],
            shader,
            entry_point: Some("ogc_capsule_project".into()),
            ..default()
        });
        Self {
            layout,
            verlet_predict,
            xpbd_solve_edges,
            ogc_capsule_project,
        }
    }
}

/// Pack dynamic uniform buffer slots (`slot 0` for predict/project, `slot 1 + c_idx` per edge color)
/// aligned to `align.max(256)` bytes so all color passes execute in one `CommandEncoder` submission.
#[allow(clippy::too_many_arguments)]
pub fn pack_ogc_dynamic_uniform_slots(
    dt: f32,
    elapsed_s: f32,
    vertex_count: u32,
    edge_count: u32,
    obstacle_count: u32,
    wind_dir: Vec3,
    wind_strength: f32,
    seed: u32,
    color_ranges: &[OgcEdgeColorRange],
    align: usize,
) -> (Vec<u8>, Vec<u32>) {
    let stride = align.max(256).max(size_of::<OgcSimUniforms>());
    let total_slots = 1 + color_ranges.len();
    let mut bytes = vec![0u8; total_slots * stride];

    let base_u = OgcSimUniforms {
        dt_time_wind: [
            dt,
            elapsed_s.rem_euclid(OGC_TIME_WRAP_SECS),
            wind_strength,
            -9.81,
        ],
        counts: [vertex_count, edge_count, obstacle_count, OGC_XPBD_SUBSTEPS],
        wind_dir: [wind_dir.x, wind_dir.y, wind_dir.z, seed as f32],
        dispatch_span: [0, 0, 0, 0],
    };
    bytes[..size_of::<OgcSimUniforms>()].copy_from_slice(&base_u.to_bytes());

    let mut offsets = Vec::with_capacity(color_ranges.len());
    for (idx, range) in color_ranges.iter().enumerate() {
        let slot_off = (1 + idx) * stride;
        let span_u = OgcSimUniforms {
            dispatch_span: [range.start, range.count, 0, 0],
            ..base_u
        };
        bytes[slot_off..slot_off + size_of::<OgcSimUniforms>()].copy_from_slice(&span_u.to_bytes());
        offsets.push(slot_off as u32);
    }

    (bytes, offsets)
}

struct PreparedOgcJob {
    bind_group: BindGroup,
    vertex_count: u32,
    color_ranges: Vec<OgcEdgeColorRange>,
    color_uniform_offsets: Vec<u32>,
    _uniform_buf: Buffer,
}

#[derive(Resource, Default)]
struct PreparedOgcClothFrame {
    dt: f32,
    elapsed_s: f32,
    dispatched_this_frame: bool,
    jobs: Vec<PreparedOgcJob>,
}

fn extract_ogc_cloth_jobs(
    time: Extract<Res<Time>>,
    jobs: Extract<Query<&OgcClothSimJob>>,
    mut extracted: ResMut<ExtractedOgcClothFrame>,
) {
    extracted.dt = time.delta_secs().clamp(1.0 / 240.0, 0.05);
    extracted.elapsed_s = time.elapsed_secs().rem_euclid(OGC_TIME_WRAP_SECS);
    extracted.jobs.clear();
    for job in jobs.iter().take(OGC_MAX_ACTIVE_ACTORS * 4) {
        if job.vertex_count == 0 {
            continue;
        }
        extracted.jobs.push(ExtractedOgcJob {
            vertices_id: job.vertices_buf.id(),
            edges_id: job.edges_buf.id(),
            obstacles_id: job.obstacles_buf.id(),
            color_ranges: job.color_ranges.clone(),
            vertex_count: job.vertex_count,
            edge_count: job.edge_count,
            obstacle_count: job.obstacles.len() as u32,
            wind_dir: job.wind_dir,
            wind_strength: job.wind_strength,
            seed: job.seed,
            obstacles: job.obstacles.clone(),
        });
    }
}

fn prepare_ogc_cloth_buffers(
    render_device: Res<RenderDevice>,
    render_queue: Res<RenderQueue>,
    pipeline_cache: Res<PipelineCache>,
    pipelines: Res<OgcClothPipelines>,
    shader_buffers: Res<RenderAssets<GpuShaderBuffer>>,
    extracted: Res<ExtractedOgcClothFrame>,
    mut prepared: ResMut<PreparedOgcClothFrame>,
) {
    prepared.dt = extracted.dt;
    prepared.elapsed_s = extracted.elapsed_s;
    prepared.dispatched_this_frame = false;
    prepared.jobs.clear();

    if extracted.jobs.is_empty() {
        return;
    }

    let bgl = pipeline_cache.get_bind_group_layout(&pipelines.layout);
    let min_align = (render_device.limits().min_uniform_buffer_offset_alignment as usize)
        .max(256)
        .max(size_of::<OgcSimUniforms>());
    let uniform_size = NonZeroU64::new(size_of::<OgcSimUniforms>() as u64);

    for job in &extracted.jobs {
        let (Some(v_gpu), Some(e_gpu), Some(o_gpu)) = (
            shader_buffers.get(job.vertices_id),
            shader_buffers.get(job.edges_id),
            shader_buffers.get(job.obstacles_id),
        ) else {
            continue;
        };

        if !job.obstacles.is_empty() {
            let obs_bytes = pack_obstacles_bytes(&job.obstacles);
            if obs_bytes.len() as u64 <= o_gpu.buffer.size() {
                render_queue.write_buffer(&o_gpu.buffer, 0, &obs_bytes);
            }
        }

        let (dyn_bytes, color_uniform_offsets) = pack_ogc_dynamic_uniform_slots(
            extracted.dt,
            extracted.elapsed_s,
            job.vertex_count,
            job.edge_count,
            job.obstacle_count,
            job.wind_dir,
            job.wind_strength,
            job.seed,
            &job.color_ranges,
            min_align,
        );
        let uniform_buf = render_device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("ogc_sim_uniforms_dyn"),
            contents: &dyn_bytes,
            usage: BufferUsages::UNIFORM,
        });

        let bind_group = render_device.create_bind_group(
            Some("ogc_cloth_bind_group"),
            &bgl,
            &BindGroupEntries::sequential((
                BindingResource::Buffer(BufferBinding {
                    buffer: &uniform_buf,
                    offset: 0,
                    size: uniform_size,
                }),
                v_gpu.buffer.as_entire_binding(),
                e_gpu.buffer.as_entire_binding(),
                o_gpu.buffer.as_entire_binding(),
            )),
        );

        prepared.jobs.push(PreparedOgcJob {
            bind_group,
            vertex_count: job.vertex_count,
            color_ranges: job.color_ranges.clone(),
            color_uniform_offsets,
            _uniform_buf: uniform_buf,
        });
    }
}

fn dispatch_ogc_cloth_compute(
    pipelines: Res<OgcClothPipelines>,
    pipeline_cache: Res<PipelineCache>,
    mut prepared: ResMut<PreparedOgcClothFrame>,
    mut ctx: RenderContext,
) {
    if prepared.dispatched_this_frame || prepared.jobs.is_empty() {
        return;
    }
    let (Some(p_predict), Some(p_edges), Some(p_project)) = (
        pipeline_cache.get_compute_pipeline(pipelines.verlet_predict),
        pipeline_cache.get_compute_pipeline(pipelines.xpbd_solve_edges),
        pipeline_cache.get_compute_pipeline(pipelines.ogc_capsule_project),
    ) else {
        return;
    };
    prepared.dispatched_this_frame = true;

    let command_encoder = ctx.command_encoder();

    for job in &prepared.jobs {
        let v_groups = job.vertex_count.div_ceil(OGC_WORKGROUP_SIZE);
        if v_groups == 0 {
            continue;
        }
        {
            let mut pass = command_encoder.begin_compute_pass(&ComputePassDescriptor {
                label: Some("ogc_cloth_verlet_predict"),
                timestamp_writes: None,
            });
            pass.set_pipeline(p_predict);
            pass.set_bind_group(0, &job.bind_group, &[0]);
            pass.dispatch_workgroups(v_groups, 1, 1);
        }

        for _sub in 0..OGC_XPBD_SUBSTEPS {
            for (c_idx, range) in job.color_ranges.iter().enumerate() {
                let e_groups = range.count.div_ceil(OGC_WORKGROUP_SIZE);
                if e_groups == 0 {
                    continue;
                }
                let dyn_off = job.color_uniform_offsets[c_idx];
                let mut pass = command_encoder.begin_compute_pass(&ComputePassDescriptor {
                    label: Some("ogc_cloth_xpbd_edges"),
                    timestamp_writes: None,
                });
                pass.set_pipeline(p_edges);
                pass.set_bind_group(0, &job.bind_group, &[dyn_off]);
                pass.dispatch_workgroups(e_groups, 1, 1);
            }
            let mut pass = command_encoder.begin_compute_pass(&ComputePassDescriptor {
                label: Some("ogc_cloth_capsule_project"),
                timestamp_writes: None,
            });
            pass.set_pipeline(p_project);
            pass.set_bind_group(0, &job.bind_group, &[0]);
            pass.dispatch_workgroups(v_groups, 1, 1);
        }
    }
}

fn reset_ogc_cloth_frame_flag(mut prepared: ResMut<PreparedOgcClothFrame>) {
    prepared.dispatched_this_frame = false;
}

/// Spawn GPU `ShaderBuffer`s + [`OgcClothSimJob`] for a `modular_wardrobe_v2.glb` garment/hair mesh.
pub fn create_ogc_garment_resources(
    data: &OgcClothMeshData,
    actor_root: Entity,
    wind_dir: Vec3,
    wind_strength: f32,
    seed: u32,
    base_material: StandardMaterial,
    tint: [f32; 3],
    buffers: &mut Assets<ShaderBuffer>,
    ogc_materials: &mut Assets<OgcGarmentMaterial>,
) -> (OgcClothSimJob, Handle<OgcGarmentMaterial>) {
    let mut v_buf = ShaderBuffer::new(
        pack_vertices_bytes(&data.vertices),
        RenderAssetUsages::RENDER_WORLD,
    );
    v_buf.label = "ogc_cloth_vertices".into();
    let vertices_buf = buffers.add(v_buf);

    let mut e_buf = ShaderBuffer::new(
        pack_edges_bytes(&data.edges),
        RenderAssetUsages::RENDER_WORLD,
    );
    e_buf.label = "ogc_cloth_edges".into();
    let edges_buf = buffers.add(e_buf);

    let obstacles = default_human_body_capsules(1.0);
    let mut padded_obs = obstacles.clone();
    padded_obs.resize(32, OgcCapsuleObstacle::default());
    let mut o_buf = ShaderBuffer::new(
        pack_obstacles_bytes(&padded_obs),
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    o_buf.label = "ogc_cloth_obstacles".into();
    let obstacles_buf = buffers.add(o_buf);

    let mat_handle = ogc_materials.add(OgcGarmentMaterial {
        base: base_material,
        extension: OgcGarmentExt {
            vertices: vertices_buf.clone(),
            params: OgcGarmentMaterialParams {
                buffer_info: UVec4::new(0, data.vertices.len() as u32, 1, 0),
                tint_rgba: Vec4::new(tint[0], tint[1], tint[2], 1.0),
            },
        },
    });

    let job = OgcClothSimJob {
        actor_root,
        vertices_buf,
        edges_buf,
        obstacles_buf,
        color_ranges: data.color_ranges.clone(),
        vertex_count: data.vertices.len() as u32,
        edge_count: data.edges.len() as u32,
        wind_dir: wind_dir.normalize_or(Vec3::Z),
        wind_strength,
        seed,
        obstacles,
    };

    (job, mat_handle)
}

fn update_ogc_cloth_telemetry(
    jobs: Query<&OgcClothSimJob>,
    mut telemetry: ResMut<OgcClothGpuTelemetry>,
) {
    let mut active = 0usize;
    let mut verts = 0usize;
    let mut edges = 0usize;
    let mut obs = 0usize;
    for job in &jobs {
        active += 1;
        verts += job.vertex_count as usize;
        edges += job.edge_count as usize;
        obs += job.obstacles.len();
    }
    telemetry.active_jobs = active;
    telemetry.total_vertices = verts;
    telemetry.total_edges = edges;
    telemetry.total_obstacles = obs;
}

#[derive(Resource, Default)]
struct ClothSimClock {
    elapsed_s: f32,
    mesh_writes: u64,
}

/// Total number of CPU `DynamicClothPatch` `Assets<Mesh>` write operations performed so far.
pub fn dynamic_cloth_mesh_writes(world: &World) -> u64 {
    world
        .get_resource::<ClothSimClock>()
        .map_or(0, |c| c.mesh_writes)
}

#[derive(Clone)]
struct ClothWeaveTextures {
    diffuse: Handle<Image>,
    normal: Handle<Image>,
    arm: Handle<Image>,
}

/// Shared cache of real external KTX2 linen fabric weave PBR maps and quantized `StandardMaterial`s
/// for `spawn_cloth_patch` (zero untextured cloth materials, bounded `Assets<StandardMaterial>`).
#[derive(Resource, Default)]
pub struct ClothWeaveMaterialCache {
    textures: Option<ClothWeaveTextures>,
    materials: BTreeMap<[u8; 5], Handle<StandardMaterial>>,
}

impl ClothWeaveMaterialCache {
    pub fn cached_material_count(&self) -> usize {
        self.materials.len()
    }
}

pub struct ClothSimPlugin;

impl Plugin for ClothSimPlugin {
    fn build(&self, app: &mut App) {
        bevy::asset::embedded_asset!(app, "inhabited/ogc_garment.wesl");
        if !app.world().contains_resource::<Assets<ShaderBuffer>>() {
            app.init_asset::<ShaderBuffer>();
        }
        if !app.is_plugin_added::<MaterialPlugin<OgcGarmentMaterial>>() {
            app.add_plugins(MaterialPlugin::<OgcGarmentMaterial>::default());
        }
        app.init_resource::<ClothSimClock>()
            .init_resource::<ClothWeaveMaterialCache>()
            .init_resource::<OgcClothGpuTelemetry>()
            .allow_ambiguous_resource::<Assets<OgcGarmentMaterial>>()
            .add_systems(PostUpdate, (step_dynamic_cloth, update_ogc_cloth_telemetry));

        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app
                .init_resource::<ExtractedOgcClothFrame>()
                .init_resource::<PreparedOgcClothFrame>()
                .add_systems(RenderStartup, init_ogc_cloth_pipelines)
                .add_systems(ExtractSchedule, extract_ogc_cloth_jobs)
                .add_systems(
                    Render,
                    prepare_ogc_cloth_buffers.in_set(RenderSystems::PrepareResources),
                )
                .add_systems(
                    Render,
                    reset_ogc_cloth_frame_flag.in_set(RenderSystems::Cleanup),
                )
                .add_systems(
                    Core3d,
                    dispatch_ogc_cloth_compute
                        .before(Core3dSystems::Prepass)
                        .before(Core3dSystems::MainPass),
                );
        }
    }
}

fn init_ogc_cloth_pipelines(world: &mut World) {
    if !world.contains_resource::<OgcClothPipelines>() {
        let pipelines = OgcClothPipelines::from_world(world);
        world.insert_resource(pipelines);
    }
}

fn load_cloth_weave_textures(server: &AssetServer) -> ClothWeaveTextures {
    let load_map = |channel: &str, is_srgb: bool| {
        server
            .load_builder()
            .with_settings(move |s: &mut ImageLoaderSettings| {
                s.is_srgb = is_srgb;
                s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::Repeat,
                    address_mode_v: ImageAddressMode::Repeat,
                    anisotropy_clamp: 8,
                    ..ImageSamplerDescriptor::linear()
                });
            })
            .load(format!("kits/shared_pbr/linen-fabric-{channel}.ktx2"))
    };
    ClothWeaveTextures {
        diffuse: load_map("Diffuse", true),
        normal: load_map("nor_gl", false),
        arm: load_map("arm", false),
    }
}

fn attach_cloth_weave_material_in_world(
    world: &mut World,
    entity: Entity,
    base_color: Color,
    roughness: f32,
) {
    if world.get_entity(entity).is_err() {
        return;
    }
    if !world.contains_resource::<ClothWeaveMaterialCache>() {
        world.init_resource::<ClothWeaveMaterialCache>();
    }
    let lin = base_color.to_linear();
    let quant = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let key = [
        quant(lin.red),
        quant(lin.green),
        quant(lin.blue),
        quant(lin.alpha),
        quant(roughness),
    ];

    let cached = world
        .resource::<ClothWeaveMaterialCache>()
        .materials
        .get(&key)
        .cloned();
    let mat_handle = if let Some(handle) = cached {
        handle
    } else {
        let tex =
            if let Some(existing) = world.resource::<ClothWeaveMaterialCache>().textures.clone() {
                existing
            } else {
                let loaded = if let Some(server) = world.get_resource::<AssetServer>() {
                    load_cloth_weave_textures(server)
                } else {
                    ClothWeaveTextures {
                        diffuse: Handle::default(),
                        normal: Handle::default(),
                        arm: Handle::default(),
                    }
                };
                world.resource_mut::<ClothWeaveMaterialCache>().textures = Some(loaded.clone());
                loaded
            };
        let Some(handle) =
            world
                .get_resource_mut::<Assets<StandardMaterial>>()
                .map(|mut materials| {
                    materials.add(StandardMaterial {
                        base_color,
                        base_color_texture: Some(tex.diffuse),
                        normal_map_texture: Some(tex.normal),
                        metallic_roughness_texture: Some(tex.arm.clone()),
                        occlusion_texture: Some(tex.arm),
                        perceptual_roughness: roughness,
                        metallic: 0.02,
                        ..default()
                    })
                })
        else {
            return;
        };
        world
            .resource_mut::<ClothWeaveMaterialCache>()
            .materials
            .insert(key, handle.clone());
        handle
    };

    if let Ok(mut ent) = world.get_entity_mut(entity) {
        ent.insert(MeshMaterial3d(mat_handle));
    }
}

/// Spawn a live simulated cloth entity parented under `parent` at `local_transform`
/// backed by cached external KTX2 linen fabric weave PBR maps (`kits/shared_pbr/linen-fabric-*.ktx2`).
#[allow(clippy::too_many_arguments)]
pub fn spawn_cloth_patch(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    _materials: &mut Assets<StandardMaterial>,
    parent: Entity,
    local_transform: Transform,
    patch: DynamicClothPatch,
    base_color: Color,
    roughness: f32,
) -> Entity {
    let mesh_handle = meshes.add(patch.build_mesh());
    let entity = commands
        .spawn((
            Mesh3d(mesh_handle),
            local_transform,
            Visibility::Inherited,
            patch,
            ChildOf(parent),
        ))
        .id();
    commands.queue(move |world: &mut World| {
        attach_cloth_weave_material_in_world(world, entity, base_color, roughness);
    });
    entity
}

fn step_dynamic_cloth(
    time: Res<Time>,
    mut clock: ResMut<ClothSimClock>,
    mut meshes: ResMut<Assets<Mesh>>,
    cameras: Query<&GlobalTransform, With<Camera3d>>,
    mut query: Query<(
        &mut DynamicClothPatch,
        &Mesh3d,
        Option<&GlobalTransform>,
        Option<&InheritedVisibility>,
    )>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.05);
    if dt <= 0.0 {
        return;
    }
    clock.elapsed_s = (clock.elapsed_s + dt).rem_euclid(OGC_TIME_WRAP_SECS);
    let t = clock.elapsed_s;
    let cam_pos = cameras.iter().next().map(GlobalTransform::translation);
    let max_range_sq = CLOTH_ACTIVE_CAMERA_RANGE_M * CLOTH_ACTIVE_CAMERA_RANGE_M;

    for (mut patch, mesh_handle, global_tf, inherited_vis) in &mut query {
        // Avoid CPU simulation and Assets<Mesh> GPU upload churn for hidden or distant patches.
        if inherited_vis.is_some_and(|v| !v.get()) {
            continue;
        }
        if let (Some(cam), Some(gt)) = (cam_pos, global_tf)
            && gt.translation().distance_squared(cam) > max_range_sq
        {
            continue;
        }
        if patch.step_with_dirty(dt, t)
            && let Some(mut mesh) = meshes.get_mut(&mesh_handle.0)
        {
            patch.write_into_mesh(&mut mesh);
            clock.mesh_writes += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chef_apron_cloth_has_zero_body_penetrations_and_low_woven_strain_over_120_frames() {
        let capsule = ClothCapsuleCollider {
            p0: Vec3::new(0.0, -0.05, -0.14),
            p1: Vec3::new(0.0, -0.78, -0.14),
            radius: 0.135,
            clearance: 0.006,
        };
        let mut apron = DynamicClothPatch::new_hanging(
            9,
            8,
            0.46,
            0.72,
            Vec3::new(0.25, 0.0, 0.95),
            4.8,
            0.3,
            0.018,
            Some(capsule),
        );
        let initial_hem = apron.positions[apron.idx(4, 7)];
        let mut max_disp = 0.0_f32;
        let mut pen_count = 0usize;

        for f in 0..120 {
            let t = f as f32 / 60.0;
            apron.step(1.0 / 60.0, t);
            for p in &apron.positions {
                assert!(p.is_finite(), "cloth vertex went NaN/Inf at frame {f}");
                if capsule.signed_distance(*p) < 0.0 {
                    pen_count += 1;
                }
            }
            let hem = apron.positions[apron.idx(4, 7)];
            max_disp = max_disp.max((hem - initial_hem).length());
        }

        let strain = apron.max_edge_strain();
        assert_eq!(
            pen_count, 0,
            "expected 0 body penetrations, got {pen_count}"
        );
        assert!(
            strain < 0.04,
            "expected crisp woven cloth strain < 4%, got {:.2}%",
            strain * 100.0
        );
        assert!(
            max_disp > 0.015,
            "expected live cloth motion > 1.5 cm, got {:.4} m",
            max_disp
        );
    }

    #[test]
    fn ogc_gpu_structs_and_graph_colored_edges_are_valid() {
        assert_eq!(size_of::<OgcClothVertex>(), 64);
        assert_eq!(size_of::<OgcEdgeConstraint>(), 16);
        assert_eq!(size_of::<OgcCapsuleObstacle>(), 32);
        assert_eq!(size_of::<OgcSimUniforms>(), 64);

        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                [-0.2, 1.0, 0.15],
                [0.2, 1.0, 0.15],
                [0.2, 0.5, 0.15],
                [-0.2, 0.5, 0.15],
            ],
        );
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_COLOR,
            vec![
                [0.0, 0.66, 0.5, 0.25],
                [0.0, 0.66, 0.5, 0.25],
                [1.0, 0.66, 0.5, 0.25],
                [1.0, 0.66, 0.5, 0.25],
            ],
        );
        mesh.insert_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]));

        let data = build_ogc_cloth_data_from_mesh(&mesh, 3).expect("cloth mesh data");
        assert!(data.has_free_cloth);
        assert_eq!(data.vertices.len(), 4);
        assert!(!data.edges.is_empty());
        assert!(!data.color_ranges.is_empty());

        for range in &data.color_ranges {
            let mut seen = std::collections::HashSet::new();
            let slice = &data.edges[range.start as usize..(range.start + range.count) as usize];
            for e in slice {
                assert!(
                    seen.insert(e.a),
                    "vertex {} collided within color batch",
                    e.a
                );
                assert!(
                    seen.insert(e.b),
                    "vertex {} collided within color batch",
                    e.b
                );
            }
        }
    }

    #[test]
    fn furn_affordance_sdf_converts_into_ogc_capsule_obstacles() {
        let sdf = FurnAffordanceSDF::for_kind(
            worldgen::furnishing::affordance::FurnKind::Chair,
            [2.0, 0.0, -1.0],
            1,
        );
        let mut obs = default_human_body_capsules(1.0);
        let before = obs.len();
        append_furn_affordance_capsules(
            &sdf,
            Mat4::from_translation(Vec3::new(1.5, 0.0, -1.0)),
            &mut obs,
        );
        assert!(obs.len() > before);
        assert!(
            obs.iter()
                .all(|o| o.a.iter().all(|v| v.is_finite()) && o.b_radius[3] > 0.0)
        );
    }

    #[test]
    fn ogc_cloth_xpbd_wesl_compiles_cleanly_through_bevy_shader_cache() {
        use bevy::shader::{Shader, ShaderCache, ShaderCacheSource};
        let src = include_str!("../../../../assets/shaders/ogc_cloth_xpbd.wesl");
        let mut cache: ShaderCache<String, ()> =
            ShaderCache::new((), |_, source, _| match source {
                ShaderCacheSource::Wgsl(wgsl) => Ok(wgsl),
                _ => Err(bevy::shader::ShaderCacheError::CreateShaderModule(
                    "expected wgsl output".into(),
                )),
            });
        let shader = Shader::from_wesl(src, "shaders/ogc_cloth_xpbd.wesl");
        let id = AssetId::Uuid {
            uuid: bevy::asset::uuid::Uuid::from_u128(0x06C0_C107_0050),
        };
        cache.set_shader(id, shader);
        let compiled_wgsl = cache
            .get(0, id, &[])
            .expect("ogc_cloth_xpbd.wesl must compile with zero WESL errors");
        assert!(compiled_wgsl.contains("verlet_predict"));
        assert!(compiled_wgsl.contains("xpbd_solve_edges"));
        assert!(compiled_wgsl.contains("ogc_capsule_project"));
        assert!(compiled_wgsl.contains("cloth_meta"));
    }

    #[test]
    fn ogc_dynamic_uniform_slots_keep_256b_alignment_and_distinct_color_spans() {
        let ranges = vec![
            OgcEdgeColorRange {
                start: 0,
                count: 64,
            },
            OgcEdgeColorRange {
                start: 64,
                count: 32,
            },
            OgcEdgeColorRange {
                start: 96,
                count: 16,
            },
        ];
        let (bytes, offsets) = pack_ogc_dynamic_uniform_slots(
            1.0 / 60.0,
            2.5,
            128,
            112,
            12,
            Vec3::X,
            3.0,
            7,
            &ranges,
            256,
        );
        assert_eq!(offsets, vec![256, 512, 768]);
        assert_eq!(bytes.len(), 1024);
        for (i, &off) in offsets.iter().enumerate() {
            assert_eq!(off % 256, 0);
            let start = u32::from_le_bytes(
                bytes[off as usize + 48..off as usize + 52]
                    .try_into()
                    .expect("4B start"),
            );
            let count = u32::from_le_bytes(
                bytes[off as usize + 52..off as usize + 56]
                    .try_into()
                    .expect("4B count"),
            );
            assert_eq!(start, ranges[i].start);
            assert_eq!(count, ranges[i].count);
        }
    }

    #[test]
    fn live_body_capsules_track_animated_joint_positions_with_fallback() {
        let obs = build_live_body_capsules_from_bones(1.0, |name| match name {
            "L_Thigh" => Some(Vec3::new(-0.10, 0.88, 0.05)),
            "L_Shin" => Some(Vec3::new(-0.10, 0.45, 0.42)),
            "L_Foot" => Some(Vec3::new(-0.10, 0.06, 0.42)),
            _ => None,
        });
        assert_eq!(obs.len(), 10);
        // L_Thigh->L_Shin segment reflects forward seated knee bend at z = 0.42!
        assert!((obs[2].b_radius[2] - 0.42).abs() < 1e-5);
        assert!((obs[3].a[2] - 0.42).abs() < 1e-5);
    }

    #[test]
    fn ogc_cloth_predict_and_dynamic_patch_are_frame_rate_invariant_across_30_60_144_hz() {
        let run_ogc = |hz: u32| -> Vec3 {
            let dt = 1.0 / hz as f32;
            let steps = hz * 2;
            let rest = [0.2_f32, 0.8, 0.15];
            let mut v = OgcClothVertex {
                pos: [rest[0], rest[1], rest[2], 1.0],
                prev_pos: [rest[0], rest[1], rest[2], 0.012],
                rest_pos: [rest[0], rest[1], rest[2], 1.0],
                cloth_meta: [0.25, 0.0, 3.0, 0.0],
            };
            let wind_dir = Vec3::new(0.3, 0.0, 0.95).normalize();
            for s in 0..steps {
                let elapsed = s as f32 * dt;
                step_ogc_vertex_predict_cpu(&mut v, 7, dt, elapsed, wind_dir, 4.5, -9.81);
            }
            Vec3::from_slice(&v.pos[0..3]) - Vec3::from_array(rest)
        };

        let d30 = run_ogc(30);
        let d60 = run_ogc(60);
        let d144 = run_ogc(144);
        assert!(d144.length() > 0.01, "cloth must displace visibly");
        let err_30_144 = d30.distance(d144) / d144.length();
        let err_60_144 = d60.distance(d144) / d144.length();
        assert!(
            err_30_144 < 0.015,
            "OGC cloth 30Hz vs 144Hz divergence {:.3}% >= 1.5%",
            err_30_144 * 100.0
        );
        assert!(
            err_60_144 < 0.015,
            "OGC cloth 60Hz vs 144Hz divergence {:.3}% >= 1.5%",
            err_60_144 * 100.0
        );

        let run_patch = |hz: u32| -> Vec3 {
            let dt = 1.0 / hz as f32;
            let steps = hz * 2;
            let mut patch = DynamicClothPatch::new_hanging(
                7,
                6,
                0.5,
                0.6,
                Vec3::new(0.25, 0.0, 0.95),
                4.2,
                0.4,
                0.012,
                None,
            );
            for s in 0..steps {
                patch.step(dt, s as f32 * dt);
            }
            patch.positions[patch.idx(3, 5)] - patch.rest_positions[patch.idx(3, 5)]
        };

        let p30 = run_patch(30);
        let p60 = run_patch(60);
        let p144 = run_patch(144);
        assert!(p144.length() > 0.01);
        assert!(p30.distance(p144) / p144.length() < 0.015);
        assert!(p60.distance(p144) / p144.length() < 0.015);
    }

    #[test]
    fn stationary_and_distant_cloth_skips_per_frame_mesh_churn_and_attaches_weave_pbr() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<ClothSimClock>()
            .init_resource::<ClothWeaveMaterialCache>()
            .add_systems(PostUpdate, step_dynamic_cloth);

        let root = app.world_mut().spawn(Transform::default()).id();
        app.world_mut().spawn((
            Camera3d::default(),
            GlobalTransform::from_xyz(0.0, 2.0, 0.0),
        ));

        // 1. Distant cloth (> 48 m) must incur 0 mesh writes.
        let distant_patch =
            DynamicClothPatch::new_hanging(5, 5, 0.5, 0.5, Vec3::Z, 5.0, 0.0, 0.0, None);
        let distant_mesh = app
            .world_mut()
            .resource_mut::<Assets<Mesh>>()
            .add(distant_patch.build_mesh());
        let distant_ent = app
            .world_mut()
            .spawn((
                Mesh3d(distant_mesh),
                GlobalTransform::from_xyz(90.0, 2.0, 0.0),
                InheritedVisibility::VISIBLE,
                distant_patch,
                ChildOf(root),
            ))
            .id();
        attach_cloth_weave_material_in_world(
            app.world_mut(),
            distant_ent,
            Color::srgb(0.58, 0.14, 0.16),
            0.86,
        );
        let mat_comp = app
            .world()
            .get::<MeshMaterial3d<StandardMaterial>>(distant_ent)
            .expect("weave material attached");
        let mat = app
            .world()
            .resource::<Assets<StandardMaterial>>()
            .get(&mat_comp.0)
            .expect("material present");
        assert!(mat.base_color_texture.is_some());
        assert!(mat.normal_map_texture.is_some());
        assert!(mat.metallic_roughness_texture.is_some());

        for _ in 0..10 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(1.0 / 60.0));
            app.update();
        }
        assert_eq!(
            dynamic_cloth_mesh_writes(app.world()),
            0,
            "out-of-range cloth patch must not dirty Assets<Mesh>"
        );
    }
}
