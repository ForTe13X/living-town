//! Save playable checkpoints during a visit from an arterial through a factory district.
#[path = "../tests/common/venue_walk.rs"]
#[allow(dead_code)]
mod venue_walk;
#[path = "../tests/common/works_block_visit.rs"]
mod works_block_visit;
use std::{error::Error, fs, path::PathBuf};
use worldgen::regional::RegionalWorld;
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().ok_or("expected output directory")?);
    let seed = args.next().ok_or("expected region seed")?.parse()?;
    fs::create_dir_all(&out)?;
    let write = |tag: &str, world: &sandbox_world::Sandbox| {
        fs::write(out.join(format!("{tag}.json")), world.to_json().unwrap())
            .expect("write checkpoint");
    };
    let mut report = works_block_visit::visit(
        RegionalWorld::new(seed).ok_or("invalid region seed")?,
        write,
    );
    report["sparse"] = works_block_visit::sparse_visit(
        RegionalWorld::new(seed).ok_or("invalid region seed")?,
        write,
    );
    fs::write(out.join("visit.json"), serde_json::to_vec_pretty(&report)?)?;
    Ok(())
}
