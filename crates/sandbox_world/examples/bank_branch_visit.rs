#[allow(dead_code)]
#[path = "../tests/common/bank_branch.rs"]
mod bank_branch;
#[path = "../tests/common/indoor_walk.rs"]
mod indoor_walk;
#[allow(dead_code)]
#[path = "../tests/common/venue_walk.rs"]
mod venue_walk;
use std::{error::Error, fs, path::PathBuf};
use worldgen::{Point, regional::BankProgram};
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(
        args.next()
            .ok_or("usage: bank_branch_visit OUT SEED [compact|office|terminal|X,Y]")?,
    );
    let seed = args.next().ok_or("seed")?.parse()?;
    let mut program = None;
    let mut address = None;
    if let Some(s) = args.next() {
        program = match s.as_str() {
            "compact" => Some(BankProgram::Compact),
            "office" => Some(BankProgram::OfficeBonsai),
            "terminal" => Some(BankProgram::TellerTerminal),
            other => {
                let (x, y) = other.split_once(',').ok_or("expected program or X,Y")?;
                address = Some(Point::new(x.parse()?, y.parse()?));
                None
            }
        };
    }
    let v = bank_branch::visit(seed, program, address)?;
    fs::create_dir_all(&out)?;
    for (name, s) in v.saves {
        fs::write(out.join(format!("{name}.json")), s)?;
    }
    for (name, s) in v.routes.into_iter().chain([("report".into(), v.report)]) {
        fs::write(
            out.join(format!("{name}.json")),
            serde_json::to_string_pretty(&s)?,
        )?;
    }
    Ok(())
}
