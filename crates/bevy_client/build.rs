fn main() {
    // Register `has_avx2_asm` as a known cfg so legacy cfg-gated tests compile without
    // `unexpected_cfgs` warnings. The active `AVX-512VBMI` + `AVX2` `RGBA8 -> RGB24`
    // kernels now assemble directly in-crate via `core::arch::global_asm!` in
    // `src/native_movie/simd.rs` without any external `w64devkit`/`gcc.exe`/`ar.exe`
    // dependency; `asm/rgba_pack_avx2.s` remains archived untouched.
    println!("cargo::rustc-check-cfg=cfg(has_avx2_asm)");
    println!("cargo::rerun-if-changed=build.rs");

    // A low-optimization client can exhaust MSVC's 1 MiB main stack
    // while registering the renderer. Bevy's worker stack settings
    // don't affect this thread. Reserve address space only.
    if std::env::var("PROFILE").as_deref() == Ok("debug")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        println!("cargo::rustc-link-arg-bin=sandbox=/STACK:16777216");
    }
}
