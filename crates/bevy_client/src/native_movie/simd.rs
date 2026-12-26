//! In-crate x86-64 `AVX-512VBMI` + `AVX2` `RGBA8 -> RGB24` frame compactor.
//!
//! Assembles directly inside `bevy_client` via [`core::arch::global_asm!`] (both Win64 and
//! SysV AMD64 ABIs, zero external `gcc`/`ar`/`w64devkit` build dependency) with cached
//! `AtomicU8` CPUID dispatch and a bit-exact scalar fallback:
//! - `sl_rgba_to_rgb24_avx512vbmi`: 16 pixels/iter (`64 B -> 48 B`) via `vpermb` + exact
//!   48-byte `{k1}` opmask store (`0x0000FFFFFFFFFFFF`) + scalar tail. Zero tail overwrite
//!   hazard down to `n_px == 16`, touching only Win64-volatile registers (`zmm0`, `zmm1`,
//!   `zmm16`, `k1`, `rax`, `rcx`, `rdx`, `r8..r10`), with `vzeroupper` before `ret`.
//! - `sl_rgba_to_rgb24_avx2`: 8 pixels/iter (`32 B -> 24 B`) via `vpshufb` + `vextracti128`
//!   + scalar tail (`safe_limit = n - 4`, `n >= 12`), touching zero `xmm6..15` registers,
//!     with `vzeroupper` before `ret`.

use std::sync::atomic::{AtomicU8, Ordering};

const ISA_UNINITIALIZED: u8 = 0;
const ISA_SCALAR: u8 = 1;
const ISA_AVX2: u8 = 2;
const ISA_AVX512VBMI: u8 = 3;

static DETECTED_ISA: AtomicU8 = AtomicU8::new(ISA_UNINITIALIZED);

/// Compactor ABI version constant preserved for compatibility checks.
pub(crate) const WHITEOUT_AVX2_VERSION: i32 = 20261214;

#[cfg(all(target_arch = "x86_64", target_os = "windows"))]
core::arch::global_asm!(
    r#"
.pushsection .rdata,"dr"
.p2align 6
.Lsl_rgba_rgb24_vbmi_perm:
    .byte  0,  1,  2,  4,  5,  6,  8,  9, 10, 12, 13, 14, 16, 17, 18, 20
    .byte 21, 22, 24, 25, 26, 28, 29, 30, 32, 33, 34, 36, 37, 38, 40, 41
    .byte 42, 44, 45, 46, 48, 49, 50, 52, 53, 54, 56, 57, 58, 60, 61, 62
    .byte  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0

.p2align 5
.Lsl_rgba_rgb24_avx2_shuf:
    .byte  0,  1,  2,  4,  5,  6,  8,  9, 10, 12, 13, 14, 0xff, 0xff, 0xff, 0xff
    .byte  0,  1,  2,  4,  5,  6,  8,  9, 10, 12, 13, 14, 0xff, 0xff, 0xff, 0xff
.popsection

.text

# Win64 ABI: rcx = src (RGBA8), rdx = dst (RGB24), r8 = num_pixels
# Volatile registers only: zmm0, zmm1, zmm16, k1, rax, rcx, rdx, r8, r9.
.globl sl_rgba_to_rgb24_avx512vbmi
.p2align 4
sl_rgba_to_rgb24_avx512vbmi:
    cmp r8, 16
    jb 2f

    mov rax, 0x0000ffffffffffff
    kmovq k1, rax
    vmovdqu8 zmm16, zmmword ptr [rip + .Lsl_rgba_rgb24_vbmi_perm]
    mov r9, r8
    shr r9, 4
    and r8, 15

.p2align 4
1:
    vmovdqu8 zmm0, zmmword ptr [rcx]
    vpermb zmm1, zmm16, zmm0
    vmovdqu8 zmmword ptr [rdx] {k1}, zmm1
    add rcx, 64
    add rdx, 48
    dec r9
    jnz 1b

    vzeroupper

2:
    test r8, r8
    jz 4f
.p2align 4
3:
    movzx eax, byte ptr [rcx]
    mov byte ptr [rdx], al
    movzx eax, byte ptr [rcx + 1]
    mov byte ptr [rdx + 1], al
    movzx eax, byte ptr [rcx + 2]
    mov byte ptr [rdx + 2], al
    add rcx, 4
    add rdx, 3
    dec r8
    jnz 3b
4:
    ret

# Win64 ABI: rcx = src (RGBA8), rdx = dst (RGB24), r8 = num_pixels
# Volatile registers only: ymm0, ymm1, ymm2, ymm4 (zero xmm6..15 clobbers), rax, rcx, rdx, r8..r10.
.globl sl_rgba_to_rgb24_avx2
.p2align 4
sl_rgba_to_rgb24_avx2:
    cmp r8, 12
    jb 2f

    vmovdqu ymm4, ymmword ptr [rip + .Lsl_rgba_rgb24_avx2_shuf]
    lea r9, [r8 - 4]
    xor r10d, r10d

.p2align 4
1:
    vmovdqu ymm0, ymmword ptr [rcx]
    vpshufb ymm1, ymm0, ymm4
    vextracti128 xmm2, ymm1, 1
    vmovdqu xmmword ptr [rdx], xmm1
    vmovdqu xmmword ptr [rdx + 12], xmm2

    add rcx, 32
    add rdx, 24
    add r10, 8
    lea rax, [r10 + 8]
    cmp rax, r9
    jbe 1b

    vzeroupper
    sub r8, r10

2:
    test r8, r8
    jz 4f
.p2align 4
3:
    movzx eax, byte ptr [rcx]
    mov byte ptr [rdx], al
    movzx eax, byte ptr [rcx + 1]
    mov byte ptr [rdx + 1], al
    movzx eax, byte ptr [rcx + 2]
    mov byte ptr [rdx + 2], al
    add rcx, 4
    add rdx, 3
    dec r8
    jnz 3b
4:
    ret
"#,
    options(raw)
);

