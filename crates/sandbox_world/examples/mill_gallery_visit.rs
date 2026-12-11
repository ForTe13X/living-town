//! Write ordinary road-to-gallery and working-shift checkpoints.
#[path = "../tests/common/mill_visit.rs"]
mod mill_visit;
#[path = "../tests/common/venue_walk.rs"]
mod venue_walk;

use std::{error::Error, fs, path::PathBuf};
use worldgen::regional::RegionalWorld;

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().ok_or("expected output directory")?);
    let seed = args.next().ok_or("expected seed")?.parse()?;
    let region = RegionalWorld::new(seed).ok_or("invalid regional seed")?;
    fs::create_dir_all(&out)?;
    let report = mill_visit::visit(region, |name, w| {
        fs::write(out.join(format!("{name}.json")), w.to_json().unwrap())
            .expect("write playable checkpoint")
    });
    fs::write(out.join("visit.json"), serde_json::to_vec_pretty(&report)?)?;
    Ok(())
}
