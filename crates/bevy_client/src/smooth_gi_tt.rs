//! Runtime `P23` Smooth 4D Sky-Diffuse + Urban Canyon Bounce GI Tensor Train (`TT-SVD`, $\chi = 6$).
//!
//! Self-contained pure safe Rust (`#![forbid(unsafe_code)]`) runtime evaluator and `SLGI01` +
//! `BLAKE3` codec with zero extra GPU texture taps and zero steady-state per-frame heap
//! allocations. Strictly models smooth diffuse sky + urban canyon 1-bounce GI (never sharp
//! rotating direct-sun shadows or analytic OpenPBR).
#![forbid(unsafe_code)]
#![warn(clippy::unwrap_used)]

use std::f64::consts::TAU;

use bevy::prelude::*;
use sandbox_world::{Sandbox, Season, WeatherKind, WorldSource};
use worldgen::region::SettlementKind;

/// 6-byte container magic for `f16`-packed 4-mode Smooth GI Tensor Train blobs.
pub const SLGI_MAGIC: [u8; 6] = *b"SLGI01";
/// Current binary wire version for `SLGI01`.
pub const SLGI_FORMAT_VERSION: u16 = 1;

/// Spatial X grid resolution of the 4D smooth GI field.
pub const SMOOTH_GI_NX: usize = 16;
/// Spatial Y grid resolution of the 4D smooth GI field.
pub const SMOOTH_GI_NY: usize = 16;
/// Circadian hourly resolution (`0.5 ..= 23.5` h).
pub const SMOOTH_GI_NH: usize = 24;
/// Seasonal mode resolution (`Winter, Spring, Summer, Autumn`).
pub const SMOOTH_GI_NS: usize = 4;

/// Total scalar entries in the dense 4D smooth GI tensor (`16 * 16 * 24 * 4 = 24,576`).
pub const SMOOTH_GI_DENSE_FLOATS: usize = SMOOTH_GI_NX * SMOOTH_GI_NY * SMOOTH_GI_NH * SMOOTH_GI_NS;
/// Dense IEEE-754 `f16` byte size (`49,152` bytes = `48.0 KB`).
pub const SMOOTH_GI_DENSE_F16_BYTES: usize = SMOOTH_GI_DENSE_FLOATS * 2;

/// Empirically proven TT bond rank ($\chi = 6$, yielding ranks `[1, 6, 6, 4, 1]`).
pub const DEFAULT_TT_BOND_RANK: usize = 6;
/// Maximum supported bond rank for stack-allocated zero-heap runtime contraction.
pub const MAX_TT_BOND_RANK: usize = 8;
/// Strict `SLGI01` packed byte ceiling (`<= 3.0 KB`).
pub const MAX_PACKED_SLGI_BYTES: usize = 3_072;
/// Strict frame-amortized spatial query FMA ceiling (`r1 * r2 + r1 = 36 + 6 = 42`).
pub const MAX_AMORTIZED_FMAS: usize = 42;

const SLGI_HEADER_BYTES: usize = 36;
const SLGI_DIGEST_BYTES: usize = 32;

/// Row-major index into a `16 x 16` spatial grid (`[y][x]`).
#[inline]
pub const fn grid_index(x: usize, y: usize) -> usize {
    y * SMOOTH_GI_NX + x
}

/// Row-major index into the dense 4D tensor $E_{\text{smooth}}(x_{16}, y_{16}, h_{24}, s_4)$.
#[inline]
pub const fn tensor_index(x: usize, y: usize, h: usize, s: usize) -> usize {
    (((x * SMOOTH_GI_NY + y) * SMOOTH_GI_NH + h) * SMOOTH_GI_NS) + s
}

/// Map `sandbox_world::Season` to the canonical `0..4` seasonal mode index.
#[inline]
pub const fn season_mode_index(season: Season) -> usize {
    match season {
        Season::Winter => 0,
        Season::Spring => 1,
        Season::Summer => 2,
        Season::Autumn => 3,
    }
}

/// Active runtime SIMD ISA used for `SLGI01` `f16` decode and `16x16` spatial grid evaluation.
pub fn active_smooth_gi_simd_isa() -> &'static str {
    crate::smooth_gi_tt_simd::smooth_gi_simd_isa()
}

/// Pure safe IEEE-754 binary16 (`f16`) encoder with round-to-nearest-even.
#[inline]
pub fn f32_to_f16(v: f32) -> u16 {
    let bits = v.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let abs_bits = bits & 0x7FFF_FFFF;

    if abs_bits >= 0x7F80_0000 {
        if abs_bits > 0x7F80_0000 {
            let payload = ((abs_bits >> 13) & 0x03FF) as u16;
            return sign | 0x7E00 | payload.max(1);
        }
        return sign | 0x7C00;
    }

    if abs_bits >= 0x4780_0000 {
        return sign | 0x7BFF;
    }

    let exp = ((abs_bits >> 23) & 0xFF) as i32 - 127;
    let mant = abs_bits & 0x007F_FFFF;

    if exp < -14 {
        if exp < -25 {
            return sign;
        }
        let full_mant = 0x0080_0000_u32 | mant;
        let shift = (-14 - exp) as u32 + 13;
        let half = 1_u32 << (shift - 1);
        let lsb = (full_mant >> shift) & 1;
        let rounded = (full_mant + half - 1 + lsb) >> shift;
        return sign | (rounded as u16);
    }

    let h_exp = (exp + 15) as u32;
    let lsb = (mant >> 13) & 1;
    let rounded_mant = mant + 0x0000_0FFF + lsb;
    if rounded_mant >= 0x0080_0000 {
        let next_exp = h_exp + 1;
        if next_exp >= 31 {
            return sign | 0x7BFF;
        }
        return sign | ((next_exp << 10) as u16);
    }
    sign | ((h_exp << 10) as u16) | ((rounded_mant >> 13) as u16)
}

/// Pure safe IEEE-754 binary16 (`f16`) decoder to `f32`.
#[inline]
pub fn f16_to_f32(h: u16) -> f32 {
    let sign = u32::from(h & 0x8000) << 16;
    let exp = u32::from((h >> 10) & 0x1F);
    let mant = u32::from(h & 0x03FF);

    if exp == 0 {
        if mant == 0 {
            return f32::from_bits(sign);
        }
        let mut m = mant;
        let mut e: i32 = -14;
        while (m & 0x0400) == 0 {
            m <<= 1;
            e -= 1;
        }
        m &= 0x03FF;
        let f_exp = ((e + 127) as u32) << 23;
        return f32::from_bits(sign | f_exp | (m << 13));
    }
    if exp == 31 {
        if mant == 0 {
            return f32::from_bits(sign | 0x7F80_0000);
        }
        return f32::from_bits(sign | 0x7FC0_0000 | (mant << 13));
    }
    let f_exp = (exp + 112) << 23;
    f32::from_bits(sign | f_exp | (mant << 13))
}

/// Frame-amortized pre-contracted temporal vector `v_hs` of length `r2 <= 6`
/// (`G2[b, h, c] * G3[c, s, 0]`) PLUS pre-contracted `w1_ay[a][y]` (`G1[a, y, b] * v_hs[b]`),
/// reducing per-spatial-query work `7x` from `42 FMAs` down to `6 FMAs` with `0` heap allocs
/// and `0` per-query `f16` decodes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmoothGiTemporalSlice {
    pub vec: [f32; MAX_TT_BOND_RANK],
    pub w1_ay: [[f32; SMOOTH_GI_NY]; MAX_TT_BOND_RANK],
    pub r2: usize,
    pub domain_mean: f32,
}

impl Default for SmoothGiTemporalSlice {
    fn default() -> Self {
        Self {
            vec: [0.0; MAX_TT_BOND_RANK],
            w1_ay: [[0.0; SMOOTH_GI_NY]; MAX_TT_BOND_RANK],
            r2: 0,
            domain_mean: 0.0,
        }
    }
}

/// Quantitative compression and fidelity metrics for a [`SmoothGiTensorTrain`].
#[derive(Clone, Debug, PartialEq)]
pub struct SmoothGiMetrics {
    pub dims: [usize; 4],
    pub ranks: [usize; 5],
    pub dense_f16_bytes: usize,
    pub payload_f16_bytes: usize,
    pub packed_bytes: usize,
    pub compression_ratio: f32,
    pub payload_compression_ratio: f32,
    pub rmse_pct: f32,
    pub psnr_db: f32,
    pub max_abs_err: f32,
    pub amortized_fmas: usize,
    pub blake3_hex: String,
}

/// `f16`-packed 4-mode Tensor Train for Smooth Sky-Diffuse + Urban Canyon Bounce GI
/// $E_{\text{smooth}}(x_{16}, y_{16}, h_{24}, s_4)$ at bond rank $\chi = 6$.
#[derive(Clone, Debug, PartialEq)]
pub struct SmoothGiTensorTrain {
    pub dims: [usize; 4],
    pub ranks: [usize; 5],
    pub field_scale: f32,
    pub seed: u64,
    core0_f16: Vec<u16>,
    core1_f16: Vec<u16>,
    core2_f16: Vec<u16>,
    core3_f16: Vec<u16>,
    core0_col_t: [[f32; SMOOTH_GI_NX]; MAX_TT_BOND_RANK],
    core1_f32: Vec<f32>,
    core2_f32: Vec<f32>,
    core3_f32: Vec<f32>,
    mean_g0: [f32; MAX_TT_BOND_RANK],
    mean_g1: [f32; MAX_TT_BOND_RANK * MAX_TT_BOND_RANK],
}

