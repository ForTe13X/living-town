//! Wave 14 `P24.3` — Dual-ABI (`Win64` + `SysV AMD64`) Hand-Written `x86-64` SIMD Kernels
//! (`core::arch::global_asm!`) for Lowered `SURVIVAL-LISP` (`SLISP01`) Bilinear Resident Policies.
//!
//! Evaluates:
//! ```text
//! u[i] = clamp(c0 * h[i] + c1 * w[i] + c2 * s[i] + c3 * h[i] * s[i] + c4, c5, c6)
//! ```
//! factored in Horner form `h * (c3 * s + c0) + (c1 * w + (c2 * s + c4))` so every backend
//! (`AVX-512F` 16-wide, `AVX2+FMA` 8-wide, and portable Rust scalar via IEEE-754 `f32::mul_add`)
//! executes the exact same single-rounded FMA sequence and produces bit-identical results.
//!
//! # ABI & Register Discipline
//! - **`sl_lisp_policy_avx512f`**: touches ONLY Win64-volatile `zmm0..4`, `zmm16..22`, and
//!   `rax, rcx, rdx, r8..r11` (zero callee-saved spills), ending with `vzeroupper` before `ret`.
//! - **`sl_lisp_policy_avx2_fma`**: touches ONLY Win64-volatile `ymm0..5` and
//!   `rax, rcx, rdx, r8..r11` (zero XMM spills), ending with `vzeroupper` before `ret`.
//! - **Runtime dispatch**: cached in a lock-free `AtomicU8` (`policy_simd_isa()`), with odd-tail
//!   scalar handling and slice-length clamping so safe callers can never panic or read/write OOB.

#![warn(clippy::unwrap_used)]

use std::sync::atomic::{AtomicU8, Ordering};

/// Runtime-selected SIMD execution tier for lowered bilinear policies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PolicySimdTier {
    Avx512F,
    Avx2Fma,
    Scalar,
}

impl PolicySimdTier {
    /// Stable lowercase ISA identifier string (`"avx512f"`, `"avx2+fma"`, or `"scalar"`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Avx512F => "avx512f",
            Self::Avx2Fma => "avx2+fma",
            Self::Scalar => "scalar",
        }
    }
}

const TIER_UNINIT: u8 = 0;
const TIER_SCALAR: u8 = 1;
const TIER_AVX2_FMA: u8 = 2;
const TIER_AVX512F: u8 = 3;

static CACHED_POLICY_ISA: AtomicU8 = AtomicU8::new(TIER_UNINIT);

#[inline]
fn probe_host_tier() -> PolicySimdTier {
    #[cfg(all(
        target_arch = "x86_64",
        any(windows, all(unix, not(target_os = "macos")))
    ))]
    {
        if std::arch::is_x86_feature_detected!("avx512f")
            && std::arch::is_x86_feature_detected!("fma")
        {
            return PolicySimdTier::Avx512F;
        }
        if std::arch::is_x86_feature_detected!("avx2") && std::arch::is_x86_feature_detected!("fma")
        {
            return PolicySimdTier::Avx2Fma;
        }
    }
    PolicySimdTier::Scalar
}

/// Detect (and cache via `AtomicU8`) the widest supported policy SIMD ISA on the current CPU.
#[inline]
pub fn detected_policy_simd_tier() -> PolicySimdTier {
    match CACHED_POLICY_ISA.load(Ordering::Relaxed) {
        TIER_AVX512F => return PolicySimdTier::Avx512F,
        TIER_AVX2_FMA => return PolicySimdTier::Avx2Fma,
        TIER_SCALAR => return PolicySimdTier::Scalar,
        _ => {}
    }
    let tier = probe_host_tier();
    let code = match tier {
        PolicySimdTier::Avx512F => TIER_AVX512F,
        PolicySimdTier::Avx2Fma => TIER_AVX2_FMA,
        PolicySimdTier::Scalar => TIER_SCALAR,
    };
    CACHED_POLICY_ISA.store(code, Ordering::Relaxed);
    tier
}

/// Active cached SIMD ISA identifier (`"avx512f"`, `"avx2+fma"`, or `"scalar"`).
#[inline]
pub fn policy_simd_isa() -> &'static str {
    detected_policy_simd_tier().as_str()
}

