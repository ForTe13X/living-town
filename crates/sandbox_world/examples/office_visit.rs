#[path = "../tests/common/office_visit.rs"]
mod office_visit;
#[path = "../tests/common/venue_walk.rs"]
#[allow(dead_code)]
mod venue_walk;
use std::{error::Error, fs, path::PathBuf};
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().ok_or("expected output")?);
    let seed = args.next().ok_or("expected seed")?.parse()?;
    let large = args.next().as_deref() == Some("large");
    let version = args
        .next()
        .map(|v| v.parse())
        .transpose()?
        .unwrap_or(worldgen::regional::FITTED_OFFICE_REGION_GENERATOR_VERSION);
    let region = worldgen::regional::RegionalWorld::with_version(seed, version)
        .ok_or("unsupported generator")?;
    fs::create_dir_all(&out)?;
    let report = office_visit::visit(region, large, |tag, w| {
        fs::write(out.join(format!("{tag}.json")), w.to_json().unwrap()).unwrap()
    });
    fs::write(out.join("visit.json"), serde_json::to_vec_pretty(&report)?)?;
    Ok(())
}