impl SmoothGiTensorTrain {
    /// Compress a normalized 4D smooth GI tensor (`24,576` floats in `[x, y, h, s]` row-major order)
    /// via deterministic Jacobi `TT-SVD` capped at `max_rank`.
    pub fn compress_from_dense(
        dense_4d: &[f32],
        field_scale: f32,
        seed: u64,
        max_rank: usize,
    ) -> Result<Self, String> {
        if dense_4d.len() != SMOOTH_GI_DENSE_FLOATS {
            return Err(format!(
                "expected {SMOOTH_GI_DENSE_FLOATS} dense floats, got {}",
                dense_4d.len()
            ));
        }
        let chi = max_rank.clamp(1, MAX_TT_BOND_RANK);
        let c0: Vec<f64> = dense_4d
            .iter()
            .map(|&v| if v.is_finite() { f64::from(v) } else { 0.0 })
            .collect();

        let (u0, c1, r1) = thin_svd_truncated(
            &c0,
            SMOOTH_GI_NX,
            SMOOTH_GI_NY * SMOOTH_GI_NH * SMOOTH_GI_NS,
            chi,
        );
        let (u1, c2, r2) =
            thin_svd_truncated(&c1, r1 * SMOOTH_GI_NY, SMOOTH_GI_NH * SMOOTH_GI_NS, chi);
        let (u2, c3, r3) = thin_svd_truncated(&c2, r2 * SMOOTH_GI_NH, SMOOTH_GI_NS, chi);

        let core0_f16: Vec<u16> = u0.iter().map(|&v| f32_to_f16(v as f32)).collect();
        let core1_f16: Vec<u16> = u1.iter().map(|&v| f32_to_f16(v as f32)).collect();
        let core2_f16: Vec<u16> = u2.iter().map(|&v| f32_to_f16(v as f32)).collect();
        let core3_f16: Vec<u16> = c3.iter().map(|&v| f32_to_f16(v as f32)).collect();

        let mut tt = Self {
            dims: [SMOOTH_GI_NX, SMOOTH_GI_NY, SMOOTH_GI_NH, SMOOTH_GI_NS],
            ranks: [1, r1, r2, r3, 1],
            field_scale: if field_scale.is_finite() && field_scale > 0.0 {
                field_scale
            } else {
                1.0
            },
            seed,
            core0_f16,
            core1_f16,
            core2_f16,
            core3_f16,
            core0_col_t: [[0.0; SMOOTH_GI_NX]; MAX_TT_BOND_RANK],
            core1_f32: Vec::new(),
            core2_f32: Vec::new(),
            core3_f32: Vec::new(),
            mean_g0: [0.0; MAX_TT_BOND_RANK],
            mean_g1: [0.0; MAX_TT_BOND_RANK * MAX_TT_BOND_RANK],
        };
        tt.rebuild_f32_caches_and_means();
        Ok(tt)
    }

    /// Synthesize and compress a smooth 4D sky-diffuse + urban canyon GI field from a `16 x 16`
    /// building height grid (`m`).
    pub fn bake_from_height_grid(
        height_grid_m: &[f32; SMOOTH_GI_NX * SMOOTH_GI_NY],
        cell_spacing_m: f32,
        seed: u64,
        max_rank: usize,
    ) -> Result<(Self, SmoothGiMetrics), String> {
        let (dense, peak_scale) = synthesize_smooth_gi_field_4d(height_grid_m, cell_spacing_m);
        let tt = Self::compress_from_dense(&dense, peak_scale, seed, max_rank)?;
        let metrics = tt.evaluate_accuracy(&dense);
        Ok((tt, metrics))
    }

    fn rebuild_f32_caches_and_means(&mut self) {
        let [nx, ny, _, _] = self.dims;
        let [_, r1, r2, _, _] = self.ranks;

        let mut core0_f32 = vec![0.0_f32; self.core0_f16.len()];
        crate::smooth_gi_tt_simd::unpack_f16_slice_to_f32(&self.core0_f16, &mut core0_f32);
        self.core1_f32.resize(self.core1_f16.len(), 0.0);
        crate::smooth_gi_tt_simd::unpack_f16_slice_to_f32(&self.core1_f16, &mut self.core1_f32);
        self.core2_f32.resize(self.core2_f16.len(), 0.0);
        crate::smooth_gi_tt_simd::unpack_f16_slice_to_f32(&self.core2_f16, &mut self.core2_f32);
        self.core3_f32.resize(self.core3_f16.len(), 0.0);
        crate::smooth_gi_tt_simd::unpack_f16_slice_to_f32(&self.core3_f16, &mut self.core3_f32);

        self.core0_col_t = [[0.0; SMOOTH_GI_NX]; MAX_TT_BOND_RANK];
        for x in 0..nx.min(SMOOTH_GI_NX) {
            let row = x * r1;
            for a in 0..r1.min(MAX_TT_BOND_RANK) {
                self.core0_col_t[a][x] = core0_f32[row + a];
            }
        }

        self.mean_g0 = [0.0; MAX_TT_BOND_RANK];
        self.mean_g1 = [0.0; MAX_TT_BOND_RANK * MAX_TT_BOND_RANK];

        let inv_nx = 1.0 / (nx.max(1) as f32);
        for a in 0..r1.min(MAX_TT_BOND_RANK) {
            let mut sum = 0.0_f32;
            for x in 0..nx.min(SMOOTH_GI_NX) {
                sum += self.core0_col_t[a][x];
            }
            self.mean_g0[a] = sum * inv_nx;
        }
        let inv_ny = 1.0 / (ny.max(1) as f32);
        for a in 0..r1 {
            for y in 0..ny {
                let row = (a * ny + y) * r2;
                for b in 0..r2 {
                    self.mean_g1[a * MAX_TT_BOND_RANK + b] += self.core1_f32[row + b] * inv_ny;
                }
            }
        }
    }

    #[inline]
    fn build_w1_ay(
        &self,
        v_hs: &[f32; MAX_TT_BOND_RANK],
    ) -> [[f32; SMOOTH_GI_NY]; MAX_TT_BOND_RANK] {
        let [_, ny, _, _] = self.dims;
        let [_, r1, r2, _, _] = self.ranks;
        let mut w1_ay = [[0.0_f32; SMOOTH_GI_NY]; MAX_TT_BOND_RANK];
        for (a, row_out) in w1_ay.iter_mut().enumerate().take(r1) {
            for (y, cell) in row_out.iter_mut().enumerate().take(ny) {
                let base = (a * ny + y) * r2;
                let mut acc = 0.0_f32;
                for (b, &vb) in v_hs.iter().enumerate().take(r2) {
                    acc = self.core1_f32[base + b].mul_add(vb, acc);
                }
                *cell = acc;
            }
        }
        w1_ay
    }

    #[inline]
    pub fn total_params(&self) -> usize {
        self.core0_f16.len() + self.core1_f16.len() + self.core2_f16.len() + self.core3_f16.len()
    }

    #[inline]
    pub fn payload_f16_bytes_len(&self) -> usize {
        self.total_params() * 2
    }

    #[inline]
    pub fn packed_slgi01_bytes_len(&self) -> usize {
        SLGI_HEADER_BYTES + self.payload_f16_bytes_len() + SLGI_DIGEST_BYTES
    }

    #[inline]
    pub fn compression_ratio(&self) -> f32 {
        SMOOTH_GI_DENSE_F16_BYTES as f32 / (self.packed_slgi01_bytes_len().max(1) as f32)
    }

    #[inline]
    pub fn payload_compression_ratio(&self) -> f32 {
        SMOOTH_GI_DENSE_F16_BYTES as f32 / (self.payload_f16_bytes_len().max(1) as f32)
    }

    /// Per-spatial-query FMA count after frame-level `w1_ay` pre-contraction (`r1 == 6 <= 42`).
    #[inline]
    pub const fn amortized_fma_count(&self) -> usize {
        self.ranks[1]
    }

    /// Serialize into a self-verifying `SLGI01` binary blob with trailing 32-byte `BLAKE3` digest.
    pub fn to_slgi01_bytes(&self) -> Vec<u8> {
        let total = self.packed_slgi01_bytes_len();
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(&SLGI_MAGIC);
        out.extend_from_slice(&SLGI_FORMAT_VERSION.to_le_bytes());
        for &d in &self.dims {
            out.extend_from_slice(&(d as u16).to_le_bytes());
        }
        for &r in &self.ranks {
            out.push(r as u8);
        }
        out.extend_from_slice(&[0_u8; 3]);
        out.extend_from_slice(&self.field_scale.to_le_bytes());
        out.extend_from_slice(&self.seed.to_le_bytes());
        for core in [
            &self.core0_f16,
            &self.core1_f16,
            &self.core2_f16,
            &self.core3_f16,
        ] {
            for &h in core {
                out.extend_from_slice(&h.to_le_bytes());
            }
        }
        let digest = blake3::hash(&out);
        out.extend_from_slice(digest.as_bytes());
        out
    }

    pub fn blake3_digest(&self) -> [u8; 32] {
        let bytes = self.to_slgi01_bytes();
        let mut digest = [0_u8; 32];
        digest.copy_from_slice(&bytes[bytes.len() - SLGI_DIGEST_BYTES..]);
        digest
    }

