//! P3.7 Distant terrain clipmap / LOD rings beyond the 120 m (`5x5`) full streaming window.
//!
//! - **Ring 2:** `96 m` simplified terrain + road ribbons + building massing out to `>= 500 m`.
//! - **Ring 3:** `384 m` DEM (`height_cm`) + water + forest canopy massing out to `>= 1.5 km`.
//!
//! All macro-cell vertices are evaluated on world-signed `i32` coordinates with `i32` origin
//! subtraction before `f32` conversion, snapped along Ring 2 ↔ Ring 3 shared borders, and built
//! asynchronously on `AsyncComputeTaskPool` within strict R3 in-flight and commit budgets.
#![warn(clippy::unwrap_used)]

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bevy::asset::RenderAssetUsages;
use bevy::camera::primitives::Aabb;
use bevy::light::NotShadowCaster;
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use bevy::render::{render_resource::ShaderType, storage::ShaderBuffer};
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, futures_lite::future};
use rustc_hash::{FxHashMap, FxHashSet};
use sandbox_world::{Sandbox, Season, WorldSource};
use worldgen::geom::bounds;
use worldgen::region::LandUse;
use worldgen::regional::RegionalWorld;
use worldgen::{BuildingKind, CHUNK_SIZE, ChunkCoord, Point, Terrain};

use super::forest_aggregate::{
    DEFAULT_INSTANCE_EVICT_PX_THRESHOLD, ForestAggregateArena, ForestAggregateTelemetry,
    ForestAggregateTileId, ForestAggregateTileSummary, ForestProxyQualityTier,
    ForestVoxelAggregateTile, emit_forest_voxel_aggregate_into_batch,
    should_evict_instances_to_aggregate,
};
use super::{Batch, Tint, color, ground_rel, subway, visual_sample};
use crate::city_block_indirect::{HorizonFrustumHiZCuller, HorizonVisibility};
use crate::{Expedition, SimSet, streaming::StreamingState};

pub const RING2_CELL_M: i32 = CHUNK_SIZE * 4; // 96 m
pub const RING3_CELL_M: i32 = RING2_CELL_M * 4; // 384 m
pub const RING4_CELL_M: i32 = RING3_CELL_M * 4; // 1,536 m
/// Live Ring 4 GPU macro-sectors group `4×4` `1,536 m` cells (`6,144 m` span) into one merged
/// draw call so the entire `2.88–24 km` (`48 km` diameter) horizon costs `<= 64` GPU entities
/// instead of `~760` individual draw calls in ArchViz perspective views.
pub const RING4_SECTOR_CELLS: i32 = 4;
pub const RING4_SECTOR_M: i32 = RING4_CELL_M * RING4_SECTOR_CELLS; // 6,144 m
pub const RING2_OUTER_RADIUS_M: i32 = 500;
/// `v39` Seamless Open-World Horizon: Ring 3 extends `>= 2.6 km` radius (`> 6.1 km` diameter!)
/// around the viewer so wide panoramas never expose a small square map-box cutoff!
pub const RING3_OUTER_RADIUS_M: i32 = 2_600;
/// Wave 4 Macro-Horizon Ring 4 radius (`2.88–24 km`, `1,536 m` cells / `6,144 m` GPU sectors)
/// rendering distant mountain relief, lake coasts, Downtown Skyline, Alpine Citadel, and Cable-Stayed Pylons.
pub const RING4_OUTER_RADIUS_M: i32 = 24_000;
/// P15 (*PlanetSmith*): Seamless `16.0 km` packed GPU horizon arena draw radius (`8 B/vertex`).
pub const PACKED_HORIZON_RADIUS_M: f32 = 16_000.0;
/// Default pre-allocated slot count in [`PackedHorizonArena`] covering Ring 3/4 tiles up to `16 km`.
pub const DEFAULT_HORIZON_ARENA_SLOTS: usize = 256;
/// Fixed vertex stride per packed horizon slot (`9×9 = 81` grid verts + skirt headroom <= `128` verts = `1,024 B/slot`).
pub const HORIZON_SLOT_MAX_VERTICES: usize = 128;

/// P15 (*PlanetSmith*): Exact `8 B/vertex` GPU-packed horizon vertex (`#[repr(C)]`, zero padding,
/// little-endian POD + Bevy `ShaderType`, compile-time `size_of == 8` assertion).
///
/// Bit layout:
/// - `pos_xz_height: u32`:
///   - bits `0..8`: quantized cell-local `X` (`0..=255` -> `[0.0, cell_span_m]`, exact borders)
///   - bits `8..16`: quantized cell-local `Z` (`0..=255` -> `[0.0, cell_span_m]`, exact borders)
///   - bits `16..32`: quantized elevation in decimetres offset by `+2048` (`-204.8 m .. +6,348.7 m`)
/// - `normal_mat_ao: u32`:
///   - bits `0..10`: `5+5`-bit octahedral unit normal (`0..=30`, exact `Vec3::Y` round-trip)
///   - bits `10..16`: biome / Ring 1–3 chrominance palette ID (`0..63`)
///   - bits `16..22`: baked ambient occlusion (`0..63`)
///   - bits `22..32`: macro-chrominance luma scale (`0..1023`)
#[repr(C)]
#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PackedHorizonVertex {
    pub pos_xz_height: u32,
    pub normal_mat_ao: u32,
}

const _: () = assert!(std::mem::size_of::<PackedHorizonVertex>() == 8);
const _: () = assert!(std::mem::align_of::<PackedHorizonVertex>() == 4);

const PACKED_HEIGHT_OFFSET_DM: f32 = 2_048.0;

#[inline]
fn encode_oct_10(normal: Vec3) -> u32 {
    let n = normal.normalize_or(Vec3::Y);
    let inv_l1 = 1.0 / (n.x.abs() + n.y.abs() + n.z.abs()).max(1e-6);
    let mut ox = n.x * inv_l1;
    let mut oz = n.z * inv_l1;
    if n.y < 0.0 {
        let sx = if ox >= 0.0 { 1.0 } else { -1.0 };
        let sz = if oz >= 0.0 { 1.0 } else { -1.0 };
        let nx = (1.0 - oz.abs()) * sx;
        let nz = (1.0 - ox.abs()) * sz;
        ox = nx;
        oz = nz;
    }
    let qx = (((ox * 0.5 + 0.5).clamp(0.0, 1.0) * 30.0).round() as u32) & 0x1F;
    let qz = (((oz * 0.5 + 0.5).clamp(0.0, 1.0) * 30.0).round() as u32) & 0x1F;
    qx | (qz << 5)
}

#[inline]
fn decode_oct_10(bits: u32) -> Vec3 {
    let ox = ((bits & 0x1F).min(30) as f32 / 30.0) * 2.0 - 1.0;
    let oz = (((bits >> 5) & 0x1F).min(30) as f32 / 30.0) * 2.0 - 1.0;
    let oy = 1.0 - ox.abs() - oz.abs();
    let (x, z) = if oy < 0.0 {
        let sx = if ox >= 0.0 { 1.0 } else { -1.0 };
        let sz = if oz >= 0.0 { 1.0 } else { -1.0 };
        ((1.0 - oz.abs()) * sx, (1.0 - ox.abs()) * sz)
    } else {
        (ox, oz)
    };
    Vec3::new(x, oy, z).normalize_or(Vec3::Y)
}

impl PackedHorizonVertex {
    pub const fn zeroed() -> Self {
        Self {
            pos_xz_height: 0,
            normal_mat_ao: 0,
        }
    }

    /// Pack a cell-local horizon terrain vertex into 8 bytes.
    pub fn pack(
        local_xz: Vec2,
        cell_span_m: f32,
        height_m: f32,
        normal: Vec3,
        biome_id: u8,
        ao_01: f32,
        chroma_luma_01: f32,
    ) -> Self {
        let inv_span = 1.0 / cell_span_m.max(1.0);
        let qx = ((local_xz.x * inv_span).clamp(0.0, 1.0) * 255.0).round() as u32 & 0xFF;
        let qz = ((local_xz.y * inv_span).clamp(0.0, 1.0) * 255.0).round() as u32 & 0xFF;
        let qh = ((height_m * 10.0 + PACKED_HEIGHT_OFFSET_DM)
            .round()
            .clamp(0.0, 65_535.0) as u32)
            & 0xFFFF;
        let pos_xz_height = qx | (qz << 8) | (qh << 16);

        let oct = encode_oct_10(normal);
        let biome = (u32::from(biome_id) & 0x3F) << 10;
        let ao = (((ao_01.clamp(0.0, 1.0) * 63.0).round() as u32) & 0x3F) << 16;
        let luma = (((chroma_luma_01.clamp(0.0, 1.0) * 1023.0).round() as u32) & 0x3FF) << 22;
        Self {
            pos_xz_height,
            normal_mat_ao: oct | biome | ao | luma,
        }
    }

    pub fn unpack_position(self, cell_span_m: f32) -> Vec3 {
        let qx = (self.pos_xz_height & 0xFF) as f32 / 255.0;
        let qz = ((self.pos_xz_height >> 8) & 0xFF) as f32 / 255.0;
        let qh = ((self.pos_xz_height >> 16) & 0xFFFF) as f32;
        Vec3::new(
            qx * cell_span_m,
            (qh - PACKED_HEIGHT_OFFSET_DM) * 0.1,
            qz * cell_span_m,
        )
    }

    pub fn unpack_normal(self) -> Vec3 {
        decode_oct_10(self.normal_mat_ao & 0x3FF)
    }

    pub const fn biome_id(self) -> u8 {
        ((self.normal_mat_ao >> 10) & 0x3F) as u8
    }

    pub fn ao_01(self) -> f32 {
        ((self.normal_mat_ao >> 16) & 0x3F) as f32 / 63.0
    }

    pub fn chroma_luma_01(self) -> f32 {
        ((self.normal_mat_ao >> 22) & 0x3FF) as f32 / 1023.0
    }

    pub const fn to_le_bytes(self) -> [u8; 8] {
        let a = self.pos_xz_height.to_le_bytes();
        let b = self.normal_mat_ao.to_le_bytes();
        [a[0], a[1], a[2], a[3], b[0], b[1], b[2], b[3]]
    }

    pub const fn from_le_bytes(bytes: [u8; 8]) -> Self {
        Self {
            pos_xz_height: u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            normal_mat_ao: u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]),
        }
    }
}

/// Stable Ring 3 / Ring 4 tile identifier inside [`PackedHorizonArena`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HorizonArenaTileId {
    pub ring: u8,
    pub cell: Point,
}

/// Metadata for one pre-allocated Ring 3 / Ring 4 vertex slot in [`PackedHorizonArena`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HorizonArenaSlotMeta {
    pub tile_id: Option<HorizonArenaTileId>,
    pub world_origin: Point,
    pub cell_span_m: f32,
    pub vertex_offset: u32,
    pub vertex_count: u32,
    pub local_aabb_min: Vec3,
    pub local_aabb_max: Vec3,
    pub last_used_frame: u64,
    pub occupied: bool,
}

impl Default for HorizonArenaSlotMeta {
    fn default() -> Self {
        Self {
            tile_id: None,
            world_origin: Point::new(0, 0),
            cell_span_m: 0.0,
            vertex_offset: 0,
            vertex_count: 0,
            local_aabb_min: Vec3::ZERO,
            local_aabb_max: Vec3::ZERO,
            last_used_frame: 0,
            occupied: false,
        }
    }
}

/// P15 (*PlanetSmith*): Pre-allocated GPU storage slot ring storing `8 B/vertex`
/// [`PackedHorizonVertex`] geometry across Ring 3 & Ring 4 horizon tiles up to `16.0 km`
/// with zero steady-state `Assets<Mesh>` or heap churn.
#[derive(Resource, Clone, Debug)]
pub struct PackedHorizonArena {
    max_slots: usize,
    verts_per_slot: usize,
    vertices: Vec<PackedHorizonVertex>,
    gpu_bytes: Vec<u8>,
    slots: Vec<HorizonArenaSlotMeta>,
    slot_lookup: FxHashMap<HorizonArenaTileId, usize>,
    next_ring_cursor: usize,
    frame_counter: u64,
    initial_vertex_cap: usize,
    initial_bytes_cap: usize,
    visible_slot_scratch: Vec<usize>,
    pub horizon_radius_m: f32,
    pub total_uploads: u64,
    pub slot_reuses: u64,
    pub steady_state_allocations: u64,
    pub last_visible_slots: usize,
    pub last_frustum_culled_slots: usize,
    pub last_hiz_culled_slots: usize,
    pub total_radius_evictions: u64,
    pub gpu_sync_count: u64,
    gpu_dirty: bool,
    pub gpu_buffer_handle: Option<Handle<ShaderBuffer>>,
}

impl Default for PackedHorizonArena {
    fn default() -> Self {
        Self::new(DEFAULT_HORIZON_ARENA_SLOTS, HORIZON_SLOT_MAX_VERTICES)
    }
}

impl PackedHorizonArena {
    /// Allocate a fixed-capacity ring of `max_slots` × `verts_per_slot` packed 8-byte vertices.
    pub fn new(max_slots: usize, verts_per_slot: usize) -> Self {
        let max_slots = max_slots.max(1);
        let verts_per_slot = verts_per_slot.clamp(1, HORIZON_SLOT_MAX_VERTICES);
        let total_verts = max_slots.saturating_mul(verts_per_slot);
        let vertices = vec![PackedHorizonVertex::zeroed(); total_verts];
        let gpu_bytes = vec![0_u8; total_verts.saturating_mul(8)];
        let initial_vertex_cap = vertices.capacity();
        let initial_bytes_cap = gpu_bytes.capacity();
        let slots = (0..max_slots)
            .map(|i| HorizonArenaSlotMeta {
                vertex_offset: (i * verts_per_slot) as u32,
                ..Default::default()
            })
            .collect();
        let slot_lookup =
            FxHashMap::with_capacity_and_hasher(max_slots.saturating_mul(2), Default::default());

        Self {
            max_slots,
            verts_per_slot,
            vertices,
            gpu_bytes,
            slots,
            slot_lookup,
            next_ring_cursor: 0,
            frame_counter: 0,
            initial_vertex_cap,
            initial_bytes_cap,
            visible_slot_scratch: Vec::with_capacity(max_slots),
            horizon_radius_m: PACKED_HORIZON_RADIUS_M,
            total_uploads: 0,
            slot_reuses: 0,
            steady_state_allocations: 0,
            last_visible_slots: 0,
            last_frustum_culled_slots: 0,
            last_hiz_culled_slots: 0,
            total_radius_evictions: 0,
            gpu_sync_count: 0,
            gpu_dirty: false,
            gpu_buffer_handle: None,
        }
    }

    pub fn is_gpu_dirty(&self) -> bool {
        self.gpu_dirty
    }

    pub fn capacity_slots(&self) -> usize {
        self.max_slots
    }

    pub fn occupied_slots(&self) -> usize {
        self.slot_lookup.len()
    }

    pub fn vertex_buffer_bytes(&self) -> usize {
        self.gpu_bytes.len()
    }

    pub fn vertex_capacity(&self) -> usize {
        self.vertices.capacity()
    }

    pub fn contains_tile(&self, tile_id: HorizonArenaTileId) -> bool {
        self.slot_lookup.contains_key(&tile_id)
    }

    pub fn slot_meta(&self, slot_idx: usize) -> Option<&HorizonArenaSlotMeta> {
        self.slots.get(slot_idx)
    }

    pub fn slot_vertices(&self, slot_idx: usize) -> &[PackedHorizonVertex] {
        let Some(meta) = self.slots.get(slot_idx) else {
            return &[];
        };
        let start = meta.vertex_offset as usize;
        let end = start
            .saturating_add(meta.vertex_count as usize)
            .min(self.vertices.len());
        &self.vertices[start..end]
    }

    pub fn gpu_bytes(&self) -> &[u8] {
        &self.gpu_bytes
    }

    /// Upload packed vertices for `tile_id` into a reused or ring-allocated slot with zero heap churn.
    pub fn upload_tile(
        &mut self,
        tile_id: HorizonArenaTileId,
        world_origin: Point,
        cell_span_m: f32,
        verts: &[PackedHorizonVertex],
        local_aabb_min: Vec3,
        local_aabb_max: Vec3,
    ) -> usize {
        self.frame_counter = self.frame_counter.saturating_add(1);
        let slot_idx = if let Some(&existing) = self.slot_lookup.get(&tile_id) {
            self.slot_reuses = self.slot_reuses.saturating_add(1);
            existing
        } else {
            // Find an unoccupied slot starting from cursor; otherwise evict the LRU slot.
            let mut chosen = None;
            for step in 0..self.max_slots {
                let idx = (self.next_ring_cursor + step) % self.max_slots;
                if !self.slots[idx].occupied {
                    chosen = Some(idx);
                    break;
                }
            }
            let idx = chosen.unwrap_or_else(|| {
                let mut lru_idx = self.next_ring_cursor;
                let mut lru_frame = u64::MAX;
                for (i, slot) in self.slots.iter().enumerate() {
                    if slot.last_used_frame < lru_frame {
                        lru_frame = slot.last_used_frame;
                        lru_idx = i;
                    }
                }
                lru_idx
            });
            if let Some(old_tile) = self.slots[idx].tile_id.take() {
                self.slot_lookup.remove(&old_tile);
                self.slot_reuses = self.slot_reuses.saturating_add(1);
            }
            self.next_ring_cursor = (idx + 1) % self.max_slots;
            idx
        };

        let base = slot_idx * self.verts_per_slot;
        let count = verts.len().min(self.verts_per_slot);
        for (i, &v) in verts.iter().take(count).enumerate() {
            let vi = base + i;
            self.vertices[vi] = v;
            let byte_off = vi * 8;
            self.gpu_bytes[byte_off..byte_off + 8].copy_from_slice(&v.to_le_bytes());
        }
        let meta = &mut self.slots[slot_idx];
        meta.tile_id = Some(tile_id);
        meta.world_origin = world_origin;
        meta.cell_span_m = cell_span_m;
        meta.vertex_offset = base as u32;
        meta.vertex_count = count as u32;
        meta.local_aabb_min = local_aabb_min;
        meta.local_aabb_max = local_aabb_max;
        meta.last_used_frame = self.frame_counter;
        meta.occupied = true;

        self.slot_lookup.insert(tile_id, slot_idx);
        self.total_uploads = self.total_uploads.saturating_add(1);
        self.gpu_dirty = true;
        if self.vertices.capacity() != self.initial_vertex_cap
            || self.gpu_bytes.capacity() != self.initial_bytes_cap
        {
            self.steady_state_allocations = self.steady_state_allocations.saturating_add(1);
        }
        slot_idx
    }

    /// Pack a `(subdiv + 1) × (subdiv + 1)` DEM height grid directly into a horizon slot without allocating.
    pub fn pack_height_grid_into_slot(
        &mut self,
        tile_id: HorizonArenaTileId,
        world_origin: Point,
        cell_span_m: f32,
        subdiv: usize,
        heights_m: &[f32],
        biome_ids: &[u8],
    ) -> usize {
        let stride = subdiv + 1;
        let step_m = cell_span_m / subdiv.max(1) as f32;
        let mut scratch = [PackedHorizonVertex::zeroed(); HORIZON_SLOT_MAX_VERTICES];
        let mut count = 0usize;
        let mut aabb_min = Vec3::splat(f32::INFINITY);
        let mut aabb_max = Vec3::splat(f32::NEG_INFINITY);

        for gz in 0..stride {
            for gx in 0..stride {
                if count >= self.verts_per_slot {
                    break;
                }
                let idx = gz * stride + gx;
                let h = heights_m.get(idx).copied().unwrap_or(0.0);
                let hx0 = if gx > 0 {
                    heights_m.get(idx - 1).copied().unwrap_or(h)
                } else {
                    h
                };
                let hx1 = if gx + 1 < stride {
                    heights_m.get(idx + 1).copied().unwrap_or(h)
                } else {
                    h
                };
                let hz0 = if gz > 0 {
                    heights_m.get(idx - stride).copied().unwrap_or(h)
                } else {
                    h
                };
                let hz1 = if gz + 1 < stride {
                    heights_m.get(idx + stride).copied().unwrap_or(h)
                } else {
                    h
                };
                let dx = if gx > 0 && gx + 1 < stride { 2.0 } else { 1.0 } * step_m;
                let dz = if gz > 0 && gz + 1 < stride { 2.0 } else { 1.0 } * step_m;
                let nrm =
                    Vec3::new(-(hx1 - hx0) / dx, 1.0, -(hz1 - hz0) / dz).normalize_or(Vec3::Y);
                let lx = gx as f32 * step_m;
                let lz = gz as f32 * step_m;
                let biome = biome_ids.get(idx).copied().unwrap_or(0);
                let ao = (0.55 + 0.45 * nrm.y.clamp(0.0, 1.0)).clamp(0.0, 1.0);
                scratch[count] = PackedHorizonVertex::pack(
                    Vec2::new(lx, lz),
                    cell_span_m,
                    h,
                    nrm,
                    biome,
                    ao,
                    0.5,
                );
                let pos = Vec3::new(lx, h, lz);
                aabb_min = aabb_min.min(pos);
                aabb_max = aabb_max.max(pos);
                count += 1;
            }
        }
        if count == 0 {
            aabb_min = Vec3::ZERO;
            aabb_max = Vec3::new(cell_span_m, 1.0, cell_span_m);
        }
        self.upload_tile(
            tile_id,
            world_origin,
            cell_span_m,
            &scratch[..count],
            aabb_min,
            aabb_max,
        )
    }

    /// Pack vertices from a built Ring 3 / Ring 4 Bevy `Mesh` into a pre-allocated slot (`0` heap allocs).
    pub fn pack_mesh_into_slot(
        &mut self,
        tile_id: HorizonArenaTileId,
        world_origin: Point,
        cell_span_m: f32,
        mesh: &Mesh,
    ) -> usize {
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            return self.upload_tile(
                tile_id,
                world_origin,
                cell_span_m,
                &[],
                Vec3::ZERO,
                Vec3::new(cell_span_m, 1.0, cell_span_m),
            );
        };
        let normals = match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
            Some(VertexAttributeValues::Float32x3(n)) => Some(n.as_slice()),
            _ => None,
        };
        let colors = match mesh.attribute(Mesh::ATTRIBUTE_COLOR) {
            Some(VertexAttributeValues::Float32x4(c)) => Some(c.as_slice()),
            _ => None,
        };

        let mut scratch = [PackedHorizonVertex::zeroed(); HORIZON_SLOT_MAX_VERTICES];
        let mut aabb_min = Vec3::splat(f32::INFINITY);
        let mut aabb_max = Vec3::splat(f32::NEG_INFINITY);
        let total = positions.len();
        let stride = (total / self.verts_per_slot.max(1)).max(1);
        let mut count = 0usize;
        let mut i = 0usize;
        while i < total && count < self.verts_per_slot {
            let p = positions[i];
            let n = normals
                .and_then(|ns| ns.get(i))
                .map_or(Vec3::Y, |v| Vec3::from_array(*v));
            let c = colors
                .and_then(|cs| cs.get(i))
                .copied()
                .unwrap_or([0.35, 0.45, 0.25, 1.0]);
            let luma = (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]).clamp(0.0, 1.0);
            let biome = if c[2] > c[1] && c[2] > c[0] {
                1 // water
            } else if c[0] > 0.78 && c[1] > 0.80 && c[2] > 0.84 {
                2 // alpine snow
            } else if c[1] >= c[0] {
                3 // vegetation/pasture
            } else {
                4 // arid/urban/rock
            };
            scratch[count] = PackedHorizonVertex::pack(
                Vec2::new(p[0], p[2]),
                cell_span_m,
                p[1],
                n,
                biome,
                (0.5 + 0.5 * n.y.clamp(0.0, 1.0)).clamp(0.0, 1.0),
                luma,
            );
            let v3 = Vec3::from_array(p);
            aabb_min = aabb_min.min(v3);
            aabb_max = aabb_max.max(v3);
            count += 1;
            i += stride;
        }
        if count == 0 {
            aabb_min = Vec3::ZERO;
            aabb_max = Vec3::new(cell_span_m, 1.0, cell_span_m);
        }
        self.upload_tile(
            tile_id,
            world_origin,
            cell_span_m,
            &scratch[..count],
            aabb_min,
            aabb_max,
        )
    }

    /// Evict occupied slots beyond `max_radius_m` from `center` so rings stay tightly packed.
    pub fn evict_outside_radius(&mut self, center: Point, max_radius_m: f32) -> usize {
        let max_r2 = f64::from(max_radius_m) * f64::from(max_radius_m);
        let mut evicted = 0usize;
        for slot in &mut self.slots {
            if !slot.occupied {
                continue;
            }
            let half = f64::from(slot.cell_span_m) * 0.5;
            let cx = f64::from(slot.world_origin.x) + half - f64::from(center.x);
            let cz = f64::from(slot.world_origin.y) + half - f64::from(center.y);
            if cx * cx + cz * cz > max_r2 {
                if let Some(tid) = slot.tile_id.take() {
                    self.slot_lookup.remove(&tid);
                }
                slot.occupied = false;
                slot.vertex_count = 0;
                evicted += 1;
            }
        }
        if evicted > 0 {
            self.total_radius_evictions =
                self.total_radius_evictions.saturating_add(evicted as u64);
            self.gpu_dirty = true;
        }
        evicted
    }

    /// Frustum + Hi-Z cull all occupied Ring 3/4 horizon slots within `horizon_radius_m`,
    /// writing visible slot indices into `out_slots` and returning `(visible, frustum_culled, hiz_culled)`.
    pub fn cull_visible_slots(
        &self,
        culler: &HorizonFrustumHiZCuller,
        render_origin: Point,
        out_slots: &mut Vec<usize>,
    ) -> (usize, usize, usize) {
        out_slots.clear();
        let mut frustum_culled = 0usize;
        let mut hiz_culled = 0usize;
        let max_r2 = self.horizon_radius_m * self.horizon_radius_m;

        for (idx, slot) in self.slots.iter().enumerate() {
            if !slot.occupied || slot.vertex_count == 0 {
                continue;
            }
            let base = ground_rel(slot.world_origin, render_origin);
            let rmin = base + slot.local_aabb_min;
            let rmax = base + slot.local_aabb_max;
            let mid = (rmin + rmax) * 0.5;
            if (mid - culler.camera_pos).length_squared() > max_r2 {
                frustum_culled += 1;
                continue;
            }
            match culler.test_aabb(rmin, rmax) {
                HorizonVisibility::Visible => out_slots.push(idx),
                HorizonVisibility::FrustumCulled => frustum_culled += 1,
                HorizonVisibility::HiZOccluded => hiz_culled += 1,
            }
        }
        (out_slots.len(), frustum_culled, hiz_culled)
    }

    /// Run internal frustum/Hi-Z culling using the arena's pre-allocated scratch buffer (`0` allocs).
    pub fn update_visibility(&mut self, culler: &HorizonFrustumHiZCuller, render_origin: Point) {
        let mut scratch = std::mem::take(&mut self.visible_slot_scratch);
        let (vis, frus, hiz) = self.cull_visible_slots(culler, render_origin, &mut scratch);
        self.visible_slot_scratch = scratch;
        self.last_visible_slots = vis;
        self.last_frustum_culled_slots = frus;
        self.last_hiz_culled_slots = hiz;
    }

    /// Create or update the persistent GPU `ShaderBuffer` backing the `8 B/vertex` arena.
    pub fn sync_to_shader_buffer(&mut self, shader_buffers: &mut Assets<ShaderBuffer>) {
        let mut buf = ShaderBuffer::new(
            self.gpu_bytes.clone(),
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        );
        buf.label = "packed_horizon_vertex_arena_8b".into();
        if let Some(ref handle) = self.gpu_buffer_handle {
            let _ = shader_buffers.insert(handle.id(), buf);
        } else {
            self.gpu_buffer_handle = Some(shader_buffers.add(buf));
        }
        self.gpu_sync_count = self.gpu_sync_count.saturating_add(1);
        self.gpu_dirty = false;
    }
}
pub const MAX_INFLIGHT_LOD_TASKS: usize = 12;
pub const MAX_LOD_COMMITS_PER_FRAME: usize = 10;
pub const LOD_COMMIT_BUDGET: Duration = Duration::from_micros(600);
/// Hysteresis deadband (metres) beyond `RING3_CELL_M / 2` (`192 m`) before shifting the
/// Ring 2 / Ring 3 macro-grid anchor (`240 m` switch threshold; preserves `>= 528 m` Ring 2
/// reach and `>= 2,832 m` Ring 3 reach while eliminating boundary oscillation flicker).
pub const DISTANT_LOD_HYSTERESIS_M: i32 = CHUNK_SIZE * 2;
/// Extra Ring-3 outer retention band (in Ring-3 macro-cells) kept resident before despawning.
pub const DISTANT_LOD_UNLOAD_MARGIN_CELLS: i32 = 1;

const RING2_SUBDIV: usize = 8; // 12 m step inside 96 m cell
const RING3_SUBDIV: usize = 8; // 48 m step inside 384 m cell
const RING4_SUBDIV: usize = 8; // 192 m step inside 1,536 m cell
const RING4_SECTOR_SUBDIV: usize = 16; // 384 m step inside 6,144 m macro-sector
const TERRAIN_Y_BIAS: f32 = -0.16;
const ROAD_Y_BIAS: f32 = -0.09;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LodRing {
    Ring2,
    Ring3,
}

impl LodRing {
    pub const fn cell_size_m(self) -> i32 {
        match self {
            Self::Ring2 => RING2_CELL_M,
            Self::Ring3 => RING3_CELL_M,
        }
    }

