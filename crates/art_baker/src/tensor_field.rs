//! Offline `P23` Smooth 4D Sky-Diffuse + Urban Canyon Bounce GI `TT-SVD` ($\chi = 6$)
//! compressor and `SLGI01` + `BLAKE3` core baker.
//!
//! Strictly encodes ONLY the smooth diffuse sky-view-factor (`SVF`) + 1-bounce urban canyon GI
//! component $E_{\text{smooth}}(x_{16}, y_{16}, h_{24}, s_4)$ (`24,576` floats = `48.0 KB` dense
//! `f16`). Sharp rotating direct-sun shadows remain on hardware shadow maps and analytic OpenPBR
//! stays analytic (matching the empirical falsification verdict in `tn_superiority_report.json`).
#![forbid(unsafe_code)]
#![warn(clippy::unwrap_used)]

use std::f64::consts::TAU;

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

/// Pure safe IEEE-754 binary16 (`f16`) encoder with round-to-nearest-even.
///
/// Finite magnitudes exceeding the maximum representable `f16` (`65504.0`) clamp to `±65504.0`
/// so quantized tensor cores never introduce `Inf` during contraction.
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
/// (`G2[b, h, c] * G3[c, s, 0]`), enabling `<= 42`-FMA spatial queries with `0` heap allocs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmoothGiTemporalSlice {
    pub vec: [f32; MAX_TT_BOND_RANK],
    pub r2: usize,
    pub domain_mean: f32,
}

impl Default for SmoothGiTemporalSlice {
    fn default() -> Self {
        Self {
            vec: [0.0; MAX_TT_BOND_RANK],
            r2: 0,
            domain_mean: 0.0,
        }
    }
}

/// Quantitative compression and fidelity metrics for a baked [`SmoothGiTensorTrain`].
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
/// $E_{\text{smooth}}(x_{16}, y_{16}, h_{24}, s_4)$ at bond rank $\chi \le 8$ (default $\chi = 6$).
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
    mean_g0: [f32; MAX_TT_BOND_RANK],
    mean_g1: [f32; MAX_TT_BOND_RANK * MAX_TT_BOND_RANK],
}

impl SmoothGiTensorTrain {
    /// Compress a normalized 4D smooth GI tensor (`24,576` floats in `[x, y, h, s]` row-major order)
    /// via deterministic Jacobi `TT-SVD` capped at `max_rank` (clamped to `1..=MAX_TT_BOND_RANK`).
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

        // Step 0: unfold (1 * 16) x (16 * 24 * 4) = 16 x 1536
        let (u0, c1, r1) = thin_svd_truncated(
            &c0,
            SMOOTH_GI_NX,
            SMOOTH_GI_NY * SMOOTH_GI_NH * SMOOTH_GI_NS,
            chi,
        );

        // Step 1: unfold (r1 * 16) x (24 * 4) = (<= 96) x 96
        let (u1, c2, r2) =
            thin_svd_truncated(&c1, r1 * SMOOTH_GI_NY, SMOOTH_GI_NH * SMOOTH_GI_NS, chi);

        // Step 2: unfold (r2 * 24) x 4 = (<= 144) x 4
        let (u2, c3, r3) = thin_svd_truncated(&c2, r2 * SMOOTH_GI_NH, SMOOTH_GI_NS, chi);

        let core0_f16: Vec<u16> = u0.iter().map(|&v| f32_to_f16(v as f32)).collect();
        let core1_f16: Vec<u16> = u1.iter().map(|&v| f32_to_f16(v as f32)).collect();
        let core2_f16: Vec<u16> = u2.iter().map(|&v| f32_to_f16(v as f32)).collect();
        let core3_f16: Vec<u16> = c3.iter().map(|&v| f32_to_f16(v as f32)).collect();

