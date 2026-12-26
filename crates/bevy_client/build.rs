fn main() {
    // Register `has_avx2_asm` as a known cfg so legacy cfg-gated tests compile without
    // `unexpected_cfgs` warnings. The active `AVX-512VBMI` + `AVX2` `RGBA8 -> RGB24`
    // kernels now assemble directly in-crate via `core::arch::global_asm!` in
    // `src/native_movie/simd.rs` without any external `w64devkit`/`gcc.exe`/`ar.exe`
    // dependency; `asm/rgba_pack_avx2.s` remains archived untouched.
    println!("cargo::rustc-check-cfg=cfg(has_avx2_asm)");
    println!("cargo::rerun-if-changed=build.rs");
}
