//! 16-Ray `AVX-512F` Packet SoA Ray-AABB Intersection Kernel (`P24.2`).
//!
//! Provides an in-crate `core::arch::global_asm!` 16-wide `AVX-512F` slab intersection leaf
//! (`sl_ray_aabb16_avx512f`) supporting both Win64 and SysV AMD64 ABIs using exclusively
//! caller-saved (volatile) registers (`zmm0..5`, `zmm16..28`, `k1`, `rax`, `rcx`, `r8..r11`),
//! paired with an 8-wide `AVX2+FMA` fallback, a portable scalar SoA fallback, and cached
//! `AtomicU8` runtime ISA dispatch.

#![warn(clippy::unwrap_used)]

use std::sync::atomic::{AtomicU8, Ordering};

const ISA_UNINIT: u8 = 0;
const ISA_SCALAR: u8 = 1;
const ISA_AVX2_FMA: u8 = 2;
const ISA_AVX512F: u8 = 3;

static CACHED_ISA: AtomicU8 = AtomicU8::new(ISA_UNINIT);

#[inline]
fn detect_isa_code() -> u8 {
    let cached = CACHED_ISA.load(Ordering::Relaxed);
    if cached != ISA_UNINIT {
        return cached;
    }
    #[cfg(target_arch = "x86_64")]
    let detected = if std::is_x86_feature_detected!("avx512f") {
        ISA_AVX512F
    } else if std::is_x86_feature_detected!("avx2") && std::is_x86_feature_detected!("fma") {
        ISA_AVX2_FMA
    } else {
        ISA_SCALAR
    };
    #[cfg(not(target_arch = "x86_64"))]
    let detected = ISA_SCALAR;

    CACHED_ISA.store(detected, Ordering::Relaxed);
    detected
}

/// Active runtime SIMD ISA selected for acoustic ray-packet AABB intersection.
///
/// Returns one of `"avx512f"`, `"avx2+fma"`, or `"scalar"`.
pub fn acoustics_simd_isa() -> &'static str {
    match detect_isa_code() {
        ISA_AVX512F => "avx512f",
        ISA_AVX2_FMA => "avx2+fma",
        _ => "scalar",
    }
}

/// Structure-of-Arrays (SoA) storage for architectural panel world-space AABBs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AcousticBoxSoa {
    pub min_x: Vec<f32>,
    pub min_y: Vec<f32>,
    pub min_z: Vec<f32>,
    pub max_x: Vec<f32>,
    pub max_y: Vec<f32>,
    pub max_z: Vec<f32>,
}

