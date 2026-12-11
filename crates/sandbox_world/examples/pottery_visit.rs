#[allow(dead_code)]
#[path = "../tests/common/indoor_walk.rs"]
mod indoor_walk;
#[allow(dead_code)]
#[path = "../tests/common/pottery_visit.rs"]
mod pottery_visit;
#[allow(dead_code)]
#[path = "../tests/common/venue_walk.rs"]
mod venue_walk;
use std::{error::Error, fs, path::PathBuf};
use worldgen::{Point, regional::PotteryProgram};
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(
        args.next()
            .ok_or("usage: pottery_visit OUT SEED production|upper|compact [X,Y]")?,
    );
    let seed = args.next().ok_or("seed")?.parse()?;
    let program = match args.next().as_deref() {
        Some("production") => PotteryProgram::Production,
        Some("compact") => PotteryProgram::Compact,
        Some("upper") => PotteryProgram::UpperWet,
        _ => return Err("expected production, compact or upper".into()),
    };
    let address = args
        .next()
        .map(|s| -> Result<Point, Box<dyn Error>> {
            let (x, y) = s.split_once(',').ok_or("X,Y")?;
            Ok(Point::new(x.parse()?, y.parse()?))
        })
        .transpose()?;
    let v = pottery_visit::visit(seed, program, address)?;
    fs::create_dir_all(&out)?;
    for (name, s) in v.saves {
        fs::write(out.join(format!("{name}.json")), s)?;
    }
    for (name, value) in v.routes.into_iter().chain([("report".into(), v.report)]) {
        fs::write(
            out.join(format!("{name}.json")),
            serde_json::to_string_pretty(&value)?,
        )?;
    }
    Ok(())
}
