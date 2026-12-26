//! Hardware-accelerated IEEE-754 binary16 (`f16`) -> `f32` SIMD unpack leaf (`F16C` `vcvtph2ps`)
//! for `SLGI01` Smooth GI Tensor Train cores.
//!
//! Provides hand-written dual-ABI (Win64 + SysV AMD64) `core::arch::global_asm!` kernels:
//! - `sl_f16_to_f32_avx512_f16c`: 16-wide `vcvtph2ps zmm0, ymm0` (`AVX-512F + F16C`)
//! - `sl_f16_to_f32_avx2_f16c`: 8-wide `vcvtph2ps ymm0, xmm0` (`AVX2 + F16C`)
//! - Portable scalar fallback (`crate::tensor_field::f16_to_f32`) for odd tails and non-F16C CPUs.
//!
//! Runtime ISA selection is cached in a lock-free `AtomicU8` so steady-state calls incur zero
//! CPUID overhead. All `unsafe` is strictly encapsulated inside this module.

use std::sync::atomic::{AtomicU8, Ordering};

use crate::tensor_field::f16_to_f32;

const ISA_UNINIT: u8 = 0;
const ISA_SCALAR: u8 = 1;
const ISA_AVX2_F16C: u8 = 2;
const ISA_AVX512_F16C: u8 = 3;

static CACHED_ISA: AtomicU8 = AtomicU8::new(ISA_UNINIT);

#[cfg(all(target_arch = "x86_64", windows))]
core::arch::global_asm!(
    r#"
    .text
    .p2align 5

    // void sl_f16_to_f32_avx512_f16c(const uint16_t* src [rcx], float* dst [rdx], size_t n [r8])
    // Win64 ABI volatile regs only: zmm0, rax, rcx, rdx, r8, r9 (zero callee-saved spills).
    .globl sl_f16_to_f32_avx512_f16c
sl_f16_to_f32_avx512_f16c:
    mov       rax, r8
    and       rax, -16
    xor       r9, r9
    cmp       r9, rax
    jae       .L_win64_f16_avx512_done
.L_win64_f16_avx512_loop:
    vmovdqu   ymm0, ymmword ptr [rcx + r9*2]
    vcvtph2ps zmm0, ymm0
    vmovups   zmmword ptr [rdx + r9*4], zmm0
    add       r9, 16
    cmp       r9, rax
    jb        .L_win64_f16_avx512_loop
.L_win64_f16_avx512_done:
    vzeroupper
    ret

    .p2align 5

    // void sl_f16_to_f32_avx2_f16c(const uint16_t* src [rcx], float* dst [rdx], size_t n [r8])
    // Win64 ABI volatile regs only: ymm0, rax, rcx, rdx, r8, r9 (zero callee-saved spills).
    .globl sl_f16_to_f32_avx2_f16c
sl_f16_to_f32_avx2_f16c:
    mov       rax, r8
    and       rax, -8
    xor       r9, r9
    cmp       r9, rax
    jae       .L_win64_f16_avx2_done
.L_win64_f16_avx2_loop:
    vmovdqu   xmm0, xmmword ptr [rcx + r9*2]
    vcvtph2ps ymm0, xmm0
    vmovups   ymmword ptr [rdx + r9*4], ymm0
    add       r9, 8
    cmp       r9, rax
    jb        .L_win64_f16_avx2_loop
.L_win64_f16_avx2_done:
    vzeroupper
    ret
"#,
    options(raw)
);

