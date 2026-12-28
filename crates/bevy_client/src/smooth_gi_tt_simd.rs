//! Audited in-crate x86-64 `global_asm!` SIMD leaf for runtime `P23` `SLGI01`
//! `SmoothGiTensorTrain` (`AVX-512F + F16C` 16-wide `vcvtph2ps` + 16-ZMM `16x16` spatial grid
//! contraction -> `AVX2 + F16C + FMA` 8-wide fallback -> bit-exact portable scalar fallback).
//!
//! Strictly obeys Win64 and SysV AMD64 ABIs: uses ONLY volatile registers
//! (`zmm0..zmm2, zmm16..zmm17`, `ymm0..ymm3`, `rax, rcx, rdx, r8..r11` on Win64;
//! `rdi, rsi, rdx, rcx, r8..r11` on SysV), zero `xmm6..xmm15` clobbers, `vzeroupper` before `ret`.

#![warn(clippy::unwrap_used)]

use std::sync::atomic::{AtomicU8, Ordering};

use crate::smooth_gi_tt::{MAX_TT_BOND_RANK, SMOOTH_GI_NX, SMOOTH_GI_NY, f16_to_f32};

const TIER_UNINIT: u8 = 0;
const TIER_SCALAR: u8 = 1;
const TIER_AVX2_F16C: u8 = 2;
const TIER_AVX512F_F16C: u8 = 3;

static DETECTED_TIER: AtomicU8 = AtomicU8::new(TIER_UNINIT);

#[inline]
fn detect_tier() -> u8 {
    let cached = DETECTED_TIER.load(Ordering::Relaxed);
    if cached != TIER_UNINIT {
        return cached;
    }
    #[cfg(target_arch = "x86_64")]
    let tier = if std::arch::is_x86_feature_detected!("avx512f")
        && std::arch::is_x86_feature_detected!("f16c")
    {
        TIER_AVX512F_F16C
    } else if std::arch::is_x86_feature_detected!("avx2")
        && std::arch::is_x86_feature_detected!("fma")
        && std::arch::is_x86_feature_detected!("f16c")
    {
        TIER_AVX2_F16C
    } else {
        TIER_SCALAR
    };
    #[cfg(not(target_arch = "x86_64"))]
    let tier = TIER_SCALAR;

    DETECTED_TIER.store(tier, Ordering::Relaxed);
    tier
}

/// Active runtime SIMD ISA selected for `SmoothGiTensorTrain` core decode & spatial grid eval.
pub fn smooth_gi_simd_isa() -> &'static str {
    match detect_tier() {
        TIER_AVX512F_F16C => "avx512f+f16c",
        TIER_AVX2_F16C => "avx2+f16c",
        _ => "scalar",
    }
}

