use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn find_w64devkit_tool(manifest_dir: &Path, tool: &str) -> Option<PathBuf> {
    if let Some(bin_dir) = env::var_os("W64DEVKIT_BIN") {
        let candidate = PathBuf::from(bin_dir).join(tool);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    if let Some(root_dir) = env::var_os("W64DEVKIT_DIR") {
        let root = PathBuf::from(root_dir);
        for candidate in [root.join("bin").join(tool), root.join(tool)] {
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    let relative_candidates = [
        manifest_dir
            .join("..")
            .join("..")
            .join("local")
            .join("research")
            .join("tools")
            .join("w64devkit")
            .join("bin")
            .join(tool),
        manifest_dir
            .join("..")
            .join("..")
            .join("..")
            .join("local")
            .join("research")
            .join("tools")
            .join("w64devkit")
            .join("bin")
            .join(tool),
    ];
    if let Some(found) = relative_candidates.into_iter().find(|p| p.is_file()) {
        return Some(found);
    }

    if let Some(path_var) = env::var_os("PATH") {
        for dir in env::split_paths(&path_var) {
            let candidate = dir.join(tool);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn main() {
    println!("cargo::rustc-check-cfg=cfg(has_avx2_asm)");
    println!("cargo::rerun-if-changed=asm/rgba_pack_avx2.s");
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=W64DEVKIT_BIN");
    println!("cargo::rerun-if-env-changed=W64DEVKIT_DIR");
    println!("cargo::rerun-if-env-changed=PATH");

    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_arch != "x86_64" || target_os != "windows" {
        return;
    }

    let Ok(manifest_dir) = env::var("CARGO_MANIFEST_DIR").map(PathBuf::from) else {
        return;
    };
    let Ok(out_dir) = env::var("OUT_DIR").map(PathBuf::from) else {
        return;
    };

    let asm_path = manifest_dir.join("asm").join("rgba_pack_avx2.s");
    if !asm_path.is_file() {
        return;
    }

    let Some(gcc_exe) = find_w64devkit_tool(&manifest_dir, "gcc.exe") else {
        println!(
            "cargo:warning=w64devkit gcc.exe not found; using core::arch::x86_64/scalar RGBA8->RGB24 fallback"
        );
        return;
    };
    let Some(ar_exe) = find_w64devkit_tool(&manifest_dir, "ar.exe") else {
        println!(
            "cargo:warning=w64devkit ar.exe not found; using core::arch::x86_64/scalar RGBA8->RGB24 fallback"
        );
        return;
    };

    let obj_path = out_dir.join("rgba_pack_avx2.o");
    let lib_path = out_dir.join("librgba_pack_avx2.a");

    let gcc_status = Command::new(&gcc_exe)
        .args(["-c", "-O2", "-x", "assembler"])
        .arg(&asm_path)
        .arg("-o")
        .arg(&obj_path)
        .status();
    let Ok(status) = gcc_status else {
        println!("cargo:warning=failed to spawn w64devkit gcc.exe; using fallback");
        return;
    };
    if !status.success() {
        println!("cargo:warning=w64devkit gcc.exe failed ({status}); using fallback");
        return;
    }

    let ar_status = Command::new(&ar_exe)
        .arg("rcs")
        .arg(&lib_path)
        .arg(&obj_path)
        .status();
    let Ok(status) = ar_status else {
        println!("cargo:warning=failed to spawn w64devkit ar.exe; using fallback");
        return;
    };
    if !status.success() {
        println!("cargo:warning=w64devkit ar.exe failed ({status}); using fallback");
        return;
    }

    println!("cargo::rustc-link-search=native={}", out_dir.display());
    println!("cargo::rustc-link-lib=static=rgba_pack_avx2");
    println!("cargo::rustc-cfg=has_avx2_asm");
}