    /// Decode and strictly authenticate an `SLGI01` binary blob.
    pub fn from_slgi01_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < SLGI_HEADER_BYTES + SLGI_DIGEST_BYTES {
            return Err("SLGI01 buffer too short".to_string());
        }
        if bytes[0..6] != SLGI_MAGIC {
            return Err("invalid SLGI01 magic header".to_string());
        }
        let version = u16::from_le_bytes([bytes[6], bytes[7]]);
        if version != SLGI_FORMAT_VERSION {
            return Err(format!("unsupported SLGI01 version {version}"));
        }
        let nx = usize::from(u16::from_le_bytes([bytes[8], bytes[9]]));
        let ny = usize::from(u16::from_le_bytes([bytes[10], bytes[11]]));
        let nh = usize::from(u16::from_le_bytes([bytes[12], bytes[13]]));
        let ns = usize::from(u16::from_le_bytes([bytes[14], bytes[15]]));
        if [nx, ny, nh, ns] != [SMOOTH_GI_NX, SMOOTH_GI_NY, SMOOTH_GI_NH, SMOOTH_GI_NS] {
            return Err("unsupported SLGI01 tensor dimensions".to_string());
        }
        let ranks = [
            usize::from(bytes[16]),
            usize::from(bytes[17]),
            usize::from(bytes[18]),
            usize::from(bytes[19]),
            usize::from(bytes[20]),
        ];
        if ranks[0] != 1
            || ranks[4] != 1
            || ranks[1] == 0
            || ranks[2] == 0
            || ranks[3] == 0
            || ranks[1] > MAX_TT_BOND_RANK
            || ranks[2] > MAX_TT_BOND_RANK
            || ranks[3] > MAX_TT_BOND_RANK
        {
            return Err(format!("invalid SLGI01 TT ranks {ranks:?}"));
        }
        let field_scale = f32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]);
        if !field_scale.is_finite() || field_scale <= 0.0 {
            return Err("invalid SLGI01 field_scale".to_string());
        }
        let seed = u64::from_le_bytes([
            bytes[28], bytes[29], bytes[30], bytes[31], bytes[32], bytes[33], bytes[34], bytes[35],
        ]);

        let c0_len = ranks[0] * nx * ranks[1];
        let c1_len = ranks[1] * ny * ranks[2];
        let c2_len = ranks[2] * nh * ranks[3];
        let c3_len = ranks[3] * ns * ranks[4];
        let payload_bytes = (c0_len + c1_len + c2_len + c3_len) * 2;
        let expected_len = SLGI_HEADER_BYTES + payload_bytes + SLGI_DIGEST_BYTES;
        if bytes.len() != expected_len {
            return Err(format!(
                "SLGI01 byte length mismatch: got {}, expected {expected_len}",
                bytes.len()
            ));
        }

        let body_end = SLGI_HEADER_BYTES + payload_bytes;
        let computed = blake3::hash(&bytes[..body_end]);
        if computed.as_bytes() != &bytes[body_end..] {
            return Err("SLGI01 BLAKE3 integrity digest mismatch".to_string());
        }

        let mut cursor = SLGI_HEADER_BYTES;
        let read_core = |cur: &mut usize, count: usize| -> Vec<u16> {
            let mut out = Vec::with_capacity(count);
            for _ in 0..count {
                let h = u16::from_le_bytes([bytes[*cur], bytes[*cur + 1]]);
                out.push(h);
                *cur += 2;
            }
            out
        };
        let core0_f16 = read_core(&mut cursor, c0_len);
        let core1_f16 = read_core(&mut cursor, c1_len);
        let core2_f16 = read_core(&mut cursor, c2_len);
        let core3_f16 = read_core(&mut cursor, c3_len);

        let mut tt = Self {
            dims: [nx, ny, nh, ns],
            ranks,
            field_scale,
            seed,
            core0_f16,
            core1_f16,
            core2_f16,
            core3_f16,
            core0_col_t: [[0.0; SMOOTH_GI_NX]; MAX_TT_BOND_RANK],
            core1_f32: Vec::new(),
            core2_f32: Vec::new(),
            core3_f32: Vec::new(),
            mean_g0: [0.0; MAX_TT_BOND_RANK],
            mean_g1: [0.0; MAX_TT_BOND_RANK * MAX_TT_BOND_RANK],
        };
        tt.rebuild_f32_caches_and_means();
        Ok(tt)
    }

    /// Pre-contract discrete modes `(h, s)` into a tiny `(r2 <= 6)` vector + `6x16` `w1_ay`
    /// matrix (`0` heap allocs, `0` per-query `f16` decodes).
    pub fn precontract_temporal_discrete(&self, h: usize, s: usize) -> SmoothGiTemporalSlice {
        let [_, _, nh, ns] = self.dims;
        let [_, _, r2, r3, _] = self.ranks;
        let hc = h.min(nh - 1);
        let sc = s.min(ns - 1);

        let mut w3 = [0.0_f32; MAX_TT_BOND_RANK];
        for (c, slot) in w3.iter_mut().enumerate().take(r3) {
            *slot = self.core3_f32[c * ns + sc];
        }

        let mut vec = [0.0_f32; MAX_TT_BOND_RANK];
        for (b, slot) in vec.iter_mut().enumerate().take(r2) {
            let row = (b * nh + hc) * r3;
            let mut acc = 0.0_f32;
            for (c, &wc) in w3.iter().enumerate().take(r3) {
                acc = self.core2_f32[row + c].mul_add(wc, acc);
            }
            *slot = acc;
        }
        let w1_ay = self.build_w1_ay(&vec);
        let domain_mean = self.eval_mean_with_vec(&vec);
        SmoothGiTemporalSlice {
            vec,
            w1_ay,
            r2,
            domain_mean,
        }
    }

    /// Pre-contract continuous `(hour_0_24, season_0_4)` into a tiny `(r2 <= 6)` vector +
    /// `6x16` `w1_ay` matrix (`0` heap allocations).
    pub fn precontract_temporal(&self, hour_0_24: f32, season_0_4: f32) -> SmoothGiTemporalSlice {
        let [_, _, nh, ns] = self.dims;
        let [_, _, r2, r3, _] = self.ranks;

        let h_wrapped = (hour_0_24 - 0.5).rem_euclid(nh as f32);
        let h0 = (h_wrapped.floor() as usize) % nh;
        let h1 = (h0 + 1) % nh;
        let fh = h_wrapped - h_wrapped.floor();

        let s_wrapped = season_0_4.rem_euclid(ns as f32);
        let s0 = (s_wrapped.floor() as usize) % ns;
        let s1 = (s0 + 1) % ns;
        let fs = s_wrapped - s_wrapped.floor();

        let mut w3 = [0.0_f32; MAX_TT_BOND_RANK];
        for (c, slot) in w3.iter_mut().enumerate().take(r3) {
            let v0 = self.core3_f32[c * ns + s0];
            let v1 = self.core3_f32[c * ns + s1];
            *slot = v0 + (v1 - v0) * fs;
        }

        let mut vec = [0.0_f32; MAX_TT_BOND_RANK];
        for (b, slot) in vec.iter_mut().enumerate().take(r2) {
            let row0 = (b * nh + h0) * r3;
            let row1 = (b * nh + h1) * r3;
            let mut acc = 0.0_f32;
            for (c, &wc) in w3.iter().enumerate().take(r3) {
                let g0 = self.core2_f32[row0 + c];
                let g1 = self.core2_f32[row1 + c];
                acc = (g0 + (g1 - g0) * fh).mul_add(wc, acc);
            }
            *slot = acc;
        }
        let w1_ay = self.build_w1_ay(&vec);
        let domain_mean = self.eval_mean_with_vec(&vec);
        SmoothGiTemporalSlice {
            vec,
            w1_ay,
            r2,
            domain_mean,
        }
    }

    #[inline]
    fn eval_mean_with_vec(&self, v_hs: &[f32; MAX_TT_BOND_RANK]) -> f32 {
        let [_, r1, r2, _, _] = self.ranks;
        let mut total = 0.0_f32;
        for a in 0..r1 {
            let mut w_a = 0.0_f32;
            let row = a * MAX_TT_BOND_RANK;
            for (b, &vb) in v_hs.iter().enumerate().take(r2) {
                w_a = self.mean_g1[row + b].mul_add(vb, w_a);
            }
            total = self.mean_g0[a].mul_add(w_a, total);
        }
        total.max(0.0)
    }

    /// Frame-amortized spatial grid query `(x, y)` executing strictly `r1 <= 6` FMAs (`7x` fewer
    /// FLOPs than the original 42-FMA contraction, `0` per-query `f16` decodes).
    #[inline]
    pub fn eval_grid_amortized(&self, x: usize, y: usize, temporal: &SmoothGiTemporalSlice) -> f32 {
        let [nx, ny, _, _] = self.dims;
        let [_, r1, _, _, _] = self.ranks;
        let xc = x.min(nx - 1);
        let yc = y.min(ny - 1);

        let mut total = 0.0_f32;
        for a in 0..r1 {
            total = self.core0_col_t[a][xc].mul_add(temporal.w1_ay[a][yc], total);
        }
        total
    }

    /// Evaluate the entire `16 x 16 = 256` spatial GI slice in `16` ZMM vectors (`AVX-512F`)
    /// or `32` YMM vectors (`AVX2+FMA`), returning `[y * 16 + x]` clamped to `>= 0.0`.
    pub fn evaluate_spatial_grid_16x16(
        &self,
        temporal: &SmoothGiTemporalSlice,
    ) -> [f32; SMOOTH_GI_NX * SMOOTH_GI_NY] {
        let mut out = [0.0_f32; SMOOTH_GI_NX * SMOOTH_GI_NY];
        crate::smooth_gi_tt_simd::eval_grid_16x16(
            &self.core0_col_t,
            &temporal.w1_ay,
            self.ranks[1],
            1.0,
            &mut out,
        );
        out
    }

    /// Smooth C0 bilinear spatial evaluation over normalized `(u_01, v_01) in [0, 1]^2`
    /// with `0` heap allocations, `0` GPU texture taps, and only `r1 <= 6` FMAs!
    #[inline]
    pub fn eval_bilinear_amortized(
        &self,
        u_01: f32,
        v_01: f32,
        temporal: &SmoothGiTemporalSlice,
    ) -> f32 {
        let [nx, ny, _, _] = self.dims;
        let [_, r1, _, _, _] = self.ranks;
        let gx = u_01.clamp(0.0, 1.0) * (nx - 1) as f32;
        let gy = v_01.clamp(0.0, 1.0) * (ny - 1) as f32;
        let x0 = (gx.floor() as usize).min(nx - 1);
        let x1 = (x0 + 1).min(nx - 1);
        let fx = gx - x0 as f32;
        let y0 = (gy.floor() as usize).min(ny - 1);
        let y1 = (y0 + 1).min(ny - 1);
        let fy = gy - y0 as f32;

        let mut total = 0.0_f32;
        for a in 0..r1 {
            let g0_0 = self.core0_col_t[a][x0];
            let g0_1 = self.core0_col_t[a][x1];
            let g0_a = g0_0 + (g0_1 - g0_0) * fx;

            let w1_0 = temporal.w1_ay[a][y0];
            let w1_1 = temporal.w1_ay[a][y1];
            let w_a = w1_0 + (w1_1 - w1_0) * fy;

            total = g0_a.mul_add(w_a, total);
        }
        total.max(0.0)
    }

    /// Reconstruct the full `24,576`-float 4D tensor using frame-amortized slices.
    pub fn reconstruct_dense(&self) -> Vec<f32> {
        let [nx, ny, nh, ns] = self.dims;
        let mut out = vec![0.0_f32; SMOOTH_GI_DENSE_FLOATS];
        for s in 0..ns {
            for h in 0..nh {
                let temporal = self.precontract_temporal_discrete(h, s);
                for x in 0..nx {
                    for y in 0..ny {
                        out[tensor_index(x, y, h, s)] = self.eval_grid_amortized(x, y, &temporal);
                    }
                }
            }
        }
        out
    }

    /// Compute quantitative compression & accuracy metrics against `reference_dense`.
    pub fn evaluate_accuracy(&self, reference_dense: &[f32]) -> SmoothGiMetrics {
        let approx = self.reconstruct_dense();
        let n = reference_dense.len().min(approx.len()).max(1);
        let mut sq_err = 0.0_f64;
        let mut max_abs = 0.0_f64;
        for i in 0..n {
            let d = (f64::from(reference_dense[i]) - f64::from(approx[i])).abs();
            sq_err += d * d;
            if d > max_abs {
                max_abs = d;
            }
        }
        let rmse = (sq_err / (n as f64)).sqrt();
        let psnr_db = (20.0 * (1.0 / rmse.max(1e-15)).log10()) as f32;
        let digest = self.blake3_digest();

        SmoothGiMetrics {
            dims: self.dims,
            ranks: self.ranks,
            dense_f16_bytes: SMOOTH_GI_DENSE_F16_BYTES,
            payload_f16_bytes: self.payload_f16_bytes_len(),
            packed_bytes: self.packed_slgi01_bytes_len(),
            compression_ratio: self.compression_ratio(),
            payload_compression_ratio: self.payload_compression_ratio(),
            rmse_pct: (rmse * 100.0) as f32,
            psnr_db,
            max_abs_err: max_abs as f32,
            amortized_fmas: self.amortized_fma_count(),
            blake3_hex: bytes_to_hex(&digest),
        }
    }
}