impl AcousticBoxSoa {
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    #[inline]
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            min_x: Vec::with_capacity(cap),
            min_y: Vec::with_capacity(cap),
            min_z: Vec::with_capacity(cap),
            max_x: Vec::with_capacity(cap),
            max_y: Vec::with_capacity(cap),
            max_z: Vec::with_capacity(cap),
        }
    }

    #[inline]
    pub fn push(&mut self, min: [f32; 3], max: [f32; 3]) {
        self.min_x.push(min[0]);
        self.min_y.push(min[1]);
        self.min_z.push(min[2]);
        self.max_x.push(max[0]);
        self.max_y.push(max[1]);
        self.max_z.push(max[2]);
    }

    /// Construct from a slice of `(world_min, world_max)` AABB pairs.
    pub fn from_min_max(boxes: &[([f32; 3], [f32; 3])]) -> Self {
        let mut soa = Self::with_capacity(boxes.len());
        for &(bmin, bmax) in boxes {
            soa.push(bmin, bmax);
        }
        soa
    }

    /// Safe common length across all six SoA coordinate arrays.
    #[inline]
    pub fn len(&self) -> usize {
        self.min_x
            .len()
            .min(self.min_y.len())
            .min(self.min_z.len())
            .min(self.max_x.len())
            .min(self.max_y.len())
            .min(self.max_z.len())
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// C-layout parameter block passed to `sl_ray_aabb16_avx512f`.
#[cfg(target_arch = "x86_64")]
#[repr(C)]
struct RayAabbCtx {
    inv_dx: *const f32,
    inv_dy: *const f32,
    inv_dz: *const f32,
    out_t: *mut f32,
    min_x: *const f32,
    min_y: *const f32,
    min_z: *const f32,
    max_x: *const f32,
    max_y: *const f32,
    max_z: *const f32,
    n_boxes: usize,
    ox: f32,
    oy: f32,
    oz: f32,
    t_min: f32,
    t_max: f32,
    _pad: u32,
}

#[cfg(target_arch = "x86_64")]
const _: () = {
    assert!(core::mem::offset_of!(RayAabbCtx, inv_dx) == 0);
    assert!(core::mem::offset_of!(RayAabbCtx, inv_dy) == 8);
    assert!(core::mem::offset_of!(RayAabbCtx, inv_dz) == 16);
    assert!(core::mem::offset_of!(RayAabbCtx, out_t) == 24);
    assert!(core::mem::offset_of!(RayAabbCtx, min_x) == 32);
    assert!(core::mem::offset_of!(RayAabbCtx, min_y) == 40);
    assert!(core::mem::offset_of!(RayAabbCtx, min_z) == 48);
    assert!(core::mem::offset_of!(RayAabbCtx, max_x) == 56);
    assert!(core::mem::offset_of!(RayAabbCtx, max_y) == 64);
    assert!(core::mem::offset_of!(RayAabbCtx, max_z) == 72);
    assert!(core::mem::offset_of!(RayAabbCtx, n_boxes) == 80);
    assert!(core::mem::offset_of!(RayAabbCtx, ox) == 88);
    assert!(core::mem::offset_of!(RayAabbCtx, oy) == 92);
    assert!(core::mem::offset_of!(RayAabbCtx, oz) == 96);
    assert!(core::mem::offset_of!(RayAabbCtx, t_min) == 100);
    assert!(core::mem::offset_of!(RayAabbCtx, t_max) == 104);
};

// Win64 ABI (`ctx` in `rcx`): uses ONLY Win64-volatile `zmm0..5`, `zmm16..28`, `k1`,
// `rax`, `rcx`, `r8..r11`, with `vzeroupper` before `ret`.
#[cfg(all(target_arch = "x86_64", windows))]
core::arch::global_asm!(
    r#"
    .text
    .p2align 4
    .globl sl_ray_aabb16_avx512f
sl_ray_aabb16_avx512f:
    mov rax, qword ptr [rcx + 0]
    vmovups zmm0, zmmword ptr [rax]
    mov rax, qword ptr [rcx + 8]
    vmovups zmm1, zmmword ptr [rax]
    mov rax, qword ptr [rcx + 16]
    vmovups zmm2, zmmword ptr [rax]

    vbroadcastss zmm3, dword ptr [rcx + 88]
    vmulps zmm3, zmm3, zmm0
    vbroadcastss zmm4, dword ptr [rcx + 92]
    vmulps zmm4, zmm4, zmm1
    vbroadcastss zmm5, dword ptr [rcx + 96]
    vmulps zmm5, zmm5, zmm2

    vbroadcastss zmm23, dword ptr [rcx + 100]
    vbroadcastss zmm22, dword ptr [rcx + 104]

    mov r10, qword ptr [rcx + 80]
    test r10, r10
    jz 2f
    shl r10, 2
    xor eax, eax

    .p2align 4
1:
    mov r8, qword ptr [rcx + 32]
    mov r9, qword ptr [rcx + 56]
    vbroadcastss zmm16, dword ptr [r8 + rax]
    vbroadcastss zmm17, dword ptr [r9 + rax]
    vfmsub213ps zmm16, zmm0, zmm3
    vfmsub213ps zmm17, zmm0, zmm3
    vminps zmm18, zmm16, zmm17
    vmaxps zmm19, zmm16, zmm17

    mov r8, qword ptr [rcx + 40]
    mov r9, qword ptr [rcx + 64]
    vbroadcastss zmm20, dword ptr [r8 + rax]
    vbroadcastss zmm21, dword ptr [r9 + rax]
    vfmsub213ps zmm20, zmm1, zmm4
    vfmsub213ps zmm21, zmm1, zmm4
    vminps zmm24, zmm20, zmm21
    vmaxps zmm25, zmm20, zmm21

    mov r8, qword ptr [rcx + 48]
    mov r9, qword ptr [rcx + 72]
    vbroadcastss zmm26, dword ptr [r8 + rax]
    vbroadcastss zmm27, dword ptr [r9 + rax]
    vfmsub213ps zmm26, zmm2, zmm5
    vfmsub213ps zmm27, zmm2, zmm5
    vminps zmm28, zmm26, zmm27
    vmaxps zmm16, zmm26, zmm27

    vmaxps zmm18, zmm18, zmm24
    vmaxps zmm28, zmm28, zmm23
    vminps zmm19, zmm19, zmm25
    vminps zmm16, zmm16, zmm22
    vmaxps zmm18, zmm18, zmm28
    vminps zmm19, zmm19, zmm16

    vcmpps k1, zmm18, zmm19, 0x12
    vmovaps zmm22{k1}, zmm18

    add rax, 4
    cmp rax, r10
    jb 1b

2:
    mov r11, qword ptr [rcx + 24]
    vmovups zmmword ptr [r11], zmm22
    vzeroupper
    ret
"#,
    options(raw)
);

// SysV AMD64 ABI (Linux/BSD ELF, `ctx` in `rdi`): copies `rdi -> rcx` and executes the exact
// same volatile-only AVX-512F kernel.
#[cfg(all(target_arch = "x86_64", not(windows), not(target_os = "macos")))]
core::arch::global_asm!(
    r#"
    .text
    .p2align 4
    .globl sl_ray_aabb16_avx512f
    .type sl_ray_aabb16_avx512f, @function
sl_ray_aabb16_avx512f:
    mov rcx, rdi
    mov rax, qword ptr [rcx + 0]
    vmovups zmm0, zmmword ptr [rax]
    mov rax, qword ptr [rcx + 8]
    vmovups zmm1, zmmword ptr [rax]
    mov rax, qword ptr [rcx + 16]
    vmovups zmm2, zmmword ptr [rax]

    vbroadcastss zmm3, dword ptr [rcx + 88]
    vmulps zmm3, zmm3, zmm0
    vbroadcastss zmm4, dword ptr [rcx + 92]
    vmulps zmm4, zmm4, zmm1
    vbroadcastss zmm5, dword ptr [rcx + 96]
    vmulps zmm5, zmm5, zmm2

    vbroadcastss zmm23, dword ptr [rcx + 100]
    vbroadcastss zmm22, dword ptr [rcx + 104]

    mov r10, qword ptr [rcx + 80]
    test r10, r10
    jz 2f
    shl r10, 2
    xor eax, eax

    .p2align 4
1:
    mov r8, qword ptr [rcx + 32]
    mov r9, qword ptr [rcx + 56]
    vbroadcastss zmm16, dword ptr [r8 + rax]
    vbroadcastss zmm17, dword ptr [r9 + rax]
    vfmsub213ps zmm16, zmm0, zmm3
    vfmsub213ps zmm17, zmm0, zmm3
    vminps zmm18, zmm16, zmm17
    vmaxps zmm19, zmm16, zmm17

    mov r8, qword ptr [rcx + 40]
    mov r9, qword ptr [rcx + 64]
    vbroadcastss zmm20, dword ptr [r8 + rax]
    vbroadcastss zmm21, dword ptr [r9 + rax]
    vfmsub213ps zmm20, zmm1, zmm4
    vfmsub213ps zmm21, zmm1, zmm4
    vminps zmm24, zmm20, zmm21
    vmaxps zmm25, zmm20, zmm21

    mov r8, qword ptr [rcx + 48]
    mov r9, qword ptr [rcx + 72]
    vbroadcastss zmm26, dword ptr [r8 + rax]
    vbroadcastss zmm27, dword ptr [r9 + rax]
    vfmsub213ps zmm26, zmm2, zmm5
    vfmsub213ps zmm27, zmm2, zmm5
    vminps zmm28, zmm26, zmm27
    vmaxps zmm16, zmm26, zmm27

    vmaxps zmm18, zmm18, zmm24
    vmaxps zmm28, zmm28, zmm23
    vminps zmm19, zmm19, zmm25
    vminps zmm16, zmm16, zmm22
    vmaxps zmm18, zmm18, zmm28
    vminps zmm19, zmm19, zmm16

    vcmpps k1, zmm18, zmm19, 0x12
    vmovaps zmm22{k1}, zmm18

    add rax, 4
    cmp rax, r10
    jb 1b

2:
    mov r11, qword ptr [rcx + 24]
    vmovups zmmword ptr [r11], zmm22
    vzeroupper
    ret
"#,
    options(raw)
);

// SysV AMD64 ABI on macOS Mach-O (`_sl_ray_aabb16_avx512f`, `ctx` in `rdi`).
#[cfg(all(target_arch = "x86_64", target_os = "macos"))]
core::arch::global_asm!(
    r#"
    .text
    .p2align 4
    .globl _sl_ray_aabb16_avx512f
_sl_ray_aabb16_avx512f:
    mov rcx, rdi
    mov rax, qword ptr [rcx + 0]
    vmovups zmm0, zmmword ptr [rax]
    mov rax, qword ptr [rcx + 8]
    vmovups zmm1, zmmword ptr [rax]
    mov rax, qword ptr [rcx + 16]
    vmovups zmm2, zmmword ptr [rax]

    vbroadcastss zmm3, dword ptr [rcx + 88]
    vmulps zmm3, zmm3, zmm0
    vbroadcastss zmm4, dword ptr [rcx + 92]
    vmulps zmm4, zmm4, zmm1
    vbroadcastss zmm5, dword ptr [rcx + 96]
    vmulps zmm5, zmm5, zmm2

    vbroadcastss zmm23, dword ptr [rcx + 100]
    vbroadcastss zmm22, dword ptr [rcx + 104]

    mov r10, qword ptr [rcx + 80]
    test r10, r10
    jz 2f
    shl r10, 2
    xor eax, eax

    .p2align 4
1:
    mov r8, qword ptr [rcx + 32]
    mov r9, qword ptr [rcx + 56]
    vbroadcastss zmm16, dword ptr [r8 + rax]
    vbroadcastss zmm17, dword ptr [r9 + rax]
    vfmsub213ps zmm16, zmm0, zmm3
    vfmsub213ps zmm17, zmm0, zmm3
    vminps zmm18, zmm16, zmm17
    vmaxps zmm19, zmm16, zmm17

    mov r8, qword ptr [rcx + 40]
    mov r9, qword ptr [rcx + 64]
    vbroadcastss zmm20, dword ptr [r8 + rax]
    vbroadcastss zmm21, dword ptr [r9 + rax]
    vfmsub213ps zmm20, zmm1, zmm4
    vfmsub213ps zmm21, zmm1, zmm4
    vminps zmm24, zmm20, zmm21
    vmaxps zmm25, zmm20, zmm21

    mov r8, qword ptr [rcx + 48]
    mov r9, qword ptr [rcx + 72]
    vbroadcastss zmm26, dword ptr [r8 + rax]
    vbroadcastss zmm27, dword ptr [r9 + rax]
    vfmsub213ps zmm26, zmm2, zmm5
    vfmsub213ps zmm27, zmm2, zmm5
    vminps zmm28, zmm26, zmm27
    vmaxps zmm16, zmm26, zmm27

    vmaxps zmm18, zmm18, zmm24
    vmaxps zmm28, zmm28, zmm23
    vminps zmm19, zmm19, zmm25
    vminps zmm16, zmm16, zmm22
    vmaxps zmm18, zmm18, zmm28
    vminps zmm19, zmm19, zmm16

    vcmpps k1, zmm18, zmm19, 0x12
    vmovaps zmm22{k1}, zmm18

    add rax, 4
    cmp rax, r10
    jb 1b

2:
    mov r11, qword ptr [rcx + 24]
    vmovups zmmword ptr [r11], zmm22
    vzeroupper
    ret
"#,
    options(raw)
);

#[cfg(target_arch = "x86_64")]
unsafe extern "C" {
    fn sl_ray_aabb16_avx512f(ctx: *const RayAabbCtx);
}

/// 8-wide `AVX2+FMA` ray-packet AABB intersection kernel (identical IEEE-754 FMA semantics to
/// `sl_ray_aabb16_avx512f`).
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
#[allow(clippy::too_many_arguments)]
unsafe fn intersect_ray_packet8_avx2_fma(
    origin: [f32; 3],
    inv_dx: *const f32,
    inv_dy: *const f32,
    inv_dz: *const f32,
    boxes: &AcousticBoxSoa,
    n_boxes: usize,
    t_min: f32,
    t_max: f32,
    out_t: *mut f32,
) {
    use core::arch::x86_64::*;

    // SAFETY: Caller verifies `inv_dx/y/z` and `out_t` point to at least 8 valid `f32` elements
    // and `n_boxes <= boxes.len()`.
    let v_idx = unsafe { _mm256_loadu_ps(inv_dx) };
    let v_idy = unsafe { _mm256_loadu_ps(inv_dy) };
    let v_idz = unsafe { _mm256_loadu_ps(inv_dz) };

    let v_ox_idx = _mm256_mul_ps(_mm256_set1_ps(origin[0]), v_idx);
    let v_oy_idy = _mm256_mul_ps(_mm256_set1_ps(origin[1]), v_idy);
    let v_oz_idz = _mm256_mul_ps(_mm256_set1_ps(origin[2]), v_idz);

    let v_tmin = _mm256_set1_ps(t_min);
    let mut v_best = _mm256_set1_ps(t_max);

    let min_x = &boxes.min_x[..n_boxes];
    let min_y = &boxes.min_y[..n_boxes];
    let min_z = &boxes.min_z[..n_boxes];
    let max_x = &boxes.max_x[..n_boxes];
    let max_y = &boxes.max_y[..n_boxes];
    let max_z = &boxes.max_z[..n_boxes];

    for b in 0..n_boxes {
        let tx0 = _mm256_fmsub_ps(_mm256_set1_ps(min_x[b]), v_idx, v_ox_idx);
        let tx1 = _mm256_fmsub_ps(_mm256_set1_ps(max_x[b]), v_idx, v_ox_idx);
        let txmin = _mm256_min_ps(tx0, tx1);
        let txmax = _mm256_max_ps(tx0, tx1);

        let ty0 = _mm256_fmsub_ps(_mm256_set1_ps(min_y[b]), v_idy, v_oy_idy);
        let ty1 = _mm256_fmsub_ps(_mm256_set1_ps(max_y[b]), v_idy, v_oy_idy);
        let tymin = _mm256_min_ps(ty0, ty1);
        let tymax = _mm256_max_ps(ty0, ty1);

        let tz0 = _mm256_fmsub_ps(_mm256_set1_ps(min_z[b]), v_idz, v_oz_idz);
        let tz1 = _mm256_fmsub_ps(_mm256_set1_ps(max_z[b]), v_idz, v_oz_idz);
        let tzmin = _mm256_min_ps(tz0, tz1);
        let tzmax = _mm256_max_ps(tz0, tz1);

        let t_enter = _mm256_max_ps(_mm256_max_ps(txmin, tymin), _mm256_max_ps(tzmin, v_tmin));
        let t_exit = _mm256_min_ps(_mm256_min_ps(txmax, tymax), _mm256_min_ps(tzmax, v_best));

        let hit_mask = _mm256_cmp_ps::<_CMP_LE_OQ>(t_enter, t_exit);
        v_best = _mm256_blendv_ps(v_best, t_enter, hit_mask);
    }

    // SAFETY: Caller verified `out_t` has at least 8 writable `f32` elements.
    unsafe { _mm256_storeu_ps(out_t, v_best) };
}

/// Portable scalar SoA ray-AABB packet intersection fallback (zero `unsafe`).
#[allow(clippy::too_many_arguments)]
pub fn intersect_ray_packet_aabb_scalar(
    origin: [f32; 3],
    inv_dx: &[f32],
    inv_dy: &[f32],
    inv_dz: &[f32],
    boxes: &AcousticBoxSoa,
    t_min: f32,
    t_max: f32,
    out_min_t: &mut [f32],
) {
    let n_rays = inv_dx
        .len()
        .min(inv_dy.len())
        .min(inv_dz.len())
        .min(out_min_t.len());
    let n_boxes = boxes.len();
    out_min_t[..n_rays].fill(t_max);
    if n_rays == 0 || n_boxes == 0 {
        return;
    }

    let ox = origin[0];
    let oy = origin[1];
    let oz = origin[2];
    let min_x = &boxes.min_x[..n_boxes];
    let min_y = &boxes.min_y[..n_boxes];
    let min_z = &boxes.min_z[..n_boxes];
    let max_x = &boxes.max_x[..n_boxes];
    let max_y = &boxes.max_y[..n_boxes];
    let max_z = &boxes.max_z[..n_boxes];

    for r in 0..n_rays {
        let idx = inv_dx[r];
        let idy = inv_dy[r];
        let idz = inv_dz[r];
        let mut best_t = t_max;
        for b in 0..n_boxes {
            let tx0 = (min_x[b] - ox) * idx;
            let tx1 = (max_x[b] - ox) * idx;
            let txmin = tx0.min(tx1);
            let txmax = tx0.max(tx1);

            let ty0 = (min_y[b] - oy) * idy;
            let ty1 = (max_y[b] - oy) * idy;
            let tymin = ty0.min(ty1);
            let tymax = ty0.max(ty1);

            let tz0 = (min_z[b] - oz) * idz;
            let tz1 = (max_z[b] - oz) * idz;
            let tzmin = tz0.min(tz1);
            let tzmax = tz0.max(tz1);

            let t_enter = txmin.max(tymin).max(tzmin.max(t_min));
            let t_exit = txmax.min(tymax).min(tzmax.min(best_t));
            if t_enter <= t_exit {
                best_t = t_enter;
            }
        }
        out_min_t[r] = best_t;
    }
}

/// Safe runtime-dispatched SoA ray-packet AABB intersection.
///
/// Intersects `n_rays = min(inv_dx.len(), inv_dy.len(), inv_dz.len(), out_min_t.len())` rays
/// sharing `origin` against every box in `boxes`, writing each ray's closest clamped slab entry
/// distance in `[t_min, t_max]` (or `t_max` on miss) into `out_min_t`.
///
/// Vectorizes 16-ray packets on `AVX-512F`, 8-ray packets on `AVX2+FMA`, and handles any
/// remaining tail elements cleanly via the portable scalar fallback with zero panics.
#[allow(clippy::too_many_arguments)]
pub fn intersect_ray_packet_aabb_soa(
    origin: [f32; 3],
    inv_dx: &[f32],
    inv_dy: &[f32],
    inv_dz: &[f32],
    boxes: &AcousticBoxSoa,
    t_min: f32,
    t_max: f32,
    out_min_t: &mut [f32],
) {
    let n_rays = inv_dx
        .len()
        .min(inv_dy.len())
        .min(inv_dz.len())
        .min(out_min_t.len());
    if n_rays == 0 {
        return;
    }
    let n_boxes = boxes.len();
    if n_boxes == 0 {
        out_min_t[..n_rays].fill(t_max);
        return;
    }

    #[cfg(target_arch = "x86_64")]
    {
        let isa = detect_isa_code();
        let mut i = 0usize;

        if isa == ISA_AVX512F && n_rays >= 16 {
            let min_x = boxes.min_x.as_ptr();
            let min_y = boxes.min_y.as_ptr();
            let min_z = boxes.min_z.as_ptr();
            let max_x = boxes.max_x.as_ptr();
            let max_y = boxes.max_y.as_ptr();
            let max_z = boxes.max_z.as_ptr();

            while i + 16 <= n_rays {
                // SAFETY: `i + 16 <= n_rays` guarantees 16 readable `f32` lanes in `inv_dx/y/z`
                // and 16 writable `f32` lanes in `out_min_t`; `n_boxes <= boxes.len()` guarantees
                // all 6 SoA pointers have `n_boxes` readable `f32` elements; `detect_isa_code()`
                // verified `avx512f` at runtime.
                let ctx = RayAabbCtx {
                    inv_dx: unsafe { inv_dx.as_ptr().add(i) },
                    inv_dy: unsafe { inv_dy.as_ptr().add(i) },
                    inv_dz: unsafe { inv_dz.as_ptr().add(i) },
                    out_t: unsafe { out_min_t.as_mut_ptr().add(i) },
                    min_x,
                    min_y,
                    min_z,
                    max_x,
                    max_y,
                    max_z,
                    n_boxes,
                    ox: origin[0],
                    oy: origin[1],
                    oz: origin[2],
                    t_min,
                    t_max,
                    _pad: 0,
                };
                unsafe { sl_ray_aabb16_avx512f(&ctx) };
                i += 16;
            }
        }

        if (isa == ISA_AVX2_FMA
            || (isa == ISA_AVX512F
                && std::is_x86_feature_detected!("avx2")
                && std::is_x86_feature_detected!("fma")))
            && i + 8 <= n_rays
        {
            while i + 8 <= n_rays {
                // SAFETY: `i + 8 <= n_rays`, `n_boxes <= boxes.len()`, and `avx2` + `fma` are
                // verified at runtime.
                unsafe {
                    intersect_ray_packet8_avx2_fma(
                        origin,
                        inv_dx.as_ptr().add(i),
                        inv_dy.as_ptr().add(i),
                        inv_dz.as_ptr().add(i),
                        boxes,
                        n_boxes,
                        t_min,
                        t_max,
                        out_min_t.as_mut_ptr().add(i),
                    );
                }
                i += 8;
            }
        }

        if i < n_rays {
            intersect_ray_packet_aabb_scalar(
                origin,
                &inv_dx[i..n_rays],
                &inv_dy[i..n_rays],
                &inv_dz[i..n_rays],
                boxes,
                t_min,
                t_max,
                &mut out_min_t[i..n_rays],
            );
        }
    }

    #[cfg(not(target_arch = "x86_64"))]
    intersect_ray_packet_aabb_scalar(
        origin,
        &inv_dx[..n_rays],
        &inv_dy[..n_rays],
        &inv_dz[..n_rays],
        boxes,
        t_min,
        t_max,
        &mut out_min_t[..n_rays],
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::acoustics_3d::generate_fibonacci_sphere_dirs;
    use std::time::Instant;

    fn make_test_boxes(count: usize) -> AcousticBoxSoa {
        let mut boxes = AcousticBoxSoa::with_capacity(count);
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next_f = || -> f32 {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            let u = ((state >> 40) as u32) as f32 / ((1u32 << 24) as f32);
            u * 2.0 - 1.0
        };
        for i in 0..count {
            let cx = next_f() * 14.0;
            let cy = (next_f() * 0.5 + 0.5) * 4.0;
            let cz = next_f() * 14.0;
            let hx = 0.25 + (i % 5) as f32 * 0.35;
            let hy = 0.30 + (i % 4) as f32 * 0.45;
            let hz = 0.25 + (i % 6) as f32 * 0.30;
            boxes.push([cx - hx, cy - hy, cz - hz], [cx + hx, cy + hy, cz + hz]);
        }
        boxes
    }

    fn safe_inv(v: f32) -> f32 {
        if v.abs() > 1e-8 {
            1.0 / v
        } else {
            1e30_f32.copysign(v)
        }
    }

    #[test]
    fn acoustics_simd_parity_across_odd_lengths_and_backends() {
        let isa = acoustics_simd_isa();
        assert!(matches!(isa, "avx512f" | "avx2+fma" | "scalar"));
        eprintln!("ACOUSTICS_SIMD_ISA={isa}");

        let boxes = make_test_boxes(64);
        let fib = generate_fibonacci_sphere_dirs();
        let origins = [
            [0.0, 1.65, -4.5],
            [-3.2, 1.65, 5.4],
            [4.5, 2.1, 2.2],
            [0.0, 0.45, 0.0],
        ];
        let t_min = 1e-4_f32;
        let t_max = 34.0_f32;

        for origin in origins {
            for n_rays in [0usize, 1, 7, 8, 9, 15, 16, 17, 24, 31, 32, 33, 63, 64, 79] {
                let mut inv_dx = Vec::with_capacity(n_rays);
                let mut inv_dy = Vec::with_capacity(n_rays);
                let mut inv_dz = Vec::with_capacity(n_rays);
                for i in 0..n_rays {
                    let d = fib[i % fib.len()];
                    inv_dx.push(safe_inv(d.x));
                    inv_dy.push(safe_inv(d.y));
                    inv_dz.push(safe_inv(d.z));
                }

                let mut out_simd = vec![-1.0_f32; n_rays];
                let mut out_scalar = vec![-1.0_f32; n_rays];
                intersect_ray_packet_aabb_soa(
                    origin,
                    &inv_dx,
                    &inv_dy,
                    &inv_dz,
                    &boxes,
                    t_min,
                    t_max,
                    &mut out_simd,
                );
                intersect_ray_packet_aabb_scalar(
                    origin,
                    &inv_dx,
                    &inv_dy,
                    &inv_dz,
                    &boxes,
                    t_min,
                    t_max,
                    &mut out_scalar,
                );

                let mut max_diff = 0.0_f32;
                for r in 0..n_rays {
                    let diff = (out_simd[r] - out_scalar[r]).abs();
                    max_diff = max_diff.max(diff);
                    assert!(
                        diff < 2e-6,
                        "SIMD vs scalar mismatch at origin={origin:?} n_rays={n_rays} r={r}: simd={} scalar={} diff={diff}",
                        out_simd[r],
                        out_scalar[r]
                    );
                }

                // When both AVX-512F and AVX2+FMA are present, verify 0-ULP bit-identity between them.
                #[cfg(target_arch = "x86_64")]
                if n_rays >= 16
                    && std::is_x86_feature_detected!("avx512f")
                    && std::is_x86_feature_detected!("avx2")
                    && std::is_x86_feature_detected!("fma")
                {
                    let mut out_avx2 = vec![t_max; 16];
                    unsafe {
                        intersect_ray_packet8_avx2_fma(
                            origin,
                            inv_dx.as_ptr(),
                            inv_dy.as_ptr(),
                            inv_dz.as_ptr(),
                            &boxes,
                            boxes.len(),
                            t_min,
                            t_max,
                            out_avx2.as_mut_ptr(),
                        );
                        intersect_ray_packet8_avx2_fma(
                            origin,
                            inv_dx.as_ptr().add(8),
                            inv_dy.as_ptr().add(8),
                            inv_dz.as_ptr().add(8),
                            &boxes,
                            boxes.len(),
                            t_min,
                            t_max,
                            out_avx2.as_mut_ptr().add(8),
                        );
                    }
                    for r in 0..16 {
                        assert_eq!(
                            out_simd[r].to_bits(),
                            out_avx2[r].to_bits(),
                            "AVX-512F and AVX2+FMA must be bit-identical on lane {r}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn acoustics_simd_handles_empty_boxes_and_zero_rays_without_panicking() {
        let empty = AcousticBoxSoa::new();
        let inv = [1.0_f32; 16];
        let mut out = [0.0_f32; 16];
        intersect_ray_packet_aabb_soa([0.0; 3], &inv, &inv, &inv, &empty, 1e-4, 34.0, &mut out);
        assert_eq!(out, [34.0; 16]);

        let boxes = make_test_boxes(4);
        let mut empty_out: [f32; 0] = [];
        intersect_ray_packet_aabb_soa([0.0; 3], &[], &[], &[], &boxes, 1e-4, 34.0, &mut empty_out);
    }

    #[test]
    fn acoustics_simd_benchmark_64_rays_x_64_boxes() {
        let boxes = make_test_boxes(64);
        let fib = generate_fibonacci_sphere_dirs();
        let inv_dx: [f32; 64] = std::array::from_fn(|i| safe_inv(fib[i].x));
        let inv_dy: [f32; 64] = std::array::from_fn(|i| safe_inv(fib[i].y));
        let inv_dz: [f32; 64] = std::array::from_fn(|i| safe_inv(fib[i].z));
        let origin = [0.5_f32, 1.65, -2.0];
        let mut out_simd = [34.0_f32; 64];
        let mut out_scalar = [34.0_f32; 64];

        let iters = 2_000_usize;
        let t0 = Instant::now();
        for _ in 0..iters {
            intersect_ray_packet_aabb_soa(
                origin,
                &inv_dx,
                &inv_dy,
                &inv_dz,
                &boxes,
                1e-4,
                34.0,
                &mut out_simd,
            );
            std::hint::black_box(&out_simd);
        }
        let simd_us = t0.elapsed().as_secs_f64() * 1e6 / iters as f64;

        let t1 = Instant::now();
        for _ in 0..iters {
            intersect_ray_packet_aabb_scalar(
                origin,
                &inv_dx,
                &inv_dy,
                &inv_dz,
                &boxes,
                1e-4,
                34.0,
                &mut out_scalar,
            );
            std::hint::black_box(&out_scalar);
        }
        let scalar_us = t1.elapsed().as_secs_f64() * 1e6 / iters as f64;
        let speedup = scalar_us / simd_us.max(1e-9);
        eprintln!(
            "ACOUSTICS_SIMD_64x64 isa={} simd_us={simd_us:.3} scalar_us={scalar_us:.3} speedup={speedup:.2}x",
            acoustics_simd_isa()
        );
        for i in 0..64 {
            assert!((out_simd[i] - out_scalar[i]).abs() < 2e-6);
        }
    }
}