#[cfg(all(
    target_arch = "x86_64",
    not(target_os = "windows"),
    not(target_vendor = "apple")
))]
core::arch::global_asm!(
    r#"
.pushsection .rodata
.p2align 6
.Lsl_rgba_rgb24_vbmi_perm:
    .byte  0,  1,  2,  4,  5,  6,  8,  9, 10, 12, 13, 14, 16, 17, 18, 20
    .byte 21, 22, 24, 25, 26, 28, 29, 30, 32, 33, 34, 36, 37, 38, 40, 41
    .byte 42, 44, 45, 46, 48, 49, 50, 52, 53, 54, 56, 57, 58, 60, 61, 62
    .byte  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0

.p2align 5
.Lsl_rgba_rgb24_avx2_shuf:
    .byte  0,  1,  2,  4,  5,  6,  8,  9, 10, 12, 13, 14, 0xff, 0xff, 0xff, 0xff
    .byte  0,  1,  2,  4,  5,  6,  8,  9, 10, 12, 13, 14, 0xff, 0xff, 0xff, 0xff
.popsection

.text

# SysV AMD64 ABI: rdi = src (RGBA8), rsi = dst (RGB24), rdx = num_pixels
.globl sl_rgba_to_rgb24_avx512vbmi
.type sl_rgba_to_rgb24_avx512vbmi, @function
.p2align 4
sl_rgba_to_rgb24_avx512vbmi:
    mov r8, rdx
    mov rcx, rdi
    mov rdx, rsi

    cmp r8, 16
    jb 2f

    mov rax, 0x0000ffffffffffff
    kmovq k1, rax
    vmovdqu8 zmm16, zmmword ptr [rip + .Lsl_rgba_rgb24_vbmi_perm]
    mov r9, r8
    shr r9, 4
    and r8, 15

.p2align 4
1:
    vmovdqu8 zmm0, zmmword ptr [rcx]
    vpermb zmm1, zmm16, zmm0
    vmovdqu8 zmmword ptr [rdx] {k1}, zmm1
    add rcx, 64
    add rdx, 48
    dec r9
    jnz 1b

    vzeroupper

2:
    test r8, r8
    jz 4f
.p2align 4
3:
    movzx eax, byte ptr [rcx]
    mov byte ptr [rdx], al
    movzx eax, byte ptr [rcx + 1]
    mov byte ptr [rdx + 1], al
    movzx eax, byte ptr [rcx + 2]
    mov byte ptr [rdx + 2], al
    add rcx, 4
    add rdx, 3
    dec r8
    jnz 3b
4:
    ret
.size sl_rgba_to_rgb24_avx512vbmi, .-sl_rgba_to_rgb24_avx512vbmi

# SysV AMD64 ABI: rdi = src (RGBA8), rsi = dst (RGB24), rdx = num_pixels
.globl sl_rgba_to_rgb24_avx2
.type sl_rgba_to_rgb24_avx2, @function
.p2align 4
sl_rgba_to_rgb24_avx2:
    mov r8, rdx
    mov rcx, rdi
    mov rdx, rsi

    cmp r8, 12
    jb 2f

    vmovdqu ymm4, ymmword ptr [rip + .Lsl_rgba_rgb24_avx2_shuf]
    lea r9, [r8 - 4]
    xor r10d, r10d

.p2align 4
1:
    vmovdqu ymm0, ymmword ptr [rcx]
    vpshufb ymm1, ymm0, ymm4
    vextracti128 xmm2, ymm1, 1
    vmovdqu xmmword ptr [rdx], xmm1
    vmovdqu xmmword ptr [rdx + 12], xmm2

    add rcx, 32
    add rdx, 24
    add r10, 8
    lea rax, [r10 + 8]
    cmp rax, r9
    jbe 1b

    vzeroupper
    sub r8, r10

2:
    test r8, r8
    jz 4f
.p2align 4
3:
    movzx eax, byte ptr [rcx]
    mov byte ptr [rdx], al
    movzx eax, byte ptr [rcx + 1]
    mov byte ptr [rdx + 1], al
    movzx eax, byte ptr [rcx + 2]
    mov byte ptr [rdx + 2], al
    add rcx, 4
    add rdx, 3
    dec r8
    jnz 3b
4:
    ret
.size sl_rgba_to_rgb24_avx2, .-sl_rgba_to_rgb24_avx2
"#,
    options(raw)
);