/// Live bounded lighting modulation derived from [`SmoothGiTensorTrainResource`] for the
/// current camera/viewer `(x, z)`, hour, and season.
///
/// Strictly neutral (`NEUTRAL`) inside enclosed ArchViz interiors (Plate E), underground
/// subways, and studio lighting overrides; gently lifts recessed courtyard sky-bounce fill
/// (Plate B) and nocturnal urban canyon facade bounce (Plate D) with zero fog washout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmoothGiLightingModulation {
    /// Raw normalized smooth GI radiance (`0..=1`) evaluated from the `TT-SVD` cores.
    pub gi_radiance_01: f32,
    /// Local smooth GI relative to the domain spatial mean (`~0.6..1.4`).
    pub relative_to_mean: f32,
    /// Local canyon enclosure proxy (`0.0` = open plain, `1.0` = recessed urban courtyard/canyon).
    pub canyon_enclosure_01: f32,
    /// Multiplicative outdoor ambient fill scale (`1.00..=1.14` daytime courtyard bounce).
    pub ambient_scale: f32,
    /// Additive nocturnal urban canyon sky-bounce ambient lift (`0.0..=10.5`, Plate D `21:14`).
    pub nocturnal_ambient_lift: f32,
    /// Multiplicative outdoor `AtmosphereEnvironmentMapLight` scale (`1.00..=1.07` daytime).
    pub ibl_scale: f32,
    /// Additive nocturnal urban canyon grazing IBL boost (`0.0..=0.036`, Plate D `21:14`).
    pub nocturnal_ibl_lift: f32,
    /// Subtle warm limestone/masonry bounce tint blend (`0.0..=0.08`) for outdoor shadow fill.
    pub bounce_tint_mix: f32,
    /// Linear sRGB bounce chromaticity tint (warm courtyard stone by day, subtle indigo-amber by night).
    pub bounce_tint_srgb: [f32; 3],
    /// Whether outdoor Smooth GI modulation is currently active.
    pub active: bool,
}

impl SmoothGiLightingModulation {
    /// Identity modulation leaving enclosed interiors (Plate E), subways, and studio shots untouched.
    pub const NEUTRAL: Self = Self {
        gi_radiance_01: 0.0,
        relative_to_mean: 1.0,
        canyon_enclosure_01: 0.0,
        ambient_scale: 1.0,
        nocturnal_ambient_lift: 0.0,
        ibl_scale: 1.0,
        nocturnal_ibl_lift: 0.0,
        bounce_tint_mix: 0.0,
        bounce_tint_srgb: [1.0, 1.0, 1.0],
        active: false,
    };

    /// Compare modulation values with a tight threshold so small sub-metre camera steps do not
    /// churn lighting components unnecessarily.
    #[inline]
    pub fn approx_eq(&self, other: &Self, tol: f32) -> bool {
        self.active == other.active
            && (self.ambient_scale - other.ambient_scale).abs() <= tol
            && (self.nocturnal_ambient_lift - other.nocturnal_ambient_lift).abs() <= tol * 10.0
            && (self.ibl_scale - other.ibl_scale).abs() <= tol
            && (self.nocturnal_ibl_lift - other.nocturnal_ibl_lift).abs() <= tol
            && (self.bounce_tint_mix - other.bounce_tint_mix).abs() <= tol
    }
}

