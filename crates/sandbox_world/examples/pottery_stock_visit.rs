//! Walk a registered pottery shop, observe a customer, and exercise real sale fixtures.
#[allow(dead_code)]
#[path = "../tests/common/indoor_walk.rs"]
mod indoor_walk;
#[allow(dead_code)]
#[path = "../tests/common/pottery_visit.rs"]
mod pottery_visit;
#[path = "../tests/common/shop_stock_visit.rs"]
mod shop_stock_visit;
#[allow(dead_code)]
#[path = "../tests/common/venue_walk.rs"]
mod venue_walk;
use std::{error::Error, fs, path::PathBuf};
use worldgen::{
    Point,
    regional::{POTTERY_SALES_REGION_GENERATOR_VERSION, PotteryProgram},
};
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let out =
        PathBuf::from(args.next().ok_or(
            "usage: pottery_stock_visit OUT SEED [VERSION] [production|upper|compact] [X,Y]",
        )?);
    let seed = args.next().ok_or("seed")?.parse()?;
    let version = args
        .next()
        .map(|s| s.parse())
        .transpose()?
        .unwrap_or(POTTERY_SALES_REGION_GENERATOR_VERSION);
    let program = match args.next().as_deref().unwrap_or("production") {
        "production" => PotteryProgram::Production,
        "upper" => PotteryProgram::UpperWet,
        "compact" => PotteryProgram::Compact,
        _ => return Err("expected production, upper or compact".into()),
    };
    let address = args
        .next()
        .map(|s| -> Result<_, Box<dyn Error>> {
            let (x, y) = s.split_once(',').ok_or("expected X,Y")?;
            Ok(Point::new(x.parse()?, y.parse()?))
        })
        .transpose()?;
    let v = shop_stock_visit::visit(seed, version, program, address)?;
    fs::create_dir_all(&out)?;
    for (name, save) in v.saves {
        fs::write(out.join(format!("{name}.json")), save)?;
    }
    for (name, data) in v.routes.into_iter().chain([("report".into(), v.report)]) {
        fs::write(
            out.join(format!("{name}.json")),
            serde_json::to_string_pretty(&data)?,
        )?;
    }
    Ok(())
}