#[cfg(all(target_arch = "x86_64", target_vendor = "apple"))]
core::arch::global_asm!(
    r#"
.pushsection __TEXT,__const
.p2align 6
Lsl_rgba_rgb24_vbmi_perm:
    .byte  0,  1,  2,  4,  5,  6,  8,  9, 10, 12, 13, 14, 16, 17, 18, 20
    .byte 21, 22, 24, 25, 26, 28, 29, 30, 32, 33, 34, 36, 37, 38, 40, 41
    .byte 42, 44, 45, 46, 48, 49, 50, 52, 53, 54, 56, 57, 58, 60, 61, 62
    .byte  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0

.p2align 5
Lsl_rgba_rgb24_avx2_shuf:
    .byte  0,  1,  2,  4,  5,  6,  8,  9, 10, 12, 13, 14, 0xff, 0xff, 0xff, 0xff
    .byte  0,  1,  2,  4,  5,  6,  8,  9, 10, 12, 13, 14, 0xff, 0xff, 0xff, 0xff
.popsection

.text

# SysV AMD64 ABI (Mach-O): rdi = src (RGBA8), rsi = dst (RGB24), rdx = num_pixels
.globl _sl_rgba_to_rgb24_avx512vbmi
.p2align 4
_sl_rgba_to_rgb24_avx512vbmi:
    mov r8, rdx
    mov rcx, rdi
    mov rdx, rsi

    cmp r8, 16
    jb 2f

    mov rax, 0x0000ffffffffffff
    kmovq k1, rax
    vmovdqu8 zmm16, zmmword ptr [rip + Lsl_rgba_rgb24_vbmi_perm]
    mov r9, r8
    shr r9, 4
    and r8, 15

.p2align 4
1:
    vmovdqu8 zmm0, zmmword ptr [rcx]
    vpermb zmm1, zmm16, zmm0
    vmovdqu8 zmmword ptr [rdx] {k1}, zmm1
    add rcx, 64
    add rdx, 48
    dec r9
    jnz 1b

    vzeroupper

2:
    test r8, r8
    jz 4f
.p2align 4
3:
    movzx eax, byte ptr [rcx]
    mov byte ptr [rdx], al
    movzx eax, byte ptr [rcx + 1]
    mov byte ptr [rdx + 1], al
    movzx eax, byte ptr [rcx + 2]
    mov byte ptr [rdx + 2], al
    add rcx, 4
    add rdx, 3
    dec r8
    jnz 3b
4:
    ret

# SysV AMD64 ABI (Mach-O): rdi = src (RGBA8), rsi = dst (RGB24), rdx = num_pixels
.globl _sl_rgba_to_rgb24_avx2
.p2align 4
_sl_rgba_to_rgb24_avx2:
    mov r8, rdx
    mov rcx, rdi
    mov rdx, rsi

    cmp r8, 12
    jb 2f

    vmovdqu ymm4, ymmword ptr [rip + Lsl_rgba_rgb24_avx2_shuf]
    lea r9, [r8 - 4]
    xor r10d, r10d

.p2align 4
1:
    vmovdqu ymm0, ymmword ptr [rcx]
    vpshufb ymm1, ymm0, ymm4
    vextracti128 xmm2, ymm1, 1
    vmovdqu xmmword ptr [rdx], xmm1
    vmovdqu xmmword ptr [rdx + 12], xmm2

    add rcx, 32
    add rdx, 24
    add r10, 8
    lea rax, [r10 + 8]
    cmp rax, r9
    jbe 1b

    vzeroupper
    sub r8, r10

2:
    test r8, r8
    jz 4f
.p2align 4
3:
    movzx eax, byte ptr [rcx]
    mov byte ptr [rdx], al
    movzx eax, byte ptr [rcx + 1]
    mov byte ptr [rdx + 1], al
    movzx eax, byte ptr [rcx + 2]
    mov byte ptr [rdx + 2], al
    add rcx, 4
    add rdx, 3
    dec r8
    jnz 3b
4:
    ret
"#,
    options(raw)
);