    pub const fn step_m(self) -> i32 {
        match self {
            Self::Ring2 => RING2_CELL_M / RING2_SUBDIV as i32,
            Self::Ring3 => RING3_CELL_M / RING3_SUBDIV as i32,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DistantCellKey {
    pub ring: LodRing,
    pub cell: Point,
    /// Bitmask of Ring 2 outer edges touching Ring 3 (`N=1, E=2, S=4, W=8`).
    pub border_mask: u8,
    pub request_epoch: u64,
}

impl DistantCellKey {
    pub const fn world_origin(self) -> Point {
        let size = self.ring.cell_size_m();
        Point::new(
            self.cell.x.saturating_mul(size),
            self.cell.y.saturating_mul(size),
        )
    }
}

/// Returns `(min, max)` world-metre bounds of the given Ring 2 or Ring 3 macro-cell.
pub const fn cell_world_bounds(ring: LodRing, cell: Point) -> (Point, Point) {
    let size = ring.cell_size_m();
    let min = Point::new(cell.x.saturating_mul(size), cell.y.saturating_mul(size));
    let max = Point::new(min.x.saturating_add(size), min.y.saturating_add(size));
    (min, max)
}

/// Key for one Ring 4 (`2.88–24 km`, `1,536 m`) macro-horizon cell.
/// Carries the active Ring 3 cutout window (`r3_min_c3..r3_max_c3` in Ring-3 cell units)
/// so inner Ring-4 sub-quads overlapping Ring 3 are omitted cleanly with zero Z-fighting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Ring4CellKey {
    pub cell: Point,
    pub r3_min_c3: Point,
    pub r3_max_c3: Point,
    pub request_epoch: u64,
}

impl Ring4CellKey {
    pub const fn world_origin(self) -> Point {
        Point::new(
            self.cell.x.saturating_mul(RING4_CELL_M),
            self.cell.y.saturating_mul(RING4_CELL_M),
        )
    }
}

/// Returns `(min, max)` world-metre bounds of a Ring 4 (`1,536 m`) macro-horizon cell.
pub const fn ring4_cell_world_bounds(cell: Point) -> (Point, Point) {
    let min = Point::new(
        cell.x.saturating_mul(RING4_CELL_M),
        cell.y.saturating_mul(RING4_CELL_M),
    );
    let max = Point::new(
        min.x.saturating_add(RING4_CELL_M),
        min.y.saturating_add(RING4_CELL_M),
    );
    (min, max)
}

#[derive(Clone, Debug)]
pub struct BuiltRing4Cell {
    pub key: Ring4CellKey,
    pub world_origin: Point,
    pub mesh: Option<Mesh>,
    pub landmark_mesh: Option<Mesh>,
    pub bounds: Option<Aabb>,
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub landmark_count: usize,
}

/// Key for one batched Ring 4 (`6,144 m` = `4×4` `1,536 m` cells) GPU macro-horizon sector.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Ring4SectorKey {
    pub sector: Point,
    pub r3_min_c3: Point,
    pub r3_max_c3: Point,
    pub request_epoch: u64,
}

impl Ring4SectorKey {
    pub const fn world_origin(self) -> Point {
        Point::new(
            self.sector.x.saturating_mul(RING4_SECTOR_M),
            self.sector.y.saturating_mul(RING4_SECTOR_M),
        )
    }
}

/// Returns `(min, max)` world-metre bounds of a Ring 4 (`6,144 m`) macro-horizon sector.
pub const fn ring4_sector_world_bounds(sector: Point) -> (Point, Point) {
    let min = Point::new(
        sector.x.saturating_mul(RING4_SECTOR_M),
        sector.y.saturating_mul(RING4_SECTOR_M),
    );
    let max = Point::new(
        min.x.saturating_add(RING4_SECTOR_M),
        min.y.saturating_add(RING4_SECTOR_M),
    );
    (min, max)
}

#[derive(Clone, Debug)]
pub struct BuiltRing4Sector {
    pub key: Ring4SectorKey,
    pub world_origin: Point,
    pub mesh: Option<Mesh>,
    pub bounds: Option<Aabb>,
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub landmark_count: usize,
}

/// Returns `true` only on explicit teleport or save/restore transitions — never during
/// continuous high-speed driving or vehicle playback deltas.
pub fn is_distant_lod_teleport(
    prev_cell: Option<Point>,
    next_cell: Point,
    restore_changed: bool,
    camera_snap: bool,
    visited_chunks: usize,
) -> bool {
    if restore_changed {
        return true;
    }
    prev_cell.is_some_and(|prev| {
        let jump = (prev.x - next_cell.x)
            .abs()
            .max((prev.y - next_cell.y).abs());
        // `[M]` Atlas fast-travel clears `visited` (`<= 2` chunks) and sets `camera_snap = true`;
        // a jump > 32 Ring-2 cells (> 3,072 m in one tick) is also strictly an explicit teleport.
        (jump > 6 && camera_snap && visited_chunks <= 2) || jump > 32
    })
}

#[derive(Clone, Debug)]
pub struct BuiltDistantCell {
    pub key: DistantCellKey,
    pub world_origin: Point,
    pub mesh: Option<Mesh>,
    pub building_mesh: Option<Mesh>,
    pub bounds: Option<Aabb>,
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub forest_summary: Option<ForestAggregateTileSummary>,
}

#[derive(Resource, Default)]
pub struct DistantLodState {
    request_epoch: u64,
    last_restore_epoch: u64,
    fast_travel_resets: u64,
    active_town_index: Option<u8>,
    active_ring3_draw_calls: usize,
    anchor_c3: Option<Point>,
    last_player_cell: Option<Point>,
    last_render_origin: Option<Point>,
    resident_chunks: Arc<[ChunkCoord]>,
    cells_settled: bool,
    desired: FxHashMap<(LodRing, Point), u8>,
    spawned: FxHashMap<(LodRing, Point), (DistantCellKey, Entity)>,
    inflight: FxHashMap<DistantCellKey, Task<BuiltDistantCell>>,
    ready: VecDeque<BuiltDistantCell>,
    ring4_desired: FxHashMap<Point, (Point, Point)>,
    ring4_spawned: FxHashMap<Point, (Ring4SectorKey, Entity)>,
    ring4_inflight: FxHashMap<Ring4SectorKey, Task<BuiltRing4Sector>>,
    ring4_ready: VecDeque<BuiltRing4Sector>,
    root: Option<Entity>,
    material: Option<Handle<StandardMaterial>>,
    #[allow(dead_code)]
    fallback_world_key: Option<(u64, u32)>,
    #[allow(dead_code)]
    fallback_world_task: Option<Task<Option<Arc<Sandbox>>>>,
    #[allow(dead_code)]
    fallback_world: Option<Arc<Sandbox>>,
    dropped_stale_tasks: u64,
    total_committed_cells: u64,
    evictions: u64,
    forest_arena: ForestAggregateArena,
    forest_telemetry: ForestAggregateTelemetry,
    forest_quality: ForestProxyQualityTier,
}

impl DistantLodState {
    pub fn set_async_world(&mut self, world: Arc<Sandbox>) {
        self.fallback_world_key = Some((world.seed(), world.generation_version()));
        self.fallback_world = Some(world);
        self.fallback_world_task = None;
    }

    pub fn inflight_len(&self) -> usize {
        self.inflight.len() + self.ring4_inflight.len()
    }

    pub fn spawned_len(&self) -> usize {
        self.spawned.len()
    }

    pub fn spawned_ring4_len(&self) -> usize {
        self.ring4_spawned.len()
    }

    pub fn ready_len(&self) -> usize {
        self.ready.len() + self.ring4_ready.len()
    }

    pub fn dropped_stale_tasks(&self) -> u64 {
        self.dropped_stale_tasks
    }

    pub fn total_committed_cells(&self) -> u64 {
        self.total_committed_cells
    }

    pub fn evictions(&self) -> u64 {
        self.evictions
    }

    pub fn anchor_c3(&self) -> Option<Point> {
        self.anchor_c3
    }

    pub fn fast_travel_resets(&self) -> u64 {
        self.fast_travel_resets
    }

    pub fn active_town_index(&self) -> Option<u8> {
        self.active_town_index
    }

    pub fn active_ring3_draw_calls(&self) -> usize {
        self.active_ring3_draw_calls
    }

    pub fn forest_telemetry(&self) -> ForestAggregateTelemetry {
        self.forest_telemetry
    }

    pub fn forest_arena(&self) -> &ForestAggregateArena {
        &self.forest_arena
    }

    pub fn forest_quality_tier(&self) -> ForestProxyQualityTier {
        self.forest_quality
    }

    pub fn set_forest_quality_tier(&mut self, tier: ForestProxyQualityTier) {
        self.forest_quality = tier;
        self.forest_arena.set_quality_tier(tier);
        self.forest_telemetry = self.forest_arena.telemetry();
    }

    /// Updates the bounded LRU forest proxy arena & telemetry when a Ring 2/3 cell commits.
    pub fn record_committed_cell_forest(&mut self, built: &BuiltDistantCell) {
        let tile_id = ForestAggregateTileId {
            ring: match built.key.ring {
                LodRing::Ring2 => 2,
                LodRing::Ring3 => 3,
            },
            cell: built.key.cell,
        };
        if let Some(summary) = built.forest_summary
            && summary.represented_trees > 0
        {
            let _ = self.forest_arena.insert_or_touch(tile_id, summary);
        } else {
            let _ = self.forest_arena.remove(tile_id);
        }
        self.forest_telemetry = self.forest_arena.telemetry();
    }

    /// Evicts a Ring 2/3 cell from the bounded forest proxy arena & refreshes telemetry.
    pub fn evict_cell_forest(&mut self, ring: LodRing, cell: Point) {
        let tile_id = ForestAggregateTileId {
            ring: match ring {
                LodRing::Ring2 => 2,
                LodRing::Ring3 => 3,
            },
            cell,
        };
        if self.forest_arena.evict_tile(tile_id) {
            self.forest_telemetry = self.forest_arena.telemetry();
        }
    }

    pub fn spawned_keys(&self) -> impl Iterator<Item = DistantCellKey> + '_ {
        self.spawned.values().map(|(k, _)| *k)
    }

    pub fn spawned_ring4_keys(&self) -> impl Iterator<Item = Ring4SectorKey> + '_ {
        self.ring4_spawned.values().map(|(k, _)| *k)
    }

    pub fn advance_epoch(&mut self, commands: &mut Commands, epoch: u64) {
        self.request_epoch = epoch;
        self.anchor_c3 = None;
        self.last_player_cell = None;
        self.cells_settled = false;
        self.desired.clear();
        self.inflight.clear();
        self.ready.clear();
        for (_, (_, entity)) in self.spawned.drain() {
            commands.entity(entity).try_despawn();
        }
        self.ring4_desired.clear();
        self.ring4_inflight.clear();
        self.ring4_ready.clear();
        for (_, (_, entity)) in self.ring4_spawned.drain() {
            commands.entity(entity).try_despawn();
        }
        self.forest_arena.clear();
        self.forest_telemetry = self.forest_arena.telemetry();
    }

    /// Returns `true` when an already-spawned distant-LOD cell should remain resident
    /// (either actively desired or inside the outer Ring-3 unload hysteresis margin,
    /// never overlapping Ring 2).
    pub fn should_retain_spawned_cell(&self, ring: LodRing, cell: Point) -> bool {
        if self.desired.contains_key(&(ring, cell)) {
            return true;
        }
        if ring != LodRing::Ring3 {
            return false;
        }
        let Some(anchor) = self.anchor_c3 else {
            return false;
        };
        let r2_min_x = anchor.x - 2;
        let r2_max_x = anchor.x + 2;
        let r2_min_z = anchor.y - 2;
        let r2_max_z = anchor.y + 2;
        if (r2_min_x..r2_max_x).contains(&cell.x) && (r2_min_z..r2_max_z).contains(&cell.y) {
            return false;
        }
        let r3_min_x = anchor.x - 8 - DISTANT_LOD_UNLOAD_MARGIN_CELLS;
        let r3_max_x = anchor.x + 8 + DISTANT_LOD_UNLOAD_MARGIN_CELLS;
        let r3_min_z = anchor.y - 8 - DISTANT_LOD_UNLOAD_MARGIN_CELLS;
        let r3_max_z = anchor.y + 8 + DISTANT_LOD_UNLOAD_MARGIN_CELLS;
        (r3_min_x..r3_max_x).contains(&cell.x) && (r3_min_z..r3_max_z).contains(&cell.y)
    }

    /// Update the Ring 2 / Ring 3 / Ring 4 macro-grid anchor and `desired` tables using hysteresis
    /// around `self.anchor_c3`. Returns Ring 2/3 spawned cell IDs that exited the retention band.
    pub fn update_desired_with_hysteresis(&mut self, player: Point) -> Vec<(LodRing, Point)> {
        let next_anchor = distant_lod_anchor(player, self.anchor_c3);
        if self.anchor_c3 == Some(next_anchor) && !self.desired.is_empty() {
            return Vec::new();
        }
        self.anchor_c3 = Some(next_anchor);
        self.cells_settled = false;
        let next_cells = desired_ring_cells_for_anchor(next_anchor);
        self.desired.clear();
        for &(ring, cell, border_mask) in &next_cells {
            self.desired.insert((ring, cell), border_mask);
        }
        self.ring4_desired.clear();
        for r4 in desired_ring4_sectors_for_anchor(next_anchor) {
            self.ring4_desired
                .insert(r4.sector, (r4.r3_min_c3, r4.r3_max_c3));
        }
        self.spawned
            .keys()
            .copied()
            .filter(|&(ring, cell)| !self.should_retain_spawned_cell(ring, cell))
            .collect()
    }

    fn evict_stale_ring4(&mut self, commands: &mut Commands) {
        let stale_r4: Vec<Point> = self
            .ring4_spawned
            .keys()
            .copied()
            .filter(|cell| !self.ring4_desired.contains_key(cell))
            .collect();
        for cell in stale_r4 {
            if let Some((_, entity)) = self.ring4_spawned.remove(&cell) {
                commands.entity(entity).try_despawn();
                self.evictions = self.evictions.saturating_add(1);
            }
        }
    }

    /// Bounded async task launcher (capped at `MAX_INFLIGHT_LOD_TASKS`), exposed for unit/integration tests.
    pub fn try_spawn_cell_future(
        &mut self,
        key: DistantCellKey,
        task: Task<BuiltDistantCell>,
    ) -> bool {
        if self.inflight_len() >= crate::streaming::worker_queue_limit(MAX_INFLIGHT_LOD_TASKS)
            || self.inflight.contains_key(&key)
        {
            return false;
        }
        self.desired.insert((key.ring, key.cell), key.border_mask);
        self.inflight.insert(key, task);
        true
    }

    /// Bounded async task launcher for Ring 4 (`6,144 m` batched `4×4` cell) macro-horizon sectors.
    pub fn try_spawn_ring4_future(
        &mut self,
        key: Ring4SectorKey,
        task: Task<BuiltRing4Sector>,
    ) -> bool {
        if self.inflight_len() >= crate::streaming::worker_queue_limit(MAX_INFLIGHT_LOD_TASKS)
            || self.ring4_inflight.contains_key(&key)
        {
            return false;
        }
        self.ring4_desired
            .insert(key.sector, (key.r3_min_c3, key.r3_max_c3));
        self.ring4_inflight.insert(key, task);
        true
    }

    /// Poll completed `AsyncComputeTaskPool` Ring 4 sector tasks within `LOD_COMMIT_BUDGET`.
    pub fn poll_completed_ring4(
        &mut self,
        started: Instant,
        budget_remaining: usize,
    ) -> Vec<BuiltRing4Sector> {
        let mut completed = Vec::new();
        let mut stale = Vec::new();
        for (&key, task) in &mut self.ring4_inflight {
            if let Some(built) = block_on(future::poll_once(task)) {
                let is_desired = self
                    .ring4_desired
                    .get(&key.sector)
                    .is_some_and(|&(rmin, rmax)| rmin == key.r3_min_c3 && rmax == key.r3_max_c3);
                if key.request_epoch == self.request_epoch && is_desired {
                    completed.push((key, built));
                } else {
                    stale.push(key);
                    self.dropped_stale_tasks = self.dropped_stale_tasks.saturating_add(1);
                }
            }
        }
        for key in stale {
            self.ring4_inflight.remove(&key);
        }
        for (key, built) in completed {
            self.ring4_inflight.remove(&key);
            self.ring4_ready.push_back(built);
        }

        let mut committed = Vec::new();
        while committed.len() < budget_remaining {
            if !committed.is_empty() && started.elapsed() >= LOD_COMMIT_BUDGET {
                break;
            }
            let Some(next) = self.ring4_ready.pop_front() else {
                break;
            };
            let is_desired =
                self.ring4_desired
                    .get(&next.key.sector)
                    .is_some_and(|&(rmin, rmax)| {
                        rmin == next.key.r3_min_c3 && rmax == next.key.r3_max_c3
                    });
            if next.key.request_epoch != self.request_epoch || !is_desired {
                self.dropped_stale_tasks = self.dropped_stale_tasks.saturating_add(1);
                continue;
            }
            self.total_committed_cells = self.total_committed_cells.saturating_add(1);
            committed.push(next);
        }
        committed
    }

    /// Poll completed `AsyncComputeTaskPool` Ring 2/3 tasks and drain up to `MAX_LOD_COMMITS_PER_FRAME`
    /// within `LOD_COMMIT_BUDGET`, discarding stale/epoch-mismatched results.
    pub fn poll_completed(&mut self, started: Instant) -> Vec<BuiltDistantCell> {
        let mut completed = Vec::new();
        let mut stale = Vec::new();
        for (&key, task) in &mut self.inflight {
            if let Some(built) = block_on(future::poll_once(task)) {
                let is_desired = self
                    .desired
                    .get(&(key.ring, key.cell))
                    .is_some_and(|&mask| mask == key.border_mask);
                if key.request_epoch == self.request_epoch && is_desired {
                    completed.push((key, built));
                } else {
                    stale.push(key);
                    self.dropped_stale_tasks = self.dropped_stale_tasks.saturating_add(1);
                }
            }
        }
        for key in stale {
            self.inflight.remove(&key);
        }
        for (key, built) in completed {
            self.inflight.remove(&key);
            self.ready.push_back(built);
        }

        let mut committed = Vec::new();
        while committed.len() < MAX_LOD_COMMITS_PER_FRAME {
            if !committed.is_empty() && started.elapsed() >= LOD_COMMIT_BUDGET {
                break;
            }
            let Some(next) = self.ready.pop_front() else {
                break;
            };
            let is_desired = self
                .desired
                .get(&(next.key.ring, next.key.cell))
                .is_some_and(|&mask| mask == next.key.border_mask);
            if next.key.request_epoch != self.request_epoch || !is_desired {
                self.dropped_stale_tasks = self.dropped_stale_tasks.saturating_add(1);
                continue;
            }
            self.total_committed_cells = self.total_committed_cells.saturating_add(1);
            committed.push(next);
        }
        committed
    }
}

pub(crate) struct DistantLodPlugin;

impl Plugin for DistantLodPlugin {
    fn build(&self, app: &mut App) {
        if app.is_plugin_added::<AssetPlugin>()
            && !app.world().contains_resource::<Assets<ShaderBuffer>>()
        {
            app.init_asset::<ShaderBuffer>();
            app.allow_ambiguous_resource::<Assets<ShaderBuffer>>();
        }
        app.init_resource::<DistantLodState>()
            .init_resource::<PackedHorizonArena>()
            .init_resource::<ForestAggregateTelemetry>()
            .add_systems(
                Update,
                sync_distant_lod
                    .in_set(SimSet::Stream)
                    .after(crate::streaming::stream_view)
                    .run_if(resource_exists::<Expedition>)
                    .run_if(crate::native_movie::fixed::gameplay_step),
            );
    }
}

/// Compute the Ring-3 macro-grid anchor `(c3x, c3z)` with an explicit
/// `DISTANT_LOD_HYSTERESIS_M` deadband around `prev_anchor` so oscillating across chunk,
/// Ring-2, or Ring-3 boundaries never thrashes distant-LOD cells.
pub fn distant_lod_anchor(player: Point, prev_anchor: Option<Point>) -> Point {
    let half3 = i64::from(RING3_CELL_M / 2);
    let cell3 = i64::from(RING3_CELL_M);
    let limit = half3 + i64::from(DISTANT_LOD_HYSTERESIS_M);
    let snap = |coord: i32| (i64::from(coord) + half3).div_euclid(cell3) as i32;
    match prev_anchor {
        None => Point::new(snap(player.x), snap(player.y)),
        Some(prev) => {
            let ax = i64::from(prev.x) * cell3;
            let az = i64::from(prev.y) * cell3;
            let cx = if (i64::from(player.x) - ax).abs() <= limit {
                prev.x
            } else {
                snap(player.x)
            };
            let cz = if (i64::from(player.y) - az).abs() <= limit {
                prev.y
            } else {
                snap(player.y)
            };
            Point::new(cx, cz)
        }
    }
}

/// Compute the deterministic Ring 2 (`96 m`, `>= 500 m` radius) and Ring 3 (`384 m`, `>= 1.5 km`
/// radius) macro-cell grid for an explicit Ring-3 anchor `anchor` so Ring 2 ↔ Ring 3 edges share
/// exact corner coordinates with zero T-junction gaps.
pub fn desired_ring_cells_for_anchor(anchor: Point) -> Vec<(LodRing, Point, u8)> {
    let c3x = anchor.x;
    let c3z = anchor.y;

    let r2_min_x3 = c3x - 2;
    let r2_max_x3 = c3x + 2; // exclusive, spans >= 576 m from anchor in all directions
    let r2_min_z3 = c3z - 2;
    let r2_max_z3 = c3z + 2;

    let r3_min_x3 = c3x - 8;
    let r3_max_x3 = c3x + 8; // exclusive, spans >= 2,880 m (> 6.14 km full horizon diameter!)
    let r3_min_z3 = c3z - 8;
    let r3_max_z3 = c3z + 8;

    let r2_min_x = r2_min_x3 * 4;
    let r2_max_x = r2_max_x3 * 4;
    let r2_min_z = r2_min_z3 * 4;
    let r2_max_z = r2_max_z3 * 4;

    let mut out = Vec::with_capacity(256 + 240);
    for mz in r2_min_z..r2_max_z {
        for mx in r2_min_x..r2_max_x {
            let mut border_mask = 0u8;
            if mz == r2_min_z {
                border_mask |= 1 << 0; // North
            }
            if mx == r2_max_x - 1 {
                border_mask |= 1 << 1; // East
            }
            if mz == r2_max_z - 1 {
                border_mask |= 1 << 2; // South
            }
            if mx == r2_min_x {
                border_mask |= 1 << 3; // West
            }
            out.push((LodRing::Ring2, Point::new(mx, mz), border_mask));
        }
    }

    for nz in r3_min_z3..r3_max_z3 {
        for nx in r3_min_x3..r3_max_x3 {
            if (r2_min_x3..r2_max_x3).contains(&nx) && (r2_min_z3..r2_max_z3).contains(&nz) {
                continue;
            }
            let mut border_mask = 0u8;
            if nz == r3_min_z3 {
                border_mask |= 1 << 0; // North outer Ring 3 -> Ring 4 seam
            }
            if nx == r3_max_x3 - 1 {
                border_mask |= 1 << 1; // East outer Ring 3 -> Ring 4 seam
            }
            if nz == r3_max_z3 - 1 {
                border_mask |= 1 << 2; // South outer Ring 3 -> Ring 4 seam
            }
            if nx == r3_min_x3 {
                border_mask |= 1 << 3; // West outer Ring 3 -> Ring 4 seam
            }
            out.push((LodRing::Ring3, Point::new(nx, nz), border_mask));
        }
    }
    out
}

/// Compute the deterministic Ring 4 (`2.88–24 km`, `1,536 m` cells) macro-horizon cell set
/// surrounding the active Ring 3 window `[anchor_c3 - 8 .. anchor_c3 + 8)`.
pub fn desired_ring4_cells_for_anchor(anchor_c3: Point) -> Vec<Ring4CellKey> {
    let r3_min_c3 = Point::new(anchor_c3.x - 8, anchor_c3.y - 8);
    let r3_max_c3 = Point::new(anchor_c3.x + 8, anchor_c3.y + 8);
    let anchor_c4 = Point::new(anchor_c3.x.div_euclid(4), anchor_c3.y.div_euclid(4));
    let anchor_wx = i64::from(anchor_c3.x) * i64::from(RING3_CELL_M);
    let anchor_wz = i64::from(anchor_c3.y) * i64::from(RING3_CELL_M);
    let max_r = i64::from(RING4_OUTER_RADIUS_M + RING4_CELL_M);
    let max_r2 = max_r * max_r;

    let span = (RING4_OUTER_RADIUS_M / RING4_CELL_M) + 1; // 16 cells = 24.576 km
    let mut out = Vec::with_capacity(800);
    for cz in (anchor_c4.y - span)..=(anchor_c4.y + span) {
        for cx in (anchor_c4.x - span)..=(anchor_c4.x + span) {
            let c3_min_x = cx * 4;
            let c3_max_x = c3_min_x + 4;
            let c3_min_z = cz * 4;
            let c3_max_z = c3_min_z + 4;
            // Skip Ring-4 cells 100% covered by Ring 2 + Ring 3.
            if c3_min_x >= r3_min_c3.x
                && c3_max_x <= r3_max_c3.x
                && c3_min_z >= r3_min_c3.y
                && c3_max_z <= r3_max_c3.y
            {
                continue;
            }
            let mid_x = i64::from(cx) * i64::from(RING4_CELL_M) + i64::from(RING4_CELL_M / 2);
            let mid_z = i64::from(cz) * i64::from(RING4_CELL_M) + i64::from(RING4_CELL_M / 2);
            let dx = mid_x - anchor_wx;
            let dz = mid_z - anchor_wz;
            if dx * dx + dz * dz > max_r2 {
                continue;
            }
            out.push(Ring4CellKey {
                cell: Point::new(cx, cz),
                r3_min_c3,
                r3_max_c3,
                request_epoch: 0,
            });
        }
    }
    out
}

/// Compute the deterministic Ring 4 (`2.88–24 km`, `1,536 m` cells) macro-horizon cell set for `player`.
pub fn desired_ring4_cells(player: Point) -> Vec<Ring4CellKey> {
    desired_ring4_cells_for_anchor(distant_lod_anchor(player, None))
}

/// Compute the batched Ring 4 (`2.88–24 km`, `6,144 m` = `4×4` cell sectors) GPU macro-horizon
/// sector set surrounding `[anchor_c3 - 8 .. anchor_c3 + 8)`. Produces `<= 64` merged GPU entities
/// covering the full `48 km × 48 km` horizon instead of `~760` individual draw calls.
pub fn desired_ring4_sectors_for_anchor(anchor_c3: Point) -> Vec<Ring4SectorKey> {
    let r3_min_c3 = Point::new(anchor_c3.x - 8, anchor_c3.y - 8);
    let r3_max_c3 = Point::new(anchor_c3.x + 8, anchor_c3.y + 8);
    let c3_per_sector = 4 * RING4_SECTOR_CELLS; // 16 Ring-3 cells = 6,144 m
    let anchor_sec = Point::new(
        anchor_c3.x.div_euclid(c3_per_sector),
        anchor_c3.y.div_euclid(c3_per_sector),
    );
    let anchor_wx = i64::from(anchor_c3.x) * i64::from(RING3_CELL_M);
    let anchor_wz = i64::from(anchor_c3.y) * i64::from(RING3_CELL_M);
    let max_r = i64::from(RING4_OUTER_RADIUS_M + RING4_SECTOR_M / 2);
    let max_r2 = max_r * max_r;

    let span = (RING4_OUTER_RADIUS_M / RING4_SECTOR_M) + 1; // 4..5 sectors = 24.5–30.7 km
    let mut out = Vec::with_capacity(68);
    for sz in (anchor_sec.y - span)..=(anchor_sec.y + span) {
        for sx in (anchor_sec.x - span)..=(anchor_sec.x + span) {
            let c3_min_x = sx * c3_per_sector;
            let c3_max_x = c3_min_x + c3_per_sector;
            let c3_min_z = sz * c3_per_sector;
            let c3_max_z = c3_min_z + c3_per_sector;
            if c3_min_x >= r3_min_c3.x
                && c3_max_x <= r3_max_c3.x
                && c3_min_z >= r3_min_c3.y
                && c3_max_z <= r3_max_c3.y
            {
                continue;
            }
            let mid_x = i64::from(sx) * i64::from(RING4_SECTOR_M) + i64::from(RING4_SECTOR_M / 2);
            let mid_z = i64::from(sz) * i64::from(RING4_SECTOR_M) + i64::from(RING4_SECTOR_M / 2);
            let dx = mid_x - anchor_wx;
            let dz = mid_z - anchor_wz;
            if dx * dx + dz * dz > max_r2 {
                continue;
            }
            out.push(Ring4SectorKey {
                sector: Point::new(sx, sz),
                r3_min_c3,
                r3_max_c3,
                request_epoch: 0,
            });
        }
    }
    out
}

/// Compute the deterministic Ring 2 (`96 m`, `>= 500 m` radius) and Ring 3 (`384 m`, `>= 1.5 km`
/// radius) macro-cell grid around `player` aligned to `RING3_CELL_M` boundaries so Ring 2 ↔ Ring 3
/// edges share exact corner coordinates with zero T-junction gaps.
pub fn desired_ring_cells(player: Point) -> Vec<(LodRing, Point, u8)> {
    desired_ring_cells_for_anchor(distant_lod_anchor(player, None))
}

/// Compute desired Ring 2 / Ring 3 macro-cells with explicit anchor hysteresis relative to
/// `prev_anchor`, returning `(next_anchor, cells)`.
pub fn desired_ring_cells_with_hysteresis(
    player: Point,
    prev_anchor: Option<Point>,
) -> (Point, Vec<(LodRing, Point, u8)>) {
    let anchor = distant_lod_anchor(player, prev_anchor);
    (anchor, desired_ring_cells_for_anchor(anchor))
}

