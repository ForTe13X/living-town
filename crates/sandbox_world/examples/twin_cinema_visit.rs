//! Write playable checkpoints along one generated cinema visit.
#[path = "../tests/common/twin_visit.rs"]
mod twin_visit;
#[path = "../tests/common/venue_walk.rs"]
mod venue_walk;
use std::{error::Error, fs, path::PathBuf};
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().ok_or("expected an output directory")?);
    let seed = args.next().ok_or("expected a regional seed")?.parse()?;
    fs::create_dir_all(&out)?;
    let region = worldgen::regional::RegionalWorld::new(seed).ok_or("invalid region")?;
    let building = region
        .twin_cinemas()
        .next()
        .ok_or("this region has no twin cinema")?;
    let storeys = building
        .resolved_storeys
        .as_ref()
        .ok_or("missing storeys")?;
    let access = region
        .twin_cinema_access()
        .ok_or("missing public approach")?;
    let plates:Vec<_>=storeys.floors.iter().map(|f| serde_json::json!({
        "level":f.level,
        "cells":f.cells.iter().map(|c|(c.point,format!("{:?}",c.kind))).collect::<Vec<_>>(),
        "fixtures":f.props.iter().map(|p|(p.point,format!("{:?}",p.role),p.facing)).collect::<Vec<_>>(),
        "edges":f.edges.iter().map(|e|(e.a,e.b,format!("{:?}",e.kind))).collect::<Vec<_>>()
    })).collect();
    fs::write(
        out.join("floor-plans.json"),
        serde_json::to_vec(&serde_json::json!({
            "seed":seed,"inward":access.inward,"door":building.door,"floors":plates,
            "stairs":storeys.stairs.iter().map(|s|(s.lower,s.upper)).collect::<Vec<_>>()
        }))?,
    )?;
    let report = twin_visit::visit(region, |label, world| {
        fs::write(out.join(format!("{label}.json")), world.to_json().unwrap())
            .expect("write playable save");
    });
    fs::write(out.join("visit.json"), serde_json::to_vec_pretty(&report)?)?;
    Ok(())
}