#[cfg(target_arch = "x86_64")]
unsafe extern "C" {
    fn sl_rgba_to_rgb24_avx512vbmi(src: *const u8, dst: *mut u8, num_pixels: usize);
    fn sl_rgba_to_rgb24_avx2(src: *const u8, dst: *mut u8, num_pixels: usize);
}

#[inline]
fn detect_isa() -> u8 {
    let cached = DETECTED_ISA.load(Ordering::Relaxed);
    if cached != ISA_UNINITIALIZED {
        return cached;
    }
    #[cfg(target_arch = "x86_64")]
    let tier = if std::arch::is_x86_feature_detected!("avx512f")
        && std::arch::is_x86_feature_detected!("avx512bw")
        && std::arch::is_x86_feature_detected!("avx512vbmi")
        && std::arch::is_x86_feature_detected!("avx2")
    {
        ISA_AVX512VBMI
    } else if std::arch::is_x86_feature_detected!("avx2") {
        ISA_AVX2
    } else {
        ISA_SCALAR
    };
    #[cfg(not(target_arch = "x86_64"))]
    let tier = ISA_SCALAR;
    DETECTED_ISA.store(tier, Ordering::Relaxed);
    tier
}

/// Returns the active runtime ISA selected for `RGBA8 -> RGB24` compaction:
/// `"avx512vbmi"`, `"avx2"`, or `"scalar"`.
#[allow(dead_code)]
pub(crate) fn compact_rgba8_to_rgb24_isa() -> &'static str {
    match detect_isa() {
        ISA_AVX512VBMI => "avx512vbmi",
        ISA_AVX2 => "avx2",
        _ => "scalar",
    }
}

/// Returns `true` when the host CPU supports AVX2, cached in an `AtomicU8` after first probe.
#[allow(dead_code)]
pub(crate) fn avx2_supported() -> bool {
    detect_isa() >= ISA_AVX2
}