/// Pure CPU builder for one Ring 2 or Ring 3 macro-cell using world-signed `i32` coordinates
/// relative to `key.world_origin()`. Safe to run on `AsyncComputeTaskPool`.
pub fn build_distant_cell_cpu(
    region: &RegionalWorld,
    key: DistantCellKey,
    excluded_chunks: &[ChunkCoord],
) -> BuiltDistantCell {
    build_distant_cell_cpu_with_options(
        region,
        key,
        excluded_chunks,
        Season::Summer,
        ForestProxyQualityTier::VoxelCluster3D,
    )
}

/// Pure CPU builder for one Ring 2 or Ring 3 macro-cell with explicit world `season` and
/// adaptive forest proxy quality tier (`VoxelCluster3D` or `CanopyRelief2D`).
pub fn build_distant_cell_cpu_with_options(
    region: &RegionalWorld,
    key: DistantCellKey,
    excluded_chunks: &[ChunkCoord],
    season: Season,
    forest_quality: ForestProxyQualityTier,
) -> BuiltDistantCell {
    let cell_origin = key.world_origin();
    let size = key.ring.cell_size_m();
    let step = key.ring.step_m();
    let n = (size / step) as usize; // 8
    let stride = n + 1; // 9

    let mut heights_m = vec![0.0_f32; stride * stride];
    let mut is_water_node = vec![false; stride * stride];
    let atlas = region.atlas();

    let geology_v3 = region.features().geology_v3;
    let use_relief = region.features().pcg_v2 || geology_v3;
    for gz in 0..stride {
        let wz = cell_origin.y + gz as i32 * step;
        for gx in 0..stride {
            let wx = cell_origin.x + gx as i32 * step;
            let p = Point::new(wx, wz);
            let h_cm = if use_relief { region.height_cm(p) } else { 0 };
            heights_m[gz * stride + gx] = h_cm as f32 * 0.01;
            is_water_node[gz * stride + gx] = atlas.sample(p).is_some_and(|s| s.water);
        }
    }

    // Snap intermediate vertices on outer ring borders (Ring 2 -> Ring 3 48 m corners, and
    // Ring 3 -> Ring 4 192 m corners) so adjacent macro-ring boundaries are 100% watertight.
    if key.border_mask != 0 {
        let snap_line = |heights: &mut [f32], indices: &[usize]| {
            // Endpoints at 0, 4, 8 match the coarser outer ring's vertices; interpolate 1..=3 and 5..=7.
            for seg_start in [0usize, 4usize] {
                let h0 = heights[indices[seg_start]];
                let h1 = heights[indices[seg_start + 4]];
                for k in 1..4 {
                    let t = k as f32 * 0.25;
                    heights[indices[seg_start + k]] = h0 + (h1 - h0) * t;
                }
            }
        };
        if key.border_mask & (1 << 0) != 0 {
            let row: Vec<usize> = (0..stride).collect();
            snap_line(&mut heights_m, &row);
        }
        if key.border_mask & (1 << 1) != 0 {
            let col: Vec<usize> = (0..stride).map(|gz| gz * stride + (stride - 1)).collect();
            snap_line(&mut heights_m, &col);
        }
        if key.border_mask & (1 << 2) != 0 {
            let row: Vec<usize> = (0..stride).map(|gx| (stride - 1) * stride + gx).collect();
            snap_line(&mut heights_m, &row);
        }
        if key.border_mask & (1 << 3) != 0 {
            let col: Vec<usize> = (0..stride).map(|gz| gz * stride).collect();
            snap_line(&mut heights_m, &col);
        }
    }

    let mut batch = Batch::default();
    let mut bldg_batch = Batch::default();
    let seed = region.seed();
    let sample_terrain_tint = |p: Point, h_m: f32, nrm_y: f32| -> Tint {
        let Some(s) = atlas.sample(p) else {
            return color([0.22, 0.29, 0.18], 1.0);
        };
        if s.water || s.land_use == LandUse::Water {
            return if geology_v3 {
                color([0.16, 0.44, 0.48], 1.0)
            } else {
                color([0.29, 0.43, 0.41], 1.0)
            };
        }
        if geology_v3 && s.settlement.is_none() && s.road.is_none() {
            use worldgen::region::geology::{WhittakerBiome, sample_geology};
            let g = sample_geology(seed, p);
            let strata = 0.88 + 0.16 * g.strata_band;
            // Steep alpine/canyon headwalls expose bare crystalline granite or sandstone strata.
            if h_m >= 1_440.0 {
                let snow_w = ((h_m - 1_420.0) / 280.0).clamp(0.0, 1.0)
                    * ((nrm_y - 0.54) / 0.24).clamp(0.0, 1.0);
                let rock = [0.36 * strata, 0.38 * strata, 0.42 * strata];
                let snow = [0.90, 0.93, 0.97];
                return color(
                    [
                        rock[0] + (snow[0] - rock[0]) * snow_w,
                        rock[1] + (snow[1] - rock[1]) * snow_w,
                        rock[2] + (snow[2] - rock[2]) * snow_w,
                    ],
                    1.0,
                );
            }
            if nrm_y < 0.72 {
                return match g.biome {
                    WhittakerBiome::RedrockBadlands | WhittakerBiome::SandDesert => {
                        let s2 =
                            0.84 + 0.24 * ((h_m * 0.19 + g.strata_band * 3.1).sin() * 0.5 + 0.5);
                        color([0.66 * s2, 0.49 * s2, 0.35 * s2], 1.0)
                    }
                    _ => color([0.44 * strata, 0.43 * strata, 0.41 * strata], 1.0),
                };
            }
            return match g.biome {
                WhittakerBiome::AlpineGlacier => color([0.84, 0.88, 0.94], 1.0),
                WhittakerBiome::SubalpineConifer => color([0.13, 0.25, 0.18], 1.0),
                WhittakerBiome::MontanePine => color([0.17, 0.30, 0.19], 1.0),
                WhittakerBiome::TemperateBroadleaf => color([0.22, 0.35, 0.18], 1.0),
                WhittakerBiome::RiparianBottomland => color([0.25, 0.40, 0.22], 1.0),
                WhittakerBiome::PrairieSavanna => color([0.48, 0.50, 0.27], 1.0),
                WhittakerBiome::AridSteppe => color([0.56, 0.50, 0.33], 1.0),
                WhittakerBiome::SandDesert => color([0.74, 0.65, 0.48], 1.0),
                WhittakerBiome::RedrockBadlands => {
                    let s2 = 0.86 + 0.22 * ((h_m * 0.19 + g.strata_band * 3.1).sin() * 0.5 + 0.5);
                    color([0.69 * s2, 0.54 * s2, 0.39 * s2], 1.0)
                }
                WhittakerBiome::CoastalHeath => color([0.34, 0.41, 0.29], 1.0),
            };
        }
        match s.terrain {
            Terrain::Rock => color([0.44, 0.43, 0.41], 1.0),
            Terrain::Sand => color([0.46, 0.42, 0.31], 1.0),
            Terrain::Forest => color([0.19, 0.30, 0.17], 1.0),
            Terrain::Road | Terrain::Bridge => color([0.28, 0.29, 0.30], 1.0),
            _ => match s.land_use {
                LandUse::Woodland => color([0.23, 0.34, 0.19], 1.0),
                LandUse::Cropland => color([0.45, 0.51, 0.29], 1.0),
                LandUse::Wetland => color([0.36, 0.43, 0.27], 1.0),
                LandUse::Urban | LandUse::Suburban => color([0.46, 0.54, 0.31], 1.0),
                LandUse::Town | LandUse::Village => color([0.46, 0.54, 0.31], 1.0),
                LandUse::Pasture => color([0.48, 0.55, 0.30], 1.0),
                LandUse::Water => color([0.29, 0.43, 0.41], 1.0),
            },
        }
    };

    // Emit shared-corner terrain grid (computing slope normal first so distant peaks & cliffs tint physically).
    let base_idx = batch.positions.len() as u32;
    for gz in 0..stride {
        let lz = (gz as i32 * step) as f32 - 0.5;
        let wz = cell_origin.y + gz as i32 * step;
        for gx in 0..stride {
            let lx = (gx as i32 * step) as f32 - 0.5;
            let wx = cell_origin.x + gx as i32 * step;
            let idx = gz * stride + gx;
            batch
                .positions
                .push([lx, heights_m[idx] + TERRAIN_Y_BIAS, lz]);
            let hx0 = if gx > 0 {
                heights_m[idx - 1]
            } else {
                heights_m[idx]
            };
            let hx1 = if gx + 1 < stride {
                heights_m[idx + 1]
            } else {
                heights_m[idx]
            };
            let hz0 = if gz > 0 {
                heights_m[idx - stride]
            } else {
                heights_m[idx]
            };
            let hz1 = if gz + 1 < stride {
                heights_m[idx + stride]
            } else {
                heights_m[idx]
            };
            let dx = if gx > 0 && gx + 1 < stride { 2.0 } else { 1.0 } * step as f32;
            let dz = if gz > 0 && gz + 1 < stride { 2.0 } else { 1.0 } * step as f32;
            let nrm = Vec3::new(-(hx1 - hx0) / dx, 1.0, -(hz1 - hz0) / dz).normalize_or_zero();
            batch.normals.push(nrm.to_array());
            batch.colors.push(sample_terrain_tint(
                Point::new(wx, wz),
                heights_m[idx],
                nrm.y,
            ));
        }
    }
    let excluded_set: FxHashSet<ChunkCoord> = if key.ring == LodRing::Ring2 {
        excluded_chunks.iter().copied().collect()
    } else {
        FxHashSet::default()
    };
    for gz in 0..n {
        let qz = cell_origin.y + gz as i32 * step + step / 2;
        for gx in 0..n {
            let qx = cell_origin.x + gx as i32 * step + step / 2;
            if !excluded_set.is_empty() && excluded_set.contains(&Point::new(qx, qz).chunk()) {
                continue;
            }
            let i00 = base_idx + (gz * stride + gx) as u32;
            let i10 = i00 + 1;
            let i01 = i00 + stride as u32;
            let i11 = i01 + 1;
            batch.indices.extend([i00, i01, i11, i00, i11, i10]);
        }
    }
    // v20 Ring-2 steep-cliff seam skirt: drop a clean -14 m vertical bedrock lip along any edge
    // bordering an excluded Ring-1 chunk in geology_v3 so 45 deg+ alpine/canyon seams stay sealed.
    if geology_v3 && key.ring == LodRing::Ring2 && !excluded_set.is_empty() {
        let is_excluded = |gx: i32, gz: i32| -> bool {
            let qx = cell_origin.x + gx * step + step / 2;
            let qz = cell_origin.y + gz * step + step / 2;
            excluded_set.contains(&Point::new(qx, qz).chunk())
        };
        let mut emit_skirt_edge = |a_idx: usize, b_idx: usize| {
            let pa = batch.positions[base_idx as usize + a_idx];
            let pb = batch.positions[base_idx as usize + b_idx];
            let ca = batch.colors[base_idx as usize + a_idx];
            let cb = batch.colors[base_idx as usize + b_idx];
            let na = batch.normals[base_idx as usize + a_idx];
            let nb = batch.normals[base_idx as usize + b_idx];
            let v0 = batch.positions.len() as u32;
            batch.positions.extend([
                pa,
                pb,
                [pb[0], pb[1] - 14.0, pb[2]],
                [pa[0], pa[1] - 14.0, pa[2]],
            ]);
            batch.normals.extend([na, nb, nb, na]);
            batch.colors.extend([ca, cb, cb, ca]);
            batch.indices.extend([
                v0,
                v0 + 1,
                v0 + 2,
                v0,
                v0 + 2,
                v0 + 3,
                v0,
                v0 + 2,
                v0 + 1,
                v0,
                v0 + 3,
                v0 + 2,
            ]);
        };
        for gz in 0..n {
            for gx in 0..n {
                if is_excluded(gx as i32, gz as i32) {
                    continue;
                }
                let i00 = gz * stride + gx;
                let i10 = i00 + 1;
                let i01 = i00 + stride;
                let i11 = i01 + 1;
                if is_excluded(gx as i32, gz as i32 - 1) {
                    emit_skirt_edge(i00, i10);
                }
                if is_excluded(gx as i32, gz as i32 + 1) {
                    emit_skirt_edge(i01, i11);
                }
                if is_excluded(gx as i32 - 1, gz as i32) {
                    emit_skirt_edge(i00, i01);
                }
                if is_excluded(gx as i32 + 1, gz as i32) {
                    emit_skirt_edge(i10, i11);
                }
            }
        }
    }

    let sample_grid_y = |lx: f32, lz: f32| -> f32 {
        let fx = ((lx + 0.5) / step as f32).clamp(0.0, n as f32);
        let fz = ((lz + 0.5) / step as f32).clamp(0.0, n as f32);
        let x0 = (fx.floor() as usize).min(n - 1);
        let z0 = (fz.floor() as usize).min(n - 1);
        let u = fx - x0 as f32;
        let v = fz - z0 as f32;
        let h00 = heights_m[z0 * stride + x0];
        let h10 = heights_m[z0 * stride + x0 + 1];
        let h01 = heights_m[(z0 + 1) * stride + x0];
        let h11 = heights_m[(z0 + 1) * stride + x0 + 1];
        let h0 = h00 + (h10 - h00) * u;
        let h1 = h01 + (h11 - h01) * u;
        h0 + (h1 - h0) * v
    };

    let cell_end = Point::new(cell_origin.x + size, cell_origin.y + size);
    let mut forest_summary: Option<ForestAggregateTileSummary> = None;
    let sample_terrain_y = |lx: f32, lz: f32| -> f32 { sample_grid_y(lx, lz) + TERRAIN_Y_BIAS };
    match key.ring {
        LodRing::Ring2 => {
            emit_ring2_airports(
                &mut batch,
                region,
                cell_origin,
                cell_end,
                &excluded_set,
                &sample_grid_y,
            );
            emit_ring2_urban_paving(
                &mut batch,
                region,
                cell_origin,
                cell_end,
                &excluded_set,
                &sample_grid_y,
            );
            emit_ring2_roads(
                &mut batch,
                region,
                cell_origin,
                size,
                &excluded_set,
                &sample_grid_y,
            );
            if region.features().non_grid_towns {
                emit_ring2_non_grid_roads(
                    &mut batch,
                    region,
                    cell_origin,
                    cell_end,
                    &excluded_set,
                    &sample_grid_y,
                );
            }
            let mut ring2_buildings = Batch::default();
            let mut building_exclusions: Vec<(Point, Point)> = Vec::new();
            collect_macro_forest_exclusions(
                region,
                cell_origin,
                cell_end,
                &mut building_exclusions,
            );
            emit_ring2_buildings(
                &mut ring2_buildings,
                region,
                cell_origin,
                cell_end,
                excluded_chunks,
                &sample_grid_y,
                &mut building_exclusions,
            );
            // Proportional Gothic Alpine Peak Castle Citadel drum/spire + viaduct silhouette in Ring 2.
            if let Some(citadel) = region.citadel()
                && citadel.anchor.x >= cell_origin.x
                && citadel.anchor.x < cell_end.x
                && citadel.anchor.y >= cell_origin.y
                && citadel.anchor.y < cell_end.y
                && !excluded_set.contains(&citadel.owner_chunk)
            {
                emit_distant_citadel_silhouette(&mut ring2_buildings, citadel, cell_origin, 2);
            }
            bldg_batch = ring2_buildings;
            // Wave 17 P33: Ring-2 (64–500 m, beyond Ring-1 instance eviction cutoff) emits level-0
            // 16×16 hierarchical voxel-aggregate forest crown clusters over woodland/forest tiles
            // outside roads, water, buildings, airports, and excluded Ring-1 chunks.
            if should_evict_instances_to_aggregate(
                RING2_CELL_M as f32,
                6.0,
                60.0_f32.to_radians(),
                1080.0,
                DEFAULT_INSTANCE_EVICT_PX_THRESHOLD,
            ) {
                let tile = ForestVoxelAggregateTile::from_region(
                    region,
                    cell_origin,
                    RING2_CELL_M,
                    season,
                    &excluded_set,
                    &building_exclusions,
                    &sample_terrain_y,
                );
                if tile.occupied_l0_voxels > 0 {
                    let stats = emit_forest_voxel_aggregate_into_batch(
                        &mut batch,
                        &tile,
                        0,
                        forest_quality,
                    );
                    forest_summary = Some(tile.summary_from_emit(stats));
                }
            }
        }
        LodRing::Ring3 => {
            forest_summary = emit_ring3_water_and_canopy(
                &mut batch,
                region,
                cell_origin,
                step,
                n,
                &heights_m,
                stride,
                season,
                forest_quality,
                &sample_terrain_y,
            );
            emit_ring3_roads_and_bridges(&mut batch, region, cell_origin, size, &sample_grid_y);
            emit_ring3_buildings_and_skyline(
                &mut batch,
                &mut bldg_batch,
                region,
                cell_origin,
                cell_end,
                &sample_grid_y,
            );
            if let Some(citadel) = region.citadel()
                && citadel.anchor.x >= cell_origin.x
                && citadel.anchor.x < cell_end.x
                && citadel.anchor.y >= cell_origin.y
                && citadel.anchor.y < cell_end.y
            {
                emit_distant_citadel_silhouette(&mut bldg_batch, citadel, cell_origin, 3);
            }
        }
    }

    let vertex_count = batch.positions.len() + bldg_batch.positions.len();
    let triangle_count = (batch.indices.len() + bldg_batch.indices.len()) / 3;
    let bounds = batch.bounds().or_else(|| bldg_batch.bounds());
    let mesh = (!batch.indices.is_empty()).then(|| batch.into_mesh());
    let building_mesh = (!bldg_batch.indices.is_empty()).then(|| bldg_batch.into_mesh());
    BuiltDistantCell {
        key,
        world_origin: cell_origin,
        mesh,
        building_mesh,
        bounds,
        vertex_count,
        triangle_count,
        forest_summary,
    }
}

/// Collects coarse world-metre exclusion rectangles (airports, runways, aprons, and Alpine Citadel)
/// overlapping `[cell_origin, cell_end)` so distant forest aggregates stay clear of infrastructure.
fn collect_macro_forest_exclusions(
    region: &RegionalWorld,
    cell_origin: Point,
    cell_end: Point,
    out: &mut Vec<(Point, Point)>,
) {
    let pad = 8;
    let overlaps = |b_min: Point, b_max: Point| {
        b_max.x + pad >= cell_origin.x
            && b_min.x - pad <= cell_end.x
            && b_max.y + pad >= cell_origin.y
            && b_min.y - pad <= cell_end.y
    };
    let push_padded = |out: &mut Vec<(Point, Point)>, min: Point, max: Point, p: i32| {
        out.push((
            Point::new(min.x.saturating_sub(p), min.y.saturating_sub(p)),
            Point::new(max.x.saturating_add(p), max.y.saturating_add(p)),
        ));
    };
    for airport in region.airports() {
        let rw = airport.runway.bounds;
        let ap = airport.apron;
        let tx = airport.taxiway_bounds();
        if overlaps(rw.min, rw.max) {
            push_padded(out, rw.min, rw.max, pad);
        }
        if overlaps(ap.min, ap.max) {
            push_padded(out, ap.min, ap.max, pad);
        }
        if overlaps(tx.min, tx.max) {
            push_padded(out, tx.min, tx.max, pad);
        }
        if let Some((tmin, tmax)) = bounds(airport.terminal.tiles.iter().copied())
            && overlaps(tmin, tmax)
        {
            push_padded(out, tmin, tmax, 6);
        }
    }
    if let Some(citadel) = region.citadel() {
        let cmin = Point::new(citadel.anchor.x - 42, citadel.anchor.y - 54);
        let cmax = Point::new(citadel.anchor.x + 42, citadel.anchor.y + 68);
        if overlaps(cmin, cmax) {
            out.push((cmin, cmax));
        }
    }
}

fn emit_ring2_airports(
    batch: &mut Batch,
    region: &RegionalWorld,
    cell_origin: Point,
    cell_end: Point,
    excluded_set: &FxHashSet<ChunkCoord>,
    sample_grid_y: &impl Fn(f32, f32) -> f32,
) {
    let ox = cell_origin.x as f32;
    let oz = cell_origin.y as f32;
    let apron_tint = color([0.62, 0.61, 0.58], 1.0);
    let taxi_tint = color([0.39, 0.40, 0.41], 1.0);
    let runway_tint = color([0.24, 0.25, 0.27], 1.0);
    let stripe_tint = color([0.90, 0.91, 0.89], 1.0);
    let mut emit_clipped = |min: Point, max: Point, lift: f32, tint: Tint| {
        let x0 = min.x.max(cell_origin.x);
        let z0 = min.y.max(cell_origin.y);
        let x1 = max.x.min(cell_end.x);
        let z1 = max.y.min(cell_end.y);
        if x1 <= x0 || z1 <= z0 {
            return;
        }
        const SUB_STEP: i32 = 12;
        let mut sz = z0;
        while sz < z1 {
            let nz = (sz + SUB_STEP).min(z1);
            let mut sx = x0;
            while sx < x1 {
                let nx = (sx + SUB_STEP).min(x1);
                if !excluded_set.is_empty() {
                    let c_mid = Point::new((sx + nx) / 2, (sz + nz) / 2).chunk();
                    let c_min = Point::new(sx, sz).chunk();
                    let c_max = Point::new(nx - 1, nz - 1).chunk();
                    if excluded_set.contains(&c_mid)
                        || excluded_set.contains(&c_min)
                        || excluded_set.contains(&c_max)
                    {
                        sx = nx;
                        continue;
                    }
                }
                let lx0 = sx as f32 - ox - 0.5;
                let lz0 = sz as f32 - oz - 0.5;
                let lx1 = nx as f32 - ox - 0.5;
                let lz1 = nz as f32 - oz - 0.5;
                let y00 = sample_grid_y(lx0, lz0) + TERRAIN_Y_BIAS + lift;
                let y01 = sample_grid_y(lx0, lz1) + TERRAIN_Y_BIAS + lift;
                let y11 = sample_grid_y(lx1, lz1) + TERRAIN_Y_BIAS + lift;
                let y10 = sample_grid_y(lx1, lz0) + TERRAIN_Y_BIAS + lift;
                batch.face(
                    [
                        Vec3::new(lx0, y00, lz0),
                        Vec3::new(lx0, y01, lz1),
                        Vec3::new(lx1, y11, lz1),
                        Vec3::new(lx1, y10, lz0),
                    ],
                    tint,
                );
                sx = nx;
            }
            sz = nz;
        }
    };
    for airport in region.airports() {
        let rw = airport.runway.bounds;
        let ap = airport.apron;
        let tx = airport.taxiway_bounds();
        let pad = 8;
        let overlaps = |b_min: Point, b_max: Point| {
            b_max.x + pad >= cell_origin.x
                && b_min.x - pad <= cell_end.x
                && b_max.y + pad >= cell_origin.y
                && b_min.y - pad <= cell_end.y
        };
        if overlaps(ap.min, ap.max) {
            emit_clipped(ap.min, ap.max, 0.030, apron_tint);
        }
        if overlaps(tx.min, tx.max) {
            emit_clipped(tx.min, tx.max, 0.042, taxi_tint);
        }
        if overlaps(rw.min, rw.max) {
            emit_clipped(rw.min, rw.max, 0.056, runway_tint);
            let along_x = (rw.max.x - rw.min.x) >= (rw.max.y - rw.min.y);
            if along_x {
                let my = (rw.min.y + rw.max.y) / 2;
                let mut sx = rw.min.x + 10;
                while sx + 12 < rw.max.x {
                    emit_clipped(
                        Point::new(sx, my),
                        Point::new(sx + 10, my + 1),
                        0.068,
                        stripe_tint,
                    );
                    sx += 22;
                }
            } else {
                let mx = (rw.min.x + rw.max.x) / 2;
                let mut sz = rw.min.y + 10;
                while sz + 12 < rw.max.y {
                    emit_clipped(
                        Point::new(mx, sz),
                        Point::new(mx + 1, sz + 10),
                        0.068,
                        stripe_tint,
                    );
                    sz += 22;
                }
            }
        }
    }
}

fn emit_ring2_urban_paving(
    batch: &mut Batch,
    region: &RegionalWorld,
    cell_origin: Point,
    cell_end: Point,
    excluded_set: &FxHashSet<ChunkCoord>,
    sample_grid_y: &impl Fn(f32, f32) -> f32,
) {
    let pad = 128;
    let overlaps_urban = region.atlas().settlements().iter().any(|s| {
        let r = s.radius + pad;
        s.center.x + r >= cell_origin.x
            && s.center.x - r <= cell_end.x
            && s.center.y + r >= cell_origin.y
            && s.center.y - r <= cell_end.y
    }) || region.airports().iter().any(|a| {
        let rw = a.runway.bounds;
        let ap = a.apron;
        let min_x = rw.min.x.min(ap.min.x) - 160;
        let min_y = rw.min.y.min(ap.min.y) - 160;
        let max_x = rw.max.x.max(ap.max.x) + 160;
        let max_y = rw.max.y.max(ap.max.y) + 160;
        max_x >= cell_origin.x
            && min_x <= cell_end.x
            && max_y >= cell_origin.y
            && min_y <= cell_end.y
    });
    if !overlaps_urban {
        return;
    }
    const STRIDE: i32 = 2;
    let ox = cell_origin.x as f32;
    let oz = cell_origin.y as f32;
    let road_tint = color([0.34, 0.35, 0.37], 1.0);
    let pave_tint = color([0.62, 0.61, 0.58], 1.0);
    let non_grid = region.features().non_grid_towns;
    let size_x = cell_end.x - cell_origin.x;
    let size_z = cell_end.y - cell_origin.y;

    let mut emit_run = |x0: i32, x1: i32, lz: i32, kind: u8| {
        let (lift, tint) = if kind == 1 {
            (0.050_f32, road_tint)
        } else {
            (0.036_f32, pave_tint)
        };
        const MAX_RUN_STEP: i32 = 6;
        let lz0 = lz as f32 - 0.5;
        let lz1 = (lz + STRIDE) as f32 - 0.5;
        let mut sx = x0;
        while sx < x1 {
            let nx = (sx + MAX_RUN_STEP).min(x1);
            let lx0 = sx as f32 - 0.5;
            let lx1 = nx as f32 - 0.5;
            let y00 = sample_grid_y(lx0, lz0) + TERRAIN_Y_BIAS + lift;
            let y01 = sample_grid_y(lx0, lz1) + TERRAIN_Y_BIAS + lift;
            let y11 = sample_grid_y(lx1, lz1) + TERRAIN_Y_BIAS + lift;
            let y10 = sample_grid_y(lx1, lz0) + TERRAIN_Y_BIAS + lift;
            batch.face(
                [
                    Vec3::new(lx0, y00, lz0),
                    Vec3::new(lx0, y01, lz1),
                    Vec3::new(lx1, y11, lz1),
                    Vec3::new(lx1, y10, lz0),
                ],
                tint,
            );
            sx = nx;
        }
    };

    let mut dz = 0;
    while dz < size_z {
        let wz = cell_origin.y + dz;
        let mut run_kind = 0u8;
        let mut run_start = 0i32;
        let mut dx = 0;
        while dx < size_x {
            let wx = cell_origin.x + dx;
            let p = Point::new(wx, wz);
            let p_far = Point::new(wx + STRIDE - 1, wz + STRIDE - 1);
            let kind = if (!excluded_set.is_empty()
                && (excluded_set.contains(&p.chunk()) || excluded_set.contains(&p_far.chunk())))
                || (non_grid && region.point_inside_non_grid_town_core(p))
            {
                0
            } else {
                match region.tile(p).terrain {
                    Terrain::Road | Terrain::Bridge => 1,
                    Terrain::Pavement => 2,
                    _ => 0,
                }
            };
            if kind != run_kind {
                if run_kind != 0 {
                    emit_run(run_start, dx, dz, run_kind);
                }
                run_kind = kind;
                run_start = dx;
            }
            dx += STRIDE;
        }
        if run_kind != 0 {
            emit_run(run_start, size_x, dz, run_kind);
        }
        dz += STRIDE;
    }
    let _ = (ox, oz);
}

#[inline]
fn ring2_local_point_excluded(
    cell_origin: Point,
    excluded_set: &FxHashSet<ChunkCoord>,
    lx: f32,
    lz: f32,
) -> bool {
    if excluded_set.is_empty() {
        return false;
    }
    let pt = Point::new(
        cell_origin.x + (lx + 0.5).floor() as i32,
        cell_origin.y + (lz + 0.5).floor() as i32,
    );
    excluded_set.contains(&pt.chunk())
}

