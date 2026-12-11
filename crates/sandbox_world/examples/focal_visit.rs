//! Save matched native-client checkpoints for the television and low-table walkthrough.
#[path = "../tests/common/focal_visit.rs"]
mod focal_visit;
#[path = "../tests/common/indoor_walk.rs"]
mod indoor_walk;
#[allow(dead_code)]
#[path = "../tests/common/venue_walk.rs"]
mod venue_walk;
use std::{env, error::Error, fs, path::PathBuf};
fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    let [out, seed, case] = args.as_slice() else {
        return Err("usage: focal_visit OUTPUT_DIRECTORY SEED house|suite|console".into());
    };
    let out = PathBuf::from(out);
    let kind = focal_visit::Family::parse(case)?;
    let result = focal_visit::visit(seed.parse()?, kind, &mut |v, label, w| {
        let dir = out.join(format!("v{v}"));
        fs::create_dir_all(&dir)?;
        fs::write(dir.join(format!("{label}.json")), w.to_json()?)?;
        Ok(())
    })?;
    let report = serde_json::to_string_pretty(&result)?;
    fs::write(out.join("visit.json"), &report)?;
    println!("{report}");
    Ok(())
}