#[cfg(all(target_arch = "x86_64", not(windows), not(target_os = "macos")))]
core::arch::global_asm!(
    r#"
    .text
    .p2align 5

    // void sl_f16_to_f32_avx512_f16c(const uint16_t* src [rdi], float* dst [rsi], size_t n [rdx])
    // SysV AMD64 ABI volatile regs only: zmm0, rax, rdi, rsi, rdx, r9.
    .globl sl_f16_to_f32_avx512_f16c
sl_f16_to_f32_avx512_f16c:
    mov       rax, rdx
    and       rax, -16
    xor       r9, r9
    cmp       r9, rax
    jae       .L_sysv_f16_avx512_done
.L_sysv_f16_avx512_loop:
    vmovdqu   ymm0, ymmword ptr [rdi + r9*2]
    vcvtph2ps zmm0, ymm0
    vmovups   zmmword ptr [rsi + r9*4], zmm0
    add       r9, 16
    cmp       r9, rax
    jb        .L_sysv_f16_avx512_loop
.L_sysv_f16_avx512_done:
    vzeroupper
    ret

    .p2align 5

    // void sl_f16_to_f32_avx2_f16c(const uint16_t* src [rdi], float* dst [rsi], size_t n [rdx])
    // SysV AMD64 ABI volatile regs only: ymm0, rax, rdi, rsi, rdx, r9.
    .globl sl_f16_to_f32_avx2_f16c
sl_f16_to_f32_avx2_f16c:
    mov       rax, rdx
    and       rax, -8
    xor       r9, r9
    cmp       r9, rax
    jae       .L_sysv_f16_avx2_done
.L_sysv_f16_avx2_loop:
    vmovdqu   xmm0, xmmword ptr [rdi + r9*2]
    vcvtph2ps ymm0, xmm0
    vmovups   ymmword ptr [rsi + r9*4], ymm0
    add       r9, 8
    cmp       r9, rax
    jb        .L_sysv_f16_avx2_loop
.L_sysv_f16_avx2_done:
    vzeroupper
    ret
"#,
    options(raw)
);

#[cfg(all(target_arch = "x86_64", target_os = "macos"))]
core::arch::global_asm!(
    r#"
    .text
    .p2align 5

    .globl _sl_f16_to_f32_avx512_f16c
_sl_f16_to_f32_avx512_f16c:
    mov       rax, rdx
    and       rax, -16
    xor       r9, r9
    cmp       r9, rax
    jae       .L_macos_f16_avx512_done
.L_macos_f16_avx512_loop:
    vmovdqu   ymm0, ymmword ptr [rdi + r9*2]
    vcvtph2ps zmm0, ymm0
    vmovups   zmmword ptr [rsi + r9*4], zmm0
    add       r9, 16
    cmp       r9, rax
    jb        .L_macos_f16_avx512_loop
.L_macos_f16_avx512_done:
    vzeroupper
    ret

    .p2align 5

    .globl _sl_f16_to_f32_avx2_f16c
_sl_f16_to_f32_avx2_f16c:
    mov       rax, rdx
    and       rax, -8
    xor       r9, r9
    cmp       r9, rax
    jae       .L_macos_f16_avx2_done
.L_macos_f16_avx2_loop:
    vmovdqu   xmm0, xmmword ptr [rdi + r9*2]
    vcvtph2ps ymm0, xmm0
    vmovups   ymmword ptr [rsi + r9*4], ymm0
    add       r9, 8
    cmp       r9, rax
    jb        .L_macos_f16_avx2_loop
.L_macos_f16_avx2_done:
    vzeroupper
    ret
"#,
    options(raw)
);

#[cfg(target_arch = "x86_64")]
unsafe extern "C" {
    fn sl_f16_to_f32_avx512_f16c(src: *const u16, dst: *mut f32, n: usize);
    fn sl_f16_to_f32_avx2_f16c(src: *const u16, dst: *mut f32, n: usize);
}

#[inline]
fn detect_isa_code() -> u8 {
    let cached = CACHED_ISA.load(Ordering::Relaxed);
    if cached != ISA_UNINIT {
        return cached;
    }

    #[cfg(target_arch = "x86_64")]
    let code = if std::arch::is_x86_feature_detected!("avx512f")
        && std::arch::is_x86_feature_detected!("f16c")
    {
        ISA_AVX512_F16C
    } else if std::arch::is_x86_feature_detected!("avx2")
        && std::arch::is_x86_feature_detected!("f16c")
    {
        ISA_AVX2_F16C
    } else {
        ISA_SCALAR
    };

    #[cfg(not(target_arch = "x86_64"))]
    let code = ISA_SCALAR;

    CACHED_ISA.store(code, Ordering::Relaxed);
    code
}

/// Returns the cached active runtime ISA tier for `f16` -> `f32` unpacking:
/// `"avx512f+f16c"`, `"avx2+f16c"`, or `"scalar"`.
#[inline]
pub fn f16c_simd_isa() -> &'static str {
    match detect_isa_code() {
        ISA_AVX512_F16C => "avx512f+f16c",
        ISA_AVX2_F16C => "avx2+f16c",
        _ => "scalar",
    }
}

