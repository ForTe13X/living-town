//! Save matched normal-play visits to furnished homes and upstairs flats.
#[path = "../tests/common/indoor_walk.rs"]
mod indoor_walk;
#[path = "../tests/common/lounge_visit.rs"]
mod lounge_visit;
#[allow(dead_code)]
#[path = "../tests/common/venue_walk.rs"]
mod venue_walk;

use std::{env, error::Error, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    let [output, seed, kind] = args.as_slice() else {
        return Err("usage: lounge_visit OUTPUT_DIRECTORY SEED home|suite".into());
    };
    let output = PathBuf::from(output);
    let suite = match kind.as_str() {
        "home" => false,
        "suite" => true,
        _ => return Err("expected home or suite".into()),
    };
    let mut write = Ok(());
    let report = lounge_visit::visit(seed.parse()?, suite, |version, name, world| {
        if write.is_ok() {
            let dir = output.join(format!("v{version}"));
            write = fs::create_dir_all(&dir).and_then(|_| {
                let bytes = world.to_json().map_err(std::io::Error::other)?;
                fs::write(dir.join(format!("{name}.json")), bytes)
            });
        }
    });
    write?;
    let report = serde_json::to_string_pretty(&report?)?;
    fs::write(output.join("visit.json"), &report)?;
    println!("{report}");
    Ok(())
}