fn emit_ring2_non_grid_roads(
    batch: &mut Batch,
    region: &RegionalWorld,
    cell_origin: Point,
    cell_end: Point,
    excluded_set: &FxHashSet<ChunkCoord>,
    sample_grid_y: &impl Fn(f32, f32) -> f32,
) {
    let mut seen = FxHashSet::default();
    let ox = cell_origin.x as f64;
    let oz = cell_origin.y as f64;
    let walk_tint = color([0.64, 0.63, 0.59], 1.0);
    let tint = color([0.35, 0.36, 0.38], 1.0);
    let stripe_tint = color([0.78, 0.72, 0.44], 1.0);
    let size = (cell_end.x - cell_origin.x) as f32;
    let lo = -0.5_f32;
    let hi = size - 0.5;
    let c0 = cell_origin.chunk();
    let c1 = Point::new(cell_end.x - 1, cell_end.y - 1).chunk();
    for cy in c0.y..=c1.y {
        for cx in c0.x..=c1.x {
            let cc = ChunkCoord::new(cx, cy);
            if !excluded_set.is_empty() && excluded_set.contains(&cc) {
                continue;
            }
            for edge in region.non_grid_road_edges_iter_in_chunk(cc) {
                if !seen.insert(edge.id) {
                    continue;
                }
                let is_alley = edge.tier == worldgen::regional::RoadTier::Alley;
                let hw = edge.tier.half_width_m();
                let walk_hw = if is_alley { hw * 1.075 } else { hw + 1.45 };
                let surface_tint = if is_alley {
                    color([0.55, 0.53, 0.49], 1.0)
                } else {
                    tint
                };
                for seg in edge.points.windows(2) {
                    let ax = (seg[0][0] - ox) as f32;
                    let az = (seg[0][1] - oz) as f32;
                    let bx = (seg[1][0] - ox) as f32;
                    let bz = (seg[1][1] - oz) as f32;
                    let margin = walk_hw + 2.0;
                    if ax.max(bx) < lo - margin
                        || ax.min(bx) > hi + margin
                        || az.max(bz) < lo - margin
                        || az.min(bz) > hi + margin
                    {
                        continue;
                    }
                    let dx = bx - ax;
                    let dz = bz - az;
                    let len = dx.hypot(dz);
                    if len < 0.4 {
                        continue;
                    }
                    let dir_x = dx / len;
                    let dir_z = dz / len;
                    let mut t0 = 0.0_f32;
                    let mut t1 = len;
                    for (o, d) in [(ax, dir_x), (az, dir_z)] {
                        if d.abs() < 1e-6 {
                            if o < lo || o > hi {
                                t1 = t0;
                                break;
                            }
                        } else {
                            let s0 = (lo - o) / d;
                            let s1 = (hi - o) / d;
                            t0 = t0.max(s0.min(s1));
                            t1 = t1.min(s0.max(s1));
                        }
                    }
                    if t1 <= t0 + 0.35 {
                        continue;
                    }
                    let unit_perp = Vec2::new(-dir_z, dir_x);
                    let pieces = (((t1 - t0) / 6.0).ceil() as usize).clamp(1, 32);
                    let mut emit_ribbon = |p0: Vec2, p1: Vec2, half_w: f32, lift: f32, c: Tint| {
                        let perp = unit_perp * half_w;
                        let q0 = p0 - perp;
                        let q1 = p0 + perp;
                        let q2 = p1 + perp;
                        let q3 = p1 - perp;
                        let y0 = sample_grid_y(q0.x, q0.y) + TERRAIN_Y_BIAS + lift;
                        let y1 = sample_grid_y(q1.x, q1.y) + TERRAIN_Y_BIAS + lift;
                        let y2 = sample_grid_y(q2.x, q2.y) + TERRAIN_Y_BIAS + lift;
                        let y3 = sample_grid_y(q3.x, q3.y) + TERRAIN_Y_BIAS + lift;
                        batch.face(
                            [
                                Vec3::new(q0.x, y0, q0.y),
                                Vec3::new(q1.x, y1, q1.y),
                                Vec3::new(q2.x, y2, q2.y),
                                Vec3::new(q3.x, y3, q3.y),
                            ],
                            c,
                        );
                    };
                    for i in 0..pieces {
                        let s0 = t0 + (t1 - t0) * (i as f32 / pieces as f32);
                        let s1 = t0 + (t1 - t0) * ((i + 1) as f32 / pieces as f32);
                        let p0 = Vec2::new(ax + dir_x * s0, az + dir_z * s0);
                        let p1 = Vec2::new(ax + dir_x * s1, az + dir_z * s1);
                        let pm = 0.5 * (p0 + p1);
                        let w_perp = unit_perp * walk_hw;
                        let c0 = p0 - w_perp;
                        let c1 = p0 + w_perp;
                        let c2 = p1 + w_perp;
                        let c3 = p1 - w_perp;
                        if ring2_local_point_excluded(cell_origin, excluded_set, pm.x, pm.y)
                            || ring2_local_point_excluded(cell_origin, excluded_set, c0.x, c0.y)
                            || ring2_local_point_excluded(cell_origin, excluded_set, c1.x, c1.y)
                            || ring2_local_point_excluded(cell_origin, excluded_set, c2.x, c2.y)
                            || ring2_local_point_excluded(cell_origin, excluded_set, c3.x, c3.y)
                        {
                            continue;
                        }
                        emit_ribbon(p0, p1, walk_hw, 0.036, walk_tint);
                        emit_ribbon(p0, p1, hw, 0.052, surface_tint);
                        if hw >= 4.0 {
                            emit_ribbon(p0, p1, 0.12, 0.066, stripe_tint);
                        }
                    }
                }
            }
        }
    }
}

fn emit_ring2_roads(
    batch: &mut Batch,
    region: &RegionalWorld,
    cell_origin: Point,
    size: i32,
    excluded_set: &FxHashSet<ChunkCoord>,
    sample_grid_y: &impl Fn(f32, f32) -> f32,
) {
    let road_tint = color([0.27, 0.28, 0.29], 1.0);
    let ox = cell_origin.x as f32;
    let oz = cell_origin.y as f32;
    let lo = -0.5_f32;
    let hi = size as f32 - 0.5;
    let margin = 10.0_f32;

    let mut emit_segment = |a: Point, b: Point, hw: f32, tint: Tint| {
        let ax = a.x as f32 - ox;
        let az = a.y as f32 - oz;
        let bx = b.x as f32 - ox;
        let bz = b.y as f32 - oz;
        if ax.max(bx) < lo - margin
            || ax.min(bx) > hi + margin
            || az.max(bz) < lo - margin
            || az.min(bz) > hi + margin
        {
            return;
        }
        let dx = bx - ax;
        let dz = bz - az;
        let len = dx.hypot(dz);
        if len < 0.5 {
            return;
        }
        let dir_x = dx / len;
        let dir_z = dz / len;
        let mut t0 = 0.0_f32;
        let mut t1 = len;
        for (o, d) in [(ax, dir_x), (az, dir_z)] {
            if d.abs() < 1e-6 {
                if o < lo || o > hi {
                    return;
                }
            } else {
                let s0 = (lo - o) / d;
                let s1 = (hi - o) / d;
                t0 = t0.max(s0.min(s1));
                t1 = t1.min(s0.max(s1));
            }
        }
        if t1 <= t0 + 0.5 {
            return;
        }
        let perp = Vec2::new(-dir_z, dir_x) * hw;
        let pieces = (((t1 - t0) / 6.0).ceil() as usize).clamp(1, 32);
        for i in 0..pieces {
            let s0 = t0 + (t1 - t0) * (i as f32 / pieces as f32);
            let s1 = t0 + (t1 - t0) * ((i + 1) as f32 / pieces as f32);
            let p0 = Vec2::new(ax + dir_x * s0, az + dir_z * s0);
            let p1 = Vec2::new(ax + dir_x * s1, az + dir_z * s1);
            let pm = 0.5 * (p0 + p1);
            let c0 = p0 - perp;
            let c1 = p0 + perp;
            let c2 = p1 + perp;
            let c3 = p1 - perp;
            if ring2_local_point_excluded(cell_origin, excluded_set, pm.x, pm.y)
                || ring2_local_point_excluded(cell_origin, excluded_set, c0.x, c0.y)
                || ring2_local_point_excluded(cell_origin, excluded_set, c1.x, c1.y)
                || ring2_local_point_excluded(cell_origin, excluded_set, c2.x, c2.y)
                || ring2_local_point_excluded(cell_origin, excluded_set, c3.x, c3.y)
            {
                continue;
            }
            let y0 = sample_grid_y(c0.x, c0.y) + ROAD_Y_BIAS;
            let y1 = sample_grid_y(c1.x, c1.y) + ROAD_Y_BIAS;
            let y2 = sample_grid_y(c2.x, c2.y) + ROAD_Y_BIAS;
            let y3 = sample_grid_y(c3.x, c3.y) + ROAD_Y_BIAS;
            batch.face(
                [
                    Vec3::new(c0.x, y0, c0.y),
                    Vec3::new(c1.x, y1, c1.y),
                    Vec3::new(c2.x, y2, c2.y),
                    Vec3::new(c3.x, y3, c3.y),
                ],
                tint,
            );
        }
    };

    for link in region.atlas().roads() {
        let hw = link.class.half_width_metres().max(3) as f32;
        for seg in link.points.windows(2) {
            emit_segment(seg[0], seg[1], hw, road_tint);
        }
    }
    if region.features().urban_planning_v1 {
        let chord_tint = color([0.32, 0.33, 0.34], 1.0);
        for chord in region.gravity_road_links() {
            let hw = chord.class.half_width_metres().max(3) as f32;
            for seg in chord.polyline().windows(2) {
                emit_segment(seg[0], seg[1], hw, chord_tint);
            }
        }
    }
    let citadel_road = region.citadel_approach_road();
    if citadel_road.len() >= 2 {
        let alpine_road_tint = color([0.34, 0.35, 0.37], 1.0);
        for seg in citadel_road.windows(2) {
            emit_segment(seg[0], seg[1], 4.0, alpine_road_tint);
        }
    }
}

/// Proportional Gothic Alpine Peak Castle Citadel silhouette matching `assembly_view/citadel.rs`
/// (battered granite crag escarpment, 10/8/6-sided cylindrical drum towers with bell-cast conical
/// slate spires, Great Hall gabled nave, central Keep + Bell Spire crown, and gorge viaduct).
fn emit_distant_citadel_silhouette(
    batch: &mut Batch,
    citadel: &worldgen::citadel::CitadelPlan,
    cell_origin: Point,
    ring_level: u8,
) {
    let lx = (citadel.anchor.x - cell_origin.x) as f32;
    let lz = (citadel.anchor.y - cell_origin.y) as f32;
    let by = citadel.base_elevation_m;
    let spire_crown_rel = (citadel.keep_crown_elevation_m - by).clamp(32.0, 56.0);
    let p = |x: f32, y: f32, z: f32| Vec3::new(lx + x, by + y, lz + z);

    let bedrock = color([0.28, 0.29, 0.32], 1.0);
    let stone_damp = color([0.39, 0.40, 0.42], 1.0);
    let stone_mid = color([0.52, 0.52, 0.50], 1.0);
    let stone_warm = color([0.58, 0.56, 0.52], 1.0);
    let slate = color([0.19, 0.22, 0.28], 1.0);
    let copper = color([0.34, 0.48, 0.44], 1.0);
    let segs: usize = match ring_level {
        2 => 10,
        3 => 8,
        _ => 6,
    };

    let add_frustum =
        |batch: &mut Batch, base_center: Vec3, r_bot: f32, r_top: f32, height: f32, tint: Tint| {
            let da = std::f32::consts::TAU / segs as f32;
            let top_center = base_center + Vec3::Y * height;
            for i in 0..segs {
                let a0 = -(i as f32) * da;
                let a1 = -((i + 1) as f32) * da;
                let (s0, c0) = a0.sin_cos();
                let (s1, c1) = a1.sin_cos();
                let p0b = base_center + Vec3::new(r_bot * c0, 0.0, r_bot * s0);
                let p1b = base_center + Vec3::new(r_bot * c1, 0.0, r_bot * s1);
                let p1t = top_center + Vec3::new(r_top * c1, 0.0, r_top * s1);
                let p0t = top_center + Vec3::new(r_top * c0, 0.0, r_top * s0);
                let shade = 0.90 + 0.14 * (a0.cos() * 0.6 + a0.sin() * 0.4);
                let t = [
                    (tint[0] * shade).clamp(0.0, 1.0),
                    (tint[1] * shade).clamp(0.0, 1.0),
                    (tint[2] * shade).clamp(0.0, 1.0),
                    tint[3],
                ];
                batch.face([p0b, p1b, p1t, p0t], t);
            }
        };

    // 1. Battered mountain crag escarpment rooting the fortress cleanly into the summit ridge.
    batch.prism(
        [
            p(-24.0, -28.0, -40.0),
            p(-24.0, -28.0, 26.0),
            p(24.0, -28.0, 26.0),
            p(24.0, -28.0, -40.0),
        ],
        [
            p(-17.0, 2.0, -34.0),
            p(-17.0, 2.0, 21.0),
            p(17.0, 2.0, 21.0),
            p(17.0, 2.0, -34.0),
        ],
        bedrock,
    );

    // 2. Crenellated curtain bailey enclosure & double-height Great Hall gabled nave.
    batch.box_at(p(0.0, 6.5, -5.0), Vec3::new(31.0, 9.5, 48.0), stone_damp);
    batch.box_at(p(0.0, 13.5, -8.0), Vec3::new(19.0, 11.0, 24.0), stone_mid);
    batch.prism(
        [
            p(-10.0, 19.0, -20.5),
            p(-10.0, 19.0, 4.5),
            p(10.0, 19.0, 4.5),
            p(10.0, 19.0, -20.5),
        ],
        [
            p(-1.2, 24.5, -19.5),
            p(-1.2, 24.5, 3.5),
            p(1.2, 24.5, 3.5),
            p(1.2, 24.5, -19.5),
        ],
        slate,
    );

    // 3. Central Keep + Tall Cylindrical Gothic Bell Spire rising to `keep_crown_elevation_m`.
    let keep_h = (spire_crown_rel * 0.52).max(18.0);
    batch.box_at(
        p(0.0, 2.0 + keep_h * 0.5, -24.5),
        Vec3::new(18.0, keep_h, 15.0),
        stone_warm,
    );
    let drum_base_y = 2.0 + keep_h;
    let drum_h = (spire_crown_rel * 0.24).max(7.5);
    let cone_h = (spire_crown_rel - drum_base_y - drum_h).max(9.0);
    add_frustum(
        batch,
        p(0.0, drum_base_y, -24.5),
        5.6,
        5.1,
        drum_h,
        stone_mid,
    );
    add_frustum(
        batch,
        p(0.0, drum_base_y + drum_h, -24.5),
        6.1,
        0.18,
        cone_h,
        slate,
    );
    add_frustum(
        batch,
        p(0.0, drum_base_y + drum_h + cone_h - 0.2, -24.5),
        0.38,
        0.08,
        3.6,
        copper,
    );

    // 4. Flanking Cylindrical Corner Drum Towers & Barbican Twin Spires.
    let towers: &[(f32, f32, f32, f32, f32)] = if ring_level <= 3 {
        &[
            (-16.0, -32.0, 3.8, 22.0, 11.0),
            (16.0, -32.0, 3.8, 22.0, 11.0),
            (-16.0, 18.0, 3.4, 17.0, 9.0),
            (16.0, 18.0, 3.4, 17.0, 9.0),
            (-6.5, 19.5, 3.0, 15.5, 8.2),
            (6.5, 19.5, 3.0, 15.5, 8.2),
        ]
    } else {
        &[
            (-16.0, -32.0, 4.4, 23.0, 12.0),
            (16.0, -32.0, 4.4, 23.0, 12.0),
            (-15.5, 18.0, 3.8, 18.0, 9.5),
            (15.5, 18.0, 3.8, 18.0, 9.5),
        ]
    };
    for &(tx, tz, rad, th, sh) in towers {
        add_frustum(batch, p(tx, 1.0, tz), rad * 1.12, rad * 0.94, th, stone_mid);
        add_frustum(batch, p(tx, 1.0 + th, tz), rad * 1.18, 0.14, sh, slate);
    }

    // 5. Gorge Viaduct Bridge & Porte-Cochère Motor Court apron (Ring 2 & Ring 3).
    if ring_level <= 3 {
        batch.box_at(p(0.0, 1.4, 34.5), Vec3::new(9.2, 1.4, 28.0), stone_damp);
        for pz in [24.0_f32, 34.0, 44.0] {
            batch.box_at(p(0.0, -14.0, pz), Vec3::new(8.2, 30.0, 2.8), bedrock);
        }
        batch.box_at(p(0.0, 0.8, 50.5), Vec3::new(23.6, 2.4, 14.2), stone_damp);
    }
}