/// Returns the legacy compactor version stamp (`20261214`).
#[allow(dead_code)]
pub(crate) const fn whiteout_avx2_version() -> i32 {
    WHITEOUT_AVX2_VERSION
}

/// Bit-exact scalar `RGBA8 -> RGB24` compaction fallback.
pub(crate) fn compact_rgba8_to_rgb24_scalar(rgba: &[u8], rgb: &mut [u8]) {
    for (src, dst) in rgba.chunks_exact(4).zip(rgb.chunks_exact_mut(3)) {
        dst[0] = src[0];
        dst[1] = src[1];
        dst[2] = src[2];
    }
}

/// Compacts `RGBA8` bytes from `rgba` into pre-sized `rgb`, dispatching to the fastest
/// runtime-detected ISA (`AVX-512VBMI` -> `AVX2` -> scalar).
pub(crate) fn compact_rgba8_to_rgb24_into(rgba: &[u8], rgb: &mut [u8]) {
    let num_pixels = (rgba.len() / 4).min(rgb.len() / 3);
    if num_pixels == 0 {
        return;
    }
    #[cfg(target_arch = "x86_64")]
    {
        match detect_isa() {
            ISA_AVX512VBMI => {
                // SAFETY: `detect_isa()` verified `avx512f`, `avx512bw`, and `avx512vbmi`.
                // `rgba` has at least `num_pixels * 4` readable bytes and `rgb` has at least
                // `num_pixels * 3` writable bytes. `sl_rgba_to_rgb24_avx512vbmi` writes exact
                // 48-byte masked stores (`k1 = 0x0000FFFFFFFFFFFF`) + scalar tail, never writing
                // outside `[dst, dst + num_pixels * 3)`.
                unsafe {
                    sl_rgba_to_rgb24_avx512vbmi(rgba.as_ptr(), rgb.as_mut_ptr(), num_pixels);
                }
            }
            ISA_AVX2 => {
                // SAFETY: `detect_isa()` verified `avx2`. `rgba` has at least `num_pixels * 4`
                // readable bytes and `rgb` has at least `num_pixels * 3` writable bytes.
                // `sl_rgba_to_rgb24_avx2` guards the 16-byte stores with `safe_limit = n - 4`
                // (`n >= 12`), never writing outside `[dst, dst + num_pixels * 3)`.
                unsafe {
                    sl_rgba_to_rgb24_avx2(rgba.as_ptr(), rgb.as_mut_ptr(), num_pixels);
                }
            }
            _ => compact_rgba8_to_rgb24_scalar(rgba, rgb),
        }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        compact_rgba8_to_rgb24_scalar(rgba, rgb);
    }
}

