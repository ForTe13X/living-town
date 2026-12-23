use std::f32::consts::{PI, TAU};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::ktx2_codec::{decode_ktx2_bytes_to_rgba8, encode_procedural_pbr_triplet_ktx2};
use crate::material_ontology::{AcousticClass, PhysicalMaterialSpec, lookup_material_spec};

/// 8-byte magic framing header for supercompressed procedural synthesis cache bundles.
pub const SLSYNTH_MAGIC: [u8; 8] = *b"SLSYNTH1";
pub const SLSYNTH_FORMAT_VERSION: u32 = 1;
pub const SLSYNTH_HEADER_LEN: usize = 64;
pub const SLSYNTH_TRAILER_LEN: usize = 32;
pub const SLSYNTH_FLAG_ZLIB_DEFLATE: u32 = 1 << 0;
pub const SLSYNTH_FLAG_BYTE_PLANE_SHUFFLE: u32 = 1 << 1;

pub const SYNTH_CACHE_SUBDIR: &str = "synth_assets_v1";
pub const DEFAULT_RUNTIME_CACHE_DIR: &str = "local/cache";
pub const MIN_REQUIRED_REDUCTION_PCT: f64 = 45.0;

/// Parametric procedural architectural/interior fixture geometry archetype.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FixtureArchetype {
    FlutedColumnPedestal,
    ArchedMullionCasement,
    SlattedJoineryBench,
    TurnedStonewareVessel,
}

impl FixtureArchetype {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FlutedColumnPedestal => "fluted_column_pedestal",
            Self::ArchedMullionCasement => "arched_mullion_casement",
            Self::SlattedJoineryBench => "slatted_joinery_bench",
            Self::TurnedStonewareVessel => "turned_stoneware_vessel",
        }
    }
}

/// Deterministic recipe parameter tuple hashed into `BLAKE3(recipe_id, version, params)`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SynthRecipeParams {
    pub archetype: FixtureArchetype,
    pub material_family: String,
    pub dimensions_m: [f32; 3],
    pub radial_segments: u32,
    pub axial_rings: u32,
    pub feature_count: u32,
    pub bevel_m: f32,
    pub tex_size: u32,
    pub seed: u64,
}

#[inline]
fn canon_f32_bytes(v: f32) -> [u8; 4] {
    let norm = if v == 0.0 { 0.0f32 } else { v };
    norm.to_le_bytes()
}

/// Compute deterministic domain-separated `BLAKE3(recipe_id, version, params)` content address.
pub fn compute_synth_cache_key(
    recipe_id: &str,
    version: u32,
    params: &SynthRecipeParams,
) -> blake3::Hash {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"SurvivalLab::SynthAssetsV1\0");
    hasher.update(&(recipe_id.len() as u64).to_le_bytes());
    hasher.update(recipe_id.as_bytes());
    hasher.update(&version.to_le_bytes());
    let arch_tag = params.archetype.as_str();
    hasher.update(&(arch_tag.len() as u32).to_le_bytes());
    hasher.update(arch_tag.as_bytes());
    hasher.update(&(params.material_family.len() as u32).to_le_bytes());
    hasher.update(params.material_family.as_bytes());
    for d in params.dimensions_m {
        hasher.update(&canon_f32_bytes(d));
    }
    hasher.update(&params.radial_segments.to_le_bytes());
    hasher.update(&params.axial_rings.to_le_bytes());
    hasher.update(&params.feature_count.to_le_bytes());
    hasher.update(&canon_f32_bytes(params.bevel_m));
    hasher.update(&params.tex_size.to_le_bytes());
    hasher.update(&params.seed.to_le_bytes());
    hasher.finalize()
}

/// Uncompressed `f32` procedural fixture mesh (`POSITION f32x3 + NORMAL f32x3 + UV0 f32x2 + u32 indices`).
#[derive(Debug, Clone)]
pub struct RawParametricMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uv0: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

impl RawParametricMesh {
    pub fn vertex_count(&self) -> usize {
        self.positions.len()
    }

    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// Raw uncompressed `f32` attribute + `u32` index buffer byte footprint (`32 * V + 4 * I`).
    pub fn raw_f32_byte_len(&self) -> usize {
        self.positions.len() * 12
            + self.normals.len() * 12
            + self.uv0.len() * 8
            + self.indices.len() * 4
    }
}

/// Encode a unit 3D normal vector into `SNORM16` octahedral coordinates (`[-32767, 32767]^2`).
pub fn encode_octahedral_snorm16(n: [f32; 3]) -> [i16; 2] {
    let l1 = (n[0].abs() + n[1].abs() + n[2].abs()).max(1e-8);
    let mut ox = n[0] / l1;
    let mut oy = n[1] / l1;
    if n[2] < 0.0 {
        let fx = (1.0 - oy.abs()) * if ox >= 0.0 { 1.0 } else { -1.0 };
        let fy = (1.0 - ox.abs()) * if oy >= 0.0 { 1.0 } else { -1.0 };
        ox = fx;
        oy = fy;
    }
    let qx = (ox.clamp(-1.0, 1.0) * 32767.0).round() as i16;
    let qy = (oy.clamp(-1.0, 1.0) * 32767.0).round() as i16;
    [qx, qy]
}

/// Decode `SNORM16` octahedral coordinates back into a unit 3D normal vector.
pub fn decode_octahedral_snorm16(q: [i16; 2]) -> [f32; 3] {
    let ex = (q[0] as f32 / 32767.0).clamp(-1.0, 1.0);
    let ey = (q[1] as f32 / 32767.0).clamp(-1.0, 1.0);
    let nz = 1.0 - ex.abs() - ey.abs();
    let (nx, ny) = if nz < 0.0 {
        (
            (1.0 - ey.abs()) * if ex >= 0.0 { 1.0 } else { -1.0 },
            (1.0 - ex.abs()) * if ey >= 0.0 { 1.0 } else { -1.0 },
        )
    } else {
        (ex, ey)
    };
    let len = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-8);
    [nx / len, ny / len, nz / len]
}

/// `KHR_mesh_quantization`-style 16-bit normalized parametric fixture geometry buffer:
/// - `positions_snorm16`: `i16x3` (`SHORT` normalized around AABB `pos_center` / `pos_half_extent`)
/// - `normals_oct_snorm16`: `i16x2` (`SHORT` normalized octahedral unit normal)
/// - `uv0_unorm16`: `u16x2` (`UNSIGNED_SHORT` normalized over `[uv_min, uv_min + uv_extent]`)
/// - `indices_u16`: `u16` triangle index buffer (`<= 65,535` vertices)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuantizedMeshBuffer {
    pub pos_center: [f32; 3],
    pub pos_half_extent: [f32; 3],
    pub uv_min: [f32; 2],
    pub uv_extent: [f32; 2],
    pub positions_snorm16: Vec<[i16; 3]>,
    pub normals_oct_snorm16: Vec<[i16; 2]>,
    pub uv0_unorm16: Vec<[u16; 2]>,
    pub indices_u16: Vec<u16>,
}

const QMESH_MAGIC: [u8; 8] = *b"SLQMESH1";

impl QuantizedMeshBuffer {
    pub fn from_raw_mesh(raw: &RawParametricMesh) -> Result<Self, String> {
        let vcount = raw.positions.len();
        if vcount == 0 {
            return Err("cannot quantize empty mesh".into());
        }
        if vcount > u16::MAX as usize {
            return Err(format!(
                "parametric fixture vertex count {vcount} exceeds u16 index budget"
            ));
        }
        if raw.normals.len() != vcount || raw.uv0.len() != vcount {
            return Err("raw mesh attribute length mismatch".into());
        }

        let mut pmin = [f32::INFINITY; 3];
        let mut pmax = [f32::NEG_INFINITY; 3];
        for p in &raw.positions {
            for k in 0..3 {
                pmin[k] = pmin[k].min(p[k]);
                pmax[k] = pmax[k].max(p[k]);
            }
        }
        let pos_center = [
            0.5 * (pmin[0] + pmax[0]),
            0.5 * (pmin[1] + pmax[1]),
            0.5 * (pmin[2] + pmax[2]),
        ];
        let pos_half_extent = [
            (0.5 * (pmax[0] - pmin[0])).max(1e-5),
            (0.5 * (pmax[1] - pmin[1])).max(1e-5),
            (0.5 * (pmax[2] - pmin[2])).max(1e-5),
        ];

        let mut umin = [f32::INFINITY; 2];
        let mut umax = [f32::NEG_INFINITY; 2];
        for uv in &raw.uv0 {
            for k in 0..2 {
                umin[k] = umin[k].min(uv[k]);
                umax[k] = umax[k].max(uv[k]);
            }
        }
        let uv_min = umin;
        let uv_extent = [(umax[0] - umin[0]).max(1e-5), (umax[1] - umin[1]).max(1e-5)];

        let mut positions_snorm16 = Vec::with_capacity(vcount);
        for p in &raw.positions {
            let qx = (((p[0] - pos_center[0]) / pos_half_extent[0]).clamp(-1.0, 1.0) * 32767.0)
                .round() as i16;
            let qy = (((p[1] - pos_center[1]) / pos_half_extent[1]).clamp(-1.0, 1.0) * 32767.0)
                .round() as i16;
            let qz = (((p[2] - pos_center[2]) / pos_half_extent[2]).clamp(-1.0, 1.0) * 32767.0)
                .round() as i16;
            positions_snorm16.push([qx, qy, qz]);
        }

        let normals_oct_snorm16: Vec<[i16; 2]> = raw
            .normals
            .iter()
            .map(|&n| encode_octahedral_snorm16(n))
            .collect();

        let mut uv0_unorm16 = Vec::with_capacity(vcount);
        for uv in &raw.uv0 {
            let qu =
                (((uv[0] - uv_min[0]) / uv_extent[0]).clamp(0.0, 1.0) * 65535.0).round() as u16;
            let qv =
                (((uv[1] - uv_min[1]) / uv_extent[1]).clamp(0.0, 1.0) * 65535.0).round() as u16;
            uv0_unorm16.push([qu, qv]);
        }

        let mut indices_u16 = Vec::with_capacity(raw.indices.len());
        for &idx in &raw.indices {
            if idx as usize >= vcount {
                return Err(format!("triangle index {idx} >= vertex count {vcount}"));
            }
            indices_u16.push(idx as u16);
        }

        Ok(Self {
            pos_center,
            pos_half_extent,
            uv_min,
            uv_extent,
            positions_snorm16,
            normals_oct_snorm16,
            uv0_unorm16,
            indices_u16,
        })
    }

