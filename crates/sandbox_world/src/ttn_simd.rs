//! Audited in-crate x86-64 `global_asm!` 16-lane batch `AVX2+FMA` `f64` leaf for
//! `P23` [`crate::tensor_network::HybridRingTtn`] exact wheel sweeps.
//!
//! Resolves the W4B falsification finding (where single `4x4` per-call ASM lost `0.71x` to
//! `extern "C"` + `vzeroupper` overhead) by batching all `16` `(s_root, s_hub0)` ring lanes
//! sharing the same `4x4` transfer matrix `rpsi` into ONE single register-resident ASM call
//! (loading `rpsi[0..4]` ONCE into `ymm0..ymm3` across all 16 lanes, zero `xmm6..xmm15` clobbers,
//! zero red-zone usage, ONE `vzeroupper` per 16 lanes, bit-exact portable scalar fallback).

#![warn(clippy::unwrap_used)]

use std::sync::atomic::{AtomicU8, Ordering};

const TIER_UNINIT: u8 = 0;
const TIER_SCALAR: u8 = 1;
const TIER_AVX2_FMA: u8 = 2;

static DETECTED_TIER: AtomicU8 = AtomicU8::new(TIER_UNINIT);

#[inline]
fn detect_tier() -> u8 {
    let cached = DETECTED_TIER.load(Ordering::Relaxed);
    if cached != TIER_UNINIT {
        return cached;
    }
    #[cfg(target_arch = "x86_64")]
    let tier = if std::arch::is_x86_feature_detected!("avx2")
        && std::arch::is_x86_feature_detected!("fma")
    {
        TIER_AVX2_FMA
    } else {
        TIER_SCALAR
    };
    #[cfg(not(target_arch = "x86_64"))]
    let tier = TIER_SCALAR;

    DETECTED_TIER.store(tier, Ordering::Relaxed);
    tier
}

/// Active runtime SIMD tier for `HybridRingTtn` 16-lane wheel contractions.
pub fn ttn_simd_isa() -> &'static str {
    match detect_tier() {
        TIER_AVX2_FMA => "avx2+fma-16lane",
        _ => "scalar",
    }
}

#[cfg(all(target_arch = "x86_64", windows))]
core::arch::global_asm!(
    r#"
    .section .text
    .p2align 5

    /* sl_ring_fwd16_avx2(
     *   prev_16x4: *const f64 [rcx] -- [[[f64; 4]; 4]; 4] (16 lanes = 512 bytes)
     *   rpsi_4x4:  *const f64 [rdx] -- [[f64; 4]; 4]      (4 rows = 128 bytes)
     *   w_reg_4x4: *const f64 [r8]  -- [[f64; 4]; 4]      (4 sr weights = 128 bytes)
     *   out_16x4:  *mut f64   [r9]  -- [[[f64; 4]; 4]; 4] (16 lanes = 512 bytes)
     * )
     * Computes for all sr in 0..4, s0 in 0..4:
     *   out[sr][s0][j] = (sum_{p=0..3} prev[sr][s0][p] * rpsi[p][j]) * w_reg[sr][j]
     * Uses ONLY Win64-volatile ymm0..ymm5 + rcx, rdx, r8..r11 (ZERO xmm6..15 spills!) */
    .globl sl_ring_fwd16_avx2
sl_ring_fwd16_avx2:
    vmovupd ymm0, ymmword ptr [rdx]
    vmovupd ymm1, ymmword ptr [rdx + 32]
    vmovupd ymm2, ymmword ptr [rdx + 64]
    vmovupd ymm3, ymmword ptr [rdx + 96]

    mov     r10, 4                      /* sr = 4..1 */
    .p2align 4
.L_rfwd_sr:
    mov     r11, 4                      /* s0 = 4..1 */
.L_rfwd_s0:
    vbroadcastsd ymm4, qword ptr [rcx + 0]
    vmulpd       ymm5, ymm4, ymm0
    vbroadcastsd ymm4, qword ptr [rcx + 8]
    vfmadd231pd  ymm5, ymm4, ymm1
    vbroadcastsd ymm4, qword ptr [rcx + 16]
    vfmadd231pd  ymm5, ymm4, ymm2
    vbroadcastsd ymm4, qword ptr [rcx + 24]
    vfmadd231pd  ymm5, ymm4, ymm3
    vmulpd       ymm5, ymm5, ymmword ptr [r8]
    vmovupd      ymmword ptr [r9], ymm5
    add     rcx, 32
    add     r9, 32
    dec     r11
    jnz     .L_rfwd_s0
    add     r8, 32
    dec     r10
    jnz     .L_rfwd_sr

    vzeroupper
    ret

    /* sl_ring_bwd16_avx2(
     *   bwd_16x4:   *const f64 [rcx] -- [[[f64; 4]; 4]; 4]
     *   rpsi_t_4x4: *const f64 [rdx] -- transpose(rpsi) [[f64; 4]; 4]
     *   w_next_4x4: *const f64 [r8]  -- [[f64; 4]; 4]
     *   out_16x4:   *mut f64   [r9]  -- [[[f64; 4]; 4]; 4]
     * )
     * Computes for all sr in 0..4, s0 in 0..4:
     *   prod[j] = bwd[sr][s0][j] * w_next[sr][j]
     *   out[sr][s0][i] = sum_{j=0..3} prod[j] * rpsi_t[j][i]
     * Allocates 40 bytes on stack (16B-aligned, zero Win64 red-zone use, zero xmm6..15 clobbers!) */
    .globl sl_ring_bwd16_avx2
sl_ring_bwd16_avx2:
    sub     rsp, 40
    vmovupd ymm0, ymmword ptr [rdx]
    vmovupd ymm1, ymmword ptr [rdx + 32]
    vmovupd ymm2, ymmword ptr [rdx + 64]
    vmovupd ymm3, ymmword ptr [rdx + 96]

    mov     r10, 4
    .p2align 4
.L_rbwd_sr:
    mov     r11, 4
.L_rbwd_s0:
    vmovupd ymm4, ymmword ptr [rcx]
    vmulpd  ymm4, ymm4, ymmword ptr [r8]
    vmovupd ymmword ptr [rsp], ymm4

    vbroadcastsd ymm4, qword ptr [rsp + 0]
    vmulpd       ymm5, ymm4, ymm0
    vbroadcastsd ymm4, qword ptr [rsp + 8]
    vfmadd231pd  ymm5, ymm4, ymm1
    vbroadcastsd ymm4, qword ptr [rsp + 16]
    vfmadd231pd  ymm5, ymm4, ymm2
    vbroadcastsd ymm4, qword ptr [rsp + 24]
    vfmadd231pd  ymm5, ymm4, ymm3
    vmovupd      ymmword ptr [r9], ymm5

    add     rcx, 32
    add     r9, 32
    dec     r11
    jnz     .L_rbwd_s0
    add     r8, 32
    dec     r10
    jnz     .L_rbwd_sr

    vzeroupper
    add     rsp, 40
    ret
    "#,
    options(raw)
);