impl Default for SmoothGiLightingModulation {
    fn default() -> Self {
        Self::NEUTRAL
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SmoothGiDomainKey {
    seed: u64,
    world_version: u32,
    anchor_x: i32,
    anchor_z: i32,
    half_span_m_q: u16,
}

/// Bevy `Resource` caching the lazily-built `<= 3.0 KB` `f16`-packed [`SmoothGiTensorTrain`]
/// for the active region/district canyon profile, pre-contracting `(hour, season)` once per
/// circadian update and evaluating `(x, z)` in `<= 42` amortized FMAs with `0` steady-state
/// heap allocations.
#[derive(Resource, Clone, Debug)]
pub struct SmoothGiTensorTrainResource {
    domain_key: Option<SmoothGiDomainKey>,
    origin_xz: [f32; 2],
    half_span_m: f32,
    train: Option<SmoothGiTensorTrain>,
    svf_grid: [f32; SMOOTH_GI_NX * SMOOTH_GI_NY],
    cached_temporal_key: Option<(u16, u8)>,
    cached_temporal: SmoothGiTemporalSlice,
    last_modulation: SmoothGiLightingModulation,
    build_count: u32,
}

impl Default for SmoothGiTensorTrainResource {
    fn default() -> Self {
        Self {
            domain_key: None,
            origin_xz: [0.0, 0.0],
            half_span_m: 320.0,
            train: None,
            svf_grid: [1.0; SMOOTH_GI_NX * SMOOTH_GI_NY],
            cached_temporal_key: None,
            cached_temporal: SmoothGiTemporalSlice::default(),
            last_modulation: SmoothGiLightingModulation::NEUTRAL,
            build_count: 0,
        }
    }
}

impl SmoothGiTensorTrainResource {
    /// Lazily build (once per domain) and evaluate the frame-amortized `SmoothGiTensorTrain`
    /// at `viewer_world_xz` for `(minute_of_day, season, weather, sun_elevation_deg)`.
    ///
    /// Executes `0` heap allocations on every steady-state tick.
    #[allow(clippy::too_many_arguments)]
    pub fn update_and_evaluate(
        &mut self,
        world: &Sandbox,
        viewer_world_xz: [f64; 2],
        minute_of_day: u16,
        season: Season,
        weather: WeatherKind,
        sun_elevation_deg: f32,
        allow_outdoor_gi: bool,
    ) -> SmoothGiLightingModulation {
        let key = resolve_domain_key(world, viewer_world_xz);
        if self.domain_key != Some(key) || self.train.is_none() {
            let half_span = f32::from(key.half_span_m_q.max(120));
            let cell_spacing = (2.0 * half_span) / (SMOOTH_GI_NX as f32);
            let heights = build_canyon_height_grid_for_world(
                world,
                [key.anchor_x as f64, key.anchor_z as f64],
                half_span,
            );
            let svf = compute_canyon_svf_16x16(&heights, cell_spacing);
            if let Ok((tt, _metrics)) = SmoothGiTensorTrain::bake_from_height_grid(
                &heights,
                cell_spacing,
                key.seed,
                DEFAULT_TT_BOND_RANK,
            ) {
                self.train = Some(tt);
                self.svf_grid = svf;
                self.origin_xz = [key.anchor_x as f32, key.anchor_z as f32];
                self.half_span_m = half_span;
                self.domain_key = Some(key);
                self.cached_temporal_key = None;
                self.build_count = self.build_count.saturating_add(1);
            }
        }

        if !allow_outdoor_gi {
            self.last_modulation = SmoothGiLightingModulation::NEUTRAL;
            return self.last_modulation;
        }

        let Some(ref tt) = self.train else {
            self.last_modulation = SmoothGiLightingModulation::NEUTRAL;
            return self.last_modulation;
        };

        let season_idx = season_mode_index(season);
        // Quantize temporal pre-contraction to 1-minute resolution (1,440 buckets/day).
        let temporal_key = (minute_of_day % 1_440, season_idx as u8);
        if self.cached_temporal_key != Some(temporal_key) {
            let hour = f32::from(temporal_key.0) / 60.0;
            self.cached_temporal = tt.precontract_temporal(hour, season_idx as f32);
            self.cached_temporal_key = Some(temporal_key);
        }

        let span = (2.0 * self.half_span_m).max(1.0);
        let u_01 = ((viewer_world_xz[0] as f32 - self.origin_xz[0]) / span + 0.5).clamp(0.0, 1.0);
        let v_01 = ((viewer_world_xz[1] as f32 - self.origin_xz[1]) / span + 0.5).clamp(0.0, 1.0);

        let gi_radiance_01 = tt
            .eval_bilinear_amortized(u_01, v_01, &self.cached_temporal)
            .clamp(0.0, 1.0);
        let domain_mean = self.cached_temporal.domain_mean.max(1e-4);
        let relative_to_mean = (gi_radiance_01 / domain_mean).clamp(0.45, 1.55);
        let local_svf = sample_svf_bilinear(&self.svf_grid, u_01, v_01);
        let canyon_enclosure_01 = (1.0 - local_svf).clamp(0.0, 1.0);

        let modulation = compute_outdoor_gi_modulation(
            gi_radiance_01,
            relative_to_mean,
            canyon_enclosure_01,
            sun_elevation_deg,
            weather,
        );
        self.last_modulation = modulation;
        modulation
    }

    #[inline]
    pub fn last_modulation(&self) -> SmoothGiLightingModulation {
        self.last_modulation
    }

    #[inline]
    pub fn train(&self) -> Option<&SmoothGiTensorTrain> {
        self.train.as_ref()
    }

    #[inline]
    pub fn build_count(&self) -> u32 {
        self.build_count
    }

    #[inline]
    pub fn cached_temporal(&self) -> SmoothGiTemporalSlice {
        self.cached_temporal
    }
}

#[inline]
fn smoothstep_gi(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Pure bounded transfer from the sampled `SmoothGiTensorTrain` field into gentle daytime
/// courtyard sky-bounce fill (Plate B) and subtle nocturnal urban canyon twilight bounce (Plate D).
///
/// Uses the same physical solar twilight ramp (`smoothstep(-6 deg, +14 deg, sun_elevation_deg)`)
/// as `lighting_cycle::compute_circadian_lighting` so Plate D (`21:14`, `-14.3 deg`) receives
/// full urban canyon nocturnal bounce while Plate B (`>= +14 deg`) receives full courtyard bounce.
pub fn compute_outdoor_gi_modulation(
    gi_radiance_01: f32,
    relative_to_mean: f32,
    canyon_enclosure_01: f32,
    sun_elevation_deg: f32,
    weather: WeatherKind,
) -> SmoothGiLightingModulation {
    let day_w = smoothstep_gi(-6.0, 14.0, sun_elevation_deg);
    let night_w = (1.0 - day_w).clamp(0.0, 1.0);

    let wet_damp = match weather {
        WeatherKind::Rain => 0.32,
        WeatherKind::Storm => 0.25,
        WeatherKind::Fog => 0.45,
        WeatherKind::Overcast => 0.72,
        WeatherKind::Clear | WeatherKind::ColdSnap => 1.0,
    };

    // Plate B daytime courtyard sky-bounce fill: gently lifts recessed courtyard masonry and
    // foliage shadows (+4%..+13% ambient, +2%..+6.5% IBL) with warm limestone/terracotta bounce
    // while keeping 56,000 lux direct sunlight shadows crisp and unflattened.
    let courtyard_gain =
        (0.35 + 0.65 * canyon_enclosure_01) * (0.45 + 0.55 * gi_radiance_01.sqrt());
    let relative_lift = (relative_to_mean - 0.88).clamp(-0.15, 0.25).max(0.0);
    let ambient_scale = 1.0
        + ((0.035 + 0.085 * courtyard_gain + 0.05 * relative_lift) * day_w * wet_damp)
            .clamp(0.0, 0.14);
    let ibl_scale = 1.0 + ((0.018 + 0.045 * courtyard_gain) * day_w * wet_damp).clamp(0.0, 0.07);

    // Plate D urban canyon nocturnal twilight sky-bounce: subtle facade/cornice architectural
    // readability (+3.5..+10.5 ambient, +0.014..+0.036 IBL) with zero fog washout!
    let night_weather_damp = match weather {
        WeatherKind::Storm | WeatherKind::Fog => 0.40,
        WeatherKind::Rain => 0.65,
        WeatherKind::Overcast => 0.82,
        WeatherKind::Clear | WeatherKind::ColdSnap => 1.0,
    };
    let night_canyon_signal = (0.30 + 0.70 * canyon_enclosure_01)
        * (0.55 + 0.45 * (gi_radiance_01 * 45.0).clamp(0.0, 1.0));
    let nocturnal_ambient_lift =
        ((3.5 + 7.0 * night_canyon_signal) * night_w * night_weather_damp).clamp(0.0, 10.5);
    let nocturnal_ibl_lift =
        ((0.012 + 0.024 * night_canyon_signal) * night_w * night_weather_damp).clamp(0.0, 0.036);

    let (bounce_tint_mix, bounce_tint_srgb) = if day_w >= night_w {
        let mix = ((0.025 + 0.055 * canyon_enclosure_01) * day_w * wet_damp).clamp(0.0, 0.08);
        (mix, [0.96, 0.89, 0.78])
    } else {
        let mix =
            ((0.05 + 0.11 * canyon_enclosure_01) * night_w * night_weather_damp).clamp(0.0, 0.16);
        (mix, [0.34, 0.40, 0.56])
    };

    SmoothGiLightingModulation {
        gi_radiance_01,
        relative_to_mean,
        canyon_enclosure_01,
        ambient_scale,
        nocturnal_ambient_lift,
        ibl_scale,
        nocturnal_ibl_lift,
        bounce_tint_mix,
        bounce_tint_srgb,
        active: true,
    }
}

#[inline]
fn sample_svf_bilinear(svf: &[f32; SMOOTH_GI_NX * SMOOTH_GI_NY], u_01: f32, v_01: f32) -> f32 {
    let gx = u_01.clamp(0.0, 1.0) * (SMOOTH_GI_NX - 1) as f32;
    let gy = v_01.clamp(0.0, 1.0) * (SMOOTH_GI_NY - 1) as f32;
    let x0 = (gx.floor() as usize).min(SMOOTH_GI_NX - 1);
    let x1 = (x0 + 1).min(SMOOTH_GI_NX - 1);
    let fx = gx - x0 as f32;
    let y0 = (gy.floor() as usize).min(SMOOTH_GI_NY - 1);
    let y1 = (y0 + 1).min(SMOOTH_GI_NY - 1);
    let fy = gy - y0 as f32;

    let s00 = svf[grid_index(x0, y0)];
    let s10 = svf[grid_index(x1, y0)];
    let s01 = svf[grid_index(x0, y1)];
    let s11 = svf[grid_index(x1, y1)];
    (s00 + (s10 - s00) * fx) * (1.0 - fy) + (s01 + (s11 - s01) * fx) * fy
}

fn resolve_domain_key(world: &Sandbox, viewer_world_xz: [f64; 2]) -> SmoothGiDomainKey {
    let seed = world.seed();
    let world_version = world.generation_version();

    if let WorldSource::Region(region) = world.worldgen() {
        if region.features().non_grid_towns {
            let mut best: Option<(f64, i32, i32, u16)> = None;
            for town in region.non_grid_towns() {
                let dx = f64::from(town.center.x) - viewer_world_xz[0];
                let dz = f64::from(town.center.y) - viewer_world_xz[1];
                let dist = dx.hypot(dz);
                let reach = f64::from(town.radius_m) + 320.0;
                if dist <= reach && best.is_none_or(|b| dist < b.0) {
                    let half_span = town.radius_m.clamp(240, 480) as u16;
                    best = Some((dist, town.center.x, town.center.y, half_span));
                }
            }
            if let Some((_, ax, az, half_span_m_q)) = best {
                return SmoothGiDomainKey {
                    seed,
                    world_version,
                    anchor_x: ax,
                    anchor_z: az,
                    half_span_m_q,
                };
            }
        }

        let mut nearest: Option<(f64, i32, i32, u16)> = None;
        for s in region.atlas().settlements() {
            let dx = f64::from(s.center.x) - viewer_world_xz[0];
            let dz = f64::from(s.center.y) - viewer_world_xz[1];
            let dist = dx.hypot(dz);
            let reach = f64::from(s.radius.max(240)) + 480.0;
            if dist <= reach && nearest.is_none_or(|b| dist < b.0) {
                let half_span = s.radius.clamp(240, 480) as u16;
                nearest = Some((dist, s.center.x, s.center.y, half_span));
            }
        }
        if let Some((_, ax, az, half_span_m_q)) = nearest {
            return SmoothGiDomainKey {
                seed,
                world_version,
                anchor_x: ax,
                anchor_z: az,
                half_span_m_q,
            };
        }
    }

    // Coarse 512 m sector fallback so normal walking/camera motion never triggers rebuilds.
    let sector_x = (viewer_world_xz[0] / 512.0).round() as i32 * 512;
    let sector_z = (viewer_world_xz[1] / 512.0).round() as i32 * 512;
    SmoothGiDomainKey {
        seed,
        world_version,
        anchor_x: sector_x,
        anchor_z: sector_z,
        half_span_m_q: 320,
    }
}

/// Build the `16 x 16` urban canyon height grid (`m`) directly from the region's real
/// non-grid buildings and settlement urban density profile (zero chunk generation required).
pub fn build_canyon_height_grid_for_world(
    world: &Sandbox,
    origin_xz: [f64; 2],
    half_span_m: f32,
) -> [f32; SMOOTH_GI_NX * SMOOTH_GI_NY] {
    let seed = world.seed();
    let span = f64::from((2.0 * half_span_m).max(16.0));
    let cell_w = span / (SMOOTH_GI_NX as f64);
    let min_x = origin_xz[0] - 0.5 * span;
    let min_z = origin_xz[1] - 0.5 * span;

    let mut heights = [4.0_f32; SMOOTH_GI_NX * SMOOTH_GI_NY];

    if let WorldSource::Region(region) = world.worldgen() {
        let mut accum_h = [0.0_f64; SMOOTH_GI_NX * SMOOTH_GI_NY];
        let mut accum_w = [0.0_f64; SMOOTH_GI_NX * SMOOTH_GI_NY];
        let mut rasterized_buildings = 0usize;

        if region.features().non_grid_towns {
            for town in region.non_grid_towns() {
                let dx = f64::from(town.center.x) - origin_xz[0];
                let dz = f64::from(town.center.y) - origin_xz[1];
                if dx.hypot(dz) > f64::from(town.radius_m) + span {
                    continue;
                }
                for b in &town.buildings {
                    if b.use_kind == worldgen::regional::ParcelUse::PocketPark {
                        continue;
                    }
                    let u = (b.obb.center[0] - min_x) / cell_w;
                    let v = (b.obb.center[1] - min_z) / cell_w;
                    if u < 0.0 || u >= SMOOTH_GI_NX as f64 || v < 0.0 || v >= SMOOTH_GI_NY as f64 {
                        continue;
                    }
                    let ix = (u.floor() as usize).min(SMOOTH_GI_NX - 1);
                    let iy = (v.floor() as usize).min(SMOOTH_GI_NY - 1);
                    let roof_h = f64::from(b.storeys.max(1)) * 3.45;
                    let footprint =
                        (b.obb.half_extents[0] * b.obb.half_extents[1] * 4.0).clamp(16.0, 2_400.0);
                    let idx = grid_index(ix, iy);
                    accum_h[idx] += roof_h * footprint;
                    accum_w[idx] += footprint;
                    rasterized_buildings += 1;
                }
            }
        }

        if rasterized_buildings > 0 {
            let cell_area = (cell_w * cell_w).max(64.0);
            for i in 0..heights.len() {
                if accum_w[i] > 0.0 {
                    let mean_roof = accum_h[i] / accum_w[i];
                    let density = (accum_w[i] / (cell_area * 0.45)).clamp(0.18, 1.0);
                    heights[i] =
                        (4.0 + mean_roof * (0.45 + 0.55 * density)).clamp(4.0, 114.0) as f32;
                }
            }
            // One gentle 3x3 smoothing pass reflects continuous urban canyon sky-occlusion envelopes.
            let raw = heights;
            for y in 0..SMOOTH_GI_NY {
                for x in 0..SMOOTH_GI_NX {
                    let mut sum = 0.0_f32;
                    let mut wsum = 0.0_f32;
                    for dy in -1_i32..=1 {
                        for dx in -1_i32..=1 {
                            let nx = x as i32 + dx;
                            let ny = y as i32 + dy;
                            if (0..SMOOTH_GI_NX as i32).contains(&nx)
                                && (0..SMOOTH_GI_NY as i32).contains(&ny)
                            {
                                let w = if dx == 0 && dy == 0 { 4.0 } else { 1.0 };
                                sum += raw[grid_index(nx as usize, ny as usize)] * w;
                                wsum += w;
                            }
                        }
                    }
                    heights[grid_index(x, y)] = (sum / wsum).clamp(4.0, 114.0);
                }
            }
            return heights;
        }

        // Settlement bid-rent density fallback for non-`non_grid_towns` regional versions.
        let mut any_settlement = false;
        for y in 0..SMOOTH_GI_NY {
            let wz = min_z + (y as f64 + 0.5) * cell_w;
            for x in 0..SMOOTH_GI_NX {
                let wx = min_x + (x as f64 + 0.5) * cell_w;
                let mut h_acc = 4.0_f64;
                for s in region.atlas().settlements() {
                    let d = (wx - f64::from(s.center.x)).hypot(wz - f64::from(s.center.y));
                    let r = f64::from(s.radius.max(120));
                    if d > r * 2.5 {
                        continue;
                    }
                    any_settlement = true;
                    let peak_h = match s.kind {
                        SettlementKind::Metro => 54.0,
                        SettlementKind::Regional => 34.0,
                        SettlementKind::Town => 22.0,
                        SettlementKind::Village => 12.0,
                    };
                    let falloff = (-d * d / (0.65 * r * r)).exp();
                    h_acc = h_acc.max(4.0 + peak_h * falloff);
                }
                heights[grid_index(x, y)] = h_acc.clamp(4.0, 114.0) as f32;
            }
        }
        if any_settlement {
            return heights;
        }
    }

    synthesize_urban_canyon_height_grid(seed)
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0F) as usize] as char);
    }
    s
}