#[inline]
fn unpack_f16_slice_scalar(src: &[u16], dst: &mut [f32]) {
    for (&h, out) in src.iter().zip(dst.iter_mut()) {
        *out = f16_to_f32(h);
    }
}

/// Safe hardware-dispatched IEEE-754 binary16 (`u16`) -> `f32` slice unpacker.
///
/// Unpacks `n = src.len().min(dst.len())` elements using 16-wide `AVX-512F + F16C`
/// (`vcvtph2ps zmm0, ymm0`), 8-wide `AVX2 + F16C` (`vcvtph2ps ymm0, xmm0`), or scalar fallback,
/// finishing any odd tail elements with [`crate::tensor_field::f16_to_f32`].
pub fn unpack_f16_slice_to_f32(src: &[u16], dst: &mut [f32]) {
    let n = src.len().min(dst.len());
    if n == 0 {
        return;
    }

    #[cfg(target_arch = "x86_64")]
    {
        match detect_isa_code() {
            ISA_AVX512_F16C if n >= 16 => {
                let vec_n = n & !15;
                // SAFETY: `AVX-512F` and `F16C` were verified via `is_x86_feature_detected!`;
                // `vec_n <= n <= src.len()` and `vec_n <= dst.len()`; non-overlapping borrows
                // guaranteed by Rust's `&[u16]` / `&mut [f32]` aliasing rules.
                unsafe {
                    sl_f16_to_f32_avx512_f16c(src.as_ptr(), dst.as_mut_ptr(), vec_n);
                }
                if vec_n < n {
                    unpack_f16_slice_scalar(&src[vec_n..n], &mut dst[vec_n..n]);
                }
                return;
            }
            ISA_AVX2_F16C if n >= 8 => {
                let vec_n = n & !7;
                // SAFETY: `AVX2` and `F16C` were verified via `is_x86_feature_detected!`;
                // `vec_n <= n <= src.len()` and `vec_n <= dst.len()`.
                unsafe {
                    sl_f16_to_f32_avx2_f16c(src.as_ptr(), dst.as_mut_ptr(), vec_n);
                }
                if vec_n < n {
                    unpack_f16_slice_scalar(&src[vec_n..n], &mut dst[vec_n..n]);
                }
                return;
            }
            _ => {}
        }
    }

    unpack_f16_slice_scalar(&src[..n], &mut dst[..n]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_ieee754_parity(label: &str, src: &[u16], got: &[f32]) {
        assert_eq!(src.len(), got.len(), "{label}: length mismatch");
        for (idx, (&h, &actual)) in src.iter().zip(got.iter()).enumerate() {
            let expected = f16_to_f32(h);
            if expected.is_nan() {
                assert!(
                    actual.is_nan(),
                    "{label}[{idx}] ({h:#06x}): expected NaN, got {actual} ({:#010x})",
                    actual.to_bits()
                );
            } else {
                assert_eq!(
                    actual.to_bits(),
                    expected.to_bits(),
                    "{label}[{idx}] ({h:#06x}): bit mismatch got={:#010x} ({actual}) expected={:#010x} ({expected})",
                    actual.to_bits(),
                    expected.to_bits()
                );
            }
        }
    }

    #[test]
    fn exhaustive_65536_and_odd_lengths_zero_bit_ieee754_parity() {
        let isa = f16c_simd_isa();
        assert!(
            matches!(isa, "avx512f+f16c" | "avx2+f16c" | "scalar"),
            "unexpected ISA string: {isa}"
        );
        println!("[art_baker f16c_simd] active ISA = {isa}");

        // 1. Exhaustive 0-bit exact parity across ALL 65,536 possible IEEE-754 binary16 bit patterns:
        //    +0.0, -0.0, all 2,046 subnormals, all 61,440 normals, +Inf, -Inf, and all 2,046 NaNs.
        let all_u16: Vec<u16> = (0_u32..=0xFFFF_u32).map(|v| v as u16).collect();
        let mut out = vec![f32::from_bits(0xDEAD_BEEF); all_u16.len()];
        unpack_f16_slice_to_f32(&all_u16, &mut out);
        assert_ieee754_parity("dispatch_all_65536", &all_u16, &out);

        // Explicitly verify each individual x86-64 ASM kernel supported on the host CPU.
        #[cfg(target_arch = "x86_64")]
        {
            if std::arch::is_x86_feature_detected!("avx512f")
                && std::arch::is_x86_feature_detected!("f16c")
            {
                let mut avx512_out = vec![f32::from_bits(0xDEAD_BEEF); all_u16.len()];
                unsafe {
                    sl_f16_to_f32_avx512_f16c(
                        all_u16.as_ptr(),
                        avx512_out.as_mut_ptr(),
                        all_u16.len(),
                    );
                }
                assert_ieee754_parity("avx512_f16c_all_65536", &all_u16, &avx512_out);
            }

            if std::arch::is_x86_feature_detected!("avx2")
                && std::arch::is_x86_feature_detected!("f16c")
            {
                let mut avx2_out = vec![f32::from_bits(0xDEAD_BEEF); all_u16.len()];
                unsafe {
                    sl_f16_to_f32_avx2_f16c(all_u16.as_ptr(), avx2_out.as_mut_ptr(), all_u16.len());
                }
                assert_ieee754_parity("avx2_f16c_all_65536", &all_u16, &avx2_out);
            }
        }

        // 2. Odd & boundary lengths 0..=67 with sentinel guard lanes to catch any over-write.
        let sentinel = f32::from_bits(0x7F80_0001);
        for len in 0_usize..=67_usize {
            // Mix edge patterns: zeros, subnormals, normals, inf, NaN across every lane.
            let src: Vec<u16> = (0..len)
                .map(|i| match i % 8 {
                    0 => 0x0000,                            // +0.0
                    1 => 0x8000,                            // -0.0
                    2 => 0x0001 + (i as u16 % 1023),        // +subnormal
                    3 => 0x8001 + (i as u16 % 1023),        // -subnormal
                    4 => 0x3C00_u16.wrapping_add(i as u16), // +normal near 1.0
                    5 => 0xBC00_u16.wrapping_add(i as u16), // -normal near -1.0
                    6 => {
                        if i % 16 == 6 {
                            0x7C00
                        } else {
                            0xFC00
                        }
                    } // +/-Inf
                    _ => 0x7E01 | ((i as u16) & 0x01FF),    // qNaN
                })
                .collect();

            let mut buf = vec![sentinel; len + 16];
            unpack_f16_slice_to_f32(&src, &mut buf[..len]);
            assert_ieee754_parity(&format!("dispatch_len_{len}"), &src, &buf[..len]);
            for (guard_idx, &g) in buf[len..].iter().enumerate() {
                assert_eq!(
                    g.to_bits(),
                    sentinel.to_bits(),
                    "len={len}: guard lane {guard_idx} was clobbered!"
                );
            }

            // Also verify direct ASM kernels handle non-multiple `n` cleanly without clobbering tails.
            #[cfg(target_arch = "x86_64")]
            {
                if std::arch::is_x86_feature_detected!("avx512f")
                    && std::arch::is_x86_feature_detected!("f16c")
                {
                    let mut abuf = vec![sentinel; len + 16];
                    unsafe {
                        sl_f16_to_f32_avx512_f16c(src.as_ptr(), abuf.as_mut_ptr(), len);
                    }
                    let vec_n = len & !15;
                    assert_ieee754_parity(
                        &format!("avx512_raw_len_{len}"),
                        &src[..vec_n],
                        &abuf[..vec_n],
                    );
                    for (tail_idx, &g) in abuf[vec_n..].iter().enumerate() {
                        assert_eq!(
                            g.to_bits(),
                            sentinel.to_bits(),
                            "avx512 raw len={len}: untouched tail/guard lane {tail_idx} clobbered!"
                        );
                    }
                }

                if std::arch::is_x86_feature_detected!("avx2")
                    && std::arch::is_x86_feature_detected!("f16c")
                {
                    let mut abuf = vec![sentinel; len + 16];
                    unsafe {
                        sl_f16_to_f32_avx2_f16c(src.as_ptr(), abuf.as_mut_ptr(), len);
                    }
                    let vec_n = len & !7;
                    assert_ieee754_parity(
                        &format!("avx2_raw_len_{len}"),
                        &src[..vec_n],
                        &abuf[..vec_n],
                    );
                    for (tail_idx, &g) in abuf[vec_n..].iter().enumerate() {
                        assert_eq!(
                            g.to_bits(),
                            sentinel.to_bits(),
                            "avx2 raw len={len}: untouched tail/guard lane {tail_idx} clobbered!"
                        );
                    }
                }
            }
        }
    }
}
