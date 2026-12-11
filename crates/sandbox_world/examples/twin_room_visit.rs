//! Walk both sides of a fitted twin bedroom and observe its two finite linen handoffs.
#[allow(dead_code)]
#[path = "../tests/common/gallery_visit.rs"]
mod gallery_visit;
#[path = "../tests/common/indoor_walk.rs"]
mod indoor_walk;
#[path = "../tests/common/twin_room_visit.rs"]
mod twin_room_visit;
#[allow(dead_code)]
#[path = "../tests/common/venue_walk.rs"]
mod venue_walk;

use std::{error::Error, fs, path::Path};
use worldgen::furnishing::lodging::GuestTwinFit;

fn main() -> Result<(), Box<dyn Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let (out, seed, program, address) = match args.as_slice() {
        [out, seed, program] => (out, seed, program, None),
        [out, seed, program, x, y] => (
            out,
            seed,
            program,
            Some(worldgen::Point::new(x.parse()?, y.parse()?)),
        ),
        _ => {
            return Err(
                "usage: twin_room_visit OUT SEED drawers|writing [PROPERTY_X PROPERTY_Y]".into(),
            );
        }
    };
    let kind = match program.as_str() {
        "drawers" => GuestTwinFit::SharedDrawers,
        "writing" => GuestTwinFit::SharedWritingTable,
        _ => return Err("choose drawers or writing".into()),
    };
    let out = Path::new(out);
    fs::create_dir_all(out)?;
    let mut v = twin_room_visit::visit(seed.parse()?, kind, address)?;
    fs::write(
        out.join("route.json"),
        serde_json::to_string_pretty(&v.route)?,
    )?;
    for (name, save) in &v.saves {
        fs::write(out.join(format!("{name}.json")), save)?;
    }
    let day = twin_room_visit::service(&mut v)?;
    fs::write(
        out.join("daytime-route.json"),
        serde_json::to_string_pretty(&day)?,
    )?;
    fs::write(
        out.join("report.json"),
        serde_json::to_string_pretty(&v.report)?,
    )?;
    for (name, save) in v.saves {
        fs::write(out.join(format!("{name}.json")), save)?;
    }
    Ok(())
}