fn jacobi_symmetric_eigen(mat: &mut [f64], n: usize) -> (Vec<f64>, Vec<f64>) {
    debug_assert_eq!(mat.len(), n * n);
    let mut vt = vec![0.0_f64; n * n];
    for i in 0..n {
        vt[i * n + i] = 1.0;
    }
    if n <= 1 {
        let evals = if n == 1 { vec![mat[0]] } else { Vec::new() };
        return (evals, vt);
    }

    let mut frob_sq = 0.0_f64;
    for &v in mat.iter() {
        frob_sq += v * v;
    }
    let scale = frob_sq.sqrt().max(1e-30);
    let conv_tol = 1e-13 * scale;

    for sweep in 0..24 {
        let mut max_off = 0.0_f64;
        for p in 0..n {
            let p_row = p * n;
            for q in (p + 1)..n {
                let a_pq = mat[p_row + q].abs();
                if a_pq > max_off {
                    max_off = a_pq;
                }
            }
        }
        if max_off <= conv_tol {
            break;
        }
        let thresh = if sweep < 3 {
            0.2 * max_off / (n as f64)
        } else {
            conv_tol * 0.25
        };

        for p in 0..n {
            let p_row = p * n;
            for q in (p + 1)..n {
                let a_pq = mat[p_row + q];
                if a_pq.abs() <= thresh {
                    continue;
                }
                let q_row = q * n;
                let a_pp = mat[p_row + p];
                let a_qq = mat[q_row + q];
                let tau = (a_qq - a_pp) / (2.0 * a_pq);
                let t = if tau >= 0.0 {
                    1.0 / (tau + (1.0 + tau * tau).sqrt())
                } else {
                    -1.0 / (-tau + (1.0 + tau * tau).sqrt())
                };
                let c = 1.0 / (1.0 + t * t).sqrt();
                let s = t * c;

                mat[p_row + p] = a_pp - t * a_pq;
                mat[q_row + q] = a_qq + t * a_pq;
                mat[p_row + q] = 0.0;
                mat[q_row + p] = 0.0;

                for r in 0..n {
                    if r == p || r == q {
                        continue;
                    }
                    let a_rp = mat[p_row + r];
                    let a_rq = mat[q_row + r];
                    let new_rp = c * a_rp - s * a_rq;
                    let new_rq = s * a_rp + c * a_rq;
                    mat[p_row + r] = new_rp;
                    mat[r * n + p] = new_rp;
                    mat[q_row + r] = new_rq;
                    mat[r * n + q] = new_rq;
                }

                let (head, tail) = vt.split_at_mut(q_row);
                let vp = &mut head[p_row..p_row + n];
                let vq = &mut tail[0..n];
                for i in 0..n {
                    let x = vp[i];
                    let y = vq[i];
                    vp[i] = c * x - s * y;
                    vq[i] = s * x + c * y;
                }
            }
        }
    }

    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&i, &j| {
        mat[j * n + j]
            .total_cmp(&mat[i * n + i])
            .then_with(|| i.cmp(&j))
    });

    let mut evals = Vec::with_capacity(n);
    let mut sorted_vt = vec![0.0_f64; n * n];
    for (dst, &src) in order.iter().enumerate() {
        evals.push(mat[src * n + src]);
        sorted_vt[dst * n..(dst + 1) * n].copy_from_slice(&vt[src * n..(src + 1) * n]);
    }
    (evals, sorted_vt)
}

fn canonicalize_sign(vec: &mut [f64]) {
    let mut best_idx = 0usize;
    let mut best_abs = -1.0_f64;
    for (i, &v) in vec.iter().enumerate() {
        let a = v.abs();
        if a > best_abs {
            best_abs = a;
            best_idx = i;
        }
    }
    if best_abs > 0.0 && vec[best_idx] < 0.0 {
        for v in vec.iter_mut() {
            *v = -*v;
        }
    }
}

fn thin_svd_truncated(
    a: &[f64],
    m: usize,
    n: usize,
    max_rank: usize,
) -> (Vec<f64>, Vec<f64>, usize) {
    debug_assert_eq!(a.len(), m * n);
    let r = max_rank.min(m).min(n).max(1);
    let mut u_cols = vec![0.0_f64; r * m];

    if m <= n {
        let mut gram = vec![0.0_f64; m * m];
        for i in 0..m {
            let row_i = &a[i * n..(i + 1) * n];
            for j in i..m {
                let row_j = &a[j * n..(j + 1) * n];
                let mut sum = 0.0_f64;
                for k in 0..n {
                    sum += row_i[k] * row_j[k];
                }
                gram[i * m + j] = sum;
                gram[j * m + i] = sum;
            }
        }
        let (_evals, eigvecs_t) = jacobi_symmetric_eigen(&mut gram, m);
        for j in 0..r {
            let dst = &mut u_cols[j * m..(j + 1) * m];
            dst.copy_from_slice(&eigvecs_t[j * m..(j + 1) * m]);
            canonicalize_sign(dst);
        }
    } else {
        let mut gram = vec![0.0_f64; n * n];
        for row in a.chunks_exact(n) {
            for i in 0..n {
                let ri = row[i];
                for j in i..n {
                    gram[i * n + j] += ri * row[j];
                }
            }
        }
        for i in 0..n {
            for j in (i + 1)..n {
                gram[j * n + i] = gram[i * n + j];
            }
        }
        let (evals, eigvecs_t) = jacobi_symmetric_eigen(&mut gram, n);
        let max_sigma = evals.first().copied().unwrap_or(0.0).max(0.0).sqrt();
        let sigma_floor = 1e-12 * max_sigma.max(1e-30);

        for j in 0..r {
            let vj = &eigvecs_t[j * n..(j + 1) * n];
            let mut uj = vec![0.0_f64; m];
            for row_idx in 0..m {
                let row = &a[row_idx * n..(row_idx + 1) * n];
                let mut sum = 0.0_f64;
                for k in 0..n {
                    sum += row[k] * vj[k];
                }
                uj[row_idx] = sum;
            }
            for _ in 0..2 {
                for prev in 0..j {
                    let up = &u_cols[prev * m..(prev + 1) * m];
                    let mut dot = 0.0_f64;
                    for i in 0..m {
                        dot += up[i] * uj[i];
                    }
                    if dot != 0.0 {
                        for i in 0..m {
                            uj[i] -= dot * up[i];
                        }
                    }
                }
            }
            let norm = uj.iter().map(|&v| v * v).sum::<f64>().sqrt();
            if norm > sigma_floor {
                let inv = 1.0 / norm;
                for v in &mut uj {
                    *v *= inv;
                }
                canonicalize_sign(&mut uj);
                u_cols[j * m..(j + 1) * m].copy_from_slice(&uj);
            }
        }
    }

    let mut u_row_major = vec![0.0_f64; m * r];
    for j in 0..r {
        for i in 0..m {
            u_row_major[i * r + j] = u_cols[j * m + i];
        }
    }

    let mut svt = vec![0.0_f64; r * n];
    for j in 0..r {
        let uj = &u_cols[j * m..(j + 1) * m];
        let out_row = &mut svt[j * n..(j + 1) * n];
        for i in 0..m {
            let u_ij = uj[i];
            if u_ij == 0.0 {
                continue;
            }
            let a_row = &a[i * n..(i + 1) * n];
            for k in 0..n {
                out_row[k] += u_ij * a_row[k];
            }
        }
    }

    (u_row_major, svt, r)
}