fn emit_ring2_buildings(
    batch: &mut Batch,
    region: &RegionalWorld,
    cell_origin: Point,
    cell_end: Point,
    excluded_chunks: &[ChunkCoord],
    sample_grid_y: &impl Fn(f32, f32) -> f32,
    building_exclusions: &mut Vec<(Point, Point)>,
) {
    let min_c = cell_origin.chunk();
    let max_c = Point::new(cell_end.x - 1, cell_end.y - 1).chunk();
    let mut seen_ids = FxHashSet::default();
    let ox = cell_origin.x as f32;
    let oz = cell_origin.y as f32;

    // Emit out-of-radius airfield terminals & control towers overlapping this cell.
    for airport in region.airports() {
        let Some((tmin, tmax)) = bounds(airport.terminal.tiles.iter().copied()) else {
            continue;
        };
        let cx_w = ((tmin.x + tmax.x) as f32) * 0.5;
        let cz_w = ((tmin.y + tmax.y) as f32) * 0.5;
        if cx_w < ox
            || cx_w >= cell_end.x as f32
            || cz_w < oz
            || cz_w >= cell_end.y as f32
            || excluded_chunks.contains(&airport.id.chunk())
        {
            continue;
        }
        let cx_local = cx_w - ox;
        let cz_local = cz_w - oz;
        let sx = ((tmax.x - tmin.x + 1).max(16)) as f32;
        let sz = ((tmax.y - tmin.y + 1).max(12)) as f32;
        let base_y = if region.features().pcg_v2 {
            region.height_cm(airport.id) as f32 * 0.01 - 0.12
        } else {
            sample_grid_y(cx_local, cz_local) - 0.12
        };
        let term_h = 9.5_f32;
        batch.box_at(
            Vec3::new(cx_local, base_y + term_h * 0.5, cz_local),
            Vec3::new(sx, term_h, sz),
            color([0.74, 0.75, 0.76], 1.0),
        );
        batch.box_at(
            Vec3::new(cx_local, base_y + term_h + 0.4, cz_local),
            Vec3::new(sx + 1.2, 0.8, sz + 1.2),
            color([0.31, 0.34, 0.38], 1.0),
        );
        // Airport ATC control tower silhouette flanking the terminal.
        let tower_h = 22.0_f32;
        batch.box_at(
            Vec3::new(cx_local + sx * 0.35, base_y + tower_h * 0.5, cz_local),
            Vec3::new(4.8, tower_h, 4.8),
            color([0.78, 0.77, 0.74], 1.0),
        );
        batch.box_at(
            Vec3::new(cx_local + sx * 0.35, base_y + tower_h + 1.8, cz_local),
            Vec3::new(7.2, 3.2, 7.2),
            color([0.22, 0.30, 0.38], 1.0),
        );
    }

    let pad = 64;
    let pt_in_cell = |p: Point| {
        p.x + pad >= cell_origin.x
            && p.x - pad <= cell_end.x
            && p.y + pad >= cell_origin.y
            && p.y - pad <= cell_end.y
    };
    let has_grid_sites = region.atlas().settlements().iter().any(|s| {
        let r = s.radius + 96;
        s.center.x + r >= cell_origin.x
            && s.center.x - r <= cell_end.x
            && s.center.y + r >= cell_origin.y
            && s.center.y - r <= cell_end.y
    }) || region.farmsteads().iter().any(|f| pt_in_cell(f.id))
        || region.grain_elevators().iter().any(|g| pt_in_cell(g.id))
        || region.feed_mills().iter().any(|m| pt_in_cell(m.id))
        || region.livestock_farms().iter().any(|l| pt_in_cell(l.id))
        || region.oilseed_presses().iter().any(|o| pt_in_cell(o.id))
        || region
            .construction_pairs()
            .iter()
            .any(|c| pt_in_cell(c.reclamation.id));

    for cy in min_c.y..=max_c.y {
        for cx in min_c.x..=max_c.x {
            let cc = ChunkCoord::new(cx, cy);
            if excluded_chunks.contains(&cc) {
                continue;
            }
            if has_grid_sites {
                for plan in region.buildings_in_chunk(cc) {
                    if !seen_ids.insert(plan.id)
                        || region.is_legacy_building_suppressed(plan.id, None)
                    {
                        continue;
                    }
                    if region.features().megaprojects
                        && plan.tiles.iter().any(|&t| {
                            super::chunk::point_inside_megaproject_or_nts_region(region, t, 5.0, 0)
                        })
                    {
                        continue;
                    }
                    if plan.id.x < cell_origin.x
                        || plan.id.x >= cell_end.x
                        || plan.id.y < cell_origin.y
                        || plan.id.y >= cell_end.y
                    {
                        continue;
                    }
                    let Some((bmin, bmax)) = bounds(plan.tiles.iter().copied()) else {
                        continue;
                    };
                    building_exclusions.push((
                        Point::new(bmin.x - 4, bmin.y - 4),
                        Point::new(bmax.x + 4, bmax.y + 4),
                    ));
                    let cx_local = ((bmin.x + bmax.x) as f32) * 0.5 - ox;
                    let cz_local = ((bmin.y + bmax.y) as f32) * 0.5 - oz;
                    let sx = ((bmax.x - bmin.x + 1).max(2)) as f32;
                    let sz = ((bmax.y - bmin.y + 1).max(2)) as f32;
                    let storeys = plan.storeys.max(1) as f32;
                    let h = match plan.kind {
                        BuildingKind::Workshop => storeys * 3.2 + 0.8,
                        BuildingKind::Civic | BuildingKind::Hospital | BuildingKind::Hotel => {
                            storeys * 3.1 + 0.9
                        }
                        _ => storeys * 2.65 + 0.7,
                    };
                    let base_y = if region.features().pcg_v2 {
                        region.height_cm(plan.id) as f32 * 0.01 - 0.12
                    } else {
                        sample_grid_y(cx_local, cz_local) - 0.12
                    };
                    let key = visual_sample(region.seed(), plan.id);
                    let wall_tint = match plan.kind {
                        BuildingKind::Workshop => color([0.52, 0.54, 0.55], 1.0),
                        BuildingKind::Civic | BuildingKind::Hospital => {
                            color([0.66, 0.63, 0.57], 1.0)
                        }
                        BuildingKind::Shop | BuildingKind::Apartment => {
                            color([0.62, 0.44, 0.36], 0.96 + 0.06 * (key & 1) as f32)
                        }
                        _ => color([0.65, 0.60, 0.50], 0.94 + 0.08 * ((key >> 2) & 1) as f32),
                    };
                    let roof_tint = color([0.34, 0.30, 0.28], 1.0);
                    if plan.storeys >= 4 && sx >= 5.0 && sz >= 5.0 {
                        let bid = ((plan.id.x as u32 as u64) << 32) | (plan.id.y as u32 as u64);
                        let hr = worldgen::HighRiseMassingProfile::for_footprint(
                            bid,
                            plan.storeys,
                            sx,
                            sz,
                            key,
                        );
                        let podium_h = hr.glazed_podium_height_m.min(h * 0.55).max(4.4);
                        let shaft_h = (h - podium_h).max(2.6);
                        let setback = hr.cornice_setback_m.clamp(0.55, 1.8);
                        let podium_tint = color(
                            [
                                (wall_tint[0] * 1.10).min(0.92),
                                (wall_tint[1] * 1.08).min(0.90),
                                (wall_tint[2] * 1.06).min(0.86),
                            ],
                            1.0,
                        );
                        batch.box_at(
                            Vec3::new(cx_local, base_y + podium_h * 0.5, cz_local),
                            Vec3::new(sx, podium_h, sz),
                            podium_tint,
                        );
                        batch.box_at(
                            Vec3::new(cx_local, base_y + podium_h + 0.14, cz_local),
                            Vec3::new(sx + 0.28, hr.cornice_height_m.clamp(0.26, 0.55), sz + 0.28),
                            roof_tint,
                        );
                        let shaft_sx = (sx - 2.0 * setback).clamp(sx * 0.62, sx - 0.8).max(3.6);
                        let shaft_sz = (sz - 2.0 * setback).clamp(sz * 0.62, sz - 0.8).max(3.6);
                        batch.box_at(
                            Vec3::new(cx_local, base_y + podium_h + shaft_h * 0.5, cz_local),
                            Vec3::new(shaft_sx, shaft_h, shaft_sz),
                            wall_tint,
                        );
                        let cornice_h = hr.cornice_height_m.clamp(0.42, 0.90);
                        batch.box_at(
                            Vec3::new(cx_local, base_y + h + cornice_h * 0.5, cz_local),
                            Vec3::new(shaft_sx + 0.34, cornice_h, shaft_sz + 0.34),
                            roof_tint,
                        );
                        let mut top_y = base_y + h + cornice_h;
                        let mut top_sx = shaft_sx;
                        let mut top_sz = shaft_sz;
                        if hr.crown_storeys > 0 && shaft_sx >= 6.0 && shaft_sz >= 5.4 {
                            let crown_sx = (shaft_sx - setback).max(3.2);
                            let crown_sz = (shaft_sz - setback).max(3.0);
                            let crown_h = 2.6_f32;
                            batch.box_at(
                                Vec3::new(cx_local, top_y + crown_h * 0.5, cz_local),
                                Vec3::new(crown_sx, crown_h, crown_sz),
                                podium_tint,
                            );
                            top_y += crown_h;
                            top_sx = crown_sx;
                            top_sz = crown_sz;
                        }
                        let pent_w =
                            hr.penthouse_footprint_m[0].clamp(1.8, (top_sx * 0.65).max(1.8));
                        let pent_d =
                            hr.penthouse_footprint_m[1].clamp(1.8, (top_sz * 0.60).max(1.8));
                        let pent_h = hr.penthouse_height_m.clamp(1.1, 3.2);
                        let max_px = ((top_sx - pent_w) * 0.45).max(0.0);
                        let max_pz = ((top_sz - pent_d) * 0.45).max(0.0);
                        let px = hr.penthouse_anchor_local_xz[0].clamp(-max_px, max_px);
                        let pz = hr.penthouse_anchor_local_xz[1].clamp(-max_pz, max_pz);
                        batch.box_at(
                            Vec3::new(cx_local + px, top_y + pent_h * 0.5, cz_local + pz),
                            Vec3::new(pent_w, pent_h, pent_d),
                            podium_tint,
                        );
                    } else {
                        batch.box_at(
                            Vec3::new(cx_local, base_y + h * 0.5, cz_local),
                            Vec3::new(sx, h, sz),
                            wall_tint,
                        );
                        batch.box_at(
                            Vec3::new(cx_local, base_y + h + 0.22, cz_local),
                            Vec3::new(sx + 0.25, 0.44, sz + 0.25),
                            roof_tint,
                        );
                    }
                }
            }
            if region.features().non_grid_towns {
                use worldgen::design::RoofGrammar;
                let mul_c = |t: [f32; 4], f: f32| [t[0] * f, t[1] * f, t[2] * f, t[3]];
                let rim_tint = color([0.18, 0.20, 0.19], 1.0);
                let win_tones = [
                    color([0.09, 0.14, 0.20], 1.0),
                    color([0.14, 0.20, 0.26], 1.0),
                    color([0.07, 0.10, 0.14], 1.0),
                    color([0.28, 0.23, 0.15], 1.0),
                ];
                for b in region.non_grid_buildings_in_chunk(cc) {
                    let bx = b.obb.center[0] as f32;
                    let bz = b.obb.center[1] as f32;
                    if bx < ox || bx >= cell_end.x as f32 || bz < oz || bz >= cell_end.y as f32 {
                        continue;
                    }
                    let spec = super::non_grid::building_massing_spec(&b);
                    if spec.eave_h <= 0.1 {
                        continue;
                    }
                    let cx_local = bx - ox;
                    let cz_local = bz - oz;
                    let bp = Point::new(bx.round() as i32, bz.round() as i32);
                    let base_y = if region.features().pcg_v2 {
                        region.height_cm(bp) as f32 * 0.01 - 0.55
                    } else {
                        sample_grid_y(cx_local, cz_local) - 0.12
                    };
                    let hw = b.obb.half_extents[0] as f32;
                    let hd = b.obb.half_extents[1] as f32;
                    let pad_r = hw.hypot(hd).ceil() as i32 + 4;
                    building_exclusions.push((
                        Point::new(bp.x - pad_r, bp.y - pad_r),
                        Point::new(bp.x + pad_r, bp.y + pad_r),
                    ));
                    let sx = hw * 2.0;
                    let sz = hd * 2.0;
                    let h = spec.eave_h;
                    let rot = Quat::from_rotation_y(-(b.obb.angle_rad as f32));
                    let center = Vec3::new(cx_local, base_y, cz_local);
                    let pt = |x: f32, y: f32, z: f32| center + rot * Vec3::new(x, y, z);

                    // Ground-contact shadow collar + darkened street plinth skirt (`v12a`).
                    batch.oriented_box(
                        center + Vec3::Y * 0.07,
                        Vec3::new(sx + 1.05, 0.06, sz + 1.05),
                        rot,
                        rim_tint,
                    );
                    let storeys = spec.storeys.clamp(1, 10);
                    let sh = h / storeys as f32;
                    let has_setback_tier = spec.highrise.is_some() || storeys >= 5;
                    let lower_storeys = if let Some(hr) = spec.highrise {
                        u32::from(hr.podium_storeys.max(1)).min(storeys.saturating_sub(1).max(1))
                    } else if has_setback_tier {
                        storeys - 2
                    } else {
                        storeys
                    };
                    let lower_h = if let Some(hr) = spec.highrise {
                        hr.glazed_podium_height_m.min(h * 0.55).max(sh)
                    } else {
                        lower_storeys as f32 * sh
                    };
                    let w_bot = mul_c(spec.wall_tint, 0.72);
                    let w_top = mul_c(spec.wall_tint, 0.98);
                    // Tuck wall shaft slightly into adjacent corners & cornice rim (`v12b`) to seal hairline AA seams.
                    let pad = 0.03_f32;
                    for (a, b_pt) in [
                        (pt(-hw - pad, 0.0, hd), pt(hw + pad, 0.0, hd)),
                        (pt(hw + pad, 0.0, -hd), pt(-hw - pad, 0.0, -hd)),
                        (pt(hw, 0.0, hd + pad), pt(hw, 0.0, -hd - pad)),
                        (pt(-hw, 0.0, -hd - pad), pt(-hw, 0.0, hd + pad)),
                    ] {
                        let dy = Vec3::Y * (lower_h + 0.06);
                        batch.face_colors(
                            [a, b_pt, b_pt + dy, a + dy],
                            [w_bot, w_bot, w_top, w_top],
                        );
                    }
                    // Articulated ground-floor commercial/lobby podium (`0..sh`) + projecting stone belt-course on `storeys >= 3`.
                    if storeys >= 3 {
                        batch.oriented_box(
                            center + Vec3::Y * (sh * 0.5),
                            Vec3::new(sx + 0.16, sh, sz + 0.16),
                            rot,
                            mul_c(spec.wall_tint, 0.56),
                        );
                        batch.oriented_box(
                            center + Vec3::Y * sh,
                            Vec3::new(sx + 0.34, 0.22, sz + 0.34),
                            rot,
                            spec.trim_tint,
                        );
                    } else {
                        batch.oriented_box(
                            center + Vec3::Y * 0.44,
                            Vec3::new(sx + 0.12, 0.88, sz + 0.12),
                            rot,
                            mul_c(spec.wall_tint, 0.62),
                        );
                    }
                    // Setback upper tier (`lower_h..h`) driven by `HighRiseMassingProfile` when present (`0` extra draw calls).
                    let setback_ratio = spec.highrise.map_or(0.74_f32, |hr| {
                        let sb = hr.cornice_setback_m.clamp(0.60, 2.10);
                        ((hw - sb) / hw.max(1.0)).clamp(0.62, 0.86)
                    });
                    let up_hw = hw * setback_ratio;
                    let up_hd = hd * setback_ratio;
                    let up_sx = up_hw * 2.0;
                    let up_sz = up_hd * 2.0;
                    if has_setback_tier {
                        let upper_h = (h - lower_h).max(sh);
                        batch.oriented_box(
                            center + Vec3::Y * (lower_h + 0.10),
                            Vec3::new(sx + 0.36, 0.24, sz + 0.36),
                            rot,
                            spec.trim_tint,
                        );
                        batch.oriented_box(
                            center + Vec3::Y * (lower_h + 0.24),
                            Vec3::new((sx - 0.12).max(1.0), 0.10, (sz - 0.12).max(1.0)),
                            rot,
                            color([0.18, 0.20, 0.23], 1.0),
                        );
                        batch.oriented_box(
                            center + Vec3::Y * (lower_h + upper_h * 0.5),
                            Vec3::new(up_sx, upper_h + 0.08, up_sz),
                            rot,
                            mul_c(spec.wall_tint, 0.94),
                        );
                    }
                    // Per-storey divided dark-slate window rhythms & horizontal stringcourse bars.
                    let faces = [
                        (0usize, std::f32::consts::FRAC_PI_2, hw, sz),
                        (1, -std::f32::consts::FRAC_PI_2, hw, sz),
                        (2, 0.0_f32, hd, sx),
                        (3, std::f32::consts::PI, hd, sx),
                    ];
                    let band_trim = mul_c(spec.trim_tint, 0.90);
                    for (side, yaw, depth_off, span) in faces {
                        if (spec.party_sides & (1 << side)) != 0 || span < 2.2 {
                            continue;
                        }
                        let frot = rot * Quat::from_rotation_y(yaw);
                        for st in 0..storeys {
                            let on_upper = has_setback_tier && st >= lower_storeys;
                            let tier_span = if on_upper { span * setback_ratio } else { span };
                            let tier_depth = if on_upper {
                                depth_off * setback_ratio + 0.04
                            } else if st == 0 && storeys >= 3 {
                                depth_off + 0.08
                            } else {
                                depth_off
                            };
                            if tier_span < 1.8 {
                                continue;
                            }
                            let cols = ((tier_span - 0.9) / 2.45).floor().clamp(1.0, 8.0) as usize;
                            let step_x = (tier_span - 0.9) / cols as f32;
                            let win_w = if st == 0 && storeys >= 3 {
                                (step_x * 0.70).clamp(0.95, 1.72)
                            } else {
                                (step_x * 0.56).clamp(0.75, 1.42)
                            };
                            let win_h = if st == 0 && storeys >= 3 {
                                (sh * 0.62).clamp(1.20, 1.90)
                            } else {
                                (sh * 0.48).clamp(0.94, 1.52)
                            };
                            let fp = |lx: f32, ly: f32, lz: f32| {
                                center + frot * Vec3::new(lx, ly, tier_depth + lz)
                            };
                            let wy = st as f32 * sh + sh * 0.54;
                            if st > 1
                                && (storeys >= 3 || st.is_multiple_of(2))
                                && st != lower_storeys
                            {
                                batch.oriented_box(
                                    fp(0.0, st as f32 * sh + 0.04, 0.07),
                                    Vec3::new(tier_span + 0.14, 0.13, 0.14),
                                    frot,
                                    band_trim,
                                );
                            }
                            for c in 0..cols {
                                let lx = -(tier_span - 0.9) * 0.5 + (c as f32 + 0.5) * step_x;
                                let wi = ((b.style_hash as usize)
                                    .wrapping_add(side * 11)
                                    .wrapping_add(st as usize * 19)
                                    .wrapping_add(c * 5))
                                    % win_tones.len();
                                let wt = win_tones[wi];
                                let wb = mul_c(wt, 0.70);
                                let ghw = win_w * 0.5;
                                let ghh = win_h * 0.5;
                                batch.face_colors(
                                    [
                                        fp(lx - ghw, wy - ghh, 0.06),
                                        fp(lx + ghw, wy - ghh, 0.06),
                                        fp(lx + ghw, wy + ghh, 0.06),
                                        fp(lx - ghw, wy + ghh, 0.06),
                                    ],
                                    [wb, wb, wt, wt],
                                );
                            }
                        }
                    }
                    // Projecting cornice rim + dark slate roof slab + penthouse matching Ring-1 silhouettes.
                    let top_sx = if has_setback_tier { up_sx } else { sx };
                    let top_sz = if has_setback_tier { up_sz } else { sz };
                    batch.oriented_box(
                        center + Vec3::Y * (h + 0.14),
                        Vec3::new(top_sx + 0.36, 0.26, top_sz + 0.36),
                        rot,
                        spec.trim_tint,
                    );
                    if storeys >= 3 {
                        batch.oriented_box(
                            center + Vec3::Y * (h + 0.29),
                            Vec3::new((top_sx - 0.10).max(0.8), 0.10, (top_sz - 0.10).max(0.8)),
                            rot,
                            color([0.17, 0.19, 0.22], 1.0),
                        );
                    }
                    if let Some(hr) = spec.highrise {
                        let mut roof_top = h + 0.34;
                        let mut cap_sx = top_sx;
                        let mut cap_sz = top_sz;
                        if hr.crown_storeys > 0 && top_sx >= 5.6 && top_sz >= 5.0 {
                            let crown_sx = (top_sx - hr.cornice_setback_m).max(3.2);
                            let crown_sz = (top_sz - hr.cornice_setback_m).max(3.0);
                            let crown_h = 2.6_f32;
                            batch.oriented_box(
                                center + Vec3::Y * (roof_top + crown_h * 0.5),
                                Vec3::new(crown_sx, crown_h, crown_sz),
                                rot,
                                spec.trim_tint,
                            );
                            roof_top += crown_h;
                            cap_sx = crown_sx;
                            cap_sz = crown_sz;
                        }
                        let pent_w =
                            hr.penthouse_footprint_m[0].clamp(1.8, (cap_sx * 0.62).max(1.8));
                        let pent_d =
                            hr.penthouse_footprint_m[1].clamp(1.8, (cap_sz * 0.58).max(1.8));
                        let pent_h = hr.penthouse_height_m.clamp(1.2, 3.4);
                        let max_px = ((cap_sx - pent_w) * 0.42).max(0.0);
                        let max_pz = ((cap_sz - pent_d) * 0.42).max(0.0);
                        let px = hr.penthouse_anchor_local_xz[0].clamp(-max_px, max_px);
                        let pz = hr.penthouse_anchor_local_xz[1].clamp(-max_pz, max_pz);
                        batch.oriented_box(
                            pt(px, roof_top + pent_h * 0.5, pz),
                            Vec3::new(pent_w, pent_h, pent_d),
                            rot,
                            spec.trim_tint,
                        );
                        batch.oriented_box(
                            pt(px, roof_top + pent_h + 0.09, pz),
                            Vec3::new(pent_w + 0.18, 0.18, pent_d + 0.18),
                            rot,
                            spec.roof_tint,
                        );
                    }
                    let ch = spec.crown_h.max(0.45);
                    match spec.roof_grammar {
                        RoofGrammar::Gable | RoofGrammar::StandingSeamGable => {
                            let (rrot, rw, rd) = if hw >= hd {
                                (rot, hw + 0.22, hd + 0.24)
                            } else {
                                (
                                    rot * Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
                                    hd + 0.22,
                                    hw + 0.24,
                                )
                            };
                            let rpt = |x: f32, y: f32, z: f32| center + rrot * Vec3::new(x, y, z);
                            let ey = h + 0.26;
                            let ry = ey + ch;
                            batch.face(
                                [
                                    rpt(-rw, ey, rd),
                                    rpt(rw, ey, rd),
                                    rpt(rw, ry, 0.0),
                                    rpt(-rw, ry, 0.0),
                                ],
                                spec.roof_tint,
                            );
                            batch.face(
                                [
                                    rpt(rw, ey, -rd),
                                    rpt(-rw, ey, -rd),
                                    rpt(-rw, ry, 0.0),
                                    rpt(rw, ry, 0.0),
                                ],
                                spec.roof_tint,
                            );
                            batch.face(
                                [
                                    rpt(rw, ey, rd),
                                    rpt(rw, ey, -rd),
                                    rpt(rw, ry, 0.0),
                                    rpt(rw, ry, 0.0),
                                ],
                                w_top,
                            );
                            batch.face(
                                [
                                    rpt(-rw, ey, -rd),
                                    rpt(-rw, ey, rd),
                                    rpt(-rw, ry, 0.0),
                                    rpt(-rw, ry, 0.0),
                                ],
                                w_top,
                            );
                        }
                        RoofGrammar::LowHip | RoofGrammar::MachiyaEave | RoofGrammar::Mansard => {
                            let ey = h + 0.30;
                            let inset = hw.min(hd)
                                * if spec.roof_grammar == RoofGrammar::Mansard {
                                    0.30
                                } else {
                                    0.56
                                };
                            let rw = (hw - inset).max(0.45);
                            let rd = (hd - inset).max(0.45);
                            batch.prism(
                                [
                                    pt(-hw - 0.14, ey, -hd - 0.14),
                                    pt(-hw - 0.14, ey, hd + 0.14),
                                    pt(hw + 0.14, ey, hd + 0.14),
                                    pt(hw + 0.14, ey, -hd - 0.14),
                                ],
                                [
                                    pt(-rw, ey + ch, -rd),
                                    pt(-rw, ey + ch, rd),
                                    pt(rw, ey + ch, rd),
                                    pt(rw, ey + ch, -rd),
                                ],
                                spec.roof_tint,
                            );
                        }
                        _ => {
                            batch.oriented_box(
                                center + Vec3::Y * (h + 0.34),
                                Vec3::new((sx - 0.42).max(0.8), 0.10, (sz - 0.42).max(0.8)),
                                rot,
                                mul_c(spec.roof_tint, 0.78),
                            );
                            if spec.is_podium
                                || spec.roof_grammar == RoofGrammar::SteppedDeco
                                || storeys >= 4
                            {
                                batch.oriented_box(
                                    center + Vec3::Y * (h + 0.34 + ch * 0.55),
                                    Vec3::new(
                                        (sx * 0.48).clamp(1.6, 5.4),
                                        ch * 1.05,
                                        (sz * 0.46).clamp(1.6, 5.0),
                                    ),
                                    rot,
                                    spec.trim_tint,
                                );
                            }
                        }
                    }
                }
            }
            if region.features().modular_variants_v1 {
                let reg = worldgen::regional::core_variant_registry();
                for site in region.modular_variants() {
                    if site.is_open_air || site.min.chunk() != cc {
                        continue;
                    }
                    let Some(theme) = reg.theme(&site.variant.theme_id) else {
                        continue;
                    };
                    let cx_w = (site.min.x + site.max.x) as f32 * 0.5;
                    let cz_w = (site.min.y + site.max.y) as f32 * 0.5;
                    if cx_w < ox
                        || cx_w >= cell_end.x as f32
                        || cz_w < oz
                        || cz_w >= cell_end.y as f32
                    {
                        continue;
                    }
                    let cx_local = cx_w - ox;
                    let cz_local = cz_w - oz;
                    let sx = (site.max.x - site.min.x) as f32;
                    let sz = (site.max.y - site.min.y) as f32;
                    building_exclusions.push((
                        Point::new(site.min.x - 4, site.min.y - 4),
                        Point::new(site.max.x + 4, site.max.y + 4),
                    ));
                    let h = (f32::from(site.variant.storeys.max(1)) * 3.35).max(3.8);
                    let base_y = if region.features().pcg_v2 {
                        region.height_cm(site.min) as f32 * 0.01 - 0.5
                    } else {
                        sample_grid_y(cx_local, cz_local) - 0.1
                    };
                    let wp = theme.palette.wall_primary;
                    let rp = theme.palette.roof;
                    batch.box_at(
                        Vec3::new(cx_local, base_y + h * 0.5, cz_local),
                        Vec3::new(sx, h, sz),
                        color([wp.0, wp.1, wp.2], 1.0),
                    );
                    batch.box_at(
                        Vec3::new(cx_local, base_y + h + 0.25, cz_local),
                        Vec3::new(sx + 0.3, 0.5, sz + 0.3),
                        color([rp.0, rp.1, rp.2], 1.0),
                    );
                }
            }
            if region.features().pcg_v2 {
                for rplan in region.outer_rural_interiors_in_chunk(cc) {
                    if rplan.owner_chunk() != cc {
                        continue;
                    }
                    let bx = rplan.frame.obb.center[0] as f32;
                    let bz = rplan.frame.obb.center[1] as f32;
                    if bx < ox || bx >= cell_end.x as f32 || bz < oz || bz >= cell_end.y as f32 {
                        continue;
                    }
                    let cx_local = bx - ox;
                    let cz_local = bz - oz;
                    let base_y = rplan.elevation_m - 0.12;
                    let hw = rplan.frame.obb.half_extents[0] as f32;
                    let hd = rplan.frame.obb.half_extents[1] as f32;
                    let r_pad = hw.hypot(hd).ceil() as i32 + 5;
                    let rc = Point::new(bx.round() as i32, bz.round() as i32);
                    building_exclusions.push((
                        Point::new(rc.x - r_pad, rc.y - r_pad),
                        Point::new(rc.x + r_pad, rc.y + r_pad),
                    ));
                    let h = f32::from(rplan.storeys.max(1)) * 2.95;
                    let rot = Quat::from_rotation_y(-(rplan.frame.obb.angle_rad as f32));
                    let (wall_c, roof_c) = match rplan.archetype {
                        worldgen::OuterRuralArchetype::FarmlandHomestead => (
                            color([0.78, 0.74, 0.64], 1.0),
                            color([0.30, 0.27, 0.25], 1.0),
                        ),
                        worldgen::OuterRuralArchetype::TimberBarn => (
                            color([0.56, 0.20, 0.17], 1.0),
                            color([0.24, 0.22, 0.21], 1.0),
                        ),
                        worldgen::OuterRuralArchetype::GrainSiloGranary => (
                            color([0.64, 0.59, 0.50], 1.0),
                            color([0.38, 0.41, 0.44], 1.0),
                        ),
                        worldgen::OuterRuralArchetype::RuralGeneralStore => (
                            color([0.74, 0.64, 0.46], 1.0),
                            color([0.28, 0.31, 0.27], 1.0),
                        ),
                    };
                    batch.oriented_box(
                        Vec3::new(cx_local, base_y + h * 0.5, cz_local),
                        Vec3::new(hw * 2.0, h, hd * 2.0),
                        rot,
                        wall_c,
                    );
                    batch.oriented_box(
                        Vec3::new(cx_local, base_y + h + 0.55, cz_local),
                        Vec3::new(hw * 2.0 + 0.5, 1.1, hd * 2.0 + 0.5),
                        rot,
                        roof_c,
                    );
                }
            }
        }
    }
}

fn emit_ring3_roads_and_bridges(
    batch: &mut Batch,
    region: &RegionalWorld,
    cell_origin: Point,
    size: i32,
    sample_grid_y: &impl Fn(f32, f32) -> f32,
) {
    let atlas = region.atlas();
    let highway_tint = color([0.26, 0.27, 0.29], 1.0);
    let collector_tint = color([0.31, 0.32, 0.34], 1.0);
    let bridge_deck_tint = color([0.62, 0.62, 0.60], 1.0);
    let ox = cell_origin.x as f32;
    let oz = cell_origin.y as f32;
    let lo = -0.5_f32;
    let hi = size as f32 - 0.5;
    let margin = 16.0_f32;

    let mut emit_segment = |a: Point, b: Point, hw: f32, tint: Tint| {
        let ax = a.x as f32 - ox;
        let az = a.y as f32 - oz;
        let bx = b.x as f32 - ox;
        let bz = b.y as f32 - oz;
        if ax.max(bx) < lo - margin
            || ax.min(bx) > hi + margin
            || az.max(bz) < lo - margin
            || az.min(bz) > hi + margin
        {
            return;
        }
        let dx = bx - ax;
        let dz = bz - az;
        let len = dx.hypot(dz);
        if len < 2.0 {
            return;
        }
        let dir_x = dx / len;
        let dir_z = dz / len;
        let mut t0 = 0.0_f32;
        let mut t1 = len;
        for (o, d) in [(ax, dir_x), (az, dir_z)] {
            if d.abs() < 1e-6 {
                if o < lo || o > hi {
                    return;
                }
            } else {
                let s0 = (lo - o) / d;
                let s1 = (hi - o) / d;
                t0 = t0.max(s0.min(s1));
                t1 = t1.min(s0.max(s1));
            }
        }
        if t1 <= t0 + 1.0 {
            return;
        }
        let pieces = (((t1 - t0) / 48.0).ceil() as usize).clamp(1, 8);
        for i in 0..pieces {
            let s0 = t0 + (t1 - t0) * (i as f32 / pieces as f32);
            let s1 = t0 + (t1 - t0) * ((i + 1) as f32 / pieces as f32);
            let p0 = Vec2::new(ax + dir_x * s0, az + dir_z * s0);
            let p1 = Vec2::new(ax + dir_x * s1, az + dir_z * s1);
            let mid_w = Point::new(
                cell_origin.x + (0.5 * (p0.x + p1.x)).round() as i32,
                cell_origin.y + (0.5 * (p0.y + p1.y)).round() as i32,
            );
            let over_water = atlas
                .sample(mid_w)
                .is_some_and(|s| s.water || s.land_use == LandUse::Water);
            let lift = if over_water { 1.45 } else { 0.14 };
            let deck_hw = if over_water { hw + 1.5 } else { hw };
            let seg_tint = if over_water { bridge_deck_tint } else { tint };
            let perp = Vec2::new(-dir_z, dir_x) * deck_hw;
            let y0 = sample_grid_y(p0.x, p0.y) + lift;
            let y1 = sample_grid_y(p1.x, p1.y) + lift;
            let c0 = p0 - perp;
            let c1 = p0 + perp;
            let c2 = p1 + perp;
            let c3 = p1 - perp;
            batch.face(
                [
                    Vec3::new(c0.x, y0, c0.y),
                    Vec3::new(c1.x, y0, c1.y),
                    Vec3::new(c2.x, y1, c2.y),
                    Vec3::new(c3.x, y1, c3.y),
                ],
                seg_tint,
            );
        }
    };

    for link in atlas.roads() {
        let hw = (link.class.half_width_metres().max(4) as f32) * 1.15;
        let tint = if link.class == worldgen::region::RoadClass::Highway {
            highway_tint
        } else {
            collector_tint
        };
        for seg in link.points.windows(2) {
            emit_segment(seg[0], seg[1], hw, tint);
        }
    }
    if region.features().urban_planning_v1 {
        for chord in region.gravity_road_links() {
            let hw = (chord.class.half_width_metres().max(3) as f32) * 1.1;
            for seg in chord.polyline().windows(2) {
                emit_segment(seg[0], seg[1], hw, collector_tint);
            }
        }
    }
    let citadel_road = region.citadel_approach_road();
    if citadel_road.len() >= 2 {
        for seg in citadel_road.windows(2) {
            emit_segment(seg[0], seg[1], 4.5, collector_tint);
        }
    }
    // Emit airport runways in Ring 3 so major airfields read cleanly across 0.58–2.88 km.
    let cell_end = Point::new(cell_origin.x + size, cell_origin.y + size);
    let no_excluded = FxHashSet::default();
    emit_ring2_airports(
        batch,
        region,
        cell_origin,
        cell_end,
        &no_excluded,
        sample_grid_y,
    );
}

fn emit_highrise_silhouette(
    batch: &mut Batch,
    center_xz: Vec2,
    base_y: f32,
    sx: f32,
    sz: f32,
    total_h: f32,
    rot: Quat,
    hr: worldgen::HighRiseMassingProfile,
    wall_tint: Tint,
    roof_tint: Tint,
    compact_ring4: bool,
) {
    let podium_h = hr.glazed_podium_height_m.min(total_h * 0.52).max(4.6);
    let shaft_h = (total_h - podium_h).max(3.0);
    let setback = hr.cornice_setback_m.clamp(0.55, 2.0);
    let shaft_sx = (sx - 2.0 * setback).clamp(sx * 0.62, sx - 0.8).max(3.6);
    let shaft_sz = (sz - 2.0 * setback).clamp(sz * 0.62, sz - 0.8).max(3.6);
    let podium_tint = color(
        [
            (wall_tint[0] * 1.08).min(0.90),
            (wall_tint[1] * 1.06).min(0.88),
            (wall_tint[2] * 1.04).min(0.86),
        ],
        1.0,
    );
    batch.oriented_box(
        Vec3::new(center_xz.x, base_y + podium_h * 0.5, center_xz.y),
        Vec3::new(sx, podium_h, sz),
        rot,
        podium_tint,
    );
    batch.oriented_box(
        Vec3::new(center_xz.x, base_y + podium_h + shaft_h * 0.5, center_xz.y),
        Vec3::new(shaft_sx, shaft_h, shaft_sz),
        rot,
        wall_tint,
    );
    let mut top_y = base_y + total_h;
    if !compact_ring4 && hr.crown_storeys > 0 && shaft_sx >= 5.4 && shaft_sz >= 5.0 {
        let crown_sx = (shaft_sx - setback).max(3.2);
        let crown_sz = (shaft_sz - setback).max(3.0);
        let crown_h = 2.8_f32;
        batch.oriented_box(
            Vec3::new(center_xz.x, top_y + crown_h * 0.5, center_xz.y),
            Vec3::new(crown_sx, crown_h, crown_sz),
            rot,
            podium_tint,
        );
        top_y += crown_h;
    }
    let pent_w = hr.penthouse_footprint_m[0].clamp(2.2, (shaft_sx * 0.60).max(2.2));
    let pent_d = hr.penthouse_footprint_m[1].clamp(2.2, (shaft_sz * 0.58).max(2.2));
    let pent_h = hr.penthouse_height_m.clamp(1.4, 3.8);
    batch.oriented_box(
        Vec3::new(center_xz.x, top_y + pent_h * 0.5, center_xz.y),
        Vec3::new(pent_w, pent_h, pent_d),
        rot,
        roof_tint,
    );
}