#[cfg(all(target_arch = "x86_64", windows))]
core::arch::global_asm!(
    r#"
    .section .text
    .p2align 5

    /* sl_gi_f16_to_f32_avx512_f16c(src: *const u16 [rcx], dst: *mut f32 [rdx], n: usize [r8]) */
    .globl sl_gi_f16_to_f32_avx512_f16c
sl_gi_f16_to_f32_avx512_f16c:
    xor     r9, r9
    mov     r10, r8
    and     r10, -16
    .p2align 4
.L_gi_f16_512:
    cmp     r9, r10
    jae     .L_gi_f16_512_done
    vmovdqu   ymm0, ymmword ptr [rcx + r9*2]
    vcvtph2ps zmm0, ymm0
    vmovups   zmmword ptr [rdx + r9*4], zmm0
    add     r9, 16
    jmp     .L_gi_f16_512
.L_gi_f16_512_done:
    vzeroupper
    ret

    /* sl_gi_f16_to_f32_avx2_f16c(src: *const u16 [rcx], dst: *mut f32 [rdx], n: usize [r8]) */
    .globl sl_gi_f16_to_f32_avx2_f16c
sl_gi_f16_to_f32_avx2_f16c:
    xor     r9, r9
    mov     r10, r8
    and     r10, -8
    .p2align 4
.L_gi_f16_256:
    cmp     r9, r10
    jae     .L_gi_f16_256_done
    vmovdqu   xmm0, xmmword ptr [rcx + r9*2]
    vcvtph2ps ymm0, xmm0
    vmovups   ymmword ptr [rdx + r9*4], ymm0
    add     r9, 8
    jmp     .L_gi_f16_256
.L_gi_f16_256_done:
    vzeroupper
    ret

    /* sl_gi_grid_16x16_avx512f(
     *   g0_col_t: *const f32 [rcx]  -- [r1][16] (stride 64B per rank a)
     *   w1_ay:    *const f32 [rdx]  -- [r1][16] (stride 64B per rank a)
     *   out_grid: *mut f32   [r8]   -- [16][16] (out[y * 16 + x], stride 64B per y)
     *   r1:       usize      [r9]   -- 1..=8
     *   scale:    *const f32 [rsp+40]
     * )
     * Uses ONLY Win64-volatile zmm0..2, zmm16..17, rax, rcx, rdx, r8..r11! */
    .globl sl_gi_grid_16x16_avx512f
sl_gi_grid_16x16_avx512f:
    mov     rax, qword ptr [rsp + 40]
    vbroadcastss zmm16, dword ptr [rax]
    vxorps  zmm17, zmm17, zmm17
    xor     r10, r10                        /* y = 0..16 */

    .p2align 4
.L_grid512_y:
    cmp     r10, 16
    jae     .L_grid512_done
    vxorps  zmm0, zmm0, zmm0                /* acc[0..16] = 0 */
    xor     r11, r11                        /* a = 0..r1 */

.L_grid512_a:
    cmp     r11, r9
    jae     .L_grid512_store
    mov     rax, r11
    shl     rax, 6                          /* a * 64 bytes */
    vmovups zmm1, zmmword ptr [rcx + rax]   /* g0_col_t[a][0..16] */
    lea     rax, [rax + r10*4]              /* a * 64 + y * 4 */
    vbroadcastss zmm2, dword ptr [rdx + rax] /* w1_ay[a][y] */
    vfmadd231ps zmm0, zmm1, zmm2
    inc     r11
    jmp     .L_grid512_a

.L_grid512_store:
    vmulps  zmm0, zmm0, zmm16
    vmaxps  zmm0, zmm0, zmm17
    mov     rax, r10
    shl     rax, 6                          /* y * 64 bytes */
    vmovups zmmword ptr [r8 + rax], zmm0
    inc     r10
    jmp     .L_grid512_y

.L_grid512_done:
    vzeroupper
    ret

    /* sl_gi_grid_16x16_avx2(g0_col_t [rcx], w1_ay [rdx], out_grid [r8], r1 [r9], scale [rsp+40]) */
    .globl sl_gi_grid_16x16_avx2
sl_gi_grid_16x16_avx2:
    mov     rax, qword ptr [rsp + 40]
    vbroadcastss ymm4, dword ptr [rax]
    vxorps  ymm5, ymm5, ymm5
    xor     r10, r10                        /* y = 0..16 */

    .p2align 4
.L_grid256_y:
    cmp     r10, 16
    jae     .L_grid256_done
    vxorps  ymm0, ymm0, ymm0                /* acc[0..8] */
    vxorps  ymm1, ymm1, ymm1                /* acc[8..16] */
    xor     r11, r11                        /* a = 0..r1 */

.L_grid256_a:
    cmp     r11, r9
    jae     .L_grid256_store
    mov     rax, r11
    shl     rax, 6
    lea     rax, [rax + r10*4]
    vbroadcastss ymm3, dword ptr [rdx + rax] /* w1_ay[a][y] */
    mov     rax, r11
    shl     rax, 6
    vmovups ymm2, ymmword ptr [rcx + rax]
    vfmadd231ps ymm0, ymm2, ymm3
    vmovups ymm2, ymmword ptr [rcx + rax + 32]
    vfmadd231ps ymm1, ymm2, ymm3
    inc     r11
    jmp     .L_grid256_a

.L_grid256_store:
    vmulps  ymm0, ymm0, ymm4
    vmulps  ymm1, ymm1, ymm4
    vmaxps  ymm0, ymm0, ymm5
    vmaxps  ymm1, ymm1, ymm5
    mov     rax, r10
    shl     rax, 6
    vmovups ymmword ptr [r8 + rax], ymm0
    vmovups ymmword ptr [r8 + rax + 32], ymm1
    inc     r10
    jmp     .L_grid256_y

.L_grid256_done:
    vzeroupper
    ret
    "#,
    options(raw)
);