// ============================================================================
// Hand-written x86-64 AVX-512F (16-wide) & AVX2+FMA (8-wide) Assembly Kernels
// ============================================================================

#[cfg(all(target_arch = "x86_64", windows))]
core::arch::global_asm!(
    r#"
    .text
    .p2align 5

    /* Win64 ABI:
     *   rcx = hunger: *const f32
     *   rdx = warmth: *const f32
     *   r8  = stress: *const f32
     *   r9  = out:    *mut f32
     *   [rsp + 40] = n: usize
     *   [rsp + 48] = coeffs: *const f32 ([c0, c1, c2, c3, c4, c5, c6])
     * Volatile registers ONLY: zmm0..4, zmm16..22, rax, rcx, rdx, r8..r11.
     */
    .globl sl_lisp_policy_avx512f
sl_lisp_policy_avx512f:
    mov          rax, qword ptr [rsp + 40]
    and          rax, -16
    jz           .L_sl_p512_done
    mov          r11, qword ptr [rsp + 48]
    vbroadcastss zmm16, dword ptr [r11 + 0]
    vbroadcastss zmm17, dword ptr [r11 + 4]
    vbroadcastss zmm18, dword ptr [r11 + 8]
    vbroadcastss zmm19, dword ptr [r11 + 12]
    vbroadcastss zmm20, dword ptr [r11 + 16]
    vbroadcastss zmm21, dword ptr [r11 + 20]
    vbroadcastss zmm22, dword ptr [r11 + 24]
    xor          r10, r10
.L_sl_p512_loop:
    vmovups      zmm0, zmmword ptr [rcx + r10*4]
    vmovups      zmm1, zmmword ptr [rdx + r10*4]
    vmovups      zmm2, zmmword ptr [r8  + r10*4]
    vmovaps      zmm3, zmm16
    vmovaps      zmm4, zmm20
    vfmadd231ps  zmm3, zmm2, zmm19
    vfmadd231ps  zmm4, zmm2, zmm18
    vfmadd231ps  zmm4, zmm1, zmm17
    vfmadd231ps  zmm4, zmm0, zmm3
    vmaxps       zmm4, zmm4, zmm21
    vminps       zmm4, zmm4, zmm22
    vmovups      zmmword ptr [r9 + r10*4], zmm4
    add          r10, 16
    cmp          r10, rax
    jb           .L_sl_p512_loop
.L_sl_p512_done:
    vzeroupper
    ret

    /* Win64 ABI AVX2+FMA 8-wide kernel:
     * Volatile registers ONLY: ymm0..5, rax, rcx, rdx, r8..r11.
     */
    .p2align 5
    .globl sl_lisp_policy_avx2_fma
sl_lisp_policy_avx2_fma:
    mov          r11, qword ptr [rsp + 40]
    and          r11, -8
    jz           .L_sl_p256_done
    mov          rax, qword ptr [rsp + 48]
    xor          r10, r10
.L_sl_p256_loop:
    vmovups      ymm0, ymmword ptr [rcx + r10*4]
    vmovups      ymm1, ymmword ptr [rdx + r10*4]
    vmovups      ymm2, ymmword ptr [r8  + r10*4]
    vbroadcastss ymm3, dword ptr [rax + 0]
    vbroadcastss ymm5, dword ptr [rax + 12]
    vfmadd231ps  ymm3, ymm2, ymm5
    vbroadcastss ymm4, dword ptr [rax + 16]
    vbroadcastss ymm5, dword ptr [rax + 8]
    vfmadd231ps  ymm4, ymm2, ymm5
    vbroadcastss ymm5, dword ptr [rax + 4]
    vfmadd231ps  ymm4, ymm1, ymm5
    vfmadd231ps  ymm4, ymm0, ymm3
    vbroadcastss ymm5, dword ptr [rax + 20]
    vmaxps       ymm4, ymm4, ymm5
    vbroadcastss ymm5, dword ptr [rax + 24]
    vminps       ymm4, ymm4, ymm5
    vmovups      ymmword ptr [r9 + r10*4], ymm4
    add          r10, 8
    cmp          r10, r11
    jb           .L_sl_p256_loop
.L_sl_p256_done:
    vzeroupper
    ret
"#,
    options(raw)
);

