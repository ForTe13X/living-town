//! Capture playable saves and ordinary patient rounds from a hospital sidewalk.
#[path = "../tests/common/open_ward.rs"]
mod open_ward;
#[path = "../tests/common/venue_walk.rs"]
mod venue_walk;

use std::{error::Error, fs, path::PathBuf};
use worldgen::regional::RegionalWorld;

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().ok_or("output directory")?);
    let seed = args.next().ok_or("seed")?.parse()?;
    let version = args.next().ok_or("generator version")?.parse()?;
    let region = RegionalWorld::with_version(seed, version).ok_or("unknown generator version")?;
    fs::create_dir_all(&out)?;
    let report = open_ward::rounds(region, |name, w| {
        fs::write(out.join(format!("{name}.json")), w.to_json().unwrap())
            .expect("write checkpoint");
    });
    fs::write(out.join("rounds.json"), serde_json::to_vec_pretty(&report)?)?;
    Ok(())
}