        let dims = [SMOOTH_GI_NX, SMOOTH_GI_NY, SMOOTH_GI_NH, SMOOTH_GI_NS];
        let ranks = [1, r1, r2, r3, 1];
        let mut tt = Self {
            dims,
            ranks,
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
            mean_g0: [0.0; MAX_TT_BOND_RANK],
            mean_g1: [0.0; MAX_TT_BOND_RANK * MAX_TT_BOND_RANK],
        };
        tt.recompute_spatial_means();
        Ok(tt)
    }

    /// End-to-end offline baker: synthesize smooth 4D sky-diffuse + urban canyon 1-bounce GI
    /// from a `16 x 16` height grid (`m`), run Jacobi `TT-SVD`, quantize to `f16`, and compute
    /// quantitative reconstruction metrics.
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

    fn recompute_spatial_means(&mut self) {
        let [nx, ny, _, _] = self.dims;
        let [_, r1, r2, _, _] = self.ranks;
        self.mean_g0 = [0.0; MAX_TT_BOND_RANK];
        self.mean_g1 = [0.0; MAX_TT_BOND_RANK * MAX_TT_BOND_RANK];

        let inv_nx = 1.0 / (nx.max(1) as f32);
        for x in 0..nx {
            let row = x * r1;
            for a in 0..r1 {
                self.mean_g0[a] += f16_to_f32(self.core0_f16[row + a]) * inv_nx;
            }
        }

        let inv_ny = 1.0 / (ny.max(1) as f32);
        for a in 0..r1 {
            for y in 0..ny {
                let row = (a * ny + y) * r2;
                for b in 0..r2 {
                    self.mean_g1[a * MAX_TT_BOND_RANK + b] +=
                        f16_to_f32(self.core1_f16[row + b]) * inv_ny;
                }
            }
        }
    }

    /// Total number of packed `f16` weights across all 4 TT cores.
    #[inline]
    pub fn total_params(&self) -> usize {
        self.core0_f16.len() + self.core1_f16.len() + self.core2_f16.len() + self.core3_f16.len()
    }

    /// Raw packed `f16` payload bytes across all 4 TT cores (`2,528 B` at $\chi = 6$).
    #[inline]
    pub fn payload_f16_bytes_len(&self) -> usize {
        self.total_params() * 2
    }

    /// Total `SLGI01` binary container size including 36 B header and 32 B `BLAKE3` digest
    /// (`2,596 B` at $\chi = 6$).
    #[inline]
    pub fn packed_slgi01_bytes_len(&self) -> usize {
        SLGI_HEADER_BYTES + self.payload_f16_bytes_len() + SLGI_DIGEST_BYTES
    }

    /// Compression ratio vs. `48.0 KB` dense `f16` LUT (measured conservatively against the full
    /// `SLGI01` binary container including header and `BLAKE3` digest).
    #[inline]
    pub fn compression_ratio(&self) -> f32 {
        SMOOTH_GI_DENSE_F16_BYTES as f32 / (self.packed_slgi01_bytes_len().max(1) as f32)
    }

    /// Payload-only compression ratio vs. `48.0 KB` dense `f16` LUT (`19.44x` at $\chi = 6$).
    #[inline]
    pub fn payload_compression_ratio(&self) -> f32 {
        SMOOTH_GI_DENSE_F16_BYTES as f32 / (self.payload_f16_bytes_len().max(1) as f32)
    }

    /// Exact number of FMAs executed by [`Self::eval_grid_amortized`] per spatial query
    /// (`r1 * r2 + r1 = 42` at $\chi = 6$).
    #[inline]
    pub const fn amortized_fma_count(&self) -> usize {
        self.ranks[1] * self.ranks[2] + self.ranks[1]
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
        debug_assert_eq!(out.len(), SLGI_HEADER_BYTES);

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
        debug_assert_eq!(out.len(), total);
        out
    }

    /// Compute the deterministic 32-byte `BLAKE3` digest of this packed `SLGI01` container.
    pub fn blake3_digest(&self) -> [u8; 32] {
        let bytes = self.to_slgi01_bytes();
        let mut digest = [0_u8; 32];
        let start = bytes.len() - SLGI_DIGEST_BYTES;
        digest.copy_from_slice(&bytes[start..]);
        digest
    }

    /// Decode and strictly authenticate an `SLGI01` binary blob (magic, version, shapes, ranks,
    /// byte length, and exact `BLAKE3` digest).
    pub fn from_slgi01_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < SLGI_HEADER_BYTES + SLGI_DIGEST_BYTES {
            return Err(format!(
                "SLGI01 buffer too short: {} bytes (min {})",
                bytes.len(),
                SLGI_HEADER_BYTES + SLGI_DIGEST_BYTES
            ));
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
            return Err(format!(
                "unsupported SLGI01 tensor dimensions [{nx}, {ny}, {nh}, {ns}]"
            ));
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
            mean_g0: [0.0; MAX_TT_BOND_RANK],
            mean_g1: [0.0; MAX_TT_BOND_RANK * MAX_TT_BOND_RANK],
        };
        tt.recompute_spatial_means();
        Ok(tt)
    }

    /// Pre-contract discrete modes `(h, s)` once per circadian/season bucket into a tiny
    /// `(r2 <= 6)` vector (`0` heap allocations).
    pub fn precontract_temporal_discrete(&self, h: usize, s: usize) -> SmoothGiTemporalSlice {
        let [_, _, nh, ns] = self.dims;
        let [_, _, r2, r3, _] = self.ranks;
        let hc = h.min(nh - 1);
        let sc = s.min(ns - 1);

        let mut w3 = [0.0_f32; MAX_TT_BOND_RANK];
        for (c, slot) in w3.iter_mut().enumerate().take(r3) {
            *slot = f16_to_f32(self.core3_f16[c * ns + sc]);
        }

        let mut vec = [0.0_f32; MAX_TT_BOND_RANK];
        for (b, slot) in vec.iter_mut().enumerate().take(r2) {
            let row = (b * nh + hc) * r3;
            let mut acc = 0.0_f32;
            for (c, &wc) in w3.iter().enumerate().take(r3) {
                acc = f16_to_f32(self.core2_f16[row + c]).mul_add(wc, acc);
            }
            *slot = acc;
        }

        let domain_mean = self.eval_mean_with_vec(&vec);
        SmoothGiTemporalSlice {
            vec,
            r2,
            domain_mean,
        }
    }

    /// Pre-contract continuous `(hour_0_24, season_0_4)` periodically wrapping hours `[0, 24)`
    /// and seasons `[0, 4)` into a tiny `(r2 <= 6)` vector (`0` heap allocations).
    pub fn precontract_temporal(&self, hour_0_24: f32, season_0_4: f32) -> SmoothGiTemporalSlice {
        let [_, _, nh, ns] = self.dims;
        let [_, _, r2, r3, _] = self.ranks;

        // Grid samples live at hour centers (h + 0.5).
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
            let v0 = f16_to_f32(self.core3_f16[c * ns + s0]);
            let v1 = f16_to_f32(self.core3_f16[c * ns + s1]);
            *slot = v0 + (v1 - v0) * fs;
        }

        let mut vec = [0.0_f32; MAX_TT_BOND_RANK];
        for (b, slot) in vec.iter_mut().enumerate().take(r2) {
            let row0 = (b * nh + h0) * r3;
            let row1 = (b * nh + h1) * r3;
            let mut acc = 0.0_f32;
            for (c, &wc) in w3.iter().enumerate().take(r3) {
                let g0 = f16_to_f32(self.core2_f16[row0 + c]);
                let g1 = f16_to_f32(self.core2_f16[row1 + c]);
                let g = g0 + (g1 - g0) * fh;
                acc = g.mul_add(wc, acc);
            }
            *slot = acc;
        }

        let domain_mean = self.eval_mean_with_vec(&vec);
        SmoothGiTemporalSlice {
            vec,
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

    /// Frame-amortized spatial grid query `(x, y)` executing strictly `r1 * r2 + r1 <= 42` FMAs
    /// with `0` heap allocations and `0` GPU texture taps.
    #[inline]
    pub fn eval_grid_amortized(&self, x: usize, y: usize, temporal: &SmoothGiTemporalSlice) -> f32 {
        let [nx, ny, _, _] = self.dims;
        let [_, r1, r2, _, _] = self.ranks;
        let xc = x.min(nx - 1);
        let yc = y.min(ny - 1);
        let g0_row = xc * r1;

        let mut total = 0.0_f32;
        for a in 0..r1 {
            let g1_row = (a * ny + yc) * r2;
            let mut w_a = 0.0_f32;
            for b in 0..r2 {
                w_a = f16_to_f32(self.core1_f16[g1_row + b]).mul_add(temporal.vec[b], w_a);
            }
            total = f16_to_f32(self.core0_f16[g0_row + a]).mul_add(w_a, total);
        }
        total
    }

    /// Smooth C0 bilinear spatial evaluation over normalized `(u_01, v_01) in [0, 1]^2`
    /// exploiting Tensor-Train multilinearity (`0` heap allocations).
    #[inline]
    pub fn eval_bilinear_amortized(
        &self,
        u_01: f32,
        v_01: f32,
        temporal: &SmoothGiTemporalSlice,
    ) -> f32 {
        let [nx, ny, _, _] = self.dims;
        let [_, r1, r2, _, _] = self.ranks;
        let gx = u_01.clamp(0.0, 1.0) * (nx - 1) as f32;
        let gy = v_01.clamp(0.0, 1.0) * (ny - 1) as f32;
        let x0 = (gx.floor() as usize).min(nx - 1);
        let x1 = (x0 + 1).min(nx - 1);
        let fx = gx - x0 as f32;
        let y0 = (gy.floor() as usize).min(ny - 1);
        let y1 = (y0 + 1).min(ny - 1);
        let fy = gy - y0 as f32;

        let row_x0 = x0 * r1;
        let row_x1 = x1 * r1;
        let mut total = 0.0_f32;
        for a in 0..r1 {
            let g0_0 = f16_to_f32(self.core0_f16[row_x0 + a]);
            let g0_1 = f16_to_f32(self.core0_f16[row_x1 + a]);
            let g0_a = g0_0 + (g0_1 - g0_0) * fx;

            let r_y0 = (a * ny + y0) * r2;
            let r_y1 = (a * ny + y1) * r2;
            let mut w_a = 0.0_f32;
            for b in 0..r2 {
                let g1_0 = f16_to_f32(self.core1_f16[r_y0 + b]);
                let g1_1 = f16_to_f32(self.core1_f16[r_y1 + b]);
                let g1_ab = g1_0 + (g1_1 - g1_0) * fy;
                w_a = g1_ab.mul_add(temporal.vec[b], w_a);
            }
            total = g0_a.mul_add(w_a, total);
        }
        total.max(0.0)
    }

    /// Bulk-unpack all four `f16`-packed TT cores into `f32` buffers using the safe
    /// hardware-dispatched `F16C` (`vcvtph2ps`) SIMD leaf (`crate::f16c_simd::unpack_f16_slice_to_f32`).
    pub fn unpack_cores_to_f32(&self) -> (Vec<f32>, Vec<f32>, Vec<f32>, Vec<f32>) {
        let mut c0 = vec![0.0_f32; self.core0_f16.len()];
        let mut c1 = vec![0.0_f32; self.core1_f16.len()];
        let mut c2 = vec![0.0_f32; self.core2_f16.len()];
        let mut c3 = vec![0.0_f32; self.core3_f16.len()];
        crate::f16c_simd::unpack_f16_slice_to_f32(&self.core0_f16, &mut c0);
        crate::f16c_simd::unpack_f16_slice_to_f32(&self.core1_f16, &mut c1);
        crate::f16c_simd::unpack_f16_slice_to_f32(&self.core2_f16, &mut c2);
        crate::f16c_simd::unpack_f16_slice_to_f32(&self.core3_f16, &mut c3);
        (c0, c1, c2, c3)
    }

    /// Reconstruct the full `24,576`-float 4D tensor by bulk-unpacking all four `f16` TT cores
    /// once via [`Self::unpack_cores_to_f32`] (`F16C` SIMD leaf) and contracting bit-identically
    /// to frame-amortized temporal/spatial evaluation.
    pub fn reconstruct_dense_4d(&self) -> Vec<f32> {
        let [nx, ny, nh, ns] = self.dims;
        let [_, r1, r2, r3, _] = self.ranks;
        let (c0, c1, c2, c3) = self.unpack_cores_to_f32();
        let mut out = vec![0.0_f32; SMOOTH_GI_DENSE_FLOATS];

        let mut w3 = [0.0_f32; MAX_TT_BOND_RANK];
        let mut v_hs = [0.0_f32; MAX_TT_BOND_RANK];
        for s in 0..ns {
            for (c, slot) in w3.iter_mut().enumerate().take(r3) {
                *slot = c3[c * ns + s];
            }
            for h in 0..nh {
                for (b, slot) in v_hs.iter_mut().enumerate().take(r2) {
                    let row = (b * nh + h) * r3;
                    let mut acc = 0.0_f32;
                    for (c, &wc) in w3.iter().enumerate().take(r3) {
                        acc = c2[row + c].mul_add(wc, acc);
                    }
                    *slot = acc;
                }
                for x in 0..nx {
                    let g0_row = x * r1;
                    for y in 0..ny {
                        let mut total = 0.0_f32;
                        for a in 0..r1 {
                            let g1_row = (a * ny + y) * r2;
                            let mut w_a = 0.0_f32;
                            for (b, &vb) in v_hs.iter().enumerate().take(r2) {
                                w_a = c1[g1_row + b].mul_add(vb, w_a);
                            }
                            total = c0[g0_row + a].mul_add(w_a, total);
                        }
                        out[tensor_index(x, y, h, s)] = total;
                    }
                }
            }
        }
        out
    }

    /// Reconstruct the full `24,576`-float 4D tensor using [`Self::reconstruct_dense_4d`].
    #[inline]
    pub fn reconstruct_dense(&self) -> Vec<f32> {
        self.reconstruct_dense_4d()
    }

    /// Evaluate exact `RMSE %`, `PSNR dB`, `max_abs_err`, compression ratio, and `BLAKE3` hex
    /// against `reference_dense`.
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
        let blake3_hex = bytes_to_hex(&digest);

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
            blake3_hex,
        }
    }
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