    pub fn dequantize(&self) -> RawParametricMesh {
        let vcount = self.positions_snorm16.len();
        let mut positions = Vec::with_capacity(vcount);
        for q in &self.positions_snorm16 {
            positions.push([
                self.pos_center[0] + (q[0] as f32 / 32767.0).max(-1.0) * self.pos_half_extent[0],
                self.pos_center[1] + (q[1] as f32 / 32767.0).max(-1.0) * self.pos_half_extent[1],
                self.pos_center[2] + (q[2] as f32 / 32767.0).max(-1.0) * self.pos_half_extent[2],
            ]);
        }
        let normals = self
            .normals_oct_snorm16
            .iter()
            .map(|&q| decode_octahedral_snorm16(q))
            .collect();
        let uv0 = self
            .uv0_unorm16
            .iter()
            .map(|q| {
                [
                    self.uv_min[0] + (q[0] as f32 / 65535.0) * self.uv_extent[0],
                    self.uv_min[1] + (q[1] as f32 / 65535.0) * self.uv_extent[1],
                ]
            })
            .collect();
        let indices = self.indices_u16.iter().map(|&i| i as u32).collect();
        RawParametricMesh {
            positions,
            normals,
            uv0,
            indices,
        }
    }

    /// Packed 16-bit binary representation (`56`-byte header + `14 * V + 2 * I` bytes).
    pub fn to_binary_bytes(&self) -> Vec<u8> {
        let vcount = self.positions_snorm16.len();
        let icount = self.indices_u16.len();
        let total = 56 + vcount * 14 + icount * 2;
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(&QMESH_MAGIC);
        out.extend_from_slice(&(vcount as u32).to_le_bytes());
        out.extend_from_slice(&(icount as u32).to_le_bytes());
        for f in self.pos_center {
            out.extend_from_slice(&canon_f32_bytes(f));
        }
        for f in self.pos_half_extent {
            out.extend_from_slice(&canon_f32_bytes(f));
        }
        for f in self.uv_min {
            out.extend_from_slice(&canon_f32_bytes(f));
        }
        for f in self.uv_extent {
            out.extend_from_slice(&canon_f32_bytes(f));
        }
        for p in &self.positions_snorm16 {
            for c in p {
                out.extend_from_slice(&c.to_le_bytes());
            }
        }
        for n in &self.normals_oct_snorm16 {
            for c in n {
                out.extend_from_slice(&c.to_le_bytes());
            }
        }
        for uv in &self.uv0_unorm16 {
            for c in uv {
                out.extend_from_slice(&c.to_le_bytes());
            }
        }
        for &idx in &self.indices_u16 {
            out.extend_from_slice(&idx.to_le_bytes());
        }
        out
    }

    pub fn from_binary_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 56 || bytes[0..8] != QMESH_MAGIC {
            return Err("invalid SLQMESH1 binary header".into());
        }
        let read_u32_at = |off: usize| -> Result<u32, String> {
            let arr: [u8; 4] = bytes[off..off + 4]
                .try_into()
                .map_err(|_| "u32 slice".to_string())?;
            Ok(u32::from_le_bytes(arr))
        };
        let read_f32_at = |off: usize| -> Result<f32, String> {
            let arr: [u8; 4] = bytes[off..off + 4]
                .try_into()
                .map_err(|_| "f32 slice".to_string())?;
            Ok(f32::from_le_bytes(arr))
        };
        let read_i16_at = |off: usize| -> i16 { i16::from_le_bytes([bytes[off], bytes[off + 1]]) };
        let read_u16_at = |off: usize| -> u16 { u16::from_le_bytes([bytes[off], bytes[off + 1]]) };

        let vcount = read_u32_at(8)? as usize;
        let icount = read_u32_at(12)? as usize;
        let expected = 56usize
            .checked_add(vcount.saturating_mul(14))
            .and_then(|n| n.checked_add(icount.saturating_mul(2)))
            .ok_or_else(|| "quantized mesh size overflow".to_string())?;
        if bytes.len() != expected {
            return Err(format!(
                "SLQMESH1 byte length {} != expected {expected}",
                bytes.len()
            ));
        }

        let pos_center = [read_f32_at(16)?, read_f32_at(20)?, read_f32_at(24)?];
        let pos_half_extent = [read_f32_at(28)?, read_f32_at(32)?, read_f32_at(36)?];
        let uv_min = [read_f32_at(40)?, read_f32_at(44)?];
        let uv_extent = [read_f32_at(48)?, read_f32_at(52)?];

        let mut cur = 56usize;
        let mut positions_snorm16 = Vec::with_capacity(vcount);
        for _ in 0..vcount {
            positions_snorm16.push([read_i16_at(cur), read_i16_at(cur + 2), read_i16_at(cur + 4)]);
            cur += 6;
        }
        let mut normals_oct_snorm16 = Vec::with_capacity(vcount);
        for _ in 0..vcount {
            normals_oct_snorm16.push([read_i16_at(cur), read_i16_at(cur + 2)]);
            cur += 4;
        }
        let mut uv0_unorm16 = Vec::with_capacity(vcount);
        for _ in 0..vcount {
            uv0_unorm16.push([read_u16_at(cur), read_u16_at(cur + 2)]);
            cur += 4;
        }
        let mut indices_u16 = Vec::with_capacity(icount);
        for _ in 0..icount {
            indices_u16.push(read_u16_at(cur));
            cur += 2;
        }

        Ok(Self {
            pos_center,
            pos_half_extent,
            uv_min,
            uv_extent,
            positions_snorm16,
            normals_oct_snorm16,
            uv0_unorm16,
            indices_u16,
        })
    }
}

/// Bijective lossless byte-plane transpose grouping identical byte offsets across `stride`-byte records.
pub fn shuffle_byte_planes(data: &[u8], stride: usize) -> Vec<u8> {
    if stride <= 1 || data.len() < stride {
        return data.to_vec();
    }
    let n_full = data.len() / stride;
    let mut out = Vec::with_capacity(data.len());
    for plane in 0..stride {
        for elem in 0..n_full {
            out.push(data[elem * stride + plane]);
        }
    }
    out.extend_from_slice(&data[n_full * stride..]);
    out
}

/// Exact inverse of `shuffle_byte_planes`.
pub fn unshuffle_byte_planes(shuffled: &[u8], stride: usize) -> Vec<u8> {
    if stride <= 1 || shuffled.len() < stride {
        return shuffled.to_vec();
    }
    let n_full = shuffled.len() / stride;
    let mut out = vec![0u8; shuffled.len()];
    for plane in 0..stride {
        let base = plane * n_full;
        for elem in 0..n_full {
            out[elem * stride + plane] = shuffled[base + elem];
        }
    }
    let tail = n_full * stride;
    out[tail..].copy_from_slice(&shuffled[tail..]);
    out
}

// --- Parametric Procedural Fixture Mesh Generators ---

type BoxFaceFrame = ([f32; 3], [f32; 3], [f32; 3], [f32; 3]);

fn append_box_part(
    mesh: &mut RawParametricMesh,
    min: [f32; 3],
    max: [f32; 3],
    subdiv_u: u32,
    subdiv_v: u32,
    uv_scale: f32,
) {
    let su = subdiv_u.max(1);
    let sv = subdiv_v.max(1);
    // 6 outward faces with crisp hard normals and non-degenerate UV0
    let faces: [BoxFaceFrame; 6] = [
        // +Z front
        (
            [0.0, 0.0, 1.0],
            [min[0], min[1], max[2]],
            [max[0] - min[0], 0.0, 0.0],
            [0.0, max[1] - min[1], 0.0],
        ),
        // -Z back
        (
            [0.0, 0.0, -1.0],
            [max[0], min[1], min[2]],
            [min[0] - max[0], 0.0, 0.0],
            [0.0, max[1] - min[1], 0.0],
        ),
        // +X right
        (
            [1.0, 0.0, 0.0],
            [max[0], min[1], max[2]],
            [0.0, 0.0, min[2] - max[2]],
            [0.0, max[1] - min[1], 0.0],
        ),
        // -X left
        (
            [-1.0, 0.0, 0.0],
            [min[0], min[1], min[2]],
            [0.0, 0.0, max[2] - min[2]],
            [0.0, max[1] - min[1], 0.0],
        ),
        // +Y top
        (
            [0.0, 1.0, 0.0],
            [min[0], max[1], max[2]],
            [max[0] - min[0], 0.0, 0.0],
            [0.0, 0.0, min[2] - max[2]],
        ),
        // -Y bottom
        (
            [0.0, -1.0, 0.0],
            [min[0], min[1], min[2]],
            [max[0] - min[0], 0.0, 0.0],
            [0.0, 0.0, max[2] - min[2]],
        ),
    ];

    for (n, origin, du, dv) in faces {
        let u_len = (du[0] * du[0] + du[1] * du[1] + du[2] * du[2]).sqrt();
        let v_len = (dv[0] * dv[0] + dv[1] * dv[1] + dv[2] * dv[2]).sqrt();
        let base_v = mesh.positions.len() as u32;
        for j in 0..=sv {
            let tv = j as f32 / sv as f32;
            for i in 0..=su {
                let tu = i as f32 / su as f32;
                mesh.positions.push([
                    origin[0] + du[0] * tu + dv[0] * tv,
                    origin[1] + du[1] * tu + dv[1] * tv,
                    origin[2] + du[2] * tu + dv[2] * tv,
                ]);
                mesh.normals.push(n);
                mesh.uv0
                    .push([tu * u_len * uv_scale, tv * v_len * uv_scale]);
            }
        }
        let row_stride = su + 1;
        for j in 0..sv {
            for i in 0..su {
                let a = base_v + j * row_stride + i;
                let b = a + 1;
                let c = a + row_stride;
                let d = c + 1;
                mesh.indices.extend_from_slice(&[a, b, d, a, d, c]);
            }
        }
    }
}

