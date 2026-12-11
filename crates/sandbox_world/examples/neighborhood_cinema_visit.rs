//! Write playable checkpoints through one ordinary neighborhood cinema.
#[path = "../tests/common/neighborhood_cinema_visit.rs"]
mod neighborhood_cinema_visit;
#[allow(
    dead_code,
    reason = "The test module also supplies an exact-goal walk helper"
)]
#[path = "../tests/common/venue_walk.rs"]
mod venue_walk;
use std::{error::Error, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().ok_or("expected an output directory")?);
    let seed = args.next().ok_or("expected a regional seed")?.parse()?;
    fs::create_dir_all(&out)?;
    let region = worldgen::regional::RegionalWorld::new(seed).ok_or("invalid region")?;
    let report = neighborhood_cinema_visit::visit(region, |label, world| {
        fs::write(out.join(format!("{label}.json")), world.to_json().unwrap())
            .expect("write playable save");
    });
    fs::write(out.join("visit.json"), serde_json::to_vec_pretty(&report)?)?;
    Ok(())
}