/// Deterministic cyclic Jacobi symmetric eigensolver for `n x n` (`n <= 96`) real symmetric
/// matrices in `f64`. Returns `(eigenvalues_desc, eigenvectors_transposed_rows)` where row `j`
/// of the returned vector is the unit eigenvector for `eigenvalues_desc[j]`.
fn jacobi_symmetric_eigen(mat: &mut [f64], n: usize) -> (Vec<f64>, Vec<f64>) {
    debug_assert_eq!(mat.len(), n * n);
    // Store eigenvectors transposed so eigenvector `p` is contiguous slice `vt[p*n .. (p+1)*n]`.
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
    let max_sweeps = 24;

    for sweep in 0..max_sweeps {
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

/// Canonicalize sign of a column vector so its largest-magnitude entry is `>= 0.0` (breaking
/// ties by smallest index) for bit-exact deterministic `SLGI01` serialization.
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

/// Deterministic truncated thin SVD `A (m x n) ~= U (m x r) * (S V^T) (r x n)` via symmetric
/// Jacobi eigendecomposition of the smaller Gram matrix (`min(m, n) <= 96`).
///
/// Computes `S V^T = U^T A` directly without dividing by small singular values, guaranteeing
/// NaN-free behavior even on rank-deficient or constant smooth fields.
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
        // Compute symmetric Gram matrix M = A * A^T (m x m).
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
        // Compute symmetric Gram matrix M = A^T * A (n x n).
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
            // Two-pass Modified Gram-Schmidt for full f64 orthonormality.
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

    // Pack U in row-major (m x r) and compute S*V^T = U^T * A in row-major (r x n).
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

/// Compute the 16-azimuth, 32-step urban canyon Sky View Factor (`SVF` in `(0, 1]`) over a
/// `16 x 16` height grid (`m`).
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
                // cos(atan(max_tan))^2 == 1 / (1 + max_tan^2)
                svf_sum += 1.0 / (1.0 + max_tan * max_tan);
            }
            svf[grid_index(x, y)] = (svf_sum / (N_AZ as f64)).clamp(0.05, 1.0) as f32;
        }
    }
    svf
}