fn append_revolved_profile(
    mesh: &mut RawParametricMesh,
    radial_segments: u32,
    profile_yr: &[(f32, f32)],
    flute_count: u32,
    flute_depth_m: f32,
    flute_y_range: (f32, f32),
    uv_scale: f32,
) {
    let segs = radial_segments.max(8);
    let rings = profile_yr.len();
    if rings < 2 {
        return;
    }
    let base_v = mesh.positions.len() as u32;
    let mut arc_v = Vec::with_capacity(rings);
    let mut acc = 0.0f32;
    arc_v.push(0.0);
    for r in 1..rings {
        let dy = profile_yr[r].0 - profile_yr[r - 1].0;
        let dr = profile_yr[r].1 - profile_yr[r - 1].1;
        acc += (dy * dy + dr * dr).sqrt();
        arc_v.push(acc);
    }

    for (ri, &(y, base_r)) in profile_yr.iter().enumerate() {
        let prev = profile_yr[ri.saturating_sub(1)];
        let next = profile_yr[(ri + 1).min(rings - 1)];
        let dy_tangent = (next.0 - prev.0).max(1e-5);
        let dr_tangent = next.1 - prev.1;
        let in_flute = y >= flute_y_range.0 && y <= flute_y_range.1 && flute_count > 0;
        let flute_env = if in_flute {
            let span = (flute_y_range.1 - flute_y_range.0).max(1e-4);
            let t = ((y - flute_y_range.0) / span).clamp(0.0, 1.0);
            (PI * t).sin()
        } else {
            0.0
        };

        for si in 0..=segs {
            let u_frac = si as f32 / segs as f32;
            let theta = u_frac * TAU;
            let (sin_t, cos_t) = theta.sin_cos();
            let flute_wave = if flute_env > 0.0 {
                (flute_count as f32 * theta).cos().max(0.0)
            } else {
                0.0
            };
            let r = (base_r - flute_depth_m * flute_env * flute_wave).max(0.005);
            let dtheta_dr = if flute_env > 0.0 && (flute_count as f32 * theta).cos() > 0.0 {
                flute_depth_m
                    * flute_env
                    * (flute_count as f32)
                    * (flute_count as f32 * theta).sin()
            } else {
                0.0
            };

            let px = r * cos_t;
            let pz = r * sin_t;

            // Outward normal from profile slope + circumferential flute derivative
            let nr = dy_tangent;
            let ny = -dr_tangent;
            let nt = -dtheta_dr / r.max(0.02);
            let nx = nr * cos_t - nt * sin_t;
            let nz = nr * sin_t + nt * cos_t;
            let nlen = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-6);

            mesh.positions.push([px, y, pz]);
            mesh.normals.push([nx / nlen, ny / nlen, nz / nlen]);
            mesh.uv0.push([
                u_frac * TAU * base_r.max(0.08) * uv_scale,
                arc_v[ri] * uv_scale,
            ]);
        }
    }

    let stride = segs + 1;
    for ri in 0..(rings as u32 - 1) {
        for si in 0..segs {
            let a = base_v + ri * stride + si;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            mesh.indices.extend_from_slice(&[a, c, d, a, d, b]);
        }
    }
}

/// Synthesize a deterministic high-detail parametric 3D architectural/prop fixture mesh.
pub fn synthesize_parametric_fixture(params: &SynthRecipeParams) -> RawParametricMesh {
    let mut mesh = RawParametricMesh {
        positions: Vec::new(),
        normals: Vec::new(),
        uv0: Vec::new(),
        indices: Vec::new(),
    };
    let [w, h, d] = [
        params.dimensions_m[0].max(0.15),
        params.dimensions_m[1].max(0.20),
        params.dimensions_m[2].max(0.15),
    ];
    let rad_segs = params.radial_segments.clamp(24, 96);
    let rings = params.axial_rings.clamp(20, 80);
    let feat = params.feature_count.clamp(4, 32);
    let bevel = params.bevel_m.clamp(0.004, 0.08);

    match params.archetype {
        FixtureArchetype::FlutedColumnPedestal => {
            // Plinth base + torus moulding + fluted shaft + capital abacus
            let plinth_h = h * 0.12;
            let cap_h = h * 0.10;
            append_box_part(
                &mut mesh,
                [-0.5 * w, 0.0, -0.5 * d],
                [0.5 * w, plinth_h, 0.5 * d],
                4,
                2,
                1.6,
            );
            append_box_part(
                &mut mesh,
                [-0.52 * w, h - cap_h, -0.52 * d],
                [0.52 * w, h, 0.52 * d],
                4,
                2,
                1.6,
            );
            let shaft_y0 = plinth_h;
            let shaft_y1 = h - cap_h;
            let r_base = 0.40 * w.min(d);
            let mut profile = Vec::with_capacity(rings as usize + 1);
            for i in 0..=rings {
                let t = i as f32 / rings as f32;
                let y = shaft_y0 + (shaft_y1 - shaft_y0) * t;
                // Classical entasis + base torus + necking astragal
                let torus = if t < 0.08 {
                    bevel * (PI * (t / 0.08)).sin()
                } else if t > 0.92 {
                    bevel * 0.8 * (PI * ((t - 0.92) / 0.08)).sin()
                } else {
                    0.0
                };
                let entasis = r_base * (1.0 - 0.12 * t * t);
                profile.push((y, entasis + torus));
            }
            append_revolved_profile(
                &mut mesh,
                rad_segs,
                &profile,
                feat,
                bevel * 0.55,
                (shaft_y0 + 0.08 * h, shaft_y1 - 0.08 * h),
                1.8,
            );
        }
        FixtureArchetype::TurnedStonewareVessel => {
            let r_max = 0.48 * w.min(d);
            let mut profile = Vec::with_capacity(rings as usize + 1);
            for i in 0..=rings {
                let t = i as f32 / rings as f32;
                let y = h * t;
                // Foot ring -> belly -> shoulder -> rolled rim lip
                let belly = (PI * (t * 0.88 + 0.08)).sin();
                let neck = if t > 0.78 {
                    0.22 * ((t - 0.78) / 0.22 * PI).cos().abs()
                } else {
                    0.0
                };
                let r =
                    (r_max * (0.48 + 0.52 * belly - 0.18 * (1.0 - belly)) + bevel * neck).max(0.04);
                profile.push((y, r));
            }
            append_revolved_profile(
                &mut mesh,
                rad_segs,
                &profile,
                feat,
                bevel * 0.25,
                (0.18 * h, 0.72 * h),
                2.2,
            );
        }
        FixtureArchetype::ArchedMullionCasement => {
            // Sill, jambs, segmental arch head, and muntin/mullion lattice
            let sill_h = (0.07 * h).max(0.05);
            let jamb_w = (0.08 * w).max(0.045);
            let spring_y = 0.72 * h;
            append_box_part(
                &mut mesh,
                [-0.52 * w, 0.0, -0.55 * d],
                [0.52 * w, sill_h, 0.55 * d],
                6,
                2,
                1.5,
            );
            // Left & right jambs
            append_box_part(
                &mut mesh,
                [-0.5 * w, sill_h, -0.45 * d],
                [-0.5 * w + jamb_w, spring_y, 0.45 * d],
                2,
                8,
                1.5,
            );
            append_box_part(
                &mut mesh,
                [0.5 * w - jamb_w, sill_h, -0.45 * d],
                [0.5 * w, spring_y, 0.45 * d],
                2,
                8,
                1.5,
            );
            // Segmental arch voussoirs / curved head segments
            let arch_segs = rad_segs.max(24);
            let rx = 0.5 * w - 0.5 * jamb_w;
            let ry = (h - spring_y - 0.5 * jamb_w).max(0.06);
            for s in 0..arch_segs {
                let t0 = PI * (s as f32 / arch_segs as f32);
                let t1 = PI * ((s + 1) as f32 / arch_segs as f32);
                let tm = 0.5 * (t0 + t1);
                let cx = rx * tm.cos();
                let cy = spring_y + ry * tm.sin();
                let seg_w = ((rx * t0.cos() - rx * t1.cos()).hypot(ry * t0.sin() - ry * t1.sin()))
                    .max(0.02);
                append_box_part(
                    &mut mesh,
                    [cx - 0.5 * seg_w, cy - 0.5 * jamb_w, -0.45 * d],
                    [cx + 0.5 * seg_w, cy + 0.5 * jamb_w, 0.45 * d],
                    2,
                    2,
                    1.5,
                );
            }
            // Vertical mullions & horizontal transoms
            let cols = (feat / 2).clamp(2, 6);
            let inner_w = w - 2.0 * jamb_w;
            for c in 1..cols {
                let x = -0.5 * inner_w + inner_w * (c as f32 / cols as f32);
                append_box_part(
                    &mut mesh,
                    [x - bevel, sill_h, -0.25 * d],
                    [x + bevel, spring_y, 0.25 * d],
                    2,
                    6,
                    1.8,
                );
            }
            let rows = (feat / 2).clamp(2, 6);
            let inner_h = spring_y - sill_h;
            for r in 1..rows {
                let y = sill_h + inner_h * (r as f32 / rows as f32);
                append_box_part(
                    &mut mesh,
                    [-0.5 * inner_w, y - bevel, -0.25 * d],
                    [0.5 * inner_w, y + bevel, 0.25 * d],
                    6,
                    2,
                    1.8,
                );
            }
        }
        FixtureArchetype::SlattedJoineryBench => {
            let leg_w = (0.07 * d).clamp(0.04, 0.09);
            let seat_y = 0.46 * h;
            // 4 mortised legs + lower stretchers
            for sx in [-1.0f32, 1.0] {
                let lx = sx * (0.5 * w - leg_w);
                append_box_part(
                    &mut mesh,
                    [lx - 0.5 * leg_w, 0.0, -0.5 * d],
                    [lx + 0.5 * leg_w, seat_y, -0.5 * d + leg_w],
                    2,
                    5,
                    1.8,
                );
                append_box_part(
                    &mut mesh,
                    [lx - 0.5 * leg_w, 0.0, 0.5 * d - leg_w],
                    [lx + 0.5 * leg_w, h, 0.5 * d],
                    2,
                    8,
                    1.8,
                );
                append_box_part(
                    &mut mesh,
                    [lx - 0.4 * leg_w, 0.16 * h, -0.5 * d + leg_w],
                    [lx + 0.4 * leg_w, 0.16 * h + 0.7 * leg_w, 0.5 * d - leg_w],
                    2,
                    4,
                    1.8,
                );
            }
            // Contoured seat slats & backrest slats
            let n_seat = feat.clamp(6, 14);
            let slat_thick = bevel.clamp(0.015, 0.035);
            for i in 0..n_seat {
                let t = i as f32 / (n_seat - 1).max(1) as f32;
                let z = -0.46 * d + 0.88 * d * t;
                let dip = -0.025 * h * (PI * t).sin();
                let slat_d = (0.88 * d / n_seat as f32) * 0.78;
                append_box_part(
                    &mut mesh,
                    [-0.5 * w, seat_y + dip, z - 0.5 * slat_d],
                    [0.5 * w, seat_y + dip + slat_thick, z + 0.5 * slat_d],
                    10,
                    2,
                    1.8,
                );
            }
            let n_back = (feat / 2).clamp(4, 10);
            for i in 0..n_back {
                let t = i as f32 / (n_back - 1).max(1) as f32;
                let y = seat_y + 0.10 * h + (0.84 * h - seat_y) * t;
                let slat_h = ((0.84 * h - seat_y) / n_back as f32) * 0.72;
                append_box_part(
                    &mut mesh,
                    [-0.5 * w, y - 0.5 * slat_h, 0.5 * d - leg_w - slat_thick],
                    [0.5 * w, y + 0.5 * slat_h, 0.5 * d - leg_w],
                    10,
                    2,
                    1.8,
                );
            }
        }
    }
    mesh
}

