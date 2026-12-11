//! Visit a registered household from the public street and save each ordinary interaction.
//! Use OUT SEED window|cabinet|clear|rug|upper|upper-N [X,Y] [--plant=X,Y] [--scout].
//! Continue with --carry INPUT_HELD_SAVE OUT nearby|downstairs to visit another home or level.
#[path = "../tests/common/home_carry.rs"]
mod home_carry;
#[path = "../tests/common/home_visit.rs"]
mod home_visit;
#[path = "../tests/common/indoor_walk.rs"]
mod indoor_walk;
#[allow(dead_code)]
#[path = "common/pottery_street.rs"]
mod pottery_street;
#[allow(dead_code)]
#[path = "../tests/common/venue_walk.rs"]
mod venue_walk;
use home_visit::{CURRENT, Export, Family};
use std::{error::Error, fs, path::Path};
use worldgen::{Point, regional::RegionalWorld};
fn export(root: &Path, x: Export) -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(root)?;
    for (name, text) in x.saves {
        fs::write(root.join(format!("{name}.json")), text)?
    }
    for (name, note) in x.routes.into_iter().chain([("report".into(), x.report)]) {
        fs::write(
            root.join(format!("{name}.json")),
            serde_json::to_vec_pretty(&note)?,
        )?
    }
    Ok(())
}
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let out = args
        .next()
        .ok_or("usage: home_plant_visit OUT SEED window|cabinet|clear|upper [X,Y] [--scout]")?;
    if out == "--carry" {
        let input = args.next().ok_or("plant-held.json")?;
        let target = args.next().ok_or("output directory")?;
        let downstairs = match args.next().as_deref() {
            Some("nearby") => false,
            Some("downstairs") => true,
            _ => return Err("choose nearby or downstairs".into()),
        };
        let world = sandbox_world::Sandbox::from_json(&fs::read_to_string(input)?)?;
        return export(Path::new(&target), home_carry::carry(world, downstairs)?);
    }
    let seed: u64 = args.next().ok_or("seed")?.parse()?;
    let family = Family::parse(&args.next().ok_or("family")?)?;
    let mut requested = None;
    let mut scout = false;
    let mut plant = None;
    for a in args {
        if a == "--scout" {
            scout = true
        } else if let Some(position) = a.strip_prefix("--plant=") {
            let (x, y) = position.split_once(',').ok_or("--plant=X,Y")?;
            plant = Some(Point::new(x.parse()?, y.parse()?));
        } else {
            let (x, y) = a.split_once(',').ok_or("X,Y")?;
            requested = Some(Point::new(x.parse()?, y.parse()?))
        }
    }
    let region =
        RegionalWorld::with_version(seed, CURRENT).ok_or("regional version unavailable")?;
    let mut sites = home_visit::find(&region, family, requested);
    if let Some(anchor) = plant {
        sites.retain(|s| s.plant.as_ref().is_some_and(|p| p.anchor == anchor));
    }
    if scout {
        for s in sites.iter().take(24) {
            println!("{:?} {:?} {:?}", s.door, s.score, s.plant)
        }
        return Ok(());
    }
    let site = sites
        .first()
        .ok_or("no household matched the requested furniture program")?;
    for (v, r) in [
        (CURRENT, region),
        (
            CURRENT - 1,
            RegionalWorld::with_version(seed, CURRENT - 1).ok_or("legacy version unavailable")?,
        ),
    ] {
        let visit = home_visit::visit(r, site, v < CURRENT)?;
        export(&Path::new(&out).join(format!("v{v}")), visit)?;
    }
    println!("seed {seed} {family:?} {:?} at {out}", site.door);
    Ok(())
}