#[cfg(all(target_arch = "x86_64", unix))]
core::arch::global_asm!(
    r#"
    .section .text
    .p2align 5

    /* SysV AMD64: rdi=src, rsi=dst, rdx=n */
    .globl sl_gi_f16_to_f32_avx512_f16c
sl_gi_f16_to_f32_avx512_f16c:
    xor     r9, r9
    mov     r10, rdx
    and     r10, -16
    .p2align 4
.L_gi_f16_512_u:
    cmp     r9, r10
    jae     .L_gi_f16_512_u_done
    vmovdqu   ymm0, ymmword ptr [rdi + r9*2]
    vcvtph2ps zmm0, ymm0
    vmovups   zmmword ptr [rsi + r9*4], zmm0
    add     r9, 16
    jmp     .L_gi_f16_512_u
.L_gi_f16_512_u_done:
    vzeroupper
    ret

    .globl sl_gi_f16_to_f32_avx2_f16c
sl_gi_f16_to_f32_avx2_f16c:
    xor     r9, r9
    mov     r10, rdx
    and     r10, -8
    .p2align 4
.L_gi_f16_256_u:
    cmp     r9, r10
    jae     .L_gi_f16_256_u_done
    vmovdqu   xmm0, xmmword ptr [rdi + r9*2]
    vcvtph2ps ymm0, xmm0
    vmovups   ymmword ptr [rsi + r9*4], ymm0
    add     r9, 8
    jmp     .L_gi_f16_256_u
.L_gi_f16_256_u_done:
    vzeroupper
    ret

    /* SysV AMD64: rdi=g0_col_t, rsi=w1_ay, rdx=out_grid, rcx=r1, r8=scale_ptr */
    .globl sl_gi_grid_16x16_avx512f
sl_gi_grid_16x16_avx512f:
    vbroadcastss zmm16, dword ptr [r8]
    vxorps  zmm17, zmm17, zmm17
    xor     r10, r10
    .p2align 4
.L_grid512_u_y:
    cmp     r10, 16
    jae     .L_grid512_u_done
    vxorps  zmm0, zmm0, zmm0
    xor     r11, r11
.L_grid512_u_a:
    cmp     r11, rcx
    jae     .L_grid512_u_store
    mov     rax, r11
    shl     rax, 6
    vmovups zmm1, zmmword ptr [rdi + rax]
    lea     rax, [rax + r10*4]
    vbroadcastss zmm2, dword ptr [rsi + rax]
    vfmadd231ps zmm0, zmm1, zmm2
    inc     r11
    jmp     .L_grid512_u_a
.L_grid512_u_store:
    vmulps  zmm0, zmm0, zmm16
    vmaxps  zmm0, zmm0, zmm17
    mov     rax, r10
    shl     rax, 6
    vmovups zmmword ptr [rdx + rax], zmm0
    inc     r10
    jmp     .L_grid512_u_y
.L_grid512_u_done:
    vzeroupper
    ret

    .globl sl_gi_grid_16x16_avx2
sl_gi_grid_16x16_avx2:
    vbroadcastss ymm4, dword ptr [r8]
    vxorps  ymm5, ymm5, ymm5
    xor     r10, r10
    .p2align 4
.L_grid256_u_y:
    cmp     r10, 16
    jae     .L_grid256_u_done
    vxorps  ymm0, ymm0, ymm0
    vxorps  ymm1, ymm1, ymm1
    xor     r11, r11
.L_grid256_u_a:
    cmp     r11, rcx
    jae     .L_grid256_u_store
    mov     rax, r11
    shl     rax, 6
    lea     rax, [rax + r10*4]
    vbroadcastss ymm3, dword ptr [rsi + rax]
    mov     rax, r11
    shl     rax, 6
    vmovups ymm2, ymmword ptr [rdi + rax]
    vfmadd231ps ymm0, ymm2, ymm3
    vmovups ymm2, ymmword ptr [rdi + rax + 32]
    vfmadd231ps ymm1, ymm2, ymm3
    inc     r11
    jmp     .L_grid256_u_a
.L_grid256_u_store:
    vmulps  ymm0, ymm0, ymm4
    vmulps  ymm1, ymm1, ymm4
    vmaxps  ymm0, ymm0, ymm5
    vmaxps  ymm1, ymm1, ymm5
    mov     rax, r10
    shl     rax, 6
    vmovups ymmword ptr [rdx + rax], ymm0
    vmovups ymmword ptr [rdx + rax + 32], ymm1
    inc     r10
    jmp     .L_grid256_u_y
.L_grid256_u_done:
    vzeroupper
    ret
    "#,
    options(raw)
);