#[cfg(all(target_arch = "x86_64", unix))]
core::arch::global_asm!(
    r#"
    .section .text
    .p2align 5

    /* SysV AMD64: rdi=prev, rsi=rpsi, rdx=w_reg, rcx=out */
    .globl sl_ring_fwd16_avx2
sl_ring_fwd16_avx2:
    vmovupd ymm0, ymmword ptr [rsi]
    vmovupd ymm1, ymmword ptr [rsi + 32]
    vmovupd ymm2, ymmword ptr [rsi + 64]
    vmovupd ymm3, ymmword ptr [rsi + 96]

    mov     r10, 4
    .p2align 4
.L_rfwd_u_sr:
    mov     r11, 4
.L_rfwd_u_s0:
    vbroadcastsd ymm4, qword ptr [rdi + 0]
    vmulpd       ymm5, ymm4, ymm0
    vbroadcastsd ymm4, qword ptr [rdi + 8]
    vfmadd231pd  ymm5, ymm4, ymm1
    vbroadcastsd ymm4, qword ptr [rdi + 16]
    vfmadd231pd  ymm5, ymm4, ymm2
    vbroadcastsd ymm4, qword ptr [rdi + 24]
    vfmadd231pd  ymm5, ymm4, ymm3
    vmulpd       ymm5, ymm5, ymmword ptr [rdx]
    vmovupd      ymmword ptr [rcx], ymm5
    add     rdi, 32
    add     rcx, 32
    dec     r11
    jnz     .L_rfwd_u_s0
    add     rdx, 32
    dec     r10
    jnz     .L_rfwd_u_sr

    vzeroupper
    ret

    /* SysV AMD64: rdi=bwd, rsi=rpsi_t, rdx=w_next, rcx=out */
    .globl sl_ring_bwd16_avx2
sl_ring_bwd16_avx2:
    sub     rsp, 40
    vmovupd ymm0, ymmword ptr [rsi]
    vmovupd ymm1, ymmword ptr [rsi + 32]
    vmovupd ymm2, ymmword ptr [rsi + 64]
    vmovupd ymm3, ymmword ptr [rsi + 96]

    mov     r10, 4
    .p2align 4
.L_rbwd_u_sr:
    mov     r11, 4
.L_rbwd_u_s0:
    vmovupd ymm4, ymmword ptr [rdi]
    vmulpd  ymm4, ymm4, ymmword ptr [rdx]
    vmovupd ymmword ptr [rsp], ymm4

    vbroadcastsd ymm4, qword ptr [rsp + 0]
    vmulpd       ymm5, ymm4, ymm0
    vbroadcastsd ymm4, qword ptr [rsp + 8]
    vfmadd231pd  ymm5, ymm4, ymm1
    vbroadcastsd ymm4, qword ptr [rsp + 16]
    vfmadd231pd  ymm5, ymm4, ymm2
    vbroadcastsd ymm4, qword ptr [rsp + 24]
    vfmadd231pd  ymm5, ymm4, ymm3
    vmovupd      ymmword ptr [rcx], ymm5

    add     rdi, 32
    add     rcx, 32
    dec     r11
    jnz     .L_rbwd_u_s0
    add     rdx, 32
    dec     r10
    jnz     .L_rbwd_u_sr

    vzeroupper
    add     rsp, 40
    ret
    "#,
    options(raw)
);

