#[allow(dead_code)]
#[path = "../tests/common/clinical_supply.rs"]
mod clinical_supply;
#[path = "../tests/common/indoor_walk.rs"]
mod indoor_walk;
#[allow(dead_code)]
#[path = "../tests/common/venue_walk.rs"]
mod venue_walk;
use std::{error::Error, fs, path::PathBuf};
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(
        args.next()
            .ok_or("usage: clinical_supply_visit OUT SEED [FLOOR]")?,
    );
    let seed = args.next().ok_or("seed")?.parse()?;
    let level = args.next().as_deref().unwrap_or("2").parse()?;
    let mut visit = clinical_supply::visit(seed, level)?;
    clinical_supply::empty_reserve(&mut visit)?;
    fs::create_dir_all(&out)?;
    for (name, data) in visit.saves {
        fs::write(out.join(format!("{name}.json")), data)?
    }
    for (name, data) in [
        ("route", visit.street_route),
        ("work-route", visit.work_route),
        ("report", visit.report),
    ] {
        fs::write(
            out.join(format!("{name}.json")),
            serde_json::to_string_pretty(&data)?,
        )?;
    }
    Ok(())
}
