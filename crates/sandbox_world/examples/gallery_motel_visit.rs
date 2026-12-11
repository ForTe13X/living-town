//! Exercise both exterior stairs, private thresholds and a full cross-storey linen delivery.
#[path = "../tests/common/gallery_visit.rs"]
mod gallery_visit;
#[path = "../tests/common/indoor_walk.rs"]
mod indoor_walk;
#[allow(dead_code)]
#[path = "../tests/common/venue_walk.rs"]
mod venue_walk;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let (folder, seed, reception) = match args.as_slice() {
        [folder, seed] => (folder, seed, None),
        [folder, seed, kind] if kind == "computer" => (
            folder,
            seed,
            Some(worldgen::motel::GalleryReception::DeskComputer),
        ),
        _ => return Err("usage: gallery_motel_visit OUT SEED [computer]".into()),
    };
    let out = std::path::Path::new(folder);
    std::fs::create_dir_all(out)?;
    let mut visit = gallery_visit::visit(seed.parse()?, reception)?;
    std::fs::write(
        out.join("route.json"),
        serde_json::to_string_pretty(&visit.route)?,
    )?;
    for (name, save) in &visit.saves {
        std::fs::write(out.join(format!("{name}.json")), save)?;
    }
    if reception.is_none() {
        gallery_visit::service(&mut visit)?;
        gallery_visit::empty_grade_shelf(&visit)?;
        visit.report["emptyGradeReserveTicks"] = 155.into();
    }
    std::fs::write(
        out.join("report.json"),
        serde_json::to_string_pretty(&visit.report)?,
    )?;
    for (name, save) in &visit.saves {
        std::fs::write(out.join(format!("{name}.json")), save)?;
    }
    Ok(())
}