fn emit_ring3_buildings_and_skyline(
    terrain_batch: &mut Batch,
    bldg_batch: &mut Batch,
    region: &RegionalWorld,
    cell_origin: Point,
    cell_end: Point,
    sample_grid_y: &impl Fn(f32, f32) -> f32,
) {
    let min_c = cell_origin.chunk();
    let max_c = Point::new(cell_end.x - 1, cell_end.y - 1).chunk();
    let ox = cell_origin.x as f32;
    let oz = cell_origin.y as f32;
    let atlas = region.atlas();
    let seed = region.seed();
    let use_relief = region.features().pcg_v2 || region.features().geology_v3;
    let non_grid = region.features().non_grid_towns;
    let roof_tint = color([0.32, 0.30, 0.29], 1.0);

    // 1. O(1) airport terminals & ATC towers overlapping this Ring-3 cell.
    for airport in region.airports() {
        let Some((tmin, tmax)) = bounds(airport.terminal.tiles.iter().copied()) else {
            continue;
        };
        let cx_w = ((tmin.x + tmax.x) as f32) * 0.5;
        let cz_w = ((tmin.y + tmax.y) as f32) * 0.5;
        if cx_w < ox || cx_w >= cell_end.x as f32 || cz_w < oz || cz_w >= cell_end.y as f32 {
            continue;
        }
        let cx_local = cx_w - ox;
        let cz_local = cz_w - oz;
        let sx = ((tmax.x - tmin.x + 1).max(18)) as f32;
        let sz = ((tmax.y - tmin.y + 1).max(14)) as f32;
        let base_y = if use_relief {
            region.height_cm(airport.id) as f32 * 0.01 - 0.15
        } else {
            sample_grid_y(cx_local, cz_local) - 0.15
        };
        bldg_batch.box_at(
            Vec3::new(cx_local, base_y + 5.0, cz_local),
            Vec3::new(sx, 10.0, sz),
            color([0.74, 0.75, 0.76], 1.0),
        );
        bldg_batch.box_at(
            Vec3::new(cx_local + sx * 0.35, base_y + 12.0, cz_local),
            Vec3::new(5.5, 24.0, 5.5),
            color([0.76, 0.76, 0.74], 1.0),
        );
    }

    // 2. O(1) low-poly urban/suburban/town/village silhouette blocks merged into `terrain_batch`
    // (0 `buildings_in_chunk` calls and 0 extra GPU draw calls outside downtown cores!).
    let step = RING3_CELL_M / RING3_SUBDIV as i32; // 48 m
    for gz in 0..RING3_SUBDIV {
        let wz = cell_origin.y + gz as i32 * step + step / 2;
        let lz = (gz as i32 * step + step / 2) as f32 - 0.5;
        for gx in 0..RING3_SUBDIV {
            let wx = cell_origin.x + gx as i32 * step + step / 2;
            let lx = (gx as i32 * step + step / 2) as f32 - 0.5;
            let p = Point::new(wx, wz);
            let Some(s) = atlas.sample(p) else {
                continue;
            };
            if s.water
                || s.road.is_some()
                || !matches!(
                    s.land_use,
                    LandUse::Urban | LandUse::Suburban | LandUse::Town | LandUse::Village
                )
                || (non_grid && region.point_inside_non_grid_town_core(p))
            {
                continue;
            }
            let h_hash = visual_sample(seed, p);
            let base_y = sample_grid_y(lx, lz) - 0.18;
            let (blocks, h_base, h_span, w_span) = match s.settlement.map(|st| st.kind) {
                Some(worldgen::region::SettlementKind::Metro) => match s.land_use {
                    LandUse::Urban => (2usize, 11.5_f32, 11.0_f32, 16.0_f32),
                    _ => (1usize, 6.2_f32, 5.5_f32, 13.0_f32),
                },
                Some(worldgen::region::SettlementKind::Regional) => (1, 7.5, 6.5, 14.0),
                Some(worldgen::region::SettlementKind::Town) => (1, 5.8, 4.2, 12.0),
                _ => {
                    if !h_hash.is_multiple_of(2) {
                        continue;
                    }
                    (1, 4.6, 3.0, 10.0)
                }
            };
            for b_idx in 0..blocks {
                let bh = h_hash.rotate_left((b_idx as u32) * 19 + 7);
                let jx = (((bh & 0xff) as f32 / 255.0) - 0.5) * 20.0;
                let jz = ((((bh >> 8) & 0xff) as f32 / 255.0) - 0.5) * 20.0;
                let sx = w_span * (0.72 + ((bh >> 16) & 15) as f32 / 15.0 * 0.50);
                let sz = w_span * (0.70 + ((bh >> 20) & 15) as f32 / 15.0 * 0.48);
                let h = h_base + ((bh >> 24) & 31) as f32 / 31.0 * h_span;
                let wall_tint = match (bh >> 29) & 3 {
                    0 => color([0.64, 0.60, 0.52], 1.0),
                    1 => color([0.60, 0.47, 0.40], 1.0),
                    2 => color([0.55, 0.56, 0.58], 1.0),
                    _ => color([0.66, 0.64, 0.58], 1.0),
                };
                terrain_batch.box_at(
                    Vec3::new(lx + jx, base_y + h * 0.5, lz + jz),
                    Vec3::new(sx, h, sz),
                    wall_tint,
                );
                terrain_batch.box_at(
                    Vec3::new(lx + jx, base_y + h + 0.30, lz + jz),
                    Vec3::new(sx + 0.3, 0.60, sz + 0.3),
                    roof_tint,
                );
            }
        }
    }

    // 3. Real `HighRiseMassingProfile` downtown skyline towers (`storeys >= 4`): ONLY scan chunks
    // inside `DOWNTOWN_RADIUS_METRES` of a Metro/Regional hub (`<= ~16` Ring-3 cells globally,
    // `2×2` chunk stride, capped at `<= 40` towers/cell — avoids 61,440 suburban `buildings_in_chunk` calls!).
    let dt_r = worldgen::regional::DOWNTOWN_RADIUS_METRES;
    let dt_r2 = i64::from(dt_r) * i64::from(dt_r);
    let dt_centers: Vec<Point> = atlas
        .settlements()
        .iter()
        .filter(|s| {
            matches!(
                s.kind,
                worldgen::region::SettlementKind::Metro
                    | worldgen::region::SettlementKind::Regional
            ) && s.center.x + dt_r >= cell_origin.x
                && s.center.x - dt_r <= cell_end.x
                && s.center.y + dt_r >= cell_origin.y
                && s.center.y - dt_r <= cell_end.y
        })
        .map(|s| s.center)
        .collect();

    if !dt_centers.is_empty() {
        let mut seen_ids = FxHashSet::default();
        let mut emitted_towers = 0usize;
        let mut cy = min_c.y;
        while cy <= max_c.y && emitted_towers < 40 {
            let mut cx = min_c.x;
            while cx <= max_c.x && emitted_towers < 40 {
                let cc = ChunkCoord::new(cx, cy);
                let co = cc.origin();
                let c_mid = Point::new(co.x + CHUNK_SIZE / 2, co.y + CHUNK_SIZE / 2);
                let in_core = dt_centers.iter().any(|&center| {
                    let dx = i64::from(c_mid.x - center.x);
                    let dz = i64::from(c_mid.y - center.y);
                    dx * dx + dz * dz <= dt_r2
                });
                if in_core {
                    for plan in region.buildings_in_chunk(cc) {
                        if plan.storeys < 4
                            || !seen_ids.insert(plan.id)
                            || region.is_legacy_building_suppressed(plan.id, None)
                            || plan.id.x < cell_origin.x
                            || plan.id.x >= cell_end.x
                            || plan.id.y < cell_origin.y
                            || plan.id.y >= cell_end.y
                        {
                            continue;
                        }
                        let Some((bmin, bmax)) = bounds(plan.tiles.iter().copied()) else {
                            continue;
                        };
                        let sx = ((bmax.x - bmin.x + 1).max(5)) as f32;
                        let sz = ((bmax.y - bmin.y + 1).max(5)) as f32;
                        let cx_local = ((bmin.x + bmax.x) as f32) * 0.5 - ox;
                        let cz_local = ((bmin.y + bmax.y) as f32) * 0.5 - oz;
                        let base_y = if use_relief {
                            region.height_cm(plan.id) as f32 * 0.01 - 0.18
                        } else {
                            sample_grid_y(cx_local, cz_local) - 0.18
                        };
                        let key = visual_sample(seed, plan.id);
                        let bid = ((plan.id.x as u32 as u64) << 32) | (plan.id.y as u32 as u64);
                        let hr = worldgen::HighRiseMassingProfile::for_footprint(
                            bid,
                            plan.storeys,
                            sx,
                            sz,
                            key,
                        );
                        let wall_tint = match plan.kind {
                            BuildingKind::Civic | BuildingKind::Hospital => {
                                color([0.66, 0.63, 0.57], 1.0)
                            }
                            BuildingKind::Hotel | BuildingKind::Apartment => {
                                color([0.60, 0.52, 0.46], 0.96 + 0.06 * (key & 1) as f32)
                            }
                            _ => color([0.56, 0.58, 0.62], 1.0),
                        };
                        emit_highrise_silhouette(
                            bldg_batch,
                            Vec2::new(cx_local, cz_local),
                            base_y,
                            sx,
                            sz,
                            hr.total_height_m.max(f32::from(plan.storeys) * 3.1),
                            Quat::IDENTITY,
                            hr,
                            wall_tint,
                            roof_tint,
                            false,
                        );
                        emitted_towers += 1;
                        if emitted_towers >= 40 {
                            break;
                        }
                    }
                }
                cx += 2;
            }
            cy += 2;
        }
    }

    // 4. O(1) non-grid town high-rise/tall silhouettes & `pcg_v2` outer rural barns/silos.
    if non_grid {
        let mut emitted_ng = 0usize;
        for cy in min_c.y..=max_c.y {
            for cx in min_c.x..=max_c.x {
                if emitted_ng >= 48 {
                    break;
                }
                let cc = ChunkCoord::new(cx, cy);
                if !region.chunk_inside_non_grid_town_core(cc) {
                    continue;
                }
                for b in region.non_grid_buildings_in_chunk(cc) {
                    let bx = b.obb.center[0] as f32;
                    let bz = b.obb.center[1] as f32;
                    if bx < ox || bx >= cell_end.x as f32 || bz < oz || bz >= cell_end.y as f32 {
                        continue;
                    }
                    let spec = super::non_grid::building_massing_spec(&b);
                    if spec.eave_h <= 0.1 || (spec.storeys < 3 && spec.highrise.is_none()) {
                        continue;
                    }
                    let cx_local = bx - ox;
                    let cz_local = bz - oz;
                    let bp = Point::new(bx.round() as i32, bz.round() as i32);
                    let base_y = if use_relief {
                        region.height_cm(bp) as f32 * 0.01 - 0.55
                    } else {
                        sample_grid_y(cx_local, cz_local) - 0.20
                    };
                    let sx = (b.obb.half_extents[0] as f32) * 2.0;
                    let sz = (b.obb.half_extents[1] as f32) * 2.0;
                    let rot = Quat::from_rotation_y(-(b.obb.angle_rad as f32));
                    if let Some(hr) = spec.highrise {
                        emit_highrise_silhouette(
                            bldg_batch,
                            Vec2::new(cx_local, cz_local),
                            base_y,
                            sx,
                            sz,
                            spec.eave_h.max(hr.total_height_m),
                            rot,
                            hr,
                            spec.wall_tint,
                            spec.roof_tint,
                            false,
                        );
                    } else {
                        terrain_batch.oriented_box(
                            Vec3::new(cx_local, base_y + spec.eave_h * 0.5, cz_local),
                            Vec3::new(sx, spec.eave_h, sz),
                            rot,
                            spec.wall_tint,
                        );
                        terrain_batch.oriented_box(
                            Vec3::new(cx_local, base_y + spec.eave_h + 0.4, cz_local),
                            Vec3::new(sx + 0.3, 0.8, sz + 0.3),
                            rot,
                            spec.roof_tint,
                        );
                    }
                    emitted_ng += 1;
                    if emitted_ng >= 48 {
                        break;
                    }
                }
            }
        }
    }

    if region.features().pcg_v2 {
        for cy in min_c.y..=max_c.y {
            for cx in min_c.x..=max_c.x {
                let cc = ChunkCoord::new(cx, cy);
                for rplan in region.outer_rural_interiors_in_chunk(cc) {
                    if rplan.owner_chunk() != cc {
                        continue;
                    }
                    let bx = rplan.frame.obb.center[0] as f32;
                    let bz = rplan.frame.obb.center[1] as f32;
                    if bx < ox || bx >= cell_end.x as f32 || bz < oz || bz >= cell_end.y as f32 {
                        continue;
                    }
                    let cx_local = bx - ox;
                    let cz_local = bz - oz;
                    let base_y = rplan.elevation_m - 0.18;
                    let sx = (rplan.frame.obb.half_extents[0] as f32) * 2.0;
                    let sz = (rplan.frame.obb.half_extents[1] as f32) * 2.0;
                    let h = f32::from(rplan.storeys.max(1)) * 3.0;
                    let rot = Quat::from_rotation_y(-(rplan.frame.obb.angle_rad as f32));
                    let (wall_c, roof_c) = match rplan.archetype {
                        worldgen::OuterRuralArchetype::FarmlandHomestead => (
                            color([0.78, 0.74, 0.64], 1.0),
                            color([0.30, 0.27, 0.25], 1.0),
                        ),
                        worldgen::OuterRuralArchetype::TimberBarn => (
                            color([0.56, 0.20, 0.17], 1.0),
                            color([0.24, 0.22, 0.21], 1.0),
                        ),
                        worldgen::OuterRuralArchetype::GrainSiloGranary => (
                            color([0.64, 0.59, 0.50], 1.0),
                            color([0.38, 0.41, 0.44], 1.0),
                        ),
                        worldgen::OuterRuralArchetype::RuralGeneralStore => (
                            color([0.74, 0.64, 0.46], 1.0),
                            color([0.28, 0.31, 0.27], 1.0),
                        ),
                    };
                    terrain_batch.oriented_box(
                        Vec3::new(cx_local, base_y + h * 0.5, cz_local),
                        Vec3::new(sx, h, sz),
                        rot,
                        wall_c,
                    );
                    terrain_batch.oriented_box(
                        Vec3::new(cx_local, base_y + h + 0.55, cz_local),
                        Vec3::new(sx + 0.5, 1.1, sz + 0.5),
                        rot,
                        roof_c,
                    );
                }
            }
        }
    }
}

/// Emit a deterministic 14-tower `HighRiseMassingProfile` downtown skyline cluster anchored on a
/// `RegionalLandmark` (`0` `buildings_in_chunk` calls -> `< 0.02 ms` on worker threads!).
fn emit_ring4_downtown_skyline_cluster(
    batch: &mut Batch,
    seed: u64,
    lm: &worldgen::RegionalLandmark,
    local_xz: Vec2,
    tower_wall: Tint,
    tower_roof: Tint,
) {
    let spire_h = lm.silhouette_height_m.clamp(42.0, 128.0);
    let base_y = lm.elevation_m - 0.35;
    let anchor = lm.anchor;
    let lx = local_xz.x;
    let lz = local_xz.y;
    let offsets: &[(f32, f32, f32, f32, f32)] = &[
        (0.0, 0.0, 26.0, 26.0, 1.00),
        (-44.0, 18.0, 22.0, 20.0, 0.84),
        (46.0, -24.0, 24.0, 22.0, 0.88),
        (-24.0, -48.0, 20.0, 22.0, 0.76),
        (32.0, 42.0, 22.0, 18.0, 0.78),
        (-86.0, -14.0, 20.0, 18.0, 0.66),
        (92.0, 28.0, 20.0, 20.0, 0.68),
        (16.0, -96.0, 18.0, 20.0, 0.64),
        (-36.0, 88.0, 20.0, 18.0, 0.62),
        (82.0, -76.0, 18.0, 18.0, 0.58),
        (-78.0, 68.0, 18.0, 18.0, 0.55),
        (134.0, -18.0, 16.0, 16.0, 0.50),
        (-128.0, -52.0, 16.0, 16.0, 0.48),
        (12.0, 126.0, 16.0, 16.0, 0.46),
    ];
    for (idx, &(dx, dz, w, d, frac)) in offsets.iter().enumerate() {
        let key = visual_sample(seed ^ (idx as u64).wrapping_mul(0x9e37_79b9), anchor);
        let h = (spire_h * frac).max(20.0);
        let storeys = (h / 3.4).round().clamp(6.0, 36.0) as u8;
        let bid = ((anchor.x as u32 as u64) << 32) ^ (anchor.y as u32 as u64) ^ (idx as u64);
        let hr = worldgen::HighRiseMassingProfile::for_footprint(bid, storeys, w, d, key);
        let shade = 0.92 + ((key & 7) as f32 / 7.0) * 0.14;
        let wall = color(
            [
                (tower_wall[0] * shade).min(0.86),
                (tower_wall[1] * shade).min(0.86),
                (tower_wall[2] * shade).min(0.88),
            ],
            1.0,
        );
        emit_highrise_silhouette(
            batch,
            Vec2::new(lx + dx, lz + dz),
            base_y,
            w,
            d,
            h,
            Quat::IDENTITY,
            hr,
            wall,
            tower_roof,
            true,
        );
    }
}

struct Ring4BuiltGeometry {
    terrain: Batch,
    landmarks: Batch,
    landmark_count: usize,
}

fn build_ring4_region_cpu(
    region: &RegionalWorld,
    cell_origin: Point,
    span_m: i32,
    subdiv: usize,
    r3_min_c3: Point,
    r3_max_c3: Point,
    merge_landmarks_into_terrain: bool,
) -> Ring4BuiltGeometry {
    let cell_end = Point::new(cell_origin.x + span_m, cell_origin.y + span_m);
    let step = span_m / subdiv as i32;
    let n = subdiv;
    let stride = n + 1;

    let r3_min_w = Point::new(
        r3_min_c3.x.saturating_mul(RING3_CELL_M),
        r3_min_c3.y.saturating_mul(RING3_CELL_M),
    );
    let r3_max_w = Point::new(
        r3_max_c3.x.saturating_mul(RING3_CELL_M),
        r3_max_c3.y.saturating_mul(RING3_CELL_M),
    );

    let atlas = region.atlas();
    let geology_v3 = region.features().geology_v3;
    let use_relief = region.features().pcg_v2 || geology_v3;
    let seed = region.seed();
    let mut heights_m = vec![0.0_f32; stride * stride];
    for gz in 0..stride {
        let wz = cell_origin.y + gz as i32 * step;
        for gx in 0..stride {
            let wx = cell_origin.x + gx as i32 * step;
            let h_cm = if use_relief {
                region.height_cm(Point::new(wx, wz))
            } else {
                0
            };
            heights_m[gz * stride + gx] = h_cm as f32 * 0.01;
        }
    }

    let mut batch = Batch::default();
    let mut landmark_batch = Batch::default();
    let base_idx = batch.positions.len() as u32;
    for gz in 0..stride {
        let lz = (gz as i32 * step) as f32 - 0.5;
        let wz = cell_origin.y + gz as i32 * step;
        for gx in 0..stride {
            let lx = (gx as i32 * step) as f32 - 0.5;
            let wx = cell_origin.x + gx as i32 * step;
            let idx = gz * stride + gx;
            batch
                .positions
                .push([lx, heights_m[idx] + TERRAIN_Y_BIAS - 0.08, lz]);
            let hx0 = if gx > 0 {
                heights_m[idx - 1]
            } else {
                heights_m[idx]
            };
            let hx1 = if gx + 1 < stride {
                heights_m[idx + 1]
            } else {
                heights_m[idx]
            };
            let hz0 = if gz > 0 {
                heights_m[idx - stride]
            } else {
                heights_m[idx]
            };
            let hz1 = if gz + 1 < stride {
                heights_m[idx + stride]
            } else {
                heights_m[idx]
            };
            let dx = if gx > 0 && gx + 1 < stride { 2.0 } else { 1.0 } * step as f32;
            let dz = if gz > 0 && gz + 1 < stride { 2.0 } else { 1.0 } * step as f32;
            let nrm = Vec3::new(-(hx1 - hx0) / dx, 1.0, -(hz1 - hz0) / dz).normalize_or_zero();
            batch.normals.push(nrm.to_array());

            let p = Point::new(wx, wz);
            let h_m = heights_m[idx];
            let tint = match atlas.sample(p) {
                None => color([0.22, 0.29, 0.18], 1.0),
                Some(s) if s.water || s.land_use == LandUse::Water => {
                    if geology_v3 {
                        color([0.16, 0.44, 0.48], 1.0)
                    } else {
                        color([0.27, 0.42, 0.43], 1.0)
                    }
                }
                Some(s) if geology_v3 && s.settlement.is_none() => {
                    use worldgen::region::geology::{WhittakerBiome, sample_geology};
                    let g = sample_geology(seed, p);
                    if h_m >= 1_440.0 {
                        let snow_w = ((h_m - 1_420.0) / 280.0).clamp(0.0, 1.0)
                            * ((nrm.y - 0.54) / 0.24).clamp(0.0, 1.0);
                        color(
                            [
                                0.38 + (0.90 - 0.38) * snow_w,
                                0.40 + (0.93 - 0.40) * snow_w,
                                0.44 + (0.97 - 0.44) * snow_w,
                            ],
                            1.0,
                        )
                    } else if nrm.y < 0.72 {
                        match g.biome {
                            WhittakerBiome::RedrockBadlands | WhittakerBiome::SandDesert => {
                                color([0.66, 0.49, 0.35], 1.0)
                            }
                            _ => color([0.44, 0.43, 0.41], 1.0),
                        }
                    } else {
                        match g.biome {
                            WhittakerBiome::AlpineGlacier => color([0.84, 0.88, 0.94], 1.0),
                            WhittakerBiome::SubalpineConifer => color([0.14, 0.26, 0.19], 1.0),
                            WhittakerBiome::MontanePine => color([0.18, 0.31, 0.20], 1.0),
                            WhittakerBiome::SandDesert => color([0.74, 0.65, 0.48], 1.0),
                            WhittakerBiome::RedrockBadlands => color([0.69, 0.54, 0.39], 1.0),
                            WhittakerBiome::AridSteppe => color([0.56, 0.50, 0.33], 1.0),
                            _ => color([0.24, 0.36, 0.20], 1.0),
                        }
                    }
                }
                Some(s) => match s.land_use {
                    LandUse::Woodland => color([0.21, 0.32, 0.18], 1.0),
                    LandUse::Cropland => color([0.44, 0.50, 0.29], 1.0),
                    LandUse::Wetland => color([0.34, 0.42, 0.27], 1.0),
                    LandUse::Urban | LandUse::Suburban => color([0.44, 0.45, 0.42], 1.0),
                    LandUse::Town | LandUse::Village => color([0.46, 0.51, 0.34], 1.0),
                    LandUse::Pasture => color([0.46, 0.53, 0.30], 1.0),
                    LandUse::Water => color([0.27, 0.42, 0.43], 1.0),
                },
            };
            batch.colors.push(tint);
        }
    }

    let water_tint = if geology_v3 {
        color([0.16, 0.44, 0.48], 1.0)
    } else {
        color([0.27, 0.42, 0.43], 1.0)
    };
    let inside_ring3 = |pt: Point| {
        pt.x >= r3_min_w.x && pt.x < r3_max_w.x && pt.y >= r3_min_w.y && pt.y < r3_max_w.y
    };

    for gz in 0..n {
        let qz = cell_origin.y + gz as i32 * step + step / 2;
        for gx in 0..n {
            let qx = cell_origin.x + gx as i32 * step + step / 2;
            let qp = Point::new(qx, qz);
            if inside_ring3(qp) {
                continue;
            }
            let i00 = base_idx + (gz * stride + gx) as u32;
            let i10 = i00 + 1;
            let i01 = i00 + stride as u32;
            let i11 = i01 + 1;
            batch.indices.extend([i00, i01, i11, i00, i11, i10]);

            // Lake & Great Lake coast flat water horizon planes.
            if let Some(sample) = atlas.sample(qp)
                && (sample.water || sample.land_use == LandUse::Water)
            {
                let h_avg = (heights_m[gz * stride + gx]
                    + heights_m[gz * stride + gx + 1]
                    + heights_m[(gz + 1) * stride + gx]
                    + heights_m[(gz + 1) * stride + gx + 1])
                    * 0.25;
                let water_y = if use_relief {
                    f32::from(sample.elevation_m).max(h_avg + 0.12)
                } else {
                    h_avg + 0.12
                };
                let lx = (gx as i32 * step) as f32 + step as f32 * 0.5 - 0.5;
                let lz = (gz as i32 * step) as f32 + step as f32 * 0.5 - 0.5;
                batch.horizontal(
                    Vec3::new(lx, water_y, lz),
                    Vec2::splat(step as f32),
                    water_tint,
                );
            }
        }
    }

    // Emit major horizon landmarks from `RegionalLandmarkCatalog` outside the Ring-3 cutout window.
    let mut landmark_count = 0usize;
    let mut emitted_citadel = false;
    let tower_wall = color([0.56, 0.58, 0.62], 1.0);
    let tower_roof = color([0.28, 0.30, 0.34], 1.0);
    let lm_target = if merge_landmarks_into_terrain {
        &mut batch
    } else {
        &mut landmark_batch
    };

    for lm in region.landmarks().all() {
        if lm.anchor.x < cell_origin.x
            || lm.anchor.x >= cell_end.x
            || lm.anchor.y < cell_origin.y
            || lm.anchor.y >= cell_end.y
            || inside_ring3(lm.anchor)
        {
            continue;
        }
        let lx = (lm.anchor.x - cell_origin.x) as f32;
        let lz = (lm.anchor.y - cell_origin.y) as f32;
        match lm.kind {
            worldgen::LandmarkKind::AlpineCitadel => {
                if let Some(citadel) = region.citadel() {
                    emit_distant_citadel_silhouette(lm_target, citadel, cell_origin, 4);
                    emitted_citadel = true;
                    landmark_count += 1;
                }
            }
            // These structures have independent roots spanning several terrain cells.
            worldgen::LandmarkKind::CableStayedCrossing
            | worldgen::LandmarkKind::GrandCentralStation => {}
            worldgen::LandmarkKind::DowntownSkyline => {
                emit_ring4_downtown_skyline_cluster(
                    lm_target,
                    seed,
                    lm,
                    Vec2::new(lx, lz),
                    tower_wall,
                    tower_roof,
                );
                landmark_count += 1;
            }
            worldgen::LandmarkKind::AirTerminal => {
                let by = lm.elevation_m - 0.25;
                let h = lm.silhouette_height_m.clamp(16.0, 36.0);
                lm_target.box_at(
                    Vec3::new(lx, by + 5.5, lz),
                    Vec3::new(56.0, 11.0, 28.0),
                    color([0.72, 0.73, 0.75], 1.0),
                );
                lm_target.box_at(
                    Vec3::new(lx + 24.0, by + h * 0.5, lz),
                    Vec3::new(8.0, h, 8.0),
                    tower_wall,
                );
                landmark_count += 1;
            }
            worldgen::LandmarkKind::SettlementCenter if lm.silhouette_height_m >= 18.0 => {
                let by = lm.elevation_m - 0.25;
                let h = lm.silhouette_height_m.clamp(18.0, 48.0);
                lm_target.box_at(
                    Vec3::new(lx, by + h * 0.5, lz),
                    Vec3::new(22.0, h, 22.0),
                    color([0.62, 0.59, 0.54], 1.0),
                );
                lm_target.box_at(
                    Vec3::new(lx + 28.0, by + h * 0.35, lz - 18.0),
                    Vec3::new(18.0, h * 0.7, 18.0),
                    color([0.58, 0.54, 0.49], 1.0),
                );
                landmark_count += 1;
            }
            _ => {}
        }
    }

    // The citadel can fall outside the filtered catalogue. Large engineering
    // structures stream independently of these cells.
    if !emitted_citadel
        && let Some(citadel) = region.citadel()
        && citadel.anchor.x >= cell_origin.x
        && citadel.anchor.x < cell_end.x
        && citadel.anchor.y >= cell_origin.y
        && citadel.anchor.y < cell_end.y
        && !inside_ring3(citadel.anchor)
    {
        emit_distant_citadel_silhouette(lm_target, citadel, cell_origin, 4);
        landmark_count += 1;
    }
    Ring4BuiltGeometry {
        terrain: batch,
        landmarks: landmark_batch,
        landmark_count,
    }
}

/// Pure CPU builder for one Ring 4 (`2.88–24 km`, `1,536 m` cell, `192 m` DEM step) macro-horizon
/// cell rendering coarse relief, lake coasts, and major horizon landmarks coordinated via
/// `RegionalWorld::landmarks()`.
pub fn build_ring4_cell_cpu(region: &RegionalWorld, key: Ring4CellKey) -> BuiltRing4Cell {
    let cell_origin = key.world_origin();
    let built = build_ring4_region_cpu(
        region,
        cell_origin,
        RING4_CELL_M,
        RING4_SUBDIV,
        key.r3_min_c3,
        key.r3_max_c3,
        false,
    );
    let vertex_count = built.terrain.positions.len() + built.landmarks.positions.len();
    let triangle_count = (built.terrain.indices.len() + built.landmarks.indices.len()) / 3;
    let bounds = built.terrain.bounds().or_else(|| built.landmarks.bounds());
    let mesh = (!built.terrain.indices.is_empty()).then(|| built.terrain.into_mesh());
    let landmark_mesh = (!built.landmarks.indices.is_empty()).then(|| built.landmarks.into_mesh());
    BuiltRing4Cell {
        key,
        world_origin: cell_origin,
        mesh,
        landmark_mesh,
        bounds,
        vertex_count,
        triangle_count,
        landmark_count: built.landmark_count,
    }
}