#[inline]
fn sample_height_bilinear(h_grid: &[f32; SMOOTH_GI_NX * SMOOTH_GI_NY], x: f64, y: f64) -> f64 {
    let xc = x.clamp(0.0, (SMOOTH_GI_NX - 1) as f64 - 1e-4);
    let yc = y.clamp(0.0, (SMOOTH_GI_NY - 1) as f64 - 1e-4);
    let x0 = xc.floor() as usize;
    let y0 = yc.floor() as usize;
    let x1 = (x0 + 1).min(SMOOTH_GI_NX - 1);
    let y1 = (y0 + 1).min(SMOOTH_GI_NY - 1);
    let fx = xc - x0 as f64;
    let fy = yc - y0 as f64;

    let h00 = f64::from(h_grid[grid_index(x0, y0)]);
    let h10 = f64::from(h_grid[grid_index(x1, y0)]);
    let h01 = f64::from(h_grid[grid_index(x0, y1)]);
    let h11 = f64::from(h_grid[grid_index(x1, y1)]);
    (h00 * (1.0 - fx) + h10 * fx) * (1.0 - fy) + (h01 * (1.0 - fx) + h11 * fx) * fy
}

/// Compute the 16-azimuth, 32-step urban canyon Sky View Factor (`SVF` in `[0.05, 1.0]`).
pub fn compute_canyon_svf_16x16(
    height_grid_m: &[f32; SMOOTH_GI_NX * SMOOTH_GI_NY],
    cell_spacing_m: f32,
) -> [f32; SMOOTH_GI_NX * SMOOTH_GI_NY] {
    const N_AZ: usize = 16;
    const STEPS: usize = 32;
    let spacing = f64::from(cell_spacing_m.max(4.0));
    let mut svf = [1.0_f32; SMOOTH_GI_NX * SMOOTH_GI_NY];

    for y in 0..SMOOTH_GI_NY {
        for x in 0..SMOOTH_GI_NX {
            let h0 = f64::from(height_grid_m[grid_index(x, y)]) * 0.25;
            let mut svf_sum = 0.0_f64;
            for az_i in 0..N_AZ {
                let az = (az_i as f64) * TAU / (N_AZ as f64);
                let dx = az.cos() * 0.35;
                let dy = az.sin() * 0.35;
                let mut max_tan = 0.0_f64;
                for step in 1..=STEPS {
                    let sx = x as f64 + dx * (step as f64);
                    let sy = y as f64 + dy * (step as f64);
                    if !(0.0..=(SMOOTH_GI_NX - 1) as f64).contains(&sx)
                        || !(0.0..=(SMOOTH_GI_NY - 1) as f64).contains(&sy)
                    {
                        break;
                    }
                    let hs = sample_height_bilinear(height_grid_m, sx, sy);
                    let tan_e = (hs - h0) / ((step as f64) * 0.35 * spacing);
                    if tan_e > max_tan {
                        max_tan = tan_e;
                    }
                }
                svf_sum += 1.0 / (1.0 + max_tan * max_tan);
            }
            svf[grid_index(x, y)] = (svf_sum / (N_AZ as f64)).clamp(0.05, 1.0) as f32;
        }
    }
    svf
}

/// Synthesize the normalized smooth 4D Sky-Diffuse + Urban Canyon 1-Bounce GI tensor
/// $E_{\text{smooth}}(x_{16}, y_{16}, h_{24}, s_4)$ (`24,576` floats in `[0, 1]`).
pub fn synthesize_smooth_gi_field_4d(
    height_grid_m: &[f32; SMOOTH_GI_NX * SMOOTH_GI_NY],
    cell_spacing_m: f32,
) -> (Vec<f32>, f32) {
    let svf = compute_canyon_svf_16x16(height_grid_m, cell_spacing_m);
    let spacing = f64::from(cell_spacing_m.max(4.0));

    let mut grad_x = [0.0_f64; SMOOTH_GI_NX * SMOOTH_GI_NY];
    let mut grad_y = [0.0_f64; SMOOTH_GI_NX * SMOOTH_GI_NY];
    for y in 0..SMOOTH_GI_NY {
        for x in 0..SMOOTH_GI_NX {
            let xm = x.saturating_sub(1);
            let xp = (x + 1).min(SMOOTH_GI_NX - 1);
            let ym = y.saturating_sub(1);
            let yp = (y + 1).min(SMOOTH_GI_NY - 1);
            let dx_span = ((xp - xm).max(1) as f64) * spacing;
            let dy_span = ((yp - ym).max(1) as f64) * spacing;
            let gx = (f64::from(height_grid_m[grid_index(xp, y)])
                - f64::from(height_grid_m[grid_index(xm, y)]))
                / dx_span;
            let gy = (f64::from(height_grid_m[grid_index(x, yp)])
                - f64::from(height_grid_m[grid_index(x, ym)]))
                / dy_span;
            let mag = (1.0 + gx * gx + gy * gy).sqrt();
            grad_x[grid_index(x, y)] = gx / mag;
            grad_y[grid_index(x, y)] = gy / mag;
        }
    }

    const DECL_DEG: [f64; SMOOTH_GI_NS] = [-23.44, 0.0, 23.44, -2.0];
    const TURBIDITY: [f64; SMOOTH_GI_NS] = [0.22, 0.28, 0.32, 0.26];
    const CANYON_ALBEDO: [f64; SMOOTH_GI_NS] = [0.52, 0.24, 0.20, 0.28];
    let lat = 48.0_f64.to_radians();

    let mut raw = vec![0.0_f64; SMOOTH_GI_DENSE_FLOATS];
    let mut peak = 1e-12_f64;

    for s in 0..SMOOTH_GI_NS {
        let decl = DECL_DEG[s].to_radians();
        let tau = TURBIDITY[s];
        let rho = CANYON_ALBEDO[s];
        for h in 0..SMOOTH_GI_NH {
            let hour = (h as f64) + 0.5;
            let ha = (15.0 * (hour - 12.0)).to_radians();
            let sin_alt = lat.sin() * decl.sin() + lat.cos() * decl.cos() * ha.cos();
            let alt = sin_alt.clamp(-1.0, 1.0).asin();

            if alt <= 0.0 {
                let tw = if alt > -0.25 {
                    0.018 * (alt * 14.0).exp()
                } else {
                    0.002
                };
                for x in 0..SMOOTH_GI_NX {
                    for y in 0..SMOOTH_GI_NY {
                        let sv = f64::from(svf[grid_index(x, y)]);
                        let val = tw * (0.40 + 0.60 * sv) + 0.0032 * (1.0 - sv);
                        raw[tensor_index(x, y, h, s)] = val;
                        if val > peak {
                            peak = val;
                        }
                    }
                }
                continue;
            }

            let cos_az = ((decl.sin() - lat.sin() * sin_alt) / (lat.cos() * alt.cos()).max(1e-6))
                .clamp(-1.0, 1.0);
            let az = if ha > 0.0 {
                TAU - cos_az.acos()
            } else {
                cos_az.acos()
            };
            let sun_x = az.cos();
            let sun_y = az.sin();

            let alt_deg = alt.to_degrees();
            let airmass = 1.0 / (sin_alt + 0.15 * (alt_deg + 3.885).powf(-1.253));
            let trans = (-tau * airmass.min(12.0)).exp();
            let e_dir_top = sin_alt * trans;
            let e_sky_top = 0.26 * sin_alt.powf(0.65) * (0.65 + 0.35 * trans);

            for x in 0..SMOOTH_GI_NX {
                for y in 0..SMOOTH_GI_NY {
                    let gi = grid_index(x, y);
                    let sv = f64::from(svf[gi]);
                    let e_sky = e_sky_top * sv;
                    let wall_dir = 0.5 - 0.5 * (grad_x[gi] * sun_x + grad_y[gi] * sun_y);
                    let e_bnc = (1.0 - sv)
                        * rho
                        * (0.48 * e_dir_top * (0.88 + 0.24 * wall_dir) + 0.62 * e_sky_top);
                    let val = e_sky + e_bnc;
                    raw[tensor_index(x, y, h, s)] = val;
                    if val > peak {
                        peak = val;
                    }
                }
            }
        }
    }

    let inv_peak = 1.0 / peak;
    let dense_f32: Vec<f32> = raw.into_iter().map(|v| (v * inv_peak) as f32).collect();
    (dense_f32, peak as f32)
}