#[cfg(all(target_arch = "x86_64", unix, not(target_os = "macos")))]
core::arch::global_asm!(
    r#"
    .text
    .p2align 5

    /* SysV AMD64 ABI:
     *   rdi = hunger: *const f32
     *   rsi = warmth: *const f32
     *   rdx = stress: *const f32
     *   rcx = out:    *mut f32
     *   r8  = n:      usize
     *   r9  = coeffs: *const f32 ([c0, c1, c2, c3, c4, c5, c6])
     */
    .globl sl_lisp_policy_avx512f
sl_lisp_policy_avx512f:
    mov          rax, r8
    and          rax, -16
    jz           .L_sl_u_p512_done
    vbroadcastss zmm16, dword ptr [r9 + 0]
    vbroadcastss zmm17, dword ptr [r9 + 4]
    vbroadcastss zmm18, dword ptr [r9 + 8]
    vbroadcastss zmm19, dword ptr [r9 + 12]
    vbroadcastss zmm20, dword ptr [r9 + 16]
    vbroadcastss zmm21, dword ptr [r9 + 20]
    vbroadcastss zmm22, dword ptr [r9 + 24]
    xor          r10, r10
.L_sl_u_p512_loop:
    vmovups      zmm0, zmmword ptr [rdi + r10*4]
    vmovups      zmm1, zmmword ptr [rsi + r10*4]
    vmovups      zmm2, zmmword ptr [rdx + r10*4]
    vmovaps      zmm3, zmm16
    vmovaps      zmm4, zmm20
    vfmadd231ps  zmm3, zmm2, zmm19
    vfmadd231ps  zmm4, zmm2, zmm18
    vfmadd231ps  zmm4, zmm1, zmm17
    vfmadd231ps  zmm4, zmm0, zmm3
    vmaxps       zmm4, zmm4, zmm21
    vminps       zmm4, zmm4, zmm22
    vmovups      zmmword ptr [rcx + r10*4], zmm4
    add          r10, 16
    cmp          r10, rax
    jb           .L_sl_u_p512_loop
.L_sl_u_p512_done:
    vzeroupper
    ret

    .p2align 5
    .globl sl_lisp_policy_avx2_fma
sl_lisp_policy_avx2_fma:
    mov          r11, r8
    and          r11, -8
    jz           .L_sl_u_p256_done
    xor          r10, r10
.L_sl_u_p256_loop:
    vmovups      ymm0, ymmword ptr [rdi + r10*4]
    vmovups      ymm1, ymmword ptr [rsi + r10*4]
    vmovups      ymm2, ymmword ptr [rdx + r10*4]
    vbroadcastss ymm3, dword ptr [r9 + 0]
    vbroadcastss ymm5, dword ptr [r9 + 12]
    vfmadd231ps  ymm3, ymm2, ymm5
    vbroadcastss ymm4, dword ptr [r9 + 16]
    vbroadcastss ymm5, dword ptr [r9 + 8]
    vfmadd231ps  ymm4, ymm2, ymm5
    vbroadcastss ymm5, dword ptr [r9 + 4]
    vfmadd231ps  ymm4, ymm1, ymm5
    vfmadd231ps  ymm4, ymm0, ymm3
    vbroadcastss ymm5, dword ptr [r9 + 20]
    vmaxps       ymm4, ymm4, ymm5
    vbroadcastss ymm5, dword ptr [r9 + 24]
    vminps       ymm4, ymm4, ymm5
    vmovups      ymmword ptr [rcx + r10*4], ymm4
    add          r10, 8
    cmp          r10, r11
    jb           .L_sl_u_p256_loop
.L_sl_u_p256_done:
    vzeroupper
    ret
"#,
    options(raw)
);

#[cfg(all(
    target_arch = "x86_64",
    any(windows, all(unix, not(target_os = "macos")))
))]
unsafe extern "C" {
    fn sl_lisp_policy_avx512f(
        hunger: *const f32,
        warmth: *const f32,
        stress: *const f32,
        out: *mut f32,
        n: usize,
        coeffs: *const f32,
    );
    fn sl_lisp_policy_avx2_fma(
        hunger: *const f32,
        warmth: *const f32,
        stress: *const f32,
        out: *mut f32,
        n: usize,
        coeffs: *const f32,
    );
}