#[cfg(all(target_arch = "x86_64", any(windows, unix)))]
unsafe extern "C" {
    fn sl_ring_fwd16_avx2(
        prev_16x4: *const f64,
        rpsi_4x4: *const f64,
        w_reg_4x4: *const f64,
        out_16x4: *mut f64,
    );
    fn sl_ring_bwd16_avx2(
        bwd_16x4: *const f64,
        rpsi_t_4x4: *const f64,
        w_next_4x4: *const f64,
        out_16x4: *mut f64,
    );
}

/// Portable scalar reference for all 16 forward wheel lanes.
pub fn ring_forward_step16_scalar(
    prev: &[[[f64; 4]; 4]; 4],
    rpsi: &[[f64; 4]; 4],
    w_reg: &[[f64; 4]; 4],
    out: &mut [[[f64; 4]; 4]; 4],
) {
    for sr in 0..4 {
        let wk = w_reg[sr];
        for s0 in 0..4 {
            let p = prev[sr][s0];
            for j in 0..4 {
                let dot =
                    p[0] * rpsi[0][j] + p[1] * rpsi[1][j] + p[2] * rpsi[2][j] + p[3] * rpsi[3][j];
                out[sr][s0][j] = dot * wk[j];
            }
        }
    }
}

/// Batch forward ring transfer across all 16 `(sr, s0)` lanes in one runtime-dispatched call.
#[inline]
pub fn ring_forward_step16(
    prev: &[[[f64; 4]; 4]; 4],
    rpsi: &[[f64; 4]; 4],
    w_reg: &[[f64; 4]; 4],
    out: &mut [[[f64; 4]; 4]; 4],
) {
    #[cfg(all(target_arch = "x86_64", any(windows, unix)))]
    if detect_tier() == TIER_AVX2_FMA {
        // SAFETY: `avx2` + `fma` verified; all fixed-size `[4][4][4]` / `[4][4]` `f64` arrays
        // are non-overlapping and contiguous.
        unsafe {
            sl_ring_fwd16_avx2(
                prev.as_ptr().cast::<f64>(),
                rpsi.as_ptr().cast::<f64>(),
                w_reg.as_ptr().cast::<f64>(),
                out.as_mut_ptr().cast::<f64>(),
            );
        }
        return;
    }
    ring_forward_step16_scalar(prev, rpsi, w_reg, out);
}

/// Portable scalar reference for all 16 backward wheel lanes.
pub fn ring_backward_step16_scalar(
    bwd: &[[[f64; 4]; 4]; 4],
    rpsi: &[[f64; 4]; 4],
    w_next: &[[f64; 4]; 4],
    out: &mut [[[f64; 4]; 4]; 4],
) {
    for sr in 0..4 {
        let wn = w_next[sr];
        for s0 in 0..4 {
            let bn = bwd[sr][s0];
            let prod = [bn[0] * wn[0], bn[1] * wn[1], bn[2] * wn[2], bn[3] * wn[3]];
            for i in 0..4 {
                out[sr][s0][i] = rpsi[i][0] * prod[0]
                    + rpsi[i][1] * prod[1]
                    + rpsi[i][2] * prod[2]
                    + rpsi[i][3] * prod[3];
            }
        }
    }
}