#[cfg(all(target_arch = "x86_64", any(windows, unix)))]
unsafe extern "C" {
    fn sl_gi_f16_to_f32_avx512_f16c(src: *const u16, dst: *mut f32, n: usize);
    fn sl_gi_f16_to_f32_avx2_f16c(src: *const u16, dst: *mut f32, n: usize);
    fn sl_gi_grid_16x16_avx512f(
        g0_col_t: *const f32,
        w1_ay: *const f32,
        out_grid: *mut f32,
        r1: usize,
        scale: *const f32,
    );
    fn sl_gi_grid_16x16_avx2(
        g0_col_t: *const f32,
        w1_ay: *const f32,
        out_grid: *mut f32,
        r1: usize,
        scale: *const f32,
    );
}

/// Unpack a slice of IEEE-754 binary16 (`u16`) values into `f32` using hardware `F16C`
/// (`vcvtph2ps`) when available, with a bit-exact portable scalar tail/fallback.
pub fn unpack_f16_slice_to_f32(src: &[u16], dst: &mut [f32]) {
    let n = src.len().min(dst.len());
    if n == 0 {
        return;
    }
    let mut done = 0usize;
    #[cfg(all(target_arch = "x86_64", any(windows, unix)))]
    match detect_tier() {
        TIER_AVX512F_F16C if n >= 16 => {
            done = n & !15;
            // SAFETY: CPU feature bits `avx512f` + `f16c` verified; `done <= n <= src.len()/dst.len()`.
            unsafe { sl_gi_f16_to_f32_avx512_f16c(src.as_ptr(), dst.as_mut_ptr(), done) };
        }
        TIER_AVX2_F16C | TIER_AVX512F_F16C if n >= 8 => {
            done = n & !7;
            // SAFETY: CPU feature bits `avx2` + `f16c` verified; `done <= n <= src.len()/dst.len()`.
            unsafe { sl_gi_f16_to_f32_avx2_f16c(src.as_ptr(), dst.as_mut_ptr(), done) };
        }
        _ => {}
    }
    for i in done..n {
        dst[i] = f16_to_f32(src[i]);
    }
}

/// Scalar reference for `16 x 16` pre-contracted `SmoothGiTensorTrain` grid evaluation.
pub fn eval_grid_16x16_scalar(
    g0_col_t: &[[f32; SMOOTH_GI_NX]; MAX_TT_BOND_RANK],
    w1_ay: &[[f32; SMOOTH_GI_NY]; MAX_TT_BOND_RANK],
    r1: usize,
    scale: f32,
    out_grid: &mut [f32; SMOOTH_GI_NX * SMOOTH_GI_NY],
) {
    let rank = r1.min(MAX_TT_BOND_RANK);
    for (y, dst_row) in out_grid.chunks_exact_mut(SMOOTH_GI_NX).enumerate() {
        for (x, cell) in dst_row.iter_mut().enumerate() {
            let mut acc = 0.0_f32;
            for a in 0..rank {
                acc = g0_col_t[a][x].mul_add(w1_ay[a][y], acc);
            }
            *cell = (acc * scale).max(0.0);
        }
    }
}