/// Bit-exact portable scalar evaluation of one resident's bilinear policy matching the exact
/// `vfmadd231ps` + `vmaxps` + `vminps` operation order of the `AVX-512F` and `AVX2+FMA` kernels.
#[inline(always)]
pub fn eval_bilinear_policy_one_scalar(h: f32, w: f32, s: f32, coeffs: [f32; 7]) -> f32 {
    let t0 = s.mul_add(coeffs[3], coeffs[0]);
    let acc = s.mul_add(coeffs[2], coeffs[4]);
    let acc = w.mul_add(coeffs[1], acc);
    let acc = h.mul_add(t0, acc);
    let lo = if acc > coeffs[5] { acc } else { coeffs[5] };
    if lo < coeffs[6] { lo } else { coeffs[6] }
}

/// Portable scalar batch evaluation over `min(hunger.len(), warmth.len(), stress.len(), out.len())`.
/// Guaranteed panic-free and bit-exact with both SIMD assembly kernels.
#[inline]
pub fn eval_bilinear_policy_scalar(
    hunger: &[f32],
    warmth: &[f32],
    stress: &[f32],
    out: &mut [f32],
    coeffs: [f32; 7],
) {
    let n = hunger
        .len()
        .min(warmth.len())
        .min(stress.len())
        .min(out.len());
    for i in 0..n {
        out[i] = eval_bilinear_policy_one_scalar(hunger[i], warmth[i], stress[i], coeffs);
    }
}

/// Evaluate a lowered bilinear policy using a specific requested [`PolicySimdTier`] (safely
/// downgrading to a supported tier if the host CPU lacks the requested ISA).
/// Returns the actual tier executed (for lengths smaller than the vector width, still reports the
/// selected tier while executing the bit-exact scalar tail).
pub fn eval_bilinear_policy_with_tier(
    hunger: &[f32],
    warmth: &[f32],
    stress: &[f32],
    out: &mut [f32],
    coeffs: [f32; 7],
    requested: PolicySimdTier,
) -> PolicySimdTier {
    let n = hunger
        .len()
        .min(warmth.len())
        .min(stress.len())
        .min(out.len());
    let host = detected_policy_simd_tier();
    let effective = match (requested, host) {
        (PolicySimdTier::Avx512F, PolicySimdTier::Avx512F) => PolicySimdTier::Avx512F,
        (PolicySimdTier::Avx512F, PolicySimdTier::Avx2Fma)
        | (PolicySimdTier::Avx2Fma, PolicySimdTier::Avx512F)
        | (PolicySimdTier::Avx2Fma, PolicySimdTier::Avx2Fma) => PolicySimdTier::Avx2Fma,
        _ => PolicySimdTier::Scalar,
    };
    if n == 0 {
        return effective;
    }

    #[cfg(all(
        target_arch = "x86_64",
        any(windows, all(unix, not(target_os = "macos")))
    ))]
    match effective {
        PolicySimdTier::Avx512F => {
            let vec_n = n & !15;
            if vec_n > 0 {
                // SAFETY:
                // - Runtime CPUID (`avx512f` + `fma`) verified via `detected_policy_simd_tier()`.
                // - `vec_n <= n <= min(hunger, warmth, stress, out).len()`, so all 16-lane
                //   unaligned loads/stores stay strictly within slice bounds.
                // - `coeffs` points to 7 contiguous `f32` values (`28` bytes).
                unsafe {
                    sl_lisp_policy_avx512f(
                        hunger.as_ptr(),
                        warmth.as_ptr(),
                        stress.as_ptr(),
                        out.as_mut_ptr(),
                        vec_n,
                        coeffs.as_ptr(),
                    );
                }
            }
            if vec_n < n {
                eval_bilinear_policy_scalar(
                    &hunger[vec_n..n],
                    &warmth[vec_n..n],
                    &stress[vec_n..n],
                    &mut out[vec_n..n],
                    coeffs,
                );
            }
            return PolicySimdTier::Avx512F;
        }
        PolicySimdTier::Avx2Fma => {
            let vec_n = n & !7;
            if vec_n > 0 {
                // SAFETY:
                // - Runtime CPUID (`avx2` + `fma`) verified via `detected_policy_simd_tier()`.
                // - `vec_n <= n <= min(hunger, warmth, stress, out).len()`, so all 8-lane
                //   unaligned loads/stores stay strictly within slice bounds.
                // - `coeffs` points to 7 contiguous `f32` values (`28` bytes).
                unsafe {
                    sl_lisp_policy_avx2_fma(
                        hunger.as_ptr(),
                        warmth.as_ptr(),
                        stress.as_ptr(),
                        out.as_mut_ptr(),
                        vec_n,
                        coeffs.as_ptr(),
                    );
                }
            }
            if vec_n < n {
                eval_bilinear_policy_scalar(
                    &hunger[vec_n..n],
                    &warmth[vec_n..n],
                    &stress[vec_n..n],
                    &mut out[vec_n..n],
                    coeffs,
                );
            }
            return PolicySimdTier::Avx2Fma;
        }
        PolicySimdTier::Scalar => {}
    }

    eval_bilinear_policy_scalar(
        &hunger[..n],
        &warmth[..n],
        &stress[..n],
        &mut out[..n],
        coeffs,
    );
    PolicySimdTier::Scalar
}