// --- Deterministic Periodic Procedural PBR Surface Synthesizer ---

#[inline]
fn hash_lattice_u32(x: u32, y: u32, seed: u64) -> f32 {
    let mut z = (x as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((y as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9))
        .wrapping_add(seed.wrapping_mul(0x94D0_49BB_1331_11EB));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    ((z >> 40) as u32) as f32 / ((1u32 << 24) as f32)
}

fn periodic_value_noise(size: u32, period_cells: u32, seed: u64) -> Vec<f32> {
    let cells = period_cells.max(2);
    let mut out = vec![0.0f32; (size * size) as usize];
    for py in 0..size {
        let gy = (py as f32 + 0.5) * (cells as f32 / size as f32);
        let y0 = gy.floor() as i32;
        let ty = gy - y0 as f32;
        let wy = ty * ty * ty * (10.0 + ty * (-15.0 + 6.0 * ty));
        let cy0 = y0.rem_euclid(cells as i32) as u32;
        let cy1 = (y0 + 1).rem_euclid(cells as i32) as u32;

        for px in 0..size {
            let gx = (px as f32 + 0.5) * (cells as f32 / size as f32);
            let x0 = gx.floor() as i32;
            let tx = gx - x0 as f32;
            let wx = tx * tx * tx * (10.0 + tx * (-15.0 + 6.0 * tx));
            let cx0 = x0.rem_euclid(cells as i32) as u32;
            let cx1 = (x0 + 1).rem_euclid(cells as i32) as u32;

            let v00 = hash_lattice_u32(cx0, cy0, seed);
            let v10 = hash_lattice_u32(cx1, cy0, seed);
            let v01 = hash_lattice_u32(cx0, cy1, seed);
            let v11 = hash_lattice_u32(cx1, cy1, seed);
            let vx0 = v00 * (1.0 - wx) + v10 * wx;
            let vx1 = v01 * (1.0 - wx) + v11 * wx;
            out[(py * size + px) as usize] = vx0 * (1.0 - wy) + vx1 * wy;
        }
    }
    out
}

/// Synthesize base-level `(diffuse_height_rgba, normal_gl_rgba, arm_rgba)` buffers coupled to `spec`.
pub fn synthesize_procedural_pbr_maps(
    spec: &PhysicalMaterialSpec,
    params: &SynthRecipeParams,
) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let size = params.tex_size.clamp(16, 1024);
    let n_px = (size * size) as usize;
    let n_low = periodic_value_noise(size, 6, params.seed ^ 0xA511);
    let n_mid = periodic_value_noise(size, 18, params.seed ^ 0xB723);
    let n_hi = periodic_value_noise(size, 48, params.seed ^ 0xC935);

    let [r_lo, r_hi] = spec.roughness_range;
    let r_mid = 0.5 * (r_lo + r_hi);
    let r_span = (r_hi - r_lo).max(0.01);

    let mut height_m = vec![0.0f32; n_px];
    let mut height_01 = vec![0.5f32; n_px];
    let mut albedo_rgb = vec![[0.92f32; 3]; n_px];
    let mut rough = vec![r_mid; n_px];
    let mut ao = vec![0.94f32; n_px];

    for py in 0..size {
        let v = py as f32 / size as f32;
        for px in 0..size {
            let u = px as f32 / size as f32;
            let idx = (py * size + px) as usize;
            let nl = n_low[idx];
            let nm = n_mid[idx];
            let nh = n_hi[idx];

            if spec.is_conductor {
                // Anisotropic brushed/hammered conductor micro-streak
                let brush = 0.5 + 0.5 * (TAU * (v * 24.0 + 0.25 * nl)).sin();
                let grain = 0.50 * brush + 0.30 * nm + 0.20 * nh;
                height_01[idx] = grain;
                height_m[idx] = 0.00045 * grain;
                rough[idx] = (r_lo + r_span * (1.0 - 0.7 * grain)).clamp(r_lo, r_hi);
                ao[idx] = (0.91 + 0.09 * grain).clamp(0.75, 1.0);
                let lum = (0.91 + (grain - 0.5) * 0.08).clamp(0.78, 0.99);
                albedo_rgb[idx] = [lum, lum, lum];
            } else {
                match spec.acoustic_class {
                    AcousticClass::Wood => {
                        let ring = 0.5 + 0.5 * (TAU * (u * 8.0 + 0.32 * nl + 0.08 * nm)).sin();
                        let grain = 0.65 * ring + 0.35 * nh;
                        height_01[idx] = grain;
                        height_m[idx] = 0.0014 * grain;
                        rough[idx] = (r_lo + r_span * (1.0 - grain)).clamp(r_lo, r_hi);
                        ao[idx] = (0.84 + 0.16 * grain).clamp(0.76, 1.0);
                        let warm = (0.88 + (grain - 0.5) * 0.12).clamp(0.72, 0.98);
                        albedo_rgb[idx] = [warm, warm * 0.96, warm * 0.90];
                    }
                    AcousticClass::Stone => {
                        // Dressed ashlar / brick / stone courses with recessed mortar joints
                        let course_y = (v * 4.0).fract();
                        let row = (v * 4.0).floor();
                        let joint_x = (u * 2.0 + 0.5 * (row % 2.0)).fract();
                        let is_joint = course_y < 0.08 || joint_x < 0.04;
                        let speck = 0.5 * nl + 0.3 * nm + 0.2 * nh;
                        let h01 = if is_joint {
                            0.12 * nm
                        } else {
                            0.45 + 0.55 * speck
                        };
                        height_01[idx] = h01;
                        height_m[idx] = 0.0024 * h01;
                        rough[idx] = if is_joint {
                            r_hi
                        } else {
                            (r_lo + r_span * (1.0 - speck)).clamp(r_lo, r_hi)
                        };
                        ao[idx] = if is_joint { 0.78 } else { 0.88 + 0.12 * speck };
                        let lum = if is_joint {
                            0.78
                        } else {
                            (0.91 + (speck - 0.5) * 0.09).clamp(0.76, 0.98)
                        };
                        albedo_rgb[idx] = [lum, lum * 0.99, lum * 0.97];
                    }
                    AcousticClass::Glass => {
                        let flute =
                            0.5 + 0.5 * (TAU * u * (params.feature_count.max(4) as f32)).sin();
                        let ripple = 0.60 * nl + 0.25 * flute + 0.15 * nm;
                        height_01[idx] = ripple;
                        height_m[idx] = 0.00008 * ripple;
                        rough[idx] = (r_lo + r_span * ripple).clamp(r_lo, r_hi);
                        ao[idx] = 0.96 + 0.04 * ripple;
                        let lum = 0.95 + (ripple - 0.5) * 0.03;
                        albedo_rgb[idx] = [lum, lum, lum];
                    }
                    AcousticClass::Velvet => {
                        let warp = (PI * u * 32.0 + 0.15 * nl).sin().abs();
                        let weft = (PI * v * 32.0 + 0.15 * nm).sin().abs();
                        let slub = 0.55 * (0.5 * (warp + weft)) + 0.45 * nh;
                        height_01[idx] = slub;
                        height_m[idx] = 0.00085 * slub;
                        rough[idx] = (r_lo + r_span * (1.0 - slub)).clamp(r_lo, r_hi);
                        ao[idx] = 0.84 + 0.16 * slub;
                        let lum = (0.90 + (slub - 0.5) * 0.12).clamp(0.74, 0.98);
                        albedo_rgb[idx] = [lum, lum * 0.99, lum * 0.97];
                    }
                }
            }
        }
    }

    let metal_u8 = if spec.is_conductor {
        (spec.metallic_factor.clamp(0.0, 1.0) * 255.0).round() as u8
    } else {
        0u8
    };
    let period_m = 0.60f32;
    let grad_scale = size as f32 / (2.0 * period_m);

    let mut diffuse_height_rgba = vec![0u8; n_px * 4];
    let mut normal_gl_rgba = vec![0u8; n_px * 4];
    let mut arm_rgba = vec![0u8; n_px * 4];

    for py in 0..size {
        let yp = (py + 1) % size;
        let ym = (py + size - 1) % size;
        for px in 0..size {
            let xp = (px + 1) % size;
            let xm = (px + size - 1) % size;
            let idx = (py * size + px) as usize;
            let base = idx * 4;

            let c = albedo_rgb[idx];
            diffuse_height_rgba[base] = (c[0].clamp(0.0, 1.0) * 255.0).round() as u8;
            diffuse_height_rgba[base + 1] = (c[1].clamp(0.0, 1.0) * 255.0).round() as u8;
            diffuse_height_rgba[base + 2] = (c[2].clamp(0.0, 1.0) * 255.0).round() as u8;
            diffuse_height_rgba[base + 3] = (height_01[idx].clamp(0.0, 1.0) * 255.0).round() as u8;

            // OpenGL (+Y up) central-difference tangent normal
            let dh_dx = (height_m[(py * size + xp) as usize] - height_m[(py * size + xm) as usize])
                * grad_scale;
            let dh_dy = (height_m[(yp * size + px) as usize] - height_m[(ym * size + px) as usize])
                * grad_scale;
            let nx = -dh_dx;
            let ny = dh_dy;
            let nz = 1.0f32;
            let nlen = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-6);
            normal_gl_rgba[base] =
                (((nx / nlen) * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            normal_gl_rgba[base + 1] =
                (((ny / nlen) * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            normal_gl_rgba[base + 2] =
                (((nz / nlen) * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            normal_gl_rgba[base + 3] = 255;

            arm_rgba[base] = (ao[idx].clamp(0.0, 1.0) * 255.0).round() as u8;
            arm_rgba[base + 1] = (rough[idx].clamp(0.04, 1.0) * 255.0).round() as u8;
            arm_rgba[base + 2] = metal_u8;
            arm_rgba[base + 3] = 255;
        }
    }

    (diffuse_height_rgba, normal_gl_rgba, arm_rgba)
}

// --- SLSYNTH1 Supercompressed Content-Addressed Cache & Framing ---

/// Metadata embedded inside each content-addressed `SLSYNTH1` asset bundle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SynthAssetMeta {
    pub recipe_id: String,
    pub recipe_version: u32,
    pub params: SynthRecipeParams,
    pub material_spec: PhysicalMaterialSpec,
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub tex_width: u32,
    pub tex_height: u32,
    pub mip_count: usize,
    pub raw_f32_mesh_bytes: usize,
    pub quantized_mesh_bytes: usize,
    pub raw_bcn_ktx2_bytes: usize,
    pub raw_rgba8_ktx2_bytes: usize,
}

impl SynthAssetMeta {
    pub fn raw_f32_plus_bcn_ktx2_bytes(&self) -> usize {
        self.raw_f32_mesh_bytes + self.raw_bcn_ktx2_bytes
    }

    pub fn raw_f32_plus_rgba8_ktx2_bytes(&self) -> usize {
        self.raw_f32_mesh_bytes + self.raw_rgba8_ktx2_bytes
    }
}

/// Complete unpacked procedural asset bundle (BC7/BC5 KTX2 triplet + quantized 16-bit mesh).
#[derive(Debug, Clone)]
pub struct SynthAssetBundle {
    pub key_hex: String,
    pub bundle_bytes: usize,
    pub meta: SynthAssetMeta,
    pub diffuse_height_ktx2: Vec<u8>,
    pub normal_gl_ktx2: Vec<u8>,
    pub arm_toksvig_ktx2: Vec<u8>,
    pub quantized_mesh: QuantizedMeshBuffer,
}

impl SynthAssetBundle {
    /// Percentage byte reduction vs raw `f32` mesh + un-supercompressed BC7/BC5 KTX2 triplet.
    pub fn reduction_vs_f32_bcn_pct(&self) -> f64 {
        let raw = self.meta.raw_f32_plus_bcn_ktx2_bytes() as f64;
        if raw <= 0.0 {
            0.0
        } else {
            (1.0 - (self.bundle_bytes as f64 / raw)) * 100.0
        }
    }

    /// Percentage byte reduction vs raw `f32` mesh + uncompressed RGBA8 KTX2 triplet.
    pub fn reduction_vs_f32_rgba8_pct(&self) -> f64 {
        let raw = self.meta.raw_f32_plus_rgba8_ktx2_bytes() as f64;
        if raw <= 0.0 {
            0.0
        } else {
            (1.0 - (self.bundle_bytes as f64 / raw)) * 100.0
        }
    }
}

/// Constant-time `O(1)` header + trailer probe result (`96` fixed bytes read regardless of bundle size).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct O1CacheProbeResult {
    pub key_hex: String,
    pub bundle_path: PathBuf,
    pub bundle_bytes: u64,
    pub compressed_payload_len: u64,
    pub uncompressed_inner_len: u64,
    pub trailer_blake3_hex: String,
    pub probe_bytes_read: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SynthCacheOutcome {
    SynthesizedCold,
    CacheHitWarm,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnpackedSynthFiles {
    pub diffuse_ktx2_path: PathBuf,
    pub normal_ktx2_path: PathBuf,
    pub arm_ktx2_path: PathBuf,
    pub quantized_mesh_path: PathBuf,
}

fn append_len_prefixed(dst: &mut Vec<u8>, slice: &[u8]) {
    dst.extend_from_slice(&(slice.len() as u32).to_le_bytes());
    dst.extend_from_slice(slice);
}

fn read_len_prefixed<'a>(src: &'a [u8], cursor: &mut usize) -> Result<&'a [u8], String> {
    if *cursor + 4 > src.len() {
        return Err("truncated inner SLSYNTH1 chunk length".into());
    }
    let len_arr: [u8; 4] = src[*cursor..*cursor + 4]
        .try_into()
        .map_err(|_| "len slice".to_string())?;
    let len = u32::from_le_bytes(len_arr) as usize;
    *cursor += 4;
    if *cursor + len > src.len() {
        return Err(format!(
            "truncated inner SLSYNTH1 chunk payload (need {len}, remain {})",
            src.len() - *cursor
        ));
    }
    let out = &src[*cursor..*cursor + len];
    *cursor += len;
    Ok(out)
}

/// Encode a `SynthAssetBundle` into `SLSYNTH1` framing (`64`-byte header + Zlib deflate supercompressed
/// payload + `32`-byte `BLAKE3` integrity trailer).
pub fn encode_slsynth_bundle_bytes(
    key: &blake3::Hash,
    meta: &SynthAssetMeta,
    diffuse_height_ktx2: &[u8],
    normal_gl_ktx2: &[u8],
    arm_toksvig_ktx2: &[u8],
    quantized_mesh: &QuantizedMeshBuffer,
) -> Result<Vec<u8>, String> {
    let meta_bytes =
        serde_json::to_vec(meta).map_err(|e| format!("serialize SynthAssetMeta: {e}"))?;
    let qmesh_raw = quantized_mesh.to_binary_bytes();

    // Lossless byte-plane transpose aligns 16-byte BC7/BC5 blocks and 2-byte SNORM16/UNORM16 vertices
    let diff_shuf = shuffle_byte_planes(diffuse_height_ktx2, 16);
    let norm_shuf = shuffle_byte_planes(normal_gl_ktx2, 16);
    let arm_shuf = shuffle_byte_planes(arm_toksvig_ktx2, 16);
    let mesh_shuf = shuffle_byte_planes(&qmesh_raw, 2);

    let mut inner = Vec::with_capacity(
        20 + meta_bytes.len()
            + diff_shuf.len()
            + norm_shuf.len()
            + arm_shuf.len()
            + mesh_shuf.len(),
    );
    append_len_prefixed(&mut inner, &meta_bytes);
    append_len_prefixed(&mut inner, &diff_shuf);
    append_len_prefixed(&mut inner, &norm_shuf);
    append_len_prefixed(&mut inner, &arm_shuf);
    append_len_prefixed(&mut inner, &mesh_shuf);

    let mut zlib = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    zlib.write_all(&inner)
        .map_err(|e| format!("SLSYNTH1 zlib encode failed: {e}"))?;
    let compressed_payload = zlib
        .finish()
        .map_err(|e| format!("SLSYNTH1 zlib finish failed: {e}"))?;

    let flags = SLSYNTH_FLAG_ZLIB_DEFLATE | SLSYNTH_FLAG_BYTE_PLANE_SHUFFLE;
    let total_len = SLSYNTH_HEADER_LEN + compressed_payload.len() + SLSYNTH_TRAILER_LEN;
    let mut framed = Vec::with_capacity(total_len);

    // Fixed 64-byte header
    framed.extend_from_slice(&SLSYNTH_MAGIC); // 0..8
    framed.extend_from_slice(&SLSYNTH_FORMAT_VERSION.to_le_bytes()); // 8..12
    framed.extend_from_slice(key.as_bytes()); // 12..44 (32 bytes)
    framed.extend_from_slice(&(compressed_payload.len() as u64).to_le_bytes()); // 44..52
    framed.extend_from_slice(&(inner.len() as u64).to_le_bytes()); // 52..60
    framed.extend_from_slice(&flags.to_le_bytes()); // 60..64
    debug_assert_eq!(framed.len(), SLSYNTH_HEADER_LEN);

    framed.extend_from_slice(&compressed_payload);

    // 32-byte cryptographic BLAKE3 trailer covering header + compressed payload
    let trailer = blake3::hash(&framed);
    framed.extend_from_slice(trailer.as_bytes());
    debug_assert_eq!(framed.len(), total_len);
    Ok(framed)
}

/// Decode and cryptographically verify an `SLSYNTH1`-framed bundle byte slice.
pub fn decode_slsynth_bundle_bytes(
    framed: &[u8],
    expected_key: Option<&blake3::Hash>,
) -> Result<SynthAssetBundle, String> {
    if framed.len() < SLSYNTH_HEADER_LEN + SLSYNTH_TRAILER_LEN {
        return Err(format!(
            "SLSYNTH1 bundle too short ({} bytes)",
            framed.len()
        ));
    }
    if framed[0..8] != SLSYNTH_MAGIC {
        return Err("invalid SLSYNTH1 magic header".into());
    }
    let ver = u32::from_le_bytes([framed[8], framed[9], framed[10], framed[11]]);
    if ver != SLSYNTH_FORMAT_VERSION {
        return Err(format!("unsupported SLSYNTH1 format version {ver}"));
    }
    let key_bytes: [u8; 32] = framed[12..44]
        .try_into()
        .map_err(|_| "header key slice".to_string())?;
    let stored_key = blake3::Hash::from_bytes(key_bytes);
    if let Some(exp) = expected_key
        && &stored_key != exp
    {
        return Err(format!(
            "SLSYNTH1 content key mismatch: header {} != expected {}",
            stored_key.to_hex(),
            exp.to_hex()
        ));
    }

    let comp_len_arr: [u8; 8] = framed[44..52]
        .try_into()
        .map_err(|_| "comp len slice".to_string())?;
    let comp_len = u64::from_le_bytes(comp_len_arr) as usize;
    let uncomp_len_arr: [u8; 8] = framed[52..60]
        .try_into()
        .map_err(|_| "uncomp len slice".to_string())?;
    let uncomp_len = u64::from_le_bytes(uncomp_len_arr) as usize;
    let flags = u32::from_le_bytes([framed[60], framed[61], framed[62], framed[63]]);

    let expected_total = SLSYNTH_HEADER_LEN
        .checked_add(comp_len)
        .and_then(|n| n.checked_add(SLSYNTH_TRAILER_LEN))
        .ok_or_else(|| "SLSYNTH1 bundle length overflow".to_string())?;
    if framed.len() != expected_total {
        return Err(format!(
            "SLSYNTH1 length mismatch: file {} != header expected {expected_total}",
            framed.len()
        ));
    }

    let trailer_start = framed.len() - SLSYNTH_TRAILER_LEN;
    let trailer_bytes: [u8; 32] = framed[trailer_start..]
        .try_into()
        .map_err(|_| "trailer slice".to_string())?;
    let stored_trailer = blake3::Hash::from_bytes(trailer_bytes);
    let computed_trailer = blake3::hash(&framed[..trailer_start]);
    if stored_trailer != computed_trailer {
        return Err("SLSYNTH1 BLAKE3 trailer integrity check failed (corrupted payload)".into());
    }

    let payload_slice = &framed[SLSYNTH_HEADER_LEN..trailer_start];
    let inner = if (flags & SLSYNTH_FLAG_ZLIB_DEFLATE) != 0 {
        let mut decoder = flate2::read::ZlibDecoder::new(payload_slice);
        let mut out = Vec::with_capacity(uncomp_len);
        decoder
            .read_to_end(&mut out)
            .map_err(|e| format!("SLSYNTH1 zlib inflate failed: {e}"))?;
        if out.len() != uncomp_len {
            return Err(format!(
                "SLSYNTH1 inflated length {} != expected {uncomp_len}",
                out.len()
            ));
        }
        out
    } else {
        payload_slice.to_vec()
    };

    let mut cursor = 0usize;
    let meta_raw = read_len_prefixed(&inner, &mut cursor)?;
    let diff_raw = read_len_prefixed(&inner, &mut cursor)?;
    let norm_raw = read_len_prefixed(&inner, &mut cursor)?;
    let arm_raw = read_len_prefixed(&inner, &mut cursor)?;
    let mesh_raw = read_len_prefixed(&inner, &mut cursor)?;
    if cursor != inner.len() {
        return Err("trailing bytes inside SLSYNTH1 inner stream".into());
    }

    let meta: SynthAssetMeta =
        serde_json::from_slice(meta_raw).map_err(|e| format!("deserialize SynthAssetMeta: {e}"))?;
    let shuffled = (flags & SLSYNTH_FLAG_BYTE_PLANE_SHUFFLE) != 0;
    let diffuse_height_ktx2 = if shuffled {
        unshuffle_byte_planes(diff_raw, 16)
    } else {
        diff_raw.to_vec()
    };
    let normal_gl_ktx2 = if shuffled {
        unshuffle_byte_planes(norm_raw, 16)
    } else {
        norm_raw.to_vec()
    };
    let arm_toksvig_ktx2 = if shuffled {
        unshuffle_byte_planes(arm_raw, 16)
    } else {
        arm_raw.to_vec()
    };
    let qmesh_bytes = if shuffled {
        unshuffle_byte_planes(mesh_raw, 2)
    } else {
        mesh_raw.to_vec()
    };
    let quantized_mesh = QuantizedMeshBuffer::from_binary_bytes(&qmesh_bytes)?;

    Ok(SynthAssetBundle {
        key_hex: stored_key.to_hex().to_string(),
        bundle_bytes: framed.len(),
        meta,
        diffuse_height_ktx2,
        normal_gl_ktx2,
        arm_toksvig_ktx2,
        quantized_mesh,
    })
}

/// Content-addressed procedural asset synthesis cache writing into `<cache_dir>/synth_assets_v1/`.
#[derive(Debug, Clone)]
pub struct SynthAssetCache {
    entries_dir: PathBuf,
}

impl SynthAssetCache {
    pub fn new(cache_dir: impl AsRef<Path>) -> Self {
        Self {
            entries_dir: cache_dir.as_ref().join(SYNTH_CACHE_SUBDIR),
        }
    }

    pub fn default_runtime() -> Self {
        Self::new(DEFAULT_RUNTIME_CACHE_DIR)
    }

    pub fn entries_dir(&self) -> &Path {
        &self.entries_dir
    }

    pub fn bundle_path(&self, key: &blake3::Hash) -> PathBuf {
        self.entries_dir.join(format!("{}.slsynth", key.to_hex()))
    }

    /// Perform strictly `O(1)` constant-byte (`96` B: `64` B header + `32` B `BLAKE3` trailer)
    /// cache-hit verification by direct content-addressed path without directory scanning or payload inflation.
    pub fn probe_cache_hit_o1(
        &self,
        key: &blake3::Hash,
    ) -> Result<Option<O1CacheProbeResult>, String> {
        let path = self.bundle_path(key);
        let mut file = match File::open(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("open {}: {e}", path.display())),
        };
        let file_len = file
            .metadata()
            .map_err(|e| format!("stat {}: {e}", path.display()))?
            .len();
        if file_len < (SLSYNTH_HEADER_LEN + SLSYNTH_TRAILER_LEN) as u64 {
            return Err(format!(
                "corrupted truncated cache entry {} ({file_len} bytes)",
                path.display()
            ));
        }

        let mut header = [0u8; SLSYNTH_HEADER_LEN];
        file.read_exact(&mut header)
            .map_err(|e| format!("read header {}: {e}", path.display()))?;
        if header[0..8] != SLSYNTH_MAGIC {
            return Err(format!("invalid SLSYNTH1 magic in {}", path.display()));
        }
        let ver = u32::from_le_bytes([header[8], header[9], header[10], header[11]]);
        if ver != SLSYNTH_FORMAT_VERSION {
            return Err(format!(
                "unsupported SLSYNTH1 version {ver} in {}",
                path.display()
            ));
        }
        if &header[12..44] != key.as_bytes() {
            return Err(format!(
                "content-addressed key mismatch in {}",
                path.display()
            ));
        }
        let comp_arr: [u8; 8] = header[44..52]
            .try_into()
            .map_err(|_| "comp len".to_string())?;
        let compressed_payload_len = u64::from_le_bytes(comp_arr);
        let uncomp_arr: [u8; 8] = header[52..60]
            .try_into()
            .map_err(|_| "uncomp len".to_string())?;
        let uncompressed_inner_len = u64::from_le_bytes(uncomp_arr);

        let expected_len = (SLSYNTH_HEADER_LEN as u64)
            .saturating_add(compressed_payload_len)
            .saturating_add(SLSYNTH_TRAILER_LEN as u64);
        if file_len != expected_len {
            return Err(format!(
                "size mismatch in {}: {file_len} != {expected_len}",
                path.display()
            ));
        }

        file.seek(SeekFrom::End(-(SLSYNTH_TRAILER_LEN as i64)))
            .map_err(|e| format!("seek trailer {}: {e}", path.display()))?;
        let mut trailer = [0u8; SLSYNTH_TRAILER_LEN];
        file.read_exact(&mut trailer)
            .map_err(|e| format!("read trailer {}: {e}", path.display()))?;
        let trailer_hash = blake3::Hash::from_bytes(trailer);

        Ok(Some(O1CacheProbeResult {
            key_hex: key.to_hex().to_string(),
            bundle_path: path,
            bundle_bytes: file_len,
            compressed_payload_len,
            uncompressed_inner_len,
            trailer_blake3_hex: trailer_hash.to_hex().to_string(),
            probe_bytes_read: SLSYNTH_HEADER_LEN + SLSYNTH_TRAILER_LEN,
        }))
    }

    /// Read, verify the 32-byte `BLAKE3` trailer over the entire payload, and unpack a cached bundle.
    pub fn load_and_verify_bundle(&self, key: &blake3::Hash) -> Result<SynthAssetBundle, String> {
        let path = self.bundle_path(key);
        let raw = fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        decode_slsynth_bundle_bytes(&raw, Some(key))
    }

    /// Look up `BLAKE3(recipe_id, version, params)` in `<cache_dir>/synth_assets_v1/`; on miss,
    /// synthesize the coupled BC7/BC5 KTX2 triplet + quantized 16-bit fixture mesh and persist atomically.
    pub fn get_or_synthesize(
        &self,
        recipe_id: &str,
        version: u32,
        params: &SynthRecipeParams,
    ) -> Result<(SynthAssetBundle, SynthCacheOutcome), String> {
        let key = compute_synth_cache_key(recipe_id, version, params);
        if self.probe_cache_hit_o1(&key)?.is_some() {
            let bundle = self.load_and_verify_bundle(&key)?;
            return Ok((bundle, SynthCacheOutcome::CacheHitWarm));
        }

        let material_spec = lookup_material_spec(&params.material_family)?;
        let raw_mesh = synthesize_parametric_fixture(params);
        let raw_f32_mesh_bytes = raw_mesh.raw_f32_byte_len();
        let quantized_mesh = QuantizedMeshBuffer::from_raw_mesh(&raw_mesh)?;
        let quantized_mesh_bytes = quantized_mesh.to_binary_bytes().len();

        let (diff_rgba, norm_rgba, arm_rgba) =
            synthesize_procedural_pbr_maps(&material_spec, params);
        let triplet = encode_procedural_pbr_triplet_ktx2(
            &diff_rgba,
            &norm_rgba,
            &arm_rgba,
            params.tex_size,
            params.tex_size,
            !material_spec.is_conductor,
            true,
            false,
        )?;

        let meta = SynthAssetMeta {
            recipe_id: recipe_id.to_string(),
            recipe_version: version,
            params: params.clone(),
            material_spec,
            vertex_count: raw_mesh.vertex_count(),
            triangle_count: raw_mesh.triangle_count(),
            tex_width: triplet.width,
            tex_height: triplet.height,
            mip_count: triplet.mip_count,
            raw_f32_mesh_bytes,
            quantized_mesh_bytes,
            raw_bcn_ktx2_bytes: triplet.raw_bcn_ktx2_bytes,
            raw_rgba8_ktx2_bytes: triplet.raw_rgba8_ktx2_bytes,
        };

        let framed = encode_slsynth_bundle_bytes(
            &key,
            &meta,
            &triplet.diffuse_height_ktx2,
            &triplet.normal_gl_ktx2,
            &triplet.arm_toksvig_ktx2,
            &quantized_mesh,
        )?;

        fs::create_dir_all(&self.entries_dir)
            .map_err(|e| format!("mkdir {}: {e}", self.entries_dir.display()))?;
        let final_path = self.bundle_path(&key);
        let tmp_path = self.entries_dir.join(format!(
            "{}.slsynth.tmp.{}",
            key.to_hex(),
            std::process::id()
        ));
        fs::write(&tmp_path, &framed)
            .map_err(|e| format!("write temp {}: {e}", tmp_path.display()))?;
        if final_path.exists() {
            let _ = fs::remove_file(&final_path);
        }
        fs::rename(&tmp_path, &final_path).map_err(|e| {
            format!(
                "atomic rename {} -> {}: {e}",
                tmp_path.display(),
                final_path.display()
            )
        })?;

        let bundle = SynthAssetBundle {
            key_hex: key.to_hex().to_string(),
            bundle_bytes: framed.len(),
            meta,
            diffuse_height_ktx2: triplet.diffuse_height_ktx2,
            normal_gl_ktx2: triplet.normal_gl_ktx2,
            arm_toksvig_ktx2: triplet.arm_toksvig_ktx2,
            quantized_mesh,
        };
        Ok((bundle, SynthCacheOutcome::SynthesizedCold))
    }

    /// Materialize standalone `.ktx2` PBR triplet files and `.qmesh` quantized buffer into `out_dir`.
    pub fn export_unpacked_entry(
        &self,
        bundle: &SynthAssetBundle,
        out_dir: &Path,
        stem: &str,
    ) -> Result<UnpackedSynthFiles, String> {
        fs::create_dir_all(out_dir).map_err(|e| format!("mkdir {}: {e}", out_dir.display()))?;
        let diffuse_ktx2_path = out_dir.join(format!("{stem}-Diffuse.ktx2"));
        let normal_ktx2_path = out_dir.join(format!("{stem}-nor_gl.ktx2"));
        let arm_ktx2_path = out_dir.join(format!("{stem}-arm.ktx2"));
        let quantized_mesh_path = out_dir.join(format!("{stem}.qmesh"));

        fs::write(&diffuse_ktx2_path, &bundle.diffuse_height_ktx2)
            .map_err(|e| format!("write {}: {e}", diffuse_ktx2_path.display()))?;
        fs::write(&normal_ktx2_path, &bundle.normal_gl_ktx2)
            .map_err(|e| format!("write {}: {e}", normal_ktx2_path.display()))?;
        fs::write(&arm_ktx2_path, &bundle.arm_toksvig_ktx2)
            .map_err(|e| format!("write {}: {e}", arm_ktx2_path.display()))?;
        fs::write(
            &quantized_mesh_path,
            bundle.quantized_mesh.to_binary_bytes(),
        )
        .map_err(|e| format!("write {}: {e}", quantized_mesh_path.display()))?;

        Ok(UnpackedSynthFiles {
            diffuse_ktx2_path,
            normal_ktx2_path,
            arm_ktx2_path,
            quantized_mesh_path,
        })
    }
}

// --- Benchmark Suite (`art_baker synth-cache-bench`) ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SynthRecipeBenchEntry {
    pub recipe_id: String,
    pub material_family: String,
    pub acoustic_class: String,
    pub key_hex: String,
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub tex_size: u32,
    pub mip_count: usize,
    pub raw_f32_mesh_bytes: usize,
    pub quantized_mesh_bytes: usize,
    pub raw_bcn_ktx2_bytes: usize,
    pub raw_rgba8_ktx2_bytes: usize,
    pub raw_f32_plus_bcn_ktx2_bytes: usize,
    pub raw_f32_plus_rgba8_ktx2_bytes: usize,
    pub slsynth_bundle_bytes: usize,
    pub reduction_vs_f32_bcn_pct: f64,
    pub reduction_vs_f32_rgba8_pct: f64,
    pub cold_synth_ms: f64,
    pub warm_o1_probe_us: f64,
    pub warm_probe_bytes_read: usize,
    pub dequantized_vertex_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SynthBenchSuiteReport {
    pub cache_dir: String,
    pub recipe_count: usize,
    pub total_raw_f32_plus_bcn_ktx2_bytes: usize,
    pub total_raw_f32_plus_rgba8_ktx2_bytes: usize,
    pub total_slsynth_bundle_bytes: usize,
    pub aggregate_reduction_vs_f32_bcn_pct: f64,
    pub aggregate_reduction_vs_f32_rgba8_pct: f64,
    pub min_recipe_reduction_vs_f32_bcn_pct: f64,
    pub all_o1_hits_verified: bool,
    pub entries: Vec<SynthRecipeBenchEntry>,
}

pub fn default_benchmark_recipes(tex_size: u32) -> Vec<(String, u32, SynthRecipeParams)> {
    let ts = tex_size.clamp(32, 512);
    vec![
        (
            "prairie_ashlar_column".to_string(),
            1,
            SynthRecipeParams {
                archetype: FixtureArchetype::FlutedColumnPedestal,
                material_family: "v53-dressed-ashlar-stone".to_string(),
                dimensions_m: [0.68, 3.20, 0.68],
                radial_segments: 56,
                axial_rings: 44,
                feature_count: 16,
                bevel_m: 0.022,
                tex_size: ts,
                seed: 0x51A0_0001,
            },
        ),
        (
            "oak_joinery_hall_bench".to_string(),
            1,
            SynthRecipeParams {
                archetype: FixtureArchetype::SlattedJoineryBench,
                material_family: "oak-timber".to_string(),
                dimensions_m: [1.85, 0.88, 0.62],
                radial_segments: 32,
                axial_rings: 28,
                feature_count: 12,
                bevel_m: 0.020,
                tex_size: ts,
                seed: 0x51A0_0002,
            },
        ),
        (
            "arched_clerestory_casement".to_string(),
            1,
            SynthRecipeParams {
                archetype: FixtureArchetype::ArchedMullionCasement,
                material_family: "clear-glass".to_string(),
                dimensions_m: [1.60, 2.40, 0.18],
                radial_segments: 40,
                axial_rings: 32,
                feature_count: 8,
                bevel_m: 0.018,
                tex_size: ts,
                seed: 0x51A0_0003,
            },
        ),
        (
            "hammered_copper_apothecary_urn".to_string(),
            1,
            SynthRecipeParams {
                archetype: FixtureArchetype::TurnedStonewareVessel,
                material_family: "v53-hammered-copper".to_string(),
                dimensions_m: [0.46, 0.74, 0.46],
                radial_segments: 60,
                axial_rings: 46,
                feature_count: 12,
                bevel_m: 0.014,
                tex_size: ts,
                seed: 0x51A0_0004,
            },
        ),
        (
            "silvered_pier_mirror_frame".to_string(),
            1,
            SynthRecipeParams {
                archetype: FixtureArchetype::ArchedMullionCasement,
                material_family: "mirror-glass".to_string(),
                dimensions_m: [1.10, 2.10, 0.12],
                radial_segments: 36,
                axial_rings: 28,
                feature_count: 6,
                bevel_m: 0.015,
                tex_size: ts,
                seed: 0x51A0_0005,
            },
        ),
        (
            "woven_linen_parlor_settee".to_string(),
            1,
            SynthRecipeParams {
                archetype: FixtureArchetype::SlattedJoineryBench,
                material_family: "linen-fabric".to_string(),
                dimensions_m: [1.72, 0.92, 0.68],
                radial_segments: 32,
                axial_rings: 28,
                feature_count: 14,
                bevel_m: 0.024,
                tex_size: ts,
                seed: 0x51A0_0006,
            },
        ),
    ]
}

/// Run the synthesis cache benchmark & verification suite into `<cache_dir>/synth_assets_v1/`.
pub fn run_synth_cache_benchmark(
    cache_dir: Option<&Path>,
    tex_size: u32,
    unpack_out_dir: Option<&Path>,
) -> Result<SynthBenchSuiteReport, String> {
    let cache = match cache_dir {
        Some(dir) => SynthAssetCache::new(dir),
        None => SynthAssetCache::default_runtime(),
    };
    let recipes = default_benchmark_recipes(tex_size);

    let mut entries = Vec::with_capacity(recipes.len());
    let mut total_bcn = 0usize;
    let mut total_rgba = 0usize;
    let mut total_bundle = 0usize;
    let mut min_red_bcn = f64::INFINITY;
    let mut all_hits_ok = true;

    for (recipe_id, ver, params) in &recipes {
        let key = compute_synth_cache_key(recipe_id, *ver, params);
        // Remove existing target file if re-running bench so Pass 1 always measures real cold synthesis
        let existing = cache.bundle_path(&key);
        if existing.exists() {
            let _ = fs::remove_file(&existing);
        }

        let t0 = Instant::now();
        let (bundle, cold_outcome) = cache.get_or_synthesize(recipe_id, *ver, params)?;
        let cold_ms = t0.elapsed().as_secs_f64() * 1000.0;
        if cold_outcome != SynthCacheOutcome::SynthesizedCold {
            return Err(format!("expected cold synthesis for `{recipe_id}`"));
        }

        // O(1) fixed 96-byte probe verification
        let tp = Instant::now();
        let probe = cache
            .probe_cache_hit_o1(&key)?
            .ok_or_else(|| format!("missing cache entry immediately after write: {recipe_id}"))?;
        let warm_us = tp.elapsed().as_secs_f64() * 1_000_000.0;
        if probe.probe_bytes_read != SLSYNTH_HEADER_LEN + SLSYNTH_TRAILER_LEN {
            all_hits_ok = false;
        }

        // Warm get_or_synthesize hit + KTX2 decode roundtrip check
        let (warm_bundle, warm_outcome) = cache.get_or_synthesize(recipe_id, *ver, params)?;
        if warm_outcome != SynthCacheOutcome::CacheHitWarm
            || warm_bundle.key_hex != bundle.key_hex
            || warm_bundle.quantized_mesh != bundle.quantized_mesh
        {
            all_hits_ok = false;
        }
        let dec_diff = decode_ktx2_bytes_to_rgba8(&warm_bundle.diffuse_height_ktx2, "bench_diff")?;
        let dec_norm = decode_ktx2_bytes_to_rgba8(&warm_bundle.normal_gl_ktx2, "bench_norm")?;
        let dec_arm = decode_ktx2_bytes_to_rgba8(&warm_bundle.arm_toksvig_ktx2, "bench_arm")?;
        if dec_diff.vk_format != 146 || dec_norm.vk_format != 141 || dec_arm.vk_format != 145 {
            return Err(format!(
                "unexpected KTX2 vkFormats ({}, {}, {}) for `{recipe_id}`",
                dec_diff.vk_format, dec_norm.vk_format, dec_arm.vk_format
            ));
        }
        let dequantized = warm_bundle.quantized_mesh.dequantize();
        if dequantized.vertex_count() != bundle.meta.vertex_count {
            return Err(format!(
                "dequantized vertex count mismatch for `{recipe_id}`"
            ));
        }
        if let Some(out_dir) = unpack_out_dir {
            let unpacked = cache.export_unpacked_entry(&warm_bundle, out_dir, recipe_id)?;
            if !unpacked.diffuse_ktx2_path.is_file()
                || !unpacked.normal_ktx2_path.is_file()
                || !unpacked.arm_ktx2_path.is_file()
                || !unpacked.quantized_mesh_path.is_file()
            {
                return Err(format!("unpacked export incomplete for `{recipe_id}`"));
            }
        }

        let raw_bcn = bundle.meta.raw_f32_plus_bcn_ktx2_bytes();
        let raw_rgba = bundle.meta.raw_f32_plus_rgba8_ktx2_bytes();
        let red_bcn = bundle.reduction_vs_f32_bcn_pct();
        let red_rgba = bundle.reduction_vs_f32_rgba8_pct();
        min_red_bcn = min_red_bcn.min(red_bcn);
        total_bcn += raw_bcn;
        total_rgba += raw_rgba;
        total_bundle += bundle.bundle_bytes;

        entries.push(SynthRecipeBenchEntry {
            recipe_id: recipe_id.clone(),
            material_family: params.material_family.clone(),
            acoustic_class: bundle
                .meta
                .material_spec
                .acoustic_class
                .as_str()
                .to_string(),
            key_hex: bundle.key_hex,
            vertex_count: bundle.meta.vertex_count,
            triangle_count: bundle.meta.triangle_count,
            tex_size: bundle.meta.tex_width,
            mip_count: bundle.meta.mip_count,
            raw_f32_mesh_bytes: bundle.meta.raw_f32_mesh_bytes,
            quantized_mesh_bytes: bundle.meta.quantized_mesh_bytes,
            raw_bcn_ktx2_bytes: bundle.meta.raw_bcn_ktx2_bytes,
            raw_rgba8_ktx2_bytes: bundle.meta.raw_rgba8_ktx2_bytes,
            raw_f32_plus_bcn_ktx2_bytes: raw_bcn,
            raw_f32_plus_rgba8_ktx2_bytes: raw_rgba,
            slsynth_bundle_bytes: bundle.bundle_bytes,
            reduction_vs_f32_bcn_pct: red_bcn,
            reduction_vs_f32_rgba8_pct: red_rgba,
            cold_synth_ms: cold_ms,
            warm_o1_probe_us: warm_us,
            warm_probe_bytes_read: probe.probe_bytes_read,
            dequantized_vertex_count: dequantized.vertex_count(),
        });
    }

    let agg_red_bcn = if total_bcn > 0 {
        (1.0 - (total_bundle as f64 / total_bcn as f64)) * 100.0
    } else {
        0.0
    };
    let agg_red_rgba = if total_rgba > 0 {
        (1.0 - (total_bundle as f64 / total_rgba as f64)) * 100.0
    } else {
        0.0
    };

    if !all_hits_ok {
        return Err("one or more O(1) warm cache hits failed verification".into());
    }
    if agg_red_bcn < MIN_REQUIRED_REDUCTION_PCT || agg_red_rgba < MIN_REQUIRED_REDUCTION_PCT {
        return Err(format!(
            "aggregate byte reduction {agg_red_bcn:.2}% (vs f32+BCn) / {agg_red_rgba:.2}% (vs f32+RGBA8) below required {MIN_REQUIRED_REDUCTION_PCT:.1}%"
        ));
    }

    Ok(SynthBenchSuiteReport {
        cache_dir: cache.entries_dir().to_string_lossy().to_string(),
        recipe_count: entries.len(),
        total_raw_f32_plus_bcn_ktx2_bytes: total_bcn,
        total_raw_f32_plus_rgba8_ktx2_bytes: total_rgba,
        total_slsynth_bundle_bytes: total_bundle,
        aggregate_reduction_vs_f32_bcn_pct: agg_red_bcn,
        aggregate_reduction_vs_f32_rgba8_pct: agg_red_rgba,
        min_recipe_reduction_vs_f32_bcn_pct: min_red_bcn,
        all_o1_hits_verified: all_hits_ok,
        entries,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_cache_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("art_baker_synth_{tag}_{nanos}"))
    }

    #[test]
    fn blake3_content_key_is_deterministic_and_sensitive_to_every_field() {
        let base = SynthRecipeParams {
            archetype: FixtureArchetype::FlutedColumnPedestal,
            material_family: "oak-timber".to_string(),
            dimensions_m: [0.60, 2.80, 0.60],
            radial_segments: 48,
            axial_rings: 36,
            feature_count: 16,
            bevel_m: 0.02,
            tex_size: 128,
            seed: 42,
        };
        let k1 = compute_synth_cache_key("column_a", 1, &base);
        let k2 = compute_synth_cache_key("column_a", 1, &base);
        assert_eq!(k1, k2, "content key must be deterministic");

        // -0.0 and +0.0 canonicalize identically
        let mut neg_zero = base.clone();
        neg_zero.bevel_m = 0.0;
        let mut pos_zero = base.clone();
        pos_zero.bevel_m = -0.0;
        assert_eq!(
            compute_synth_cache_key("column_a", 1, &neg_zero),
            compute_synth_cache_key("column_a", 1, &pos_zero)
        );

        // Changing recipe_id, version, or any param changes the BLAKE3 digest
        assert_ne!(k1, compute_synth_cache_key("column_b", 1, &base));
        assert_ne!(k1, compute_synth_cache_key("column_a", 2, &base));
        let mut diff_seed = base.clone();
        diff_seed.seed = 43;
        assert_ne!(k1, compute_synth_cache_key("column_a", 1, &diff_seed));
        let mut diff_mat = base;
        diff_mat.material_family = "bare-steel".to_string();
        assert_ne!(k1, compute_synth_cache_key("column_a", 1, &diff_mat));
    }

    #[test]
    fn quantized_16bit_mesh_and_octahedral_normals_roundtrip_accurately() {
        let params = SynthRecipeParams {
            archetype: FixtureArchetype::FlutedColumnPedestal,
            material_family: "v53-dressed-ashlar-stone".to_string(),
            dimensions_m: [0.70, 3.00, 0.70],
            radial_segments: 48,
            axial_rings: 36,
            feature_count: 16,
            bevel_m: 0.02,
            tex_size: 64,
            seed: 7,
        };
        let raw = synthesize_parametric_fixture(&params);
        assert!(raw.vertex_count() > 1500);
        let q = QuantizedMeshBuffer::from_raw_mesh(&raw).expect("quantize");
        let bin = q.to_binary_bytes();
        assert!(
            bin.len() * 2 < raw.raw_f32_byte_len(),
            "16-bit quantization alone must cut mesh bytes by > 50% ({} vs {})",
            bin.len(),
            raw.raw_f32_byte_len()
        );
        let q2 = QuantizedMeshBuffer::from_binary_bytes(&bin).expect("parse SLQMESH1");
        assert_eq!(q, q2);
        let deq = q2.dequantize();
        for (p0, p1) in raw.positions.iter().zip(&deq.positions) {
            let err = ((p0[0] - p1[0]).powi(2) + (p0[1] - p1[1]).powi(2) + (p0[2] - p1[2]).powi(2))
                .sqrt();
            assert!(
                err < 0.0002,
                "position quantization error {err} m >= 0.2 mm"
            );
        }
        for (n0, n1) in raw.normals.iter().zip(&deq.normals) {
            let dot = (n0[0] * n1[0] + n0[1] * n1[1] + n0[2] * n1[2]).clamp(-1.0, 1.0);
            assert!(dot > 0.9995, "octahedral normal dot {dot} < 0.9995");
        }
    }

    #[test]
    fn synth_cache_slsynth1_bundle_exceeds_45_pct_reduction_and_detects_corruption() {
        let dir = temp_cache_dir("bundle");
        let unpack_dir = dir.join("unpacked_check");
        let report =
            run_synth_cache_benchmark(Some(&dir), 128, Some(&unpack_dir)).expect("benchmark suite");
        assert_eq!(report.recipe_count, 6);
        assert!(report.all_o1_hits_verified);
        assert!(
            report.aggregate_reduction_vs_f32_bcn_pct >= 45.0,
            "expected >= 45% reduction vs f32+BCn KTX2, got {:.2}%",
            report.aggregate_reduction_vs_f32_bcn_pct
        );
        assert!(
            report.aggregate_reduction_vs_f32_rgba8_pct >= 45.0,
            "expected >= 45% reduction vs f32+RGBA8 KTX2, got {:.2}%",
            report.aggregate_reduction_vs_f32_rgba8_pct
        );

        // Verify unpacked KTX2 export + corrupt-byte BLAKE3 trailer rejection
        let cache = SynthAssetCache::new(&dir);
        let (recipe_id, ver, params) = &default_benchmark_recipes(128)[0];
        let key = compute_synth_cache_key(recipe_id, *ver, params);
        let bundle = cache.load_and_verify_bundle(&key).expect("load bundle");
        let unpacked = cache
            .export_unpacked_entry(&bundle, &unpack_dir, "test_col")
            .expect("export unpacked");
        assert!(unpacked.diffuse_ktx2_path.is_file());
        assert!(unpacked.normal_ktx2_path.is_file());
        assert!(unpacked.arm_ktx2_path.is_file());
        assert!(unpacked.quantized_mesh_path.is_file());

        // Flip 1 bit inside the compressed payload on disk and prove BLAKE3 trailer rejects it
        let path = cache.bundle_path(&key);
        let mut raw_bytes = fs::read(&path).expect("read bundle");
        assert_eq!(&raw_bytes[0..8], &SLSYNTH_MAGIC);
        let mid = raw_bytes.len() / 2;
        raw_bytes[mid] ^= 0x01;
        fs::write(&path, &raw_bytes).expect("write corrupted");
        let err = cache
            .load_and_verify_bundle(&key)
            .expect_err("corrupted payload must fail BLAKE3 trailer check");
        assert!(
            err.contains("BLAKE3 trailer"),
            "unexpected error message: {err}"
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