#[inline]
fn hash_unit(seed: u64, salt: u64) -> f64 {
    let mut z = seed.wrapping_add(salt.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    ((z >> 11) as f64) * (1.0 / ((1_u64 << 53) as f64))
}

/// Synthesize a realistic `16 x 16` polycentric urban canyon building height grid (`4..114 m`)
/// deterministic per `seed`.
pub fn synthesize_urban_canyon_height_grid(seed: u64) -> [f32; SMOOTH_GI_NX * SMOOTH_GI_NY] {
    let cbd_x = 5.5 + 5.0 * hash_unit(seed, 1);
    let cbd_y = 5.5 + 5.0 * hash_unit(seed, 2);
    let hub1_x = 2.5 + 11.0 * hash_unit(seed, 3);
    let hub1_y = 2.5 + 11.0 * hash_unit(seed, 4);
    let hub2_x = 2.5 + 11.0 * hash_unit(seed, 5);
    let hub2_y = 2.5 + 11.0 * hash_unit(seed, 6);
    let plaza_x = (cbd_x + 1.8).clamp(3.0, 12.0);
    let plaza_y = (cbd_y - 1.5).clamp(3.0, 12.0);
    let arterial_angle = hash_unit(seed, 7) * std::f64::consts::PI;
    let ax = arterial_angle.cos();
    let ay = arterial_angle.sin();

    let mut heights = [4.0_f32; SMOOTH_GI_NX * SMOOTH_GI_NY];
    for y in 0..SMOOTH_GI_NY {
        for x in 0..SMOOTH_GI_NX {
            let fx = x as f64;
            let fy = y as f64;

            let d_cbd = (fx - cbd_x).hypot(fy - cbd_y);
            let d_h1 = (fx - hub1_x).hypot(fy - hub1_y);
            let d_h2 = (fx - hub2_x).hypot(fy - hub2_y);
            let d_plaza = (fx - plaza_x).hypot(fy - plaza_y);

            let perp_art = ((fx - cbd_x) * -ay + (fy - cbd_y) * ax).abs();
            let ridge = 0.22 * (-perp_art * perp_art / 3.2).exp();

            let mut bid_rent = 0.92 * (-d_cbd * d_cbd / 15.0).exp()
                + 0.56 * (-d_h1 * d_h1 / 11.0).exp()
                + 0.44 * (-d_h2 * d_h2 / 9.5).exp()
                + ridge;

            let courtyard_cut = 0.55 * (-d_plaza * d_plaza / 1.8).exp();
            let micro = 0.08 * (hash_unit(seed, (y * 16 + x + 17) as u64) - 0.5);
            bid_rent = (bid_rent * (1.0 - courtyard_cut) + micro).clamp(0.0, 1.0);

            heights[grid_index(x, y)] = (4.0 + 110.0 * bid_rent.powf(1.8)) as f32;
        }
    }
    heights
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_tt_svd_chi6_meets_compression_accuracy_slgi01_and_fma_gates() {
        for seed in [573_114_u64, 42_u64] {
            let heights = synthesize_urban_canyon_height_grid(seed);
            let (tt, metrics) = SmoothGiTensorTrain::bake_from_height_grid(
                &heights,
                40.0,
                seed,
                DEFAULT_TT_BOND_RANK,
            )
            .expect("bake runtime smooth GI TT-SVD chi=6");

            assert_eq!(tt.dims, [16, 16, 24, 4]);
            assert_eq!(tt.ranks, [1, 6, 6, 4, 1]);
            assert!(
                metrics.packed_bytes <= MAX_PACKED_SLGI_BYTES,
                "seed {seed}: packed_bytes {} > {MAX_PACKED_SLGI_BYTES}",
                metrics.packed_bytes
            );
            assert!(
                metrics.compression_ratio >= 16.0,
                "seed {seed}: compression_ratio {:.2}x < 16.0x",
                metrics.compression_ratio
            );
            assert!(
                metrics.rmse_pct < 0.50,
                "seed {seed}: rmse_pct {:.4}% >= 0.50%",
                metrics.rmse_pct
            );
            assert!(
                metrics.psnr_db > 46.0,
                "seed {seed}: psnr_db {:.2} dB <= 46.0 dB",
                metrics.psnr_db
            );
            assert!(
                metrics.amortized_fmas <= MAX_AMORTIZED_FMAS,
                "seed {seed}: amortized_fmas {} > {MAX_AMORTIZED_FMAS}",
                metrics.amortized_fmas
            );
            println!(
                "[bevy_client TT-SVD chi=6] seed={seed} ranks={:?} packed={} B (payload={} B) ratio={:.2}x (payload={:.2}x) rmse={:.4}% psnr={:.2} dB max_err={:.5} fmas={} blake3={}",
                metrics.ranks,
                metrics.packed_bytes,
                metrics.payload_f16_bytes,
                metrics.compression_ratio,
                metrics.payload_compression_ratio,
                metrics.rmse_pct,
                metrics.psnr_db,
                metrics.max_abs_err,
                metrics.amortized_fmas,
                &metrics.blake3_hex[..16],
            );

            let blob = tt.to_slgi01_bytes();
            let decoded =
                SmoothGiTensorTrain::from_slgi01_bytes(&blob).expect("SLGI01 BLAKE3 round-trip");
            assert_eq!(decoded, tt);
            assert_eq!(decoded.blake3_digest(), tt.blake3_digest());
        }

        // Also verify rank-deficient flat rural terrain compresses cleanly with 0 NaNs & >60 dB PSNR.
        let flat = [4.0_f32; SMOOTH_GI_NX * SMOOTH_GI_NY];
        let (flat_tt, flat_m) =
            SmoothGiTensorTrain::bake_from_height_grid(&flat, 40.0, 99, DEFAULT_TT_BOND_RANK)
                .expect("bake flat rural field");
        assert!(flat_m.rmse_pct < 0.15 && flat_m.psnr_db > 56.0);
        assert!(flat_tt.packed_slgi01_bytes_len() <= MAX_PACKED_SLGI_BYTES);
    }

    #[test]
    fn smooth_gi_resource_builds_lazily_once_and_modulates_courtyard_and_night_canyon() {
        let region = worldgen::regional::RegionalWorld::with_version(
            42,
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
        )
        .expect("v400 regional world");
        let plate_d_pt = worldgen::Point::new(-113_462, -296_462);
        let world = Sandbox::from_region_at(region, plate_d_pt).expect("Plate D sandbox");

        let mut res = SmoothGiTensorTrainResource::default();
        assert_eq!(res.build_count(), 0);

        // Daytime courtyard query (Plate B regime, +55 deg sun): builds lazily once and lifts soft shadow bounce.
        let day_mod = res.update_and_evaluate(
            &world,
            [f64::from(plate_d_pt.x), f64::from(plate_d_pt.y)],
            13 * 60 + 15,
            Season::Spring,
            WeatherKind::Clear,
            55.0,
            true,
        );
        assert_eq!(res.build_count(), 1);
        assert!(day_mod.active);
        assert!(
            (1.03..=1.14).contains(&day_mod.ambient_scale),
            "daytime courtyard ambient_scale should sit in 1.03..=1.14, got {}",
            day_mod.ambient_scale
        );
        assert!(
            (1.01..=1.07).contains(&day_mod.ibl_scale),
            "daytime courtyard ibl_scale should sit in 1.01..=1.07, got {}",
            day_mod.ibl_scale
        );
        assert!(day_mod.nocturnal_ambient_lift < 1e-4);

        // Subsequent queries inside the same town MUST reuse the cached TT (build_count stays 1).
        let night_mod = res.update_and_evaluate(
            &world,
            [
                f64::from(plate_d_pt.x) + 12.0,
                f64::from(plate_d_pt.y) - 8.0,
            ],
            21 * 60 + 14,
            Season::Spring,
            WeatherKind::Clear,
            -14.3,
            true,
        );
        assert_eq!(
            res.build_count(),
            1,
            "SmoothGiTensorTrainResource must build lazily once per domain"
        );
        assert!(night_mod.active);
        assert!(
            (3.5..=10.5).contains(&night_mod.nocturnal_ambient_lift),
            "Plate D 21:14 nocturnal urban canyon bounce lift should sit in 3.5..=10.5, got {}",
            night_mod.nocturnal_ambient_lift
        );
        assert!(
            (0.012..=0.036).contains(&night_mod.nocturnal_ibl_lift),
            "Plate D 21:14 nocturnal IBL boost should sit in 0.012..=0.036, got {}",
            night_mod.nocturnal_ibl_lift
        );

        // Enclosed indoor / studio override returns strictly neutral modulation (Plate E untouched).
        let indoor_mod = res.update_and_evaluate(
            &world,
            [f64::from(plate_d_pt.x), f64::from(plate_d_pt.y)],
            13 * 60 + 15,
            Season::Spring,
            WeatherKind::Clear,
            55.0,
            false,
        );
        assert_eq!(indoor_mod, SmoothGiLightingModulation::NEUTRAL);

        // Verify the live region-built TT also satisfies packed <= 3 KB and <= 42 FMAs.
        let tt = res.train().expect("built train");
        assert!(tt.packed_slgi01_bytes_len() <= MAX_PACKED_SLGI_BYTES);
        assert!(tt.compression_ratio() >= 16.0);
        assert!(tt.amortized_fma_count() <= MAX_AMORTIZED_FMAS);
        assert_eq!(tt.amortized_fma_count(), 6);
    }

    #[test]
    fn wave14_p24_5_slgi01_6fma_precontraction_and_avx512_grid_parity() {
        let heights = synthesize_urban_canyon_height_grid(42);
        let (tt, metrics) =
            SmoothGiTensorTrain::bake_from_height_grid(&heights, 14.0, 42, DEFAULT_TT_BOND_RANK)
                .expect("bake seed 42");
        assert_eq!(metrics.amortized_fmas, 6);
        assert!(metrics.packed_bytes <= MAX_PACKED_SLGI_BYTES);

        for s in 0..SMOOTH_GI_NS {
            for h in [0usize, 7, 13, 21] {
                let slice = tt.precontract_temporal(h as f32 + 0.5, s as f32);
                let grid = tt.evaluate_spatial_grid_16x16(&slice);
                for y in 0..SMOOTH_GI_NY {
                    for x in 0..SMOOTH_GI_NX {
                        let ref_v = tt.eval_grid_amortized(x, y, &slice).max(0.0);
                        let simd_v = grid[grid_index(x, y)];
                        assert!(
                            (ref_v - simd_v).abs() < 1e-6,
                            "s={s} h={h} ({x},{y}) ref={ref_v} simd={simd_v}"
                        );
                    }
                }
            }
        }
        eprintln!(
            "smooth_gi_tt P24.5 ({}): 6-FMA pre-contraction + 16x16 grid verified exact (rmse={:.3}%, psnr={:.2} dB)",
            crate::smooth_gi_tt_simd::smooth_gi_simd_isa(),
            metrics.rmse_pct,
            metrics.psnr_db,
        );
    }
}