/// Safe Rust entry point evaluating `u = clamp(c0*h + c1*w + c2*s + c3*h*s + c4, c5, c6)`
/// across Structure-of-Arrays resident slices using the cached runtime SIMD ISA (`AVX-512F` ->
/// `AVX2+FMA` -> portable scalar) with odd-tail scalar handling.
///
/// Clamps iteration count to `min(hunger.len(), warmth.len(), stress.len(), out.len())`,
/// never panics, and never accesses out of bounds.
pub fn eval_bilinear_policy_soa(
    hunger: &[f32],
    warmth: &[f32],
    stress: &[f32],
    out: &mut [f32],
    coeffs: [f32; 7],
) {
    let tier = detected_policy_simd_tier();
    let _ = eval_bilinear_policy_with_tier(hunger, warmth, stress, out, coeffs, tier);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deterministic_inputs(len: usize, seed: u64) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
        let mut h = Vec::with_capacity(len);
        let mut w = Vec::with_capacity(len);
        let mut s = Vec::with_capacity(len);
        let mut x = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut next_u01 = || -> f32 {
            x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = x;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^= z >> 31;
            ((z >> 40) as f32) / 16_777_215.0
        };
        for _ in 0..len {
            h.push(next_u01() * 1.4 - 0.2);
            w.push(next_u01() * 1.4 - 0.2);
            s.push(next_u01() * 1.4 - 0.2);
        }
        (h, w, s)
    }

    #[test]
    fn policy_simd_isa_is_known_and_cached() {
        let first = policy_simd_isa();
        let second = policy_simd_isa();
        assert_eq!(first, second);
        assert!(
            matches!(first, "avx512f" | "avx2+fma" | "scalar"),
            "unexpected ISA string: {first}"
        );
    }

    #[test]
    fn odd_tail_fuzz_0_to_127_is_bit_exact_across_all_tiers_with_guard_sentinels() {
        const SENTINEL: f32 = -777.25;
        let coeff_sets: [[f32; 7]; 4] = [
            [0.32, -0.48, 0.32, 0.24, 0.52, 0.0, 1.0],
            [0.70, -0.23, 0.125, 0.12, 0.11, 0.0, 1.0],
            [-0.41, 0.88, -0.17, -0.63, 0.25, -2.5, 2.5],
            [
                0.15,
                0.25,
                0.35,
                0.45,
                -0.10,
                f32::NEG_INFINITY,
                f32::INFINITY,
            ],
        ];

        for (ci, &coeffs) in coeff_sets.iter().enumerate() {
            for len in 0..=127usize {
                let (h, w, s) =
                    deterministic_inputs(len, 0x5150_0000 + (ci as u64) * 997 + len as u64);
                let mut ref_out = vec![SENTINEL; len + 17];
                eval_bilinear_policy_scalar(&h, &w, &s, &mut ref_out[..len], coeffs);

                // Auto-dispatched entry point
                let mut auto_out = vec![SENTINEL; len + 17];
                eval_bilinear_policy_soa(&h, &w, &s, &mut auto_out[..len], coeffs);
                for i in 0..len {
                    assert_eq!(
                        auto_out[i].to_bits(),
                        ref_out[i].to_bits(),
                        "auto mismatch ci={ci} len={len} i={i}: got={} ref={}",
                        auto_out[i],
                        ref_out[i]
                    );
                }
                for &g in &auto_out[len..] {
                    assert_eq!(g.to_bits(), SENTINEL.to_bits(), "OOB write past len={len}");
                }

                // Explicitly test every tier supported by this CPU
                for tier in [
                    PolicySimdTier::Scalar,
                    PolicySimdTier::Avx2Fma,
                    PolicySimdTier::Avx512F,
                ] {
                    let mut tier_out = vec![SENTINEL; len + 17];
                    let _ = eval_bilinear_policy_with_tier(
                        &h,
                        &w,
                        &s,
                        &mut tier_out[..len],
                        coeffs,
                        tier,
                    );
                    for i in 0..len {
                        assert_eq!(
                            tier_out[i].to_bits(),
                            ref_out[i].to_bits(),
                            "tier={tier:?} mismatch ci={ci} len={len} i={i}: got={} ref={}",
                            tier_out[i],
                            ref_out[i]
                        );
                    }
                    for &g in &tier_out[len..] {
                        assert_eq!(
                            g.to_bits(),
                            SENTINEL.to_bits(),
                            "tier={tier:?} OOB write past len={len}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn mismatched_slice_lengths_and_inverted_bounds_never_panic_or_write_oob() {
        let h = vec![0.5_f32; 37];
        let w = vec![0.3_f32; 19];
        let s = vec![0.8_f32; 29];
        let mut out = vec![-99.0_f32; 50];
        let coeffs = [0.4, -0.2, 0.3, 0.1, 0.05, 0.0, 1.0];
        eval_bilinear_policy_soa(&h, &w, &s, &mut out, coeffs);

        let expected = eval_bilinear_policy_one_scalar(0.5, 0.3, 0.8, coeffs);
        for (i, &val) in out.iter().enumerate() {
            if i < 19 {
                assert_eq!(val.to_bits(), expected.to_bits());
            } else {
                assert_eq!(
                    val.to_bits(),
                    (-99.0_f32).to_bits(),
                    "untouched tail slot {i}"
                );
            }
        }

        // Inverted clamp bounds (c5 > c6): must never panic and must match scalar exactly.
        let inv_coeffs = [0.4, -0.2, 0.3, 0.1, 0.05, 0.9, 0.2];
        let mut inv_simd = vec![0.0_f32; 33];
        let mut inv_scalar = vec![0.0_f32; 33];
        eval_bilinear_policy_soa(&h[..33], &h[..33], &h[..33], &mut inv_simd, inv_coeffs);
        eval_bilinear_policy_scalar(&h[..33], &h[..33], &h[..33], &mut inv_scalar, inv_coeffs);
        for i in 0..33 {
            assert_eq!(inv_simd[i].to_bits(), inv_scalar[i].to_bits());
        }
    }

    #[test]
    fn bench_102400_residents_parity_and_throughput() {
        const N: usize = 102_400;
        let (h, w, s) = deterministic_inputs(N, 0xBEEF_2403);
        let coeffs = [0.32, -0.48, 0.32, 0.24, 0.52, 0.0, 1.0];
        let mut out_scalar = vec![0.0_f32; N];
        let mut out_avx2 = vec![0.0_f32; N];
        let mut out_active = vec![0.0_f32; N];

        eval_bilinear_policy_scalar(&h, &w, &s, &mut out_scalar, coeffs);
        let _ = eval_bilinear_policy_with_tier(
            &h,
            &w,
            &s,
            &mut out_avx2,
            coeffs,
            PolicySimdTier::Avx2Fma,
        );
        eval_bilinear_policy_soa(&h, &w, &s, &mut out_active, coeffs);

        let mut max_diff = 0.0_f32;
        for i in 0..N {
            assert_eq!(out_active[i].to_bits(), out_scalar[i].to_bits());
            assert_eq!(out_avx2[i].to_bits(), out_scalar[i].to_bits());
            let d = (out_active[i] - out_scalar[i]).abs();
            if d > max_diff {
                max_diff = d;
            }
        }
        assert_eq!(max_diff, 0.0);
    }
}