/// Pure CPU builder for one batched Ring 4 (`6,144 m` = `4×4` `1,536 m` cells) GPU macro-sector,
/// merging relief, lake coasts, Downtown Skyline, Alpine Citadel, and Cable-Stayed Crossing pylons
/// into ONE single `Mesh3d` draw call (`<= 64` GPU entities for the entire `48 km × 48 km` horizon).
pub fn build_ring4_sector_cpu(region: &RegionalWorld, key: Ring4SectorKey) -> BuiltRing4Sector {
    let sector_origin = key.world_origin();
    let built = build_ring4_region_cpu(
        region,
        sector_origin,
        RING4_SECTOR_M,
        RING4_SECTOR_SUBDIV,
        key.r3_min_c3,
        key.r3_max_c3,
        true,
    );
    let vertex_count = built.terrain.positions.len();
    let triangle_count = built.terrain.indices.len() / 3;
    let bounds = built.terrain.bounds();
    let mesh = (!built.terrain.indices.is_empty()).then(|| built.terrain.into_mesh());
    BuiltRing4Sector {
        key,
        world_origin: sector_origin,
        mesh,
        bounds,
        vertex_count,
        triangle_count,
        landmark_count: built.landmark_count,
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_ring3_water_and_canopy(
    batch: &mut Batch,
    region: &RegionalWorld,
    cell_origin: Point,
    step: i32,
    n: usize,
    heights_m: &[f32],
    stride: usize,
    season: Season,
    forest_quality: ForestProxyQualityTier,
    sample_terrain_y: &impl Fn(f32, f32) -> f32,
) -> Option<ForestAggregateTileSummary> {
    let atlas = region.atlas();
    let use_relief = region.features().pcg_v2;
    let water_tint = color([0.29, 0.43, 0.41], 1.0);

    for gz in 0..n {
        for gx in 0..n {
            let wx = cell_origin.x + gx as i32 * step + step / 2;
            let wz = cell_origin.y + gz as i32 * step + step / 2;
            let p = Point::new(wx, wz);
            let Some(sample) = atlas.sample(p) else {
                continue;
            };
            if sample.water || sample.land_use == LandUse::Water {
                let lx = (gx as i32 * step) as f32 + step as f32 * 0.5 - 0.5;
                let lz = (gz as i32 * step) as f32 + step as f32 * 0.5 - 0.5;
                let h_avg = (heights_m[gz * stride + gx]
                    + heights_m[gz * stride + gx + 1]
                    + heights_m[(gz + 1) * stride + gx]
                    + heights_m[(gz + 1) * stride + gx + 1])
                    * 0.25;
                let water_y = if use_relief {
                    f32::from(sample.elevation_m).max(h_avg + 0.08)
                } else {
                    h_avg + 0.08
                };
                batch.horizontal(
                    Vec3::new(lx, water_y, lz),
                    Vec2::splat(step as f32),
                    water_tint,
                );
            }
        }
    }

    // Wave 17 P33: Upgrade Ring-3 canopy massing from crude tapered boxes to Chlorophyll-style
    // 3-level hierarchical voxel-aggregate forest proxy tiles rendered at mip level 1 (`8×8`).
    let cell_end = Point::new(cell_origin.x + RING3_CELL_M, cell_origin.y + RING3_CELL_M);
    let mut r3_exclusions: Vec<(Point, Point)> = Vec::new();
    collect_macro_forest_exclusions(region, cell_origin, cell_end, &mut r3_exclusions);
    let empty_excluded = FxHashSet::default();
    let tile = ForestVoxelAggregateTile::from_region(
        region,
        cell_origin,
        RING3_CELL_M,
        season,
        &empty_excluded,
        &r3_exclusions,
        sample_terrain_y,
    );
    if tile.occupied_l0_voxels > 0 {
        let stats = emit_forest_voxel_aggregate_into_batch(batch, &tile, 1, forest_quality);
        Some(tile.summary_from_emit(stats))
    } else {
        None
    }
}

impl DistantLodState {
    /// The source is the sorted set of visible detailed chunks. Track both
    /// entrants and departures so the last departing chunk restores the
    /// underlying terrain. Edge samples also read the adjacent chunk.
    fn refresh_residents(
        &mut self,
        views: impl ExactSizeIterator<Item = ChunkCoord> + Clone,
    ) -> FxHashSet<Point> {
        let mut dirty = FxHashSet::default();
        if views.len() == self.resident_chunks.len()
            && views.clone().eq(self.resident_chunks.iter().copied())
        {
            return dirty;
        }
        let next: Arc<[ChunkCoord]> = views.collect();
        debug_assert!(next.is_sorted());
        let old = std::mem::replace(&mut self.resident_chunks, next);
        let current = &self.resident_chunks;
        let entering = current.iter().filter(|cc| old.binary_search(cc).is_err());
        let leaving = old.iter().filter(|cc| current.binary_search(cc).is_err());
        const SIDE: i32 = RING2_CELL_M / CHUNK_SIZE;
        for cc in entering.chain(leaving) {
            for y in (cc.y - 1).div_euclid(SIDE)..=(cc.y + 1).div_euclid(SIDE) {
                for x in (cc.x - 1).div_euclid(SIDE)..=(cc.x + 1).div_euclid(SIDE) {
                    dirty.insert(Point::new(x, y));
                }
            }
        }

        // Never let a worker built under the previous cutout replace a
        // synchronous repair in a later frame. Keep unrelated work alive.
        let valid = |key: &DistantCellKey| key.ring != LodRing::Ring2 || !dirty.contains(&key.cell);
        let pending = self.inflight.len() + self.ready.len();
        self.inflight.retain(|k, _| valid(k));
        self.ready.retain(|v| valid(&v.key));
        let dropped = pending - self.inflight.len() - self.ready.len();
        self.dropped_stale_tasks = self.dropped_stale_tasks.saturating_add(dropped as u64);
        self.cells_settled = false;
        dirty
    }
}
fn ensure_distant_root_and_material(
    commands: &mut Commands,
    lod_state: &mut DistantLodState,
    materials: &mut Assets<StandardMaterial>,
) -> (Entity, Handle<StandardMaterial>) {
    let root = match lod_state.root {
        Some(entity) => entity,
        None => {
            let entity = commands
                .spawn((Transform::IDENTITY, Visibility::Inherited))
                .id();
            lod_state.root = Some(entity);
            entity
        }
    };
    let material = match &lod_state.material {
        Some(handle) => handle.clone(),
        None => {
            let handle = materials.add(StandardMaterial {
                base_color: Color::WHITE,
                perceptual_roughness: 0.92,
                reflectance: 0.18,
                metallic: 0.0,
                ..default()
            });
            lod_state.material = Some(handle.clone());
            handle
        }
    };
    (root, material)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn sync_distant_lod(
    mut commands: Commands,
    expedition: Res<Expedition>,
    mut lod_state: ResMut<DistantLodState>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    streaming: Option<Res<StreamingState>>,
    mut horizon_arena: Option<ResMut<PackedHorizonArena>>,
    mut shader_buffers: Option<ResMut<Assets<ShaderBuffer>>>,
    mut forest_telemetry_res: Option<ResMut<ForestAggregateTelemetry>>,
    cameras: Query<(&Transform, Option<&Projection>, Option<&Camera>), With<Camera3d>>,
) {
    let started = Instant::now();
    let mut forest_telemetry_dirty = false;
    let restore_changed = lod_state.last_restore_epoch != expedition.view_restore_epoch;
    if restore_changed {
        lod_state.last_restore_epoch = expedition.view_restore_epoch;
        let next_epoch = lod_state
            .request_epoch
            .wrapping_add(1)
            .max(expedition.view_restore_epoch);
        lod_state.advance_epoch(&mut commands, next_epoch);
        forest_telemetry_dirty = true;
    }

    if expedition.world.atlas().is_none() {
        if !lod_state.spawned.is_empty() || !lod_state.ring4_spawned.is_empty() {
            let epoch = lod_state.request_epoch;
            lod_state.advance_epoch(&mut commands, epoch);
            forest_telemetry_dirty = true;
        }
        if forest_telemetry_dirty && let Some(res) = forest_telemetry_res.as_deref_mut() {
            *res = lod_state.forest_telemetry;
        }
        return;
    }

    let (root, material) =
        ensure_distant_root_and_material(&mut commands, &mut lod_state, &mut materials);
    let visible = if subway::below_street(&expedition.world) || expedition.world.player_level() < 0
    {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    commands.entity(root).insert(visible);

    // Rebase existing Ring 2, Ring 3, and Ring 4 macro-cell entities using exact `i32` `ground_rel`.
    if lod_state.last_render_origin != Some(expedition.render_origin) {
        for (&(ring, cell), &(_, entity)) in &lod_state.spawned {
            let size = ring.cell_size_m();
            let world_origin = Point::new(cell.x * size, cell.y * size);
            commands
                .entity(entity)
                .insert(Transform::from_translation(ground_rel(
                    world_origin,
                    expedition.render_origin,
                )));
        }
        for (&sector, &(_, entity)) in &lod_state.ring4_spawned {
            let world_origin = Point::new(sector.x * RING4_SECTOR_M, sector.y * RING4_SECTOR_M);
            commands
                .entity(entity)
                .insert(Transform::from_translation(ground_rel(
                    world_origin,
                    expedition.render_origin,
                )));
        }
        lod_state.last_render_origin = Some(expedition.render_origin);
    }

    let player = expedition.world.player();
    let player_cell = Point::new(
        player.x.div_euclid(RING2_CELL_M),
        player.y.div_euclid(RING2_CELL_M),
    );
    // Key fast-travel purge off explicit teleport/restore epochs rather than continuous fast driving.
    let fast_traveled = is_distant_lod_teleport(
        lod_state.last_player_cell,
        player_cell,
        restore_changed,
        expedition.camera_snap,
        expedition.visited.len(),
    );
    if fast_traveled {
        lod_state.fast_travel_resets = lod_state.fast_travel_resets.saturating_add(1);
        if !restore_changed {
            let next_epoch = lod_state.request_epoch.wrapping_add(1);
            lod_state.advance_epoch(&mut commands, next_epoch);
            forest_telemetry_dirty = true;
        }
        lod_state.last_render_origin = Some(expedition.render_origin);
    }
    if let WorldSource::Region(region) = expedition.world.worldgen()
        && region.features().pcg_v2
        && (lod_state.active_town_index.is_none() || fast_traveled)
    {
        let batches = region.town_streaming_batch_descriptors_24();
        if let Some(nearest) = batches.iter().min_by_key(|b| {
            let dx = i64::from(b.center.x - player.x);
            let dy = i64::from(b.center.y - player.y);
            dx * dx + dy * dy
        }) {
            lod_state.active_town_index = Some(nearest.town_index);
            lod_state.active_ring3_draw_calls = nearest.merged_ring3_draw_calls.min(24);
        }
    }
    let dirty = lod_state.refresh_residents(expedition.views.keys().copied());
    let resident_changed = !dirty.is_empty();
    lod_state.last_player_cell = Some(player_cell);
    let stale_spawned = lod_state.update_desired_with_hysteresis(player);
    let evicted_any = !stale_spawned.is_empty();
    for id in stale_spawned {
        if let Some((_, entity)) = lod_state.spawned.remove(&id) {
            commands.entity(entity).try_despawn();
            lod_state.evictions = lod_state.evictions.saturating_add(1);
            lod_state.evict_cell_forest(id.0, id.1);
            forest_telemetry_dirty = true;
        }
    }
    lod_state.evict_stale_ring4(&mut commands);

    // Keep the Ring 3/4 `PackedHorizonArena` tightly pruned around the active player position.
    if let Some(arena) = horizon_arena.as_deref_mut()
        && arena.occupied_slots() > 0
        && (fast_traveled || restore_changed || evicted_any)
    {
        let evict_radius = if fast_traveled || restore_changed {
            arena.horizon_radius_m
        } else {
            arena.horizon_radius_m + RING4_SECTOR_M as f32 * 0.5
        };
        arena.evict_outside_radius(player, evict_radius);
    }

    let active_camera = cameras.iter().next();
    let sync_arena_gpu_and_visibility =
        |arena: &mut PackedHorizonArena,
         shader_buffers: &mut Option<ResMut<Assets<ShaderBuffer>>>| {
            if (arena.is_gpu_dirty()
                || (arena.gpu_buffer_handle.is_none() && arena.occupied_slots() > 0))
                && let Some(buffers) = shader_buffers.as_deref_mut()
            {
                arena.sync_to_shader_buffer(buffers);
            }
            if let Some((cam_tf, proj, cam)) = active_camera
                && arena.occupied_slots() > 0
            {
                let (fov_y_rad, aspect, near_m, far_m) =
                    crate::city_block_indirect::extract_camera_frustum_params(proj, cam);
                let culler = HorizonFrustumHiZCuller::from_camera_view(
                    cam_tf.translation,
                    cam_tf.forward().as_vec3(),
                    cam_tf.up().as_vec3(),
                    fov_y_rad,
                    aspect,
                    near_m,
                    far_m.min(arena.horizon_radius_m).max(near_m + 1.0),
                );
                arena.update_visibility(&culler, expedition.render_origin);
            }
        };

    // Steady-state O(1) fast path: once all Ring 2/3 cells and Ring 4 sectors are spawned and
    // idle for the current anchor & resident window, update lightweight Hi-Z slot culling and
    // sync any pending packed arena changes only.
    if lod_state.cells_settled
        && !resident_changed
        && !restore_changed
        && !fast_traveled
        && lod_state.inflight_len() == 0
        && lod_state.ready_len() == 0
    {
        if let Some(arena) = horizon_arena.as_deref_mut() {
            sync_arena_gpu_and_visibility(arena, &mut shader_buffers);
        }
        if forest_telemetry_dirty && let Some(res) = forest_telemetry_res.as_deref_mut() {
            *res = lod_state.forest_telemetry;
        }
        return;
    }

    // Commit completed Ring 2 / Ring 3 / Ring 4 meshes within frame budget using exact `ground_rel`.
    let render_origin = expedition.render_origin;
    let commit_cell = |commands: &mut Commands,
                       lod_state: &mut DistantLodState,
                       meshes: &mut Assets<Mesh>,
                       arena: &mut Option<&mut PackedHorizonArena>,
                       built: BuiltDistantCell| {
        let id = (built.key.ring, built.key.cell);
        if let Some((_, prev_entity)) = lod_state.spawned.remove(&id) {
            commands.entity(prev_entity).try_despawn();
        }
        lod_state.record_committed_cell_forest(&built);
        if built.key.ring == LodRing::Ring3
            && let (Some(arena), Some(mesh)) = (arena.as_deref_mut(), built.mesh.as_ref())
        {
            arena.pack_mesh_into_slot(
                HorizonArenaTileId {
                    ring: 3,
                    cell: built.key.cell,
                },
                built.world_origin,
                RING3_CELL_M as f32,
                mesh,
            );
        }
        let translation = ground_rel(built.world_origin, render_origin);
        let entity = if let Some(mesh) = built.mesh {
            let mut entity_cmd = commands.spawn((
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(material.clone()),
                Transform::from_translation(translation),
                Visibility::Inherited,
                NotShadowCaster,
                ChildOf(root),
            ));
            if let Some(bounds) = built.bounds {
                entity_cmd.insert(bounds);
            }
            let parent_id = entity_cmd.id();
            if let Some(bmesh) = built.building_mesh {
                let mut b_cmd = commands.spawn((
                    Mesh3d(meshes.add(bmesh)),
                    MeshMaterial3d(material.clone()),
                    Transform::IDENTITY,
                    Visibility::Inherited,
                    ChildOf(parent_id),
                ));
                if built.key.ring == LodRing::Ring3 {
                    b_cmd.insert(NotShadowCaster);
                }
            }
            parent_id
        } else if let Some(bmesh) = built.building_mesh {
            let mut b_cmd = commands.spawn((
                Mesh3d(meshes.add(bmesh)),
                MeshMaterial3d(material.clone()),
                Transform::from_translation(translation),
                Visibility::Inherited,
                ChildOf(root),
            ));
            if built.key.ring == LodRing::Ring3 {
                b_cmd.insert(NotShadowCaster);
            }
            b_cmd.id()
        } else {
            commands
                .spawn((
                    Transform::from_translation(translation),
                    Visibility::Hidden,
                    ChildOf(root),
                ))
                .id()
        };
        lod_state.spawned.insert(id, (built.key, entity));
    };

    let commit_ring4_sector = |commands: &mut Commands,
                               lod_state: &mut DistantLodState,
                               meshes: &mut Assets<Mesh>,
                               arena: &mut Option<&mut PackedHorizonArena>,
                               built: BuiltRing4Sector| {
        let sector = built.key.sector;
        if let Some((_, prev_entity)) = lod_state.ring4_spawned.remove(&sector) {
            commands.entity(prev_entity).try_despawn();
        }
        if let (Some(arena), Some(mesh)) = (arena.as_deref_mut(), built.mesh.as_ref()) {
            let half = RING4_SECTOR_M as f32 * 0.5;
            let dx = (built.world_origin.x as f32 + half) - player.x as f32;
            let dz = (built.world_origin.y as f32 + half) - player.y as f32;
            let reach = arena.horizon_radius_m + half;
            if dx * dx + dz * dz <= reach * reach {
                arena.pack_mesh_into_slot(
                    HorizonArenaTileId {
                        ring: 4,
                        cell: sector,
                    },
                    built.world_origin,
                    RING4_SECTOR_M as f32,
                    mesh,
                );
            }
        }
        let translation = ground_rel(built.world_origin, render_origin);
        let entity = if let Some(mesh) = built.mesh {
            let mut entity_cmd = commands.spawn((
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(material.clone()),
                Transform::from_translation(translation),
                Visibility::Inherited,
                NotShadowCaster,
                ChildOf(root),
            ));
            if let Some(bounds) = built.bounds {
                entity_cmd.insert(bounds);
            }
            entity_cmd.id()
        } else {
            commands
                .spawn((
                    Transform::from_translation(translation),
                    Visibility::Hidden,
                    ChildOf(root),
                ))
                .id()
        };
        lod_state.ring4_spawned.insert(sector, (built.key, entity));
    };

    // Commit completed Ring 2 / Ring 3 meshes and batched Ring 4 macro-horizon sectors within budget.
    let mut arena_ref = horizon_arena.as_deref_mut();
    let committed_r23 = lod_state.poll_completed(started);
    let r23_count = committed_r23.len();
    if r23_count > 0 {
        forest_telemetry_dirty = true;
    }
    for built in committed_r23 {
        commit_cell(
            &mut commands,
            &mut lod_state,
            &mut meshes,
            &mut arena_ref,
            built,
        );
    }
    let r4_budget = MAX_LOD_COMMITS_PER_FRAME.saturating_sub(r23_count).max(1);
    for built_r4 in lod_state.poll_completed_ring4(started, r4_budget) {
        commit_ring4_sector(
            &mut commands,
            &mut lod_state,
            &mut meshes,
            &mut arena_ref,
            built_r4,
        );
    }

    // Share the live immutable `Arc<WorldSource>` directly (zero duplicate regional world rebuild,
    // preserving exact `WorldFeatures` including `non_grid_towns`, `venues_v2`, and `megaprojects`).
    let worker_source = expedition.world.shared_worldgen();
    let excluded_chunks = Arc::clone(&lod_state.resident_chunks);
    let active_season = expedition.world.season();
    let active_forest_quality = lod_state.forest_quality;

    // Synchronously seed nearby Ring-2 cells (and inner Ring-3 when zoomed far out) on frame 1 or
    // during synchronous offscreen capture so zoomed-out views never degrade into a floating 5x5
    // Ring-1 mini-map surrounded by empty black clear void.
    let sync_mode = streaming.is_none();
    let initial_seed = lod_state.spawned.is_empty();
    if (sync_mode || initial_seed || resident_changed)
        && let WorldSource::Region(region) = worker_source.as_ref()
    {
        let only_resident = !sync_mode && !initial_seed;
        let r2_reach = if expedition.zoom >= 2.2 {
            520_i64
        } else {
            320_i64
        };
        let r3_reach = if expedition.zoom >= 5.0 {
            1_150_i64
        } else {
            0_i64
        };
        let mut sync_keys: Vec<DistantCellKey> = Vec::new();
        for (&(ring, cell), &border_mask) in &lod_state.desired {
            let reach = match ring {
                LodRing::Ring2 => r2_reach,
                LodRing::Ring3 => r3_reach,
            };
            if reach == 0 {
                continue;
            }
            let (min, max) = cell_world_bounds(ring, cell);
            let cx = i64::from((min.x + max.x) / 2 - player.x);
            let cz = i64::from((min.y + max.y) / 2 - player.y);
            let touches_resident = ring == LodRing::Ring2 && dirty.contains(&cell);
            if !touches_resident && (only_resident || cx * cx + cz * cz > reach * reach) {
                continue;
            }
            let up_to_date = !touches_resident
                && lod_state.spawned.get(&(ring, cell)).is_some_and(|(k, _)| {
                    k.border_mask == border_mask && k.request_epoch == lod_state.request_epoch
                });
            if !up_to_date {
                sync_keys.push(DistantCellKey {
                    ring,
                    cell,
                    border_mask,
                    request_epoch: lod_state.request_epoch,
                });
            }
        }
        for key in sync_keys {
            let excluded = if key.ring == LodRing::Ring2 {
                excluded_chunks.as_ref()
            } else {
                &[]
            };
            let built = build_distant_cell_cpu_with_options(
                region,
                key,
                excluded,
                active_season,
                active_forest_quality,
            );
            lod_state.total_committed_cells += 1;
            forest_telemetry_dirty = true;
            commit_cell(
                &mut commands,
                &mut lod_state,
                &mut meshes,
                &mut arena_ref,
                built,
            );
        }
        // Seed batched Ring-4 sectors containing major horizon landmarks (Downtown Skyline, Alpine
        // Citadel, Cable-Stayed Crossings within 24 km) on initial seed so frame 1 frames 3D landmarks.
        if !only_resident {
            let mut landmark_r4_sectors: FxHashSet<Point> = FxHashSet::default();
            for lm in region.landmarks().horizon_majors() {
                let sec = Point::new(
                    lm.anchor.x.div_euclid(RING4_SECTOR_M),
                    lm.anchor.y.div_euclid(RING4_SECTOR_M),
                );
                if lod_state.ring4_desired.contains_key(&sec) {
                    landmark_r4_sectors.insert(sec);
                }
            }
            for sec in landmark_r4_sectors {
                if let Some(&(r3_min_c3, r3_max_c3)) = lod_state.ring4_desired.get(&sec) {
                    let up_to_date = lod_state.ring4_spawned.get(&sec).is_some_and(|(k, _)| {
                        k.r3_min_c3 == r3_min_c3
                            && k.r3_max_c3 == r3_max_c3
                            && k.request_epoch == lod_state.request_epoch
                    });
                    if !up_to_date {
                        let key = Ring4SectorKey {
                            sector: sec,
                            r3_min_c3,
                            r3_max_c3,
                            request_epoch: lod_state.request_epoch,
                        };
                        let built_r4 = build_ring4_sector_cpu(region, key);
                        lod_state.total_committed_cells += 1;
                        commit_ring4_sector(
                            &mut commands,
                            &mut lod_state,
                            &mut meshes,
                            &mut arena_ref,
                            built_r4,
                        );
                    }
                }
            }
        }
        if sync_mode {
            if let Some(arena) = arena_ref {
                sync_arena_gpu_and_visibility(arena, &mut shader_buffers);
            }
            if forest_telemetry_dirty && let Some(res) = forest_telemetry_res.as_deref_mut() {
                *res = lod_state.forest_telemetry;
            }
            return;
        }
    }

    if let Some(arena) = arena_ref {
        sync_arena_gpu_and_visibility(arena, &mut shader_buffers);
    }
    if forest_telemetry_dirty && let Some(res) = forest_telemetry_res.as_deref_mut() {
        *res = lod_state.forest_telemetry;
    }

    // Enqueue missing or border-updated Ring 2 / Ring 3 / Ring 4 cells nearest-first onto
    // `AsyncComputeTaskPool`, interleaving Ring 2, Ring 3, and Ring 4 so the full 24 km horizon
    // streams in smoothly within `MAX_INFLIGHT_LOD_TASKS`.
    let mut missing_r2: Vec<(i64, Point, u8)> = Vec::new();
    let mut missing_r3: Vec<(i64, Point, u8)> = Vec::new();
    let mut missing_r4: Vec<(i64, Point, Point, Point)> = Vec::new();
    for (&(ring, cell), &border_mask) in &lod_state.desired {
        let up_to_date = lod_state.spawned.get(&(ring, cell)).is_some_and(|(k, _)| {
            k.border_mask == border_mask && k.request_epoch == lod_state.request_epoch
        });
        if up_to_date {
            continue;
        }
        let key = DistantCellKey {
            ring,
            cell,
            border_mask,
            request_epoch: lod_state.request_epoch,
        };
        if lod_state.inflight.contains_key(&key) || lod_state.ready.iter().any(|b| b.key == key) {
            continue;
        }
        let (min, max) = cell_world_bounds(ring, cell);
        let cx = (min.x + max.x) / 2;
        let cz = (min.y + max.y) / 2;
        let dx = i64::from(cx - player.x);
        let dz = i64::from(cz - player.y);
        let dist_sq = dx * dx + dz * dz;
        match ring {
            LodRing::Ring2 => missing_r2.push((dist_sq, cell, border_mask)),
            LodRing::Ring3 => missing_r3.push((dist_sq, cell, border_mask)),
        }
    }
    for (&sector, &(r3_min_c3, r3_max_c3)) in &lod_state.ring4_desired {
        let up_to_date = lod_state.ring4_spawned.get(&sector).is_some_and(|(k, _)| {
            k.r3_min_c3 == r3_min_c3
                && k.r3_max_c3 == r3_max_c3
                && k.request_epoch == lod_state.request_epoch
        });
        if up_to_date {
            continue;
        }
        let key = Ring4SectorKey {
            sector,
            r3_min_c3,
            r3_max_c3,
            request_epoch: lod_state.request_epoch,
        };
        if lod_state.ring4_inflight.contains_key(&key)
            || lod_state.ring4_ready.iter().any(|b| b.key == key)
        {
            continue;
        }
        let (min, max) = ring4_sector_world_bounds(sector);
        let cx = (min.x + max.x) / 2;
        let cz = (min.y + max.y) / 2;
        let dx = i64::from(cx - player.x);
        let dz = i64::from(cz - player.y);
        missing_r4.push((dx * dx + dz * dz, sector, r3_min_c3, r3_max_c3));
    }
    if missing_r2.is_empty() && missing_r3.is_empty() && missing_r4.is_empty() {
        if lod_state.inflight_len() == 0 && lod_state.ready_len() == 0 {
            lod_state.cells_settled = true;
        }
        return;
    }
    missing_r2.sort_unstable_by_key(|a| (a.0, a.1.x, a.1.y));
    missing_r3.sort_unstable_by_key(|a| (a.0, a.1.x, a.1.y));
    missing_r4.sort_unstable_by_key(|a| (a.0, a.1.x, a.1.y));

    enum QueuedLod {
        R23(LodRing, Point, u8),
        R4(Point, Point, Point),
    }

    let mut missing: Vec<QueuedLod> =
        Vec::with_capacity(missing_r2.len() + missing_r3.len() + missing_r4.len());
    let (mut i2, mut i3, mut i4) = (0, 0, 0);
    while i2 < missing_r2.len() || i3 < missing_r3.len() || i4 < missing_r4.len() {
        for _ in 0..2 {
            if i2 < missing_r2.len() {
                let (_, cell, mask) = missing_r2[i2];
                missing.push(QueuedLod::R23(LodRing::Ring2, cell, mask));
                i2 += 1;
            }
        }
        if i3 < missing_r3.len() {
            let (_, cell, mask) = missing_r3[i3];
            missing.push(QueuedLod::R23(LodRing::Ring3, cell, mask));
            i3 += 1;
        }
        if i4 < missing_r4.len() {
            let (_, cell, r3_min_c3, r3_max_c3) = missing_r4[i4];
            missing.push(QueuedLod::R4(cell, r3_min_c3, r3_max_c3));
            i4 += 1;
        }
    }

    let pool = AsyncComputeTaskPool::get_or_init(crate::streaming::fallback_async_pool);
    let task_limit = crate::streaming::worker_queue_limit(MAX_INFLIGHT_LOD_TASKS);
    for item in missing {
        if lod_state.inflight_len() >= task_limit {
            break;
        }
        match item {
            QueuedLod::R23(ring, cell, border_mask) => {
                let key = DistantCellKey {
                    ring,
                    cell,
                    border_mask,
                    request_epoch: lod_state.request_epoch,
                };
                let source_ref = Arc::clone(&worker_source);
                let excluded = Arc::clone(&excluded_chunks);
                let task = pool.spawn(async move {
                    let WorldSource::Region(region) = source_ref.as_ref() else {
                        return BuiltDistantCell {
                            key,
                            world_origin: key.world_origin(),
                            mesh: None,
                            building_mesh: None,
                            bounds: None,
                            vertex_count: 0,
                            triangle_count: 0,
                            forest_summary: None,
                        };
                    };
                    build_distant_cell_cpu_with_options(
                        region,
                        key,
                        if ring == LodRing::Ring2 {
                            &excluded
                        } else {
                            &[]
                        },
                        active_season,
                        active_forest_quality,
                    )
                });
                let _ = lod_state.try_spawn_cell_future(key, task);
            }
            QueuedLod::R4(sector, r3_min_c3, r3_max_c3) => {
                let key = Ring4SectorKey {
                    sector,
                    r3_min_c3,
                    r3_max_c3,
                    request_epoch: lod_state.request_epoch,
                };
                let source_ref = Arc::clone(&worker_source);
                let task = pool.spawn(async move {
                    let WorldSource::Region(region) = source_ref.as_ref() else {
                        return BuiltRing4Sector {
                            key,
                            world_origin: key.world_origin(),
                            mesh: None,
                            bounds: None,
                            vertex_count: 0,
                            triangle_count: 0,
                            landmark_count: 0,
                        };
                    };
                    build_ring4_sector_cpu(region, key)
                });
                let _ = lod_state.try_spawn_ring4_future(key, task);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring2_and_ring3_cover_500m_to_1500m_with_shared_border_vertices() {
        let region = RegionalWorld::new_v2(42).expect("v300 world");
        let player = region.spawn();
        let cells = desired_ring_cells(player);

        let mut r2_min = Point::new(i32::MAX, i32::MAX);
        let mut r2_max = Point::new(i32::MIN, i32::MIN);
        let mut r3_min = Point::new(i32::MAX, i32::MAX);
        let mut r3_max = Point::new(i32::MIN, i32::MIN);

        let mut r2_map = FxHashMap::default();
        let mut r3_map = FxHashMap::default();
        for &(ring, cell, border_mask) in &cells {
            let (bmin, bmax) = cell_world_bounds(ring, cell);
            match ring {
                LodRing::Ring2 => {
                    r2_min.x = r2_min.x.min(bmin.x);
                    r2_min.y = r2_min.y.min(bmin.y);
                    r2_max.x = r2_max.x.max(bmax.x);
                    r2_max.y = r2_max.y.max(bmax.y);
                    r2_map.insert(cell, border_mask);
                }
                LodRing::Ring3 => {
                    r3_min.x = r3_min.x.min(bmin.x);
                    r3_min.y = r3_min.y.min(bmin.y);
                    r3_max.x = r3_max.x.max(bmax.x);
                    r3_max.y = r3_max.y.max(bmax.y);
                    r3_map.insert(cell, border_mask);
                }
            }
        }

        // Verify >= 500 m coverage for Ring 2 and >= 1.5 km horizon for Ring 3 in all 4 directions.
        assert!(player.x - r2_min.x >= RING2_OUTER_RADIUS_M);
        assert!(r2_max.x - player.x >= RING2_OUTER_RADIUS_M);
        assert!(player.y - r2_min.y >= RING2_OUTER_RADIUS_M);
        assert!(r2_max.y - player.y >= RING2_OUTER_RADIUS_M);

        assert!(player.x - r3_min.x >= RING3_OUTER_RADIUS_M);
        assert!(r3_max.x - player.x >= RING3_OUTER_RADIUS_M);
        assert!(player.y - r3_min.y >= RING3_OUTER_RADIUS_M);
        assert!(r3_max.y - player.y >= RING3_OUTER_RADIUS_M);

        // Pick a Ring 2 east-border cell and its adjoining Ring 3 neighbor and verify shared border vertices.
        let (&r2_east_cell, &border_mask) = r2_map
            .iter()
            .find(|(_, mask)| **mask == (1 << 1))
            .expect("pure east-border Ring 2 cell");
        let r3_neighbor = Point::new(
            (r2_east_cell.x + 1).div_euclid(4),
            r2_east_cell.y.div_euclid(4),
        );
        assert!(r3_map.contains_key(&r3_neighbor));

        let r2_built = build_distant_cell_cpu(
            &region,
            DistantCellKey {
                ring: LodRing::Ring2,
                cell: r2_east_cell,
                border_mask,
                request_epoch: 0,
            },
            &[],
        );
        let r3_built = build_distant_cell_cpu(
            &region,
            DistantCellKey {
                ring: LodRing::Ring3,
                cell: r3_neighbor,
                border_mask: 0,
                request_epoch: 0,
            },
            &[],
        );

        let extract_world_edge =
            |built: &BuiltDistantCell, target_world_x: f32| -> Vec<(i32, i32)> {
                let mesh = built.mesh.as_ref().expect("mesh");
                let Some(VertexAttributeValues::Float32x3(pos)) =
                    mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    panic!("missing positions");
                };
                let mut pts: Vec<(i32, i32)> = pos
                    .iter()
                    .filter(|p| (p[0] + built.world_origin.x as f32 - target_world_x).abs() < 1e-3)
                    .map(|p| {
                        (
                            ((p[2] + built.world_origin.y as f32) * 100.0).round() as i32,
                            (p[1] * 100.0).round() as i32,
                        )
                    })
                    .collect();
                pts.sort_unstable();
                pts.dedup();
                pts
            };

        let seam_x = (r2_east_cell.x + 1) as f32 * RING2_CELL_M as f32 - 0.5;
        let r2_edge = extract_world_edge(&r2_built, seam_x);
        let r3_edge = extract_world_edge(&r3_built, seam_x);
        assert!(!r2_edge.is_empty());
        assert!(!r3_edge.is_empty());
        // Every Ring 3 seam corner at 48 m spacing inside this Ring 2 cell's Z span matches Ring 2.
        let r2_z_min = (r2_east_cell.y * RING2_CELL_M) * 100 - 50;
        let r2_z_max = ((r2_east_cell.y + 1) * RING2_CELL_M) * 100 - 50;
        for pt in r3_edge
            .iter()
            .filter(|(z, _)| *z >= r2_z_min && *z <= r2_z_max)
        {
            assert!(
                r2_edge.contains(pt),
                "Ring 3 seam corner {pt:?} missing from Ring 2 east edge {r2_edge:?}"
            );
        }
    }

    #[test]
    fn resident_cutouts_invalidate_both_sides_of_a_move_and_drop_old_pending_work() {
        let mut state = DistantLodState::default();
        let at = |x| ChunkCoord::new(x, -2);
        let first = state.refresh_residents([at(-1)].into_iter());
        assert_eq!(first.len(), 2);
        assert!(first.contains(&Point::new(-1, -1)));
        assert!(first.contains(&Point::new(0, -1)));
        assert!(state.refresh_residents([at(-1)].into_iter()).is_empty());

        for (ring, x) in [
            (LodRing::Ring2, -1),
            (LodRing::Ring2, 1),
            (LodRing::Ring2, 2),
            (LodRing::Ring3, -1),
        ] {
            let key = DistantCellKey {
                ring,
                cell: Point::new(x, -1),
                border_mask: 0,
                request_epoch: 0,
            };
            state.ready.push_back(BuiltDistantCell {
                key,
                world_origin: key.world_origin(),
                mesh: None,
                building_mesh: None,
                bounds: None,
                vertex_count: 0,
                triangle_count: 0,
                forest_summary: None,
            });
        }
        let moved = state.refresh_residents([at(5)].into_iter());
        assert_eq!(moved.len(), 3);
        assert!(moved.contains(&Point::new(-1, -1)) && moved.contains(&Point::new(1, -1)));
        assert_eq!(state.dropped_stale_tasks(), 2);
        assert_eq!(state.ready.len(), 2);
        assert_eq!(state.ready[0].key.cell.x, 2);
        assert_eq!(state.ready[1].key.ring, LodRing::Ring3);
        assert_eq!(state.refresh_residents([].into_iter()).len(), 1);
    }

    #[test]
    fn terrain_cells_never_duplicate_standalone_landmarks() {
        let version = worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION;
        for seed in [42, 573114, 99173] {
            let mut features = worldgen::regional::WorldFeatures::for_version(version);
            features.megaprojects = true;
            let region =
                RegionalWorld::load_or_build_cached_features(seed, version, features).unwrap();
            let mut bridges = 0;
            for plan in region.megaprojects() {
                let p = plan.anchor;
                let c = Point::new(p.x.div_euclid(RING3_CELL_M), p.y.div_euclid(RING3_CELL_M));
                // Isolate the tile containing this anchor. An entire
                // 384m cell may also contain a downtown or settlement.
                let origin = p.chunk().origin();
                for edge in [c, Point::new(c.x + 1, c.y + 1)] {
                    let cell =
                        build_ring4_region_cpu(&region, origin, CHUNK_SIZE, 4, c, edge, false);
                    assert_eq!(cell.landmark_count, 0);
                    assert!(cell.landmarks.indices.is_empty());
                }
                bridges += usize::from(plan.cable_deck().is_some());
            }
            assert!(bridges > 0);
        }
    }

    #[test]
    fn distant_lod_bounds_inflight_tasks_and_drops_stale_epoch_results() {
        let pool = AsyncComputeTaskPool::get_or_init(crate::streaming::fallback_async_pool);
        let mut state = DistantLodState::default();
        for x in 0..12 {
            let key = DistantCellKey {
                ring: LodRing::Ring2,
                cell: Point::new(x, 0),
                border_mask: 0,
                request_epoch: 0,
            };
            let accepted = state.try_spawn_cell_future(
                key,
                pool.spawn(async move {
                    BuiltDistantCell {
                        key,
                        world_origin: key.world_origin(),
                        mesh: None,
                        building_mesh: None,
                        bounds: None,
                        vertex_count: 0,
                        triangle_count: 0,
                        forest_summary: None,
                    }
                }),
            );
            assert_eq!(
                accepted,
                x < crate::streaming::worker_queue_limit(MAX_INFLIGHT_LOD_TASKS) as i32
            );
        }
        assert_eq!(
            state.inflight_len(),
            crate::streaming::worker_queue_limit(MAX_INFLIGHT_LOD_TASKS)
        );

        // Stale epoch cancellation
        let mut app = App::new();
        let mut cmds = app.world_mut().commands();
        state.advance_epoch(&mut cmds, 1);
        assert_eq!(state.inflight_len(), 0);
        let stale_key = DistantCellKey {
            ring: LodRing::Ring3,
            cell: Point::new(1, 1),
            border_mask: 0,
            request_epoch: 0,
        };
        assert!(state.try_spawn_cell_future(
            stale_key,
            pool.spawn(async move {
                BuiltDistantCell {
                    key: stale_key,
                    world_origin: stale_key.world_origin(),
                    mesh: None,
                    building_mesh: None,
                    bounds: None,
                    vertex_count: 0,
                    triangle_count: 0,
                    forest_summary: None,
                }
            }),
        ));
        for _ in 0..300 {
            std::thread::sleep(Duration::from_millis(10));
            let committed = state.poll_completed(Instant::now());
            assert!(committed.is_empty());
            if state.dropped_stale_tasks() == 1 {
                break;
            }
        }
        assert_eq!(state.dropped_stale_tasks(), 1);
    }

    #[test]
    fn distant_lod_hysteresis_zero_flickers_on_10x_boundary_oscillation() {
        // Initial deterministic cell set matches `desired_ring_cells`.
        let start = Point::new(15, 0);
        let (anchor0, init_cells) = desired_ring_cells_with_hysteresis(start, None);
        assert_eq!(init_cells, desired_ring_cells(start));

        let mut state = DistantLodState::default();
        assert!(state.update_desired_with_hysteresis(start).is_empty());
        assert_eq!(state.anchor_c3(), Some(anchor0));

        // Seed synthetic spawned handles for all initial desired cells.
        let mut world = World::new();
        for (&(ring, cell), &border_mask) in &state.desired {
            let entity = world.spawn_empty().id();
            state.spawned.insert(
                (ring, cell),
                (
                    DistantCellKey {
                        ring,
                        cell,
                        border_mask,
                        request_epoch: 0,
                    },
                    entity,
                ),
            );
        }

        // 10x oscillations across chunk seams (`15 <-> 16`, `23 <-> 24`), Ring-2 seam (`95 <-> 96`),
        // and Ring-3 midpoint (`191 <-> 192`) trigger 0 anchor shifts and 0 evictions.
        let seams = [
            (15, 16),
            (CHUNK_SIZE - 1, CHUNK_SIZE),
            (RING2_CELL_M - 1, RING2_CELL_M),
            (RING3_CELL_M / 2 - 1, RING3_CELL_M / 2),
        ];
        for &(xa, xb) in &seams {
            for _ in 0..10 {
                let ev_a = state.update_desired_with_hysteresis(Point::new(xa, 0));
                assert!(ev_a.is_empty(), "evicted at x={xa}");
                assert_eq!(state.anchor_c3(), Some(anchor0));

                let ev_b = state.update_desired_with_hysteresis(Point::new(xb, 0));
                assert!(ev_b.is_empty(), "evicted at x={xb}");
                assert_eq!(state.anchor_c3(), Some(anchor0));
            }
        }

        // Coverage right at the hysteresis edge (`192 + 48 = 240 m`) still exceeds Ring 2 & Ring 3 radii.
        let edge_x = RING3_CELL_M / 2 + DISTANT_LOD_HYSTERESIS_M;
        assert_eq!(
            distant_lod_anchor(Point::new(edge_x, 0), Some(anchor0)),
            anchor0
        );
        let mut r2_max_x = i32::MIN;
        let mut r3_max_x = i32::MIN;
        for &(ring, cell, _) in &init_cells {
            let (_, bmax) = cell_world_bounds(ring, cell);
            match ring {
                LodRing::Ring2 => r2_max_x = r2_max_x.max(bmax.x),
                LodRing::Ring3 => r3_max_x = r3_max_x.max(bmax.x),
            }
        }
        assert!(r2_max_x - edge_x >= RING2_OUTER_RADIUS_M);
        assert!(r3_max_x - edge_x >= RING3_OUTER_RADIUS_M);

        // Stepping past `edge_x` (`241`) shifts anchor once to `(1, 0)`, then 10x oscillation
        // `240 <-> 241` triggers 0 further shifts and 0 evictions, while outer Ring-3 margin
        // retains the 1-cell trailing Ring-3 border without overlapping Ring 2.
        let shifted = state.update_desired_with_hysteresis(Point::new(edge_x + 1, 0));
        assert_eq!(state.anchor_c3(), Some(Point::new(1, 0)));
        assert!(!shifted.is_empty());
        for id in &shifted {
            state.spawned.remove(id);
        }
        assert!(
            state.should_retain_spawned_cell(LodRing::Ring3, Point::new(-8, 0)),
            "trailing Ring-3 cell within 1-cell hysteresis margin should be retained"
        );
        assert!(
            !state.should_retain_spawned_cell(LodRing::Ring3, Point::new(-9, 0)),
            "Ring-3 cell beyond 1-cell hysteresis margin should be evicted"
        );
        assert!(
            !state.should_retain_spawned_cell(LodRing::Ring2, Point::new(-8, 0)),
            "old Ring-2 cells transitioning into Ring-3 must not overlap Ring-3"
        );
        for _ in 0..10 {
            assert!(
                state
                    .update_desired_with_hysteresis(Point::new(edge_x, 0))
                    .is_empty()
            );
            assert_eq!(state.anchor_c3(), Some(Point::new(1, 0)));
            assert!(
                state
                    .update_desired_with_hysteresis(Point::new(edge_x + 1, 0))
                    .is_empty()
            );
            assert_eq!(state.anchor_c3(), Some(Point::new(1, 0)));
        }
    }

    #[test]
    fn ring3_and_ring4_emit_downtown_skyline_and_alpine_citadel_up_to_24km() {
        let mut features = worldgen::regional::WorldFeatures::for_version(
            worldgen::regional::PCG_V2_REGION_GENERATOR_VERSION,
        );
        features.geology_v3 = true;
        features.megaprojects = true;
        let region = RegionalWorld::with_features(
            42,
            worldgen::regional::PCG_V2_REGION_GENERATOR_VERSION,
            features,
        )
        .expect("geology_v3 regional world");

        // 1. Ring 3 at the Metro downtown core emits real HighRiseMassingProfile skyline geometry.
        let metro = region
            .atlas()
            .settlements()
            .iter()
            .find(|s| s.kind == worldgen::region::SettlementKind::Metro)
            .expect("metro settlement");
        let r3_metro_cell = Point::new(
            metro.center.x.div_euclid(RING3_CELL_M),
            metro.center.y.div_euclid(RING3_CELL_M),
        );
        let built_r3_metro = build_distant_cell_cpu(
            &region,
            DistantCellKey {
                ring: LodRing::Ring3,
                cell: r3_metro_cell,
                border_mask: 0,
                request_epoch: 0,
            },
            &[],
        );
        assert!(
            built_r3_metro.building_mesh.is_some(),
            "Ring 3 over Metro downtown core must emit merged skyline building massing"
        );

        // 2. Ring 4 covers 2.88–24 km around player without overlapping the inner Ring 3 cutout.
        let r4_cells = desired_ring4_cells(metro.center);
        assert!(
            !r4_cells.is_empty(),
            "Ring 4 must populate 1,536 m macro-horizon cells"
        );
        let max_r4_dist = r4_cells
            .iter()
            .map(|k| {
                let (bmin, bmax) = ring4_cell_world_bounds(k.cell);
                (bmin.x - metro.center.x)
                    .abs()
                    .max((bmax.x - metro.center.x).abs())
                    .max((bmin.y - metro.center.y).abs())
                    .max((bmax.y - metro.center.y).abs())
            })
            .max()
            .unwrap_or(0);
        assert!(
            max_r4_dist >= RING4_OUTER_RADIUS_M,
            "Ring 4 horizon reach {max_r4_dist} m must reach >= {RING4_OUTER_RADIUS_M} m"
        );
        // Batched GPU macro-sectors (`6,144 m` = `4×4` cells) keep draw calls compact (`<= 80`)
        // across the entire `48 km × 48 km` horizon!
        let r4_sectors = desired_ring4_sectors_for_anchor(distant_lod_anchor(metro.center, None));
        assert!(
            !r4_sectors.is_empty() && r4_sectors.len() <= 80,
            "Ring 4 GPU sector count must stay compact (<= 80), got {}",
            r4_sectors.len()
        );

        // 3. Ring 4 emits proportional Gothic Alpine Citadel drum/spire massing when outside Ring 3.
        let citadel = region.citadel().expect("geology_v3 citadel");
        let c4_citadel = Point::new(
            citadel.anchor.x.div_euclid(RING4_CELL_M),
            citadel.anchor.y.div_euclid(RING4_CELL_M),
        );
        let far_r3_min = Point::new(c4_citadel.x * 4 + 40, c4_citadel.y * 4 + 40);
        let far_r3_max = Point::new(far_r3_min.x + 16, far_r3_min.y + 16);
        let built_r4_citadel = build_ring4_cell_cpu(
            &region,
            Ring4CellKey {
                cell: c4_citadel,
                r3_min_c3: far_r3_min,
                r3_max_c3: far_r3_max,
                request_epoch: 0,
            },
        );
        assert!(
            built_r4_citadel.landmark_mesh.is_some() && built_r4_citadel.landmark_count >= 1,
            "Ring 4 over Alpine Citadel must emit proportional Gothic drum/spire landmark mesh"
        );
        let citadel_mesh = built_r4_citadel
            .landmark_mesh
            .as_ref()
            .expect("citadel landmark mesh");
        let Some(VertexAttributeValues::Float32x3(pos)) =
            citadel_mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("missing citadel landmark positions");
        };
        let max_y = pos.iter().map(|p| p[1]).fold(f32::NEG_INFINITY, f32::max);
        assert!(
            max_y >= citadel.base_elevation_m + 30.0,
            "Ring 4 Gothic Citadel Bell Spire must rise >= 30 m above base elevation (max_y={max_y}, base={})",
            citadel.base_elevation_m
        );
    }

    #[test]
    fn fast_traveled_keys_off_teleport_and_restore_never_fast_driving() {
        let start = Point::new(10, 10);
        // High-speed driving across 8 Ring-2 cells (> 768 m) with active visited trail & no camera_snap
        // must NOT trigger a full distant-LOD epoch purge.
        assert!(!is_distant_lod_teleport(
            Some(start),
            Point::new(18, 10),
            false,
            false,
            24
        ));
        // Save/restore epoch bump always triggers a clean reset.
        assert!(is_distant_lod_teleport(
            Some(start),
            Point::new(10, 10),
            true,
            false,
            24
        ));
        // `[M]` Atlas fast-travel clears visited (`<= 2`) and sets `camera_snap = true` -> resets cleanly.
        assert!(is_distant_lod_teleport(
            Some(start),
            Point::new(22, 10),
            false,
            true,
            1
        ));
        // Massive single-frame teleport (> 3 km) also triggers clean reset.
        assert!(is_distant_lod_teleport(
            Some(start),
            Point::new(60, 10),
            false,
            false,
            12
        ));
    }

    #[test]
    fn p15_packed_horizon_vertex_8b_layout_and_16km_zero_churn_arena_reuse() {
        assert_eq!(std::mem::size_of::<PackedHorizonVertex>(), 8);
        assert_eq!(std::mem::align_of::<PackedHorizonVertex>(), 4);

        // Verify exact border stitching + octahedral normal + biome/AO round-trip.
        let v_origin = PackedHorizonVertex::pack(
            Vec2::new(0.0, 0.0),
            RING3_CELL_M as f32,
            1_420.5,
            Vec3::Y,
            17,
            0.85,
            0.62,
        );
        let v_corner = PackedHorizonVertex::pack(
            Vec2::new(RING3_CELL_M as f32, RING3_CELL_M as f32),
            RING3_CELL_M as f32,
            -42.0,
            Vec3::new(0.35, 0.88, -0.32).normalize(),
            3,
            0.40,
            0.25,
        );
        let rt_origin = PackedHorizonVertex::from_le_bytes(v_origin.to_le_bytes());
        assert_eq!(rt_origin, v_origin);
        let p0 = rt_origin.unpack_position(RING3_CELL_M as f32);
        assert!(p0.x.abs() < 1e-4 && p0.z.abs() < 1e-4);
        assert!((p0.y - 1_420.5).abs() <= 0.11);
        assert!((rt_origin.unpack_normal().dot(Vec3::Y) - 1.0).abs() < 1e-4);
        assert_eq!(rt_origin.biome_id(), 17);
        assert!((rt_origin.ao_01() - 0.85).abs() < 0.03);

        let p1 = v_corner.unpack_position(RING3_CELL_M as f32);
        assert!((p1.x - RING3_CELL_M as f32).abs() < 1e-3);
        assert!((p1.z - RING3_CELL_M as f32).abs() < 1e-3);
        assert!((p1.y - (-42.0)).abs() <= 0.11);
        assert!(
            v_corner
                .unpack_normal()
                .dot(Vec3::new(0.35, 0.88, -0.32).normalize())
                > 0.98
        );

        // Pre-allocate 64-slot arena covering tiles out to 16.0 km and stream 160 tiles ->
        // 0 steady-state reallocations and deterministic slot ring reuse!
        let mut arena = PackedHorizonArena::new(64, HORIZON_SLOT_MAX_VERTICES);
        assert_eq!(arena.horizon_radius_m, PACKED_HORIZON_RADIUS_M);
        assert_eq!(
            arena.vertex_buffer_bytes(),
            64 * HORIZON_SLOT_MAX_VERTICES * 8
        );
        let initial_cap = arena.vertex_capacity();
        let heights = vec![125.0_f32; 81];
        let biomes = vec![3_u8; 81];

        for i in 0..160_i32 {
            let tile_id = HorizonArenaTileId {
                ring: if i < 96 { 3 } else { 4 },
                cell: Point::new(i % 16, i / 16),
            };
            let span = if tile_id.ring == 3 {
                RING3_CELL_M as f32
            } else {
                RING4_CELL_M as f32
            };
            let origin = Point::new(tile_id.cell.x * span as i32, tile_id.cell.y * span as i32);
            let slot =
                arena.pack_height_grid_into_slot(tile_id, origin, span, 8, &heights, &biomes);
            assert!(slot < 64);
            assert_eq!(arena.slot_vertices(slot).len(), 81);
        }

        assert_eq!(arena.vertex_capacity(), initial_cap);
        assert_eq!(arena.steady_state_allocations, 0);
        assert_eq!(arena.total_uploads, 160);
        assert_eq!(arena.occupied_slots(), 64);
        assert!(
            arena.slot_reuses >= 96,
            "expected >= 96 zero-churn ring slot reuses across 160 uploads, got {}",
            arena.slot_reuses
        );

        // Verify HorizonFrustumHiZCuller integrates cleanly with 16 km PackedHorizonArena.
        let mut culler = HorizonFrustumHiZCuller::from_camera_view(
            Vec3::new(0.0, 200.0, 0.0),
            Vec3::new(1.0, 0.0, 1.0).normalize(),
            Vec3::Y,
            60_f32.to_radians(),
            16.0 / 9.0,
            0.5,
            PACKED_HORIZON_RADIUS_M,
        );
        culler.rebuild_hiz_pyramid();
        let mut visible = Vec::new();
        let (vis_n, frus_n, _hiz_n) =
            arena.cull_visible_slots(&culler, Point::new(0, 0), &mut visible);
        assert!(
            vis_n > 0,
            "16 km arena must expose visible tiles in camera frustum"
        );
        assert!(
            vis_n + frus_n <= arena.occupied_slots(),
            "culled + visible counts must stay bounded by occupied slots"
        );

        // Verify live `evict_outside_radius` + `sync_to_shader_buffer` GPU ShaderBuffer round-trip.
        let mut buffers = Assets::<ShaderBuffer>::default();
        assert!(arena.is_gpu_dirty());
        arena.sync_to_shader_buffer(&mut buffers);
        assert!(!arena.is_gpu_dirty());
        assert_eq!(arena.gpu_sync_count, 1);
        let gpu_handle = arena
            .gpu_buffer_handle
            .as_ref()
            .expect("gpu_buffer_handle populated");
        let gpu_buf = buffers.get(gpu_handle).expect("ShaderBuffer asset present");
        let raw_len = match &gpu_buf.data {
            bevy::render::storage::ShaderBufferData::Initialized { data, .. } => data.len(),
            _ => 0,
        };
        assert_eq!(raw_len, arena.vertex_buffer_bytes());

        // Teleport far away -> evict_outside_radius clears stale distant tiles and re-marks GPU dirty.
        let evicted =
            arena.evict_outside_radius(Point::new(250_000, 250_000), PACKED_HORIZON_RADIUS_M);
        assert_eq!(evicted, 64);
        assert_eq!(arena.occupied_slots(), 0);
        assert!(arena.is_gpu_dirty());
        arena.sync_to_shader_buffer(&mut buffers);
        assert!(!arena.is_gpu_dirty());
        assert_eq!(arena.gpu_sync_count, 2);
    }

    #[test]
    fn ring2_roads_and_paving_clip_excluded_chunks_and_conform_to_terrain() {
        let mut features = worldgen::regional::WorldFeatures::for_version(
            worldgen::regional::PCG_V2_REGION_GENERATOR_VERSION,
        );
        features.geology_v3 = true;
        features.non_grid_towns = true;
        let region = RegionalWorld::with_features(
            42,
            worldgen::regional::PCG_V2_REGION_GENERATOR_VERSION,
            features,
        )
        .expect("v400 non-grid regional world");

        let center = region.spawn();
        let cell = Point::new(
            center.x.div_euclid(RING2_CELL_M),
            center.y.div_euclid(RING2_CELL_M),
        );
        let cell_origin = Point::new(cell.x * RING2_CELL_M, cell.y * RING2_CELL_M);
        let cell_end = Point::new(cell_origin.x + RING2_CELL_M, cell_origin.y + RING2_CELL_M);
        let excluded_chunk = center.chunk();
        let mut excluded_set = FxHashSet::default();
        excluded_set.insert(excluded_chunk);

        let sample_y = |lx: f32, lz: f32| -> f32 {
            // Steep synthetic coastal hill slope (12 m rise across cell) to catch any flat cantilevered slab!
            10.0 + 0.125 * lx + 0.08 * lz
        };
        let mut batch = Batch::default();
        emit_ring2_urban_paving(
            &mut batch,
            &region,
            cell_origin,
            cell_end,
            &excluded_set,
            &sample_y,
        );
        emit_ring2_roads(
            &mut batch,
            &region,
            cell_origin,
            RING2_CELL_M,
            &excluded_set,
            &sample_y,
        );
        emit_ring2_non_grid_roads(
            &mut batch,
            &region,
            cell_origin,
            cell_end,
            &excluded_set,
            &sample_y,
        );

        let ex_min = excluded_chunk.origin();
        let ex_max = Point::new(ex_min.x + CHUNK_SIZE, ex_min.y + CHUNK_SIZE);
        for pos in &batch.positions {
            let wx = cell_origin.x as f32 + pos[0] + 0.5;
            let wz = cell_origin.y as f32 + pos[2] + 0.5;
            // Zero Ring-2 road/paving vertices may protrude into an excluded Ring-1 chunk!
            assert!(
                !(wx >= ex_min.x as f32
                    && wx < ex_max.x as f32
                    && wz >= ex_min.y as f32
                    && wz < ex_max.y as f32),
                "Ring-2 road/paving vertex ({wx:.1}, {:.2}, {wz:.1}) intruded into excluded Ring-1 chunk {excluded_chunk:?}",
                pos[1]
            );
            // Every Ring-2 road/paving vertex must hug the local hill surface tightly (no floating sky slabs!).
            let expected_y = sample_y(pos[0], pos[2]);
            let dy = (pos[1] - expected_y).abs();
            assert!(
                dy <= 0.35,
                "Ring-2 road/paving vertex at ({:.1}, {:.1}) floated by {dy:.2} m above terrain (y={:.2}, ground={expected_y:.2})",
                pos[0],
                pos[2],
                pos[1]
            );
        }
    }

    #[test]
    fn ring2_and_ring3_woodland_emit_chlorophyll_forest_aggregates_and_update_telemetry() {
        let mut features = worldgen::regional::WorldFeatures::for_version(
            worldgen::regional::PCG_V2_REGION_GENERATOR_VERSION,
        );
        features.geology_v3 = true;
        let region = RegionalWorld::with_features(
            42,
            worldgen::regional::PCG_V2_REGION_GENERATOR_VERSION,
            features,
        )
        .expect("geology_v3 regional world");

        // Locate a genuinely forested Ring-2 cell and Ring-3 cell near the geology_v3 ConiferForest biome.
        let atlas = region.atlas();
        let forest_anchor = worldgen::region::geology::find_showcase_site(
            42,
            worldgen::region::geology::GeologyShowcaseKind::ConiferForest,
        );
        let mut woodland_r2_cell: Option<Point> = None;
        'find_r2: for dz in -8..=8_i32 {
            for dx in -8..=8_i32 {
                let cell = Point::new(
                    forest_anchor.x.div_euclid(RING2_CELL_M) + dx,
                    forest_anchor.y.div_euclid(RING2_CELL_M) + dz,
                );
                let origin = Point::new(cell.x * RING2_CELL_M, cell.y * RING2_CELL_M);
                let mut woodland_hits = 0usize;
                for gz in 0..4 {
                    for gx in 0..4 {
                        let p = Point::new(origin.x + gx * 24 + 12, origin.y + gz * 24 + 12);
                        if atlas.sample(p).is_some_and(|s| {
                            !s.water
                                && s.road.is_none()
                                && (s.land_use == LandUse::Woodland || s.terrain == Terrain::Forest)
                        }) {
                            woodland_hits += 1;
                        }
                    }
                }
                if woodland_hits >= 10 {
                    woodland_r2_cell = Some(cell);
                    break 'find_r2;
                }
            }
        }
        let r2_cell = woodland_r2_cell.expect("woodland Ring-2 cell in seed 42 geology_v3");
        let r3_cell = Point::new(r2_cell.x.div_euclid(4), r2_cell.y.div_euclid(4));

        // Exclude one corner Ring-1 chunk inside the Ring-2 cell to verify zero intrusion into Ring-1.
        let r2_origin = Point::new(r2_cell.x * RING2_CELL_M, r2_cell.y * RING2_CELL_M);
        let excluded_chunk = Point::new(r2_origin.x + 12, r2_origin.y + 12).chunk();
        let built_r2 = build_distant_cell_cpu_with_options(
            &region,
            DistantCellKey {
                ring: LodRing::Ring2,
                cell: r2_cell,
                border_mask: 0,
                request_epoch: 0,
            },
            &[excluded_chunk],
            Season::Autumn,
            ForestProxyQualityTier::VoxelCluster3D,
        );
        let r2_summary = built_r2
            .forest_summary
            .expect("Ring-2 woodland cell must emit level-0 forest voxel aggregates");
        assert_eq!(r2_summary.mip_level, 0);
        assert!(r2_summary.occupied_nodes > 0);
        assert!(r2_summary.represented_trees > 0);
        assert!(r2_summary.vertex_count > 0 && r2_summary.index_count > 0);
        assert!(r2_summary.vram_bytes > 0);

        // Verify direct Ring-2 forest batch respects excluded Ring-1 chunk boundaries cleanly.
        let mut excluded_set = FxHashSet::default();
        excluded_set.insert(excluded_chunk);
        let direct_tile = ForestVoxelAggregateTile::from_region(
            &region,
            r2_origin,
            RING2_CELL_M,
            Season::Autumn,
            &excluded_set,
            &[],
            &|_, _| 120.0,
        );
        let mut direct_batch = Batch::default();
        let _ = emit_forest_voxel_aggregate_into_batch(
            &mut direct_batch,
            &direct_tile,
            0,
            ForestProxyQualityTier::VoxelCluster3D,
        );
        let ex_min = excluded_chunk.origin();
        let ex_max = Point::new(ex_min.x + CHUNK_SIZE, ex_min.y + CHUNK_SIZE);
        for p in &direct_batch.positions {
            let wx = r2_origin.x as f32 + p[0] + 0.5;
            let wz = r2_origin.y as f32 + p[2] + 0.5;
            assert!(
                !(wx >= ex_min.x as f32
                    && wx < ex_max.x as f32
                    && wz >= ex_min.y as f32
                    && wz < ex_max.y as f32),
                "Ring-2 forest aggregate vertex ({wx:.1}, {wz:.1}) intruded into excluded Ring-1 chunk {excluded_chunk:?}"
            );
        }

        // Build Ring-3 woodland cell (mip level 1, 8x8 hierarchical forest aggregates).
        let built_r3 = build_distant_cell_cpu_with_options(
            &region,
            DistantCellKey {
                ring: LodRing::Ring3,
                cell: r3_cell,
                border_mask: 0,
                request_epoch: 0,
            },
            &[],
            Season::Summer,
            ForestProxyQualityTier::VoxelCluster3D,
        );
        let r3_summary = built_r3
            .forest_summary
            .expect("Ring-3 woodland cell must emit level-1 forest voxel aggregates");
        assert_eq!(r3_summary.mip_level, 1);
        assert!(r3_summary.occupied_nodes > 0);
        assert!(r3_summary.represented_trees > 0);
        assert!(r3_summary.vertex_count > 0 && r3_summary.index_count > 0);
        assert!(r3_summary.vram_bytes > 0);

        // Verify live DistantLodState telemetry updates cleanly on commit, eviction, and epoch reset.
        let mut state = DistantLodState::default();
        state.record_committed_cell_forest(&built_r2);
        state.record_committed_cell_forest(&built_r3);
        let t_live = state.forest_telemetry();
        assert_eq!(t_live.resident_tiles, 2);
        assert_eq!(t_live.ring2_resident_tiles, 1);
        assert_eq!(t_live.ring3_resident_tiles, 1);
        assert_eq!(
            t_live.represented_trees_total,
            u64::from(r2_summary.represented_trees) + u64::from(r3_summary.represented_trees)
        );
        assert_eq!(
            t_live.vram_bytes,
            r2_summary.vram_bytes + r3_summary.vram_bytes
        );
        assert!(t_live.area_km2_covered > 0.15);
        assert_eq!(
            t_live.draw_calls_saved_estimate,
            t_live.represented_trees_total - 2
        );

        state.evict_cell_forest(LodRing::Ring2, r2_cell);
        let t_after_evict = state.forest_telemetry();
        assert_eq!(t_after_evict.resident_tiles, 1);
        assert_eq!(t_after_evict.evicted_tiles_total, 1);
        assert_eq!(
            t_after_evict.represented_trees_total,
            u64::from(r3_summary.represented_trees)
        );

        let mut app = App::new();
        let mut cmds = app.world_mut().commands();
        state.advance_epoch(&mut cmds, 1);
        let t_reset = state.forest_telemetry();
        assert_eq!(t_reset.resident_tiles, 0);
        assert_eq!(t_reset.vram_bytes, 0);
        assert_eq!(t_reset.evicted_tiles_total, 2);
    }
}