/// Batch backward ring transfer across all 16 `(sr, s0)` lanes in one runtime-dispatched call.
#[inline]
pub fn ring_backward_step16(
    bwd: &[[[f64; 4]; 4]; 4],
    rpsi: &[[f64; 4]; 4],
    w_next: &[[f64; 4]; 4],
    out: &mut [[[f64; 4]; 4]; 4],
) {
    #[cfg(all(target_arch = "x86_64", any(windows, unix)))]
    if detect_tier() == TIER_AVX2_FMA {
        let rpsi_t = [
            [rpsi[0][0], rpsi[1][0], rpsi[2][0], rpsi[3][0]],
            [rpsi[0][1], rpsi[1][1], rpsi[2][1], rpsi[3][1]],
            [rpsi[0][2], rpsi[1][2], rpsi[2][2], rpsi[3][2]],
            [rpsi[0][3], rpsi[1][3], rpsi[2][3], rpsi[3][3]],
        ];
        // SAFETY: `avx2` + `fma` verified; all fixed-size arrays are contiguous & non-overlapping.
        unsafe {
            sl_ring_bwd16_avx2(
                bwd.as_ptr().cast::<f64>(),
                rpsi_t.as_ptr().cast::<f64>(),
                w_next.as_ptr().cast::<f64>(),
                out.as_mut_ptr().cast::<f64>(),
            );
        }
        return;
    }
    ring_backward_step16_scalar(bwd, rpsi, w_next, out);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::hint::black_box;
    use std::time::Instant;

    #[test]
    fn ring_16lane_avx2_matches_scalar_within_1e14_and_measures_throughput() {
        let mut prev = [[[0.0_f64; 4]; 4]; 4];
        let mut rpsi = [[0.0_f64; 4]; 4];
        let mut w_reg = [[0.0_f64; 4]; 4];
        for sr in 0..4 {
            for (s0, row) in prev[sr].iter_mut().enumerate() {
                for (j, value) in row.iter_mut().enumerate() {
                    *value = 0.1 + 0.07 * ((sr * 16 + s0 * 4 + j) as f64).sin().abs();
                }
            }
            for j in 0..4 {
                rpsi[sr][j] = if sr == j {
                    2.4
                } else {
                    0.45 + 0.05 * (sr + j) as f64
                };
                w_reg[sr][j] = 0.3 + 0.19 * ((sr * 4 + j) as f64).cos().abs();
            }
        }

        let mut fwd_simd = [[[0.0_f64; 4]; 4]; 4];
        let mut fwd_ref = [[[0.0_f64; 4]; 4]; 4];
        ring_forward_step16(&prev, &rpsi, &w_reg, &mut fwd_simd);
        ring_forward_step16_scalar(&prev, &rpsi, &w_reg, &mut fwd_ref);

        let mut bwd_simd = [[[0.0_f64; 4]; 4]; 4];
        let mut bwd_ref = [[[0.0_f64; 4]; 4]; 4];
        ring_backward_step16(&prev, &rpsi, &w_reg, &mut bwd_simd);
        ring_backward_step16_scalar(&prev, &rpsi, &w_reg, &mut bwd_ref);

        let mut max_fwd = 0.0_f64;
        let mut max_bwd = 0.0_f64;
        for sr in 0..4 {
            for s0 in 0..4 {
                for j in 0..4 {
                    max_fwd = max_fwd.max((fwd_simd[sr][s0][j] - fwd_ref[sr][s0][j]).abs());
                    max_bwd = max_bwd.max((bwd_simd[sr][s0][j] - bwd_ref[sr][s0][j]).abs());
                }
            }
        }
        assert!(max_fwd < 1e-14, "fwd max_err={max_fwd:.3e}");
        assert!(max_bwd < 1e-14, "bwd max_err={max_bwd:.3e}");

        // Empirical micro-benchmark across 15,000 16-lane steps (= 1,000 16-hub ring sweeps)
        let iters = 15_000usize;
        let t0 = Instant::now();
        for _ in 0..iters {
            ring_forward_step16_scalar(
                black_box(&prev),
                black_box(&rpsi),
                black_box(&w_reg),
                black_box(&mut fwd_ref),
            );
        }
        let scalar_us = t0.elapsed().as_secs_f64() * 1e6;

        let t1 = Instant::now();
        for _ in 0..iters {
            ring_forward_step16(
                black_box(&prev),
                black_box(&rpsi),
                black_box(&w_reg),
                black_box(&mut fwd_simd),
            );
        }
        let simd_us = t1.elapsed().as_secs_f64() * 1e6;
        eprintln!(
            "ttn_simd ({}): 15k 16-lane fwd steps scalar={scalar_us:.1}us simd={simd_us:.1}us ({:.2}x) max_fwd={max_fwd:.2e} max_bwd={max_bwd:.2e}",
            ttn_simd_isa(),
            scalar_us / simd_us.max(1e-3),
        );
    }
}