/// Compacts `RGBA8` pixels into packed `RGB24`, resizing `rgb` to `(rgba.len() / 4) * 3`.
pub(crate) fn compact_rgba8_to_rgb24(rgba: &[u8], rgb: &mut Vec<u8>) {
    let num_pixels = rgba.len() / 4;
    rgb.resize(num_pixels * 3, 0);
    if num_pixels == 0 {
        return;
    }
    compact_rgba8_to_rgb24_into(rgba, rgb.as_mut_slice());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::hint::black_box;
    use std::time::Instant;

    const GUARD_PRE_BYTE: u8 = 0xA5;
    const GUARD_POST_BYTE: u8 = 0x5A;
    const GUARD_BYTES: usize = 64;

    fn fill_rgba_pattern(dst: &mut [u8], num_pixels: usize, salt: usize) {
        for p in 0..num_pixels {
            let base = p * 4;
            dst[base] =
                ((p.wrapping_mul(37) ^ salt.wrapping_mul(13)).wrapping_add(11) & 0xff) as u8;
            dst[base + 1] =
                ((p.wrapping_mul(59) ^ salt.wrapping_mul(29)).wrapping_add(23) & 0xff) as u8;
            dst[base + 2] =
                ((p.wrapping_mul(83) ^ salt.wrapping_mul(43)).wrapping_add(41) & 0xff) as u8;
            dst[base + 3] = ((p.wrapping_mul(97) ^ salt).wrapping_add(7) & 0xff) as u8;
        }
    }

    fn verify_kernel_with_canaries(
        label: &str,
        num_pixels: usize,
        src_off: usize,
        dst_off: usize,
        expected: &[u8],
        src_buf: &[u8],
        run: impl FnOnce(*const u8, *mut u8, usize),
    ) {
        let pre_len = GUARD_BYTES + dst_off;
        let out_len = num_pixels * 3;
        let mut dst_buf = vec![GUARD_POST_BYTE; pre_len + out_len + GUARD_BYTES];
        dst_buf[..pre_len].fill(GUARD_PRE_BYTE);
        dst_buf[pre_len..pre_len + out_len].fill(0xCC);

        let src_ptr = src_buf[src_off..src_off + num_pixels * 4].as_ptr();
        let dst_ptr = dst_buf[pre_len..pre_len + out_len].as_mut_ptr();
        run(src_ptr, dst_ptr, num_pixels);

        assert!(
            dst_buf[..pre_len].iter().all(|&b| b == GUARD_PRE_BYTE),
            "{label}: underflow write before dst at num_pixels={num_pixels}, src_off={src_off}, dst_off={dst_off}"
        );
        assert!(
            dst_buf[pre_len + out_len..]
                .iter()
                .all(|&b| b == GUARD_POST_BYTE),
            "{label}: out-of-bounds canary overwrite past dst.len() at num_pixels={num_pixels}, src_off={src_off}, dst_off={dst_off}"
        );
        assert_eq!(
            &dst_buf[pre_len..pre_len + out_len],
            expected,
            "{label}: bit-parity mismatch at num_pixels={num_pixels}, src_off={src_off}, dst_off={dst_off}"
        );
    }

    #[test]
    fn zero_bit_parity_all_lengths_0_to_127_and_1440x900_with_canary_guards() {
        assert_eq!(whiteout_avx2_version(), 20261214);

        #[cfg(target_arch = "x86_64")]
        let has_avx2 = std::arch::is_x86_feature_detected!("avx2");
        #[cfg(not(target_arch = "x86_64"))]
        let has_avx2 = false;

        #[cfg(target_arch = "x86_64")]
        let has_vbmi = std::arch::is_x86_feature_detected!("avx512f")
            && std::arch::is_x86_feature_detected!("avx512bw")
            && std::arch::is_x86_feature_detected!("avx512vbmi");
        #[cfg(not(target_arch = "x86_64"))]
        let has_vbmi = false;

        assert_eq!(avx2_supported(), has_avx2);

        // Exhaustive parity & canary verification across ALL pixel counts 0..=127
        // with misaligned source & destination byte offsets.
        for num_pixels in 0..=127usize {
            for src_off in [0usize, 1, 3] {
                for dst_off in [0usize, 1, 3] {
                    let mut src_buf = vec![0x77u8; src_off + num_pixels * 4 + GUARD_BYTES];
                    fill_rgba_pattern(
                        &mut src_buf[src_off..src_off + num_pixels * 4],
                        num_pixels,
                        num_pixels * 7 + src_off * 3 + dst_off,
                    );
                    let src_slice = &src_buf[src_off..src_off + num_pixels * 4];

                    let mut expected = vec![0u8; num_pixels * 3];
                    compact_rgba8_to_rgb24_scalar(src_slice, &mut expected);

                    // 1. Scalar tier with canaries
                    verify_kernel_with_canaries(
                        "scalar",
                        num_pixels,
                        src_off,
                        dst_off,
                        &expected,
                        &src_buf,
                        |s, d, n| {
                            // SAFETY: buffers are valid for `n * 4` and `n * 3` bytes.
                            let s_slice = unsafe { std::slice::from_raw_parts(s, n * 4) };
                            let d_slice = unsafe { std::slice::from_raw_parts_mut(d, n * 3) };
                            compact_rgba8_to_rgb24_scalar(s_slice, d_slice);
                        },
                    );

                    // 2. Runtime dispatched tier with canaries
                    verify_kernel_with_canaries(
                        "dispatch",
                        num_pixels,
                        src_off,
                        dst_off,
                        &expected,
                        &src_buf,
                        |s, d, n| {
                            // SAFETY: buffers are valid for `n * 4` and `n * 3` bytes.
                            let s_slice = unsafe { std::slice::from_raw_parts(s, n * 4) };
                            let d_slice = unsafe { std::slice::from_raw_parts_mut(d, n * 3) };
                            compact_rgba8_to_rgb24_into(s_slice, d_slice);
                        },
                    );

                    // 3. Direct AVX2 tier with canaries
                    #[cfg(target_arch = "x86_64")]
                    if has_avx2 {
                        verify_kernel_with_canaries(
                            "avx2",
                            num_pixels,
                            src_off,
                            dst_off,
                            &expected,
                            &src_buf,
                            |s, d, n| {
                                // SAFETY: `has_avx2` checked above and pointers cover `n` pixels.
                                unsafe {
                                    sl_rgba_to_rgb24_avx2(s, d, n);
                                }
                            },
                        );
                    }

                    // 4. Direct AVX-512VBMI tier with canaries
                    #[cfg(target_arch = "x86_64")]
                    if has_vbmi {
                        verify_kernel_with_canaries(
                            "avx512vbmi",
                            num_pixels,
                            src_off,
                            dst_off,
                            &expected,
                            &src_buf,
                            |s, d, n| {
                                // SAFETY: `has_vbmi` checked above and pointers cover `n` pixels.
                                unsafe {
                                    sl_rgba_to_rgb24_avx512vbmi(s, d, n);
                                }
                            },
                        );
                    }

                    // 5. Public Vec wrapper parity
                    if src_off == 0 && dst_off == 0 {
                        let mut vec_out = vec![0xEEu8; 17];
                        compact_rgba8_to_rgb24(src_slice, &mut vec_out);
                        assert_eq!(vec_out, expected);
                    }
                }
            }
        }

        // Full 1440x900 movie frame (1,296,000 px) plus odd-tail frame sizes with 64-byte canaries.
        for &num_pixels in &[1440usize * 900, 1440 * 900 + 1, 1440 * 900 + 15] {
            let mut src_buf = vec![0x77u8; num_pixels * 4 + GUARD_BYTES];
            fill_rgba_pattern(&mut src_buf[..num_pixels * 4], num_pixels, 0x51A7);
            let src_slice = &src_buf[..num_pixels * 4];

            let mut expected = vec![0u8; num_pixels * 3];
            compact_rgba8_to_rgb24_scalar(src_slice, &mut expected);

            verify_kernel_with_canaries(
                "dispatch-1440x900",
                num_pixels,
                0,
                0,
                &expected,
                &src_buf,
                |s, d, n| {
                    // SAFETY: pointers cover `n` pixels inside `src_buf`/`dst_buf`.
                    let s_slice = unsafe { std::slice::from_raw_parts(s, n * 4) };
                    let d_slice = unsafe { std::slice::from_raw_parts_mut(d, n * 3) };
                    compact_rgba8_to_rgb24_into(s_slice, d_slice);
                },
            );

            #[cfg(target_arch = "x86_64")]
            if has_avx2 {
                verify_kernel_with_canaries(
                    "avx2-1440x900",
                    num_pixels,
                    0,
                    0,
                    &expected,
                    &src_buf,
                    |s, d, n| {
                        // SAFETY: `has_avx2` verified above.
                        unsafe {
                            sl_rgba_to_rgb24_avx2(s, d, n);
                        }
                    },
                );
            }

            #[cfg(target_arch = "x86_64")]
            if has_vbmi {
                verify_kernel_with_canaries(
                    "avx512vbmi-1440x900",
                    num_pixels,
                    0,
                    0,
                    &expected,
                    &src_buf,
                    |s, d, n| {
                        // SAFETY: `has_vbmi` verified above.
                        unsafe {
                            sl_rgba_to_rgb24_avx512vbmi(s, d, n);
                        }
                    },
                );
            }
        }
    }

    #[test]
    fn active_isa_is_avx512vbmi_when_supported_and_reports_throughput_gbps() {
        let isa = compact_rgba8_to_rgb24_isa();
        #[cfg(target_arch = "x86_64")]
        {
            if std::arch::is_x86_feature_detected!("avx512f")
                && std::arch::is_x86_feature_detected!("avx512bw")
                && std::arch::is_x86_feature_detected!("avx512vbmi")
                && std::arch::is_x86_feature_detected!("avx2")
            {
                assert_eq!(isa, "avx512vbmi");
            } else if std::arch::is_x86_feature_detected!("avx2") {
                assert_eq!(isa, "avx2");
            } else {
                assert_eq!(isa, "scalar");
            }
        }
        #[cfg(not(target_arch = "x86_64"))]
        assert_eq!(isa, "scalar");

        const WIDTH: usize = 1440;
        const HEIGHT: usize = 900;
        const NUM_PIXELS: usize = WIDTH * HEIGHT;
        const RGBA_BYTES: usize = NUM_PIXELS * 4;
        const RGB_BYTES: usize = NUM_PIXELS * 3;
        const TRAFFIC_BYTES: usize = RGBA_BYTES + RGB_BYTES;

        let mut rgba = vec![0u8; RGBA_BYTES];
        fill_rgba_pattern(&mut rgba, NUM_PIXELS, 0xB3A7);
        let mut expected = vec![0u8; RGB_BYTES];
        compact_rgba8_to_rgb24_scalar(&rgba, &mut expected);

        let measure = |label: &str, iters: usize, mut f: Box<dyn FnMut(&[u8], &mut [u8])>| {
            let mut dst = vec![0u8; RGB_BYTES];
            // Warm up caches & page tables.
            f(&rgba, &mut dst);
            assert_eq!(dst, expected, "{label} benchmark output parity mismatch");
            let start = Instant::now();
            for _ in 0..iters {
                f(black_box(&rgba), black_box(&mut dst));
            }
            let elapsed_s = start.elapsed().as_secs_f64().max(1e-9);
            let total_in_gb = (RGBA_BYTES as f64 * iters as f64) / 1e9;
            let total_rw_gb = (TRAFFIC_BYTES as f64 * iters as f64) / 1e9;
            let in_gbps = total_in_gb / elapsed_s;
            let rw_gbps = total_rw_gb / elapsed_s;
            let ms_per_frame = (elapsed_s * 1e3) / iters as f64;
            eprintln!(
                "[native_movie::simd] tier={label:<10} active_isa={isa} frame={WIDTH}x{HEIGHT} iters={iters} in={in_gbps:.2} GB/s rw={rw_gbps:.2} GB/s ({ms_per_frame:.3} ms/frame)"
            );
            assert!(in_gbps > 0.0 && rw_gbps > 0.0);
        };

        measure(
            "dispatch",
            64,
            Box::new(|src, dst| compact_rgba8_to_rgb24_into(src, dst)),
        );
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("avx512f")
            && std::arch::is_x86_feature_detected!("avx512bw")
            && std::arch::is_x86_feature_detected!("avx512vbmi")
        {
            measure(
                "avx512vbmi",
                64,
                Box::new(|src, dst| {
                    // SAFETY: AVX-512F + AVX-512BW + AVX-512VBMI checked above.
                    unsafe {
                        sl_rgba_to_rgb24_avx512vbmi(src.as_ptr(), dst.as_mut_ptr(), NUM_PIXELS);
                    }
                }),
            );
        }
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("avx2") {
            measure(
                "avx2",
                64,
                Box::new(|src, dst| {
                    // SAFETY: AVX2 checked above.
                    unsafe {
                        sl_rgba_to_rgb24_avx2(src.as_ptr(), dst.as_mut_ptr(), NUM_PIXELS);
                    }
                }),
            );
        }
        measure(
            "scalar",
            16,
            Box::new(|src, dst| compact_rgba8_to_rgb24_scalar(src, dst)),
        );
    }
}
