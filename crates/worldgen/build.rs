//! Keep derived world snapshots local to the generation rules that produced
//! them. Two builds with the same world epoch can place different furniture
//! long before a save or binary format changes.
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[path = "build/inputs.rs"]
mod inputs;

fn collect(dir: &Path, inputs: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let path = entry.path();
        if kind.is_dir() {
            collect(&path, inputs)?;
        } else if kind.is_file()
            && matches!(
                path.extension().and_then(|s| s.to_str()),
                Some("rs" | "ron" | "json")
            )
        {
            inputs.push(path);
        }
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let mut inputs = Vec::new();
    for root in ["src", "../../assets/worldgen"] {
        // Watch directories too, so adding or removing a module is visible.
        println!("cargo:rerun-if-changed={root}");
        collect(Path::new(root), &mut inputs)?;
    }
    let (atlas, region) = inputs::revisions(&mut inputs)?;
    println!("cargo:rustc-env=SL_ATLAS_INPUTS={atlas:016x}");
    println!("cargo:rustc-env=SL_WORLDGEN_INPUTS={region:016x}");
    Ok(())
}