/// Evaluate all `16 x 16 = 256` spatial cells of a frame-amortized `SmoothGiTensorTrain`
/// (`out_grid[y * 16 + x]`) in `16` ZMM vectors (`AVX-512F`) or `32` YMM vectors (`AVX2+FMA`),
/// falling back cleanly to [`eval_grid_16x16_scalar`].
pub fn eval_grid_16x16(
    g0_col_t: &[[f32; SMOOTH_GI_NX]; MAX_TT_BOND_RANK],
    w1_ay: &[[f32; SMOOTH_GI_NY]; MAX_TT_BOND_RANK],
    r1: usize,
    scale: f32,
    out_grid: &mut [f32; SMOOTH_GI_NX * SMOOTH_GI_NY],
) {
    let rank = r1.min(MAX_TT_BOND_RANK);
    #[cfg(all(target_arch = "x86_64", any(windows, unix)))]
    match detect_tier() {
        TIER_AVX512F_F16C => {
            // SAFETY: `avx512f` verified; `g0_col_t` & `w1_ay` are `[8][16]` contiguous `f32`,
            // `rank <= 8`, and `out_grid` has exact length 256.
            unsafe {
                sl_gi_grid_16x16_avx512f(
                    g0_col_t.as_ptr().cast::<f32>(),
                    w1_ay.as_ptr().cast::<f32>(),
                    out_grid.as_mut_ptr(),
                    rank,
                    &scale,
                );
            }
            return;
        }
        TIER_AVX2_F16C => {
            // SAFETY: `avx2` + `fma` verified; exact contiguous `[8][16]` / `[256]` buffers.
            unsafe {
                sl_gi_grid_16x16_avx2(
                    g0_col_t.as_ptr().cast::<f32>(),
                    w1_ay.as_ptr().cast::<f32>(),
                    out_grid.as_mut_ptr(),
                    rank,
                    &scale,
                );
            }
            return;
        }
        _ => {}
    }
    eval_grid_16x16_scalar(g0_col_t, w1_ay, rank, scale, out_grid);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f16c_runtime_unpack_matches_scalar_zero_bit_for_all_65536_codes() {
        let all_u16: Vec<u16> = (0..=u16::MAX).collect();
        let mut got = vec![0.0_f32; all_u16.len()];
        unpack_f16_slice_to_f32(&all_u16, &mut got);
        for (i, (&code, &val)) in all_u16.iter().zip(got.iter()).enumerate() {
            let expected = f16_to_f32(code);
            if expected.is_nan() {
                assert!(val.is_nan(), "code {code:#06x} at {i} should be NaN");
            } else {
                assert_eq!(
                    val.to_bits(),
                    expected.to_bits(),
                    "bit mismatch for f16 {code:#06x}"
                );
            }
        }
        for odd in 0..=35usize {
            let src = &all_u16[0x3400..0x3400 + odd];
            let mut dst = vec![-99.0_f32; odd + 4];
            unpack_f16_slice_to_f32(src, &mut dst[..odd]);
            for k in 0..odd {
                assert_eq!(dst[k].to_bits(), f16_to_f32(src[k]).to_bits());
            }
            assert_eq!(&dst[odd..], &[-99.0_f32; 4]);
        }
    }

    #[test]
    fn avx512_grid_16x16_matches_scalar_within_1e6() {
        let mut g0 = [[0.0_f32; SMOOTH_GI_NX]; MAX_TT_BOND_RANK];
        let mut w1 = [[0.0_f32; SMOOTH_GI_NY]; MAX_TT_BOND_RANK];
        for a in 0..6 {
            for (x, value) in g0[a][..16].iter_mut().enumerate() {
                *value = ((a * 17 + x * 13) as f32 * 0.037).sin();
            }
            for (y, value) in w1[a][..16].iter_mut().enumerate() {
                *value = ((a * 11 + y * 19) as f32 * 0.041).cos();
            }
        }
        let mut out_simd = [0.0_f32; 256];
        let mut out_scalar = [0.0_f32; 256];
        eval_grid_16x16(&g0, &w1, 6, 1.35, &mut out_simd);
        eval_grid_16x16_scalar(&g0, &w1, 6, 1.35, &mut out_scalar);

        let max_err = out_simd
            .iter()
            .zip(out_scalar.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f32, f32::max);
        assert!(
            max_err < 1e-6,
            "smooth_gi_tt_simd ({}) max_err={max_err:.3e}",
            smooth_gi_simd_isa()
        );
    }
}