/// Synthesize the normalized smooth 4D Sky-Diffuse + Urban Canyon 1-Bounce GI tensor
/// $E_{\text{smooth}}(x_{16}, y_{16}, h_{24}, s_4)$ (`24,576` floats in `[0, 1]`) plus its
/// physical peak normalization scale.
///
/// Deliberately excludes hard rotating direct-sun shadow fronts (which fail low-rank compression
/// due to the Kolmogorov $n$-width barrier) and models smooth sky-diffuse, sunlit canyon-wall
/// 1-bounce irradiance, and gentle nocturnal twilight urban scatter.
pub fn synthesize_smooth_gi_field_4d(
    height_grid_m: &[f32; SMOOTH_GI_NX * SMOOTH_GI_NY],
    cell_spacing_m: f32,
) -> (Vec<f32>, f32) {
    let svf = compute_canyon_svf_16x16(height_grid_m, cell_spacing_m);
    let spacing = f64::from(cell_spacing_m.max(4.0));

    // Smooth normalized canyon height gradient for directional sunlit opposing-facade bounce.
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

    // Seasonal declination (deg), atmospheric turbidity, and urban canyon albedo
    // ordered [Winter, Spring, Summer, Autumn] matching `sandbox_world::Season`.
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

/// Deterministic `splitmix64` hash mapping `(seed, salt)` into `[0, 1)`.
#[inline]
fn hash_unit(seed: u64, salt: u64) -> f64 {
    let mut z = seed.wrapping_add(salt.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    ((z >> 11) as f64) * (1.0 / ((1_u64 << 53) as f64))
}

/// Synthesize a realistic `16 x 16` polycentric urban canyon building height grid (`4..114 m`)
/// with a primate CBD cluster, secondary district peaks, recessed courtyards, and arterial
/// canyons, deterministic per `seed`.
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

            // Recessed civic courtyard depression flanked by tall blocks (Plate B canyon bounce).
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
    fn f16_codec_round_trips_signed_normals_subnormals_and_zeros() {
        assert_eq!(f32_to_f16(0.0), 0x0000);
        assert_eq!(f32_to_f16(-0.0), 0x8000);
        assert_eq!(f16_to_f32(0x0000).to_bits(), 0.0_f32.to_bits());
        assert_eq!(f16_to_f32(0x8000).to_bits(), (-0.0_f32).to_bits());
        assert_eq!(f32_to_f16(1.0), 0x3C00);
        assert_eq!(f32_to_f16(-1.0), 0xBC00);
        assert!((f16_to_f32(f32_to_f16(0.375)) - 0.375).abs() < 1e-6);
        assert!((f16_to_f32(f32_to_f16(-12.5)) - (-12.5)).abs() < 1e-6);

        // Exhaustive bijection over all finite IEEE-754 binary16 bit patterns (positive & negative).
        for sign in [0_u16, 0x8000_u16] {
            for mag in 0_u16..=0x7BFF_u16 {
                let h = sign | mag;
                let f = f16_to_f32(h);
                assert!(f.is_finite(), "expected finite f32 for f16 {h:#06x}");
                let back = f32_to_f16(f);
                assert_eq!(
                    back, h,
                    "f16 round-trip mismatch at {h:#06x} -> {f} -> {back:#06x}"
                );
            }
        }
    }

    #[test]
    fn p23_tt_svd_chi6_smooth_gi_clears_all_empirical_gates_and_slgi01_blake3_roundtrip() {
        for seed in [573_114_u64, 42_u64] {
            let heights = synthesize_urban_canyon_height_grid(seed);
            let (tt, metrics) = SmoothGiTensorTrain::bake_from_height_grid(
                &heights,
                40.0,
                seed,
                DEFAULT_TT_BOND_RANK,
            )
            .expect("bake smooth GI TT-SVD chi=6");

            assert_eq!(tt.dims, [16, 16, 24, 4]);
            assert_eq!(tt.ranks, [1, 6, 6, 4, 1]);
            assert!(
                metrics.packed_bytes <= MAX_PACKED_SLGI_BYTES,
                "seed {seed}: packed_bytes {} exceeded {MAX_PACKED_SLGI_BYTES}",
                metrics.packed_bytes
            );
            assert!(
                metrics.compression_ratio >= 16.0,
                "seed {seed}: compression_ratio {:.2}x < 16.0x (packed={} B)",
                metrics.compression_ratio,
                metrics.packed_bytes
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
                "[art_baker TT-SVD chi=6] seed={seed} ranks={:?} packed={} B (payload={} B) ratio={:.2}x (payload={:.2}x) rmse={:.4}% psnr={:.2} dB max_err={:.5} fmas={} blake3={}",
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

            // Exact SLGI01 + BLAKE3 serialization round-trip and bit-exact determinism.
            let blob = tt.to_slgi01_bytes();
            assert_eq!(blob.len(), metrics.packed_bytes);
            assert_eq!(&blob[0..6], &SLGI_MAGIC);
            let decoded = SmoothGiTensorTrain::from_slgi01_bytes(&blob)
                .expect("SLGI01 BLAKE3 round-trip decode");
            assert_eq!(decoded, tt);
            assert_eq!(decoded.blake3_digest(), tt.blake3_digest());

            // Corrupting a single byte MUST fail BLAKE3 authentication.
            let mut tampered = blob.clone();
            tampered[SLGI_HEADER_BYTES + 17] ^= 0x01;
            let err = SmoothGiTensorTrain::from_slgi01_bytes(&tampered)
                .expect_err("tampered SLGI01 blob must fail BLAKE3 verification");
            assert!(err.contains("BLAKE3"), "unexpected error: {err}");

            // Determinism check: baking the same grid twice yields identical SLGI01 bytes.
            let (tt_repeat, _) = SmoothGiTensorTrain::bake_from_height_grid(
                &heights,
                40.0,
                seed,
                DEFAULT_TT_BOND_RANK,
            )
            .expect("repeat bake");
            assert_eq!(tt_repeat.to_slgi01_bytes(), blob);

            // Verify continuous bilinear evaluation matches discrete grid corners exactly.
            let temporal = tt.precontract_temporal_discrete(13, 2);
            let corner_grid = tt.eval_grid_amortized(7, 9, &temporal);
            let corner_bilerp = tt.eval_bilinear_amortized(7.0 / 15.0, 9.0 / 15.0, &temporal);
            assert!(
                (corner_grid - corner_bilerp).abs() < 1e-5,
                "bilinear eval at exact grid node diverged: {corner_grid} vs {corner_bilerp}"
            );

            // Verify F16C bulk-unpacked dense 4D reconstruction is 0-bit identical to scalar
            // frame-amortized evaluation across all 24,576 entries.
            let dense_f16c = tt.reconstruct_dense_4d();
            assert_eq!(dense_f16c.len(), SMOOTH_GI_DENSE_FLOATS);
            let [nx, ny, nh, ns] = tt.dims;
            for s in 0..ns {
                for h in 0..nh {
                    let t_slice = tt.precontract_temporal_discrete(h, s);
                    for x in 0..nx {
                        for y in 0..ny {
                            let expected = tt.eval_grid_amortized(x, y, &t_slice);
                            let actual = dense_f16c[tensor_index(x, y, h, s)];
                            assert_eq!(
                                actual.to_bits(),
                                expected.to_bits(),
                                "seed {seed}: reconstruct_dense_4d diverged at ({x},{y},{h},{s})"
                            );
                        }
                    }
                }
            }
        }
    }
}
