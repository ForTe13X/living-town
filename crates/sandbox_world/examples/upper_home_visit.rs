//! Walk from a public street into a real fitted upper home, exchange finite stock, and return.
#[path = "common/home_activity_visit.rs"]
mod home_activity_visit;
#[allow(dead_code)]
#[path = "../tests/common/home_visit.rs"]
mod home_visit;
#[path = "../tests/common/indoor_walk.rs"]
mod indoor_walk;
#[allow(dead_code)]
#[path = "common/pottery_street.rs"]
mod pottery_street;
#[path = "../tests/common/upper_visit.rs"]
mod upper_visit;
#[allow(dead_code)]
#[path = "../tests/common/venue_walk.rs"]
mod venue_walk;
use std::{error::Error, fs, path::Path};
use worldgen::{Point, furnishing::upper_home::UpperProgram, regional::RegionalWorld};
fn main() -> Result<(), Box<dyn Error>> {
    let mut a = std::env::args().skip(1);
    let output = a
        .next()
        .ok_or("upper_home_visit OUT SEED landing|shop [X,Y]")?;
    let seed = a.next().ok_or("seed")?.parse()?;
    let program = match a.next().as_deref() {
        Some("landing") => UpperProgram::StairLanding,
        Some("shop") => UpperProgram::ShopSitting,
        _ => return Err("choose landing or shop".into()),
    };
    let door = a
        .next()
        .map(|s| -> Result<Point, Box<dyn Error>> {
            let (x, y) = s.split_once(',').ok_or("X,Y")?;
            Ok(Point::new(x.parse()?, y.parse()?))
        })
        .transpose()?;
    let mode = a.next();
    if matches!(mode.as_deref(), Some("--frontage" | "--activities")) {
        let activities = mode.as_deref() == Some("--activities");
        let address = door.ok_or("supply a grade entrance X,Y for the frontage visit")?;
        let region = RegionalWorld::with_version(
            seed,
            if activities {
                worldgen::regional::HOUSEHOLD_ACTIVITY_REGION_GENERATOR_VERSION
            } else {
                worldgen::regional::UPPER_FRONTAGE_REGION_GENERATOR_VERSION
            },
        )
        .ok_or("no frontage region")?;
        let b = region
            .buildings_in_chunk(address.chunk())
            .into_iter()
            .find(|b| b.id == address)
            .ok_or("no property at that grade entrance")?;
        let levels = b
            .resolved_storeys
            .as_ref()
            .ok_or("property has no floor plans")?;
        let pick = a.next();
        let mut candidates: Vec<_> = levels
            .upper_home
            .values()
            .flatten()
            .filter(|r| {
                r.program == program
                    && r.frontage.is_some()
                    && (!activities || !r.activities.is_empty())
            })
            .collect();
        candidates.sort_by_key(|r| {
            (
                std::cmp::Reverse(r.frontage.as_ref().map_or(0, Vec::len)),
                r.level,
                r.entrance,
                r.cells[0],
            )
        });
        let room = if activities
            && let Some(level) = pick
                .as_ref()
                .and_then(|id| id.strip_prefix('+'))
                .and_then(|s| s.parse::<i8>().ok())
        {
            let mut rooms = candidates.into_iter().filter(|r| r.level == level);
            let first = rooms.next();
            if rooms.next().is_some() {
                return Err(
                    "more than one activity room on this floor; supply ROOM_X,ROOM_Y,LEVEL".into(),
                );
            }
            first
        } else if let Some(id) = pick {
            candidates.into_iter().find(|r| {
                format!("{},{},{}", r.cells[0].x, r.cells[0].y, r.level) == id
                    || activities
                        && format!("{},{},{}", r.entrance.point.x, r.entrance.point.y, r.level)
                            == id
            })
        } else {
            candidates.first().copied()
        }
        .ok_or("no matching upstairs frontage")?
        .clone();
        if activities {
            return export(
                Path::new(&output),
                home_activity_visit::record(region, b, room)?,
            );
        }
        return export(
            Path::new(&output),
            upper_visit::visit_windows(region, b, room)?,
        );
    }
    if mode.is_some() {
        return Err(
            "expected --frontage or --activities, followed by an optional ROOM_X,ROOM_Y,LEVEL"
                .into(),
        );
    }
    let region = RegionalWorld::with_version(seed, upper_visit::CURRENT).ok_or("no v66 region")?;
    let (plan, room) = upper_visit::select(&region, program, door)?;
    eprintln!(
        "Selected {:?} at {:?}: {:?} from landing {:?}",
        program, plan.id, room.entrance, room.landing
    );
    let result = upper_visit::visit(region, plan, room.clone())?;
    let observer: worldgen::storeys::StoreyPosition =
        serde_json::from_value(result.report["visitor"].clone())?;
    let output = Path::new(&output);
    export(output, result)?;
    let previous = upper_visit::archived(seed, room, observer.point)?;
    export(&output.join("v65"), previous)
}
fn export(output: &Path, result: home_visit::Export) -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(output)?;
    for (name, save) in result.saves {
        fs::write(output.join(format!("{name}.json")), save)?
    }
    for (name, value) in result
        .routes
        .into_iter()
        .chain([("report".into(), result.report)])
    {
        fs::write(
            output.join(format!("{name}.json")),
            serde_json::to_vec_pretty(&value)?,
        )?
    }
    Ok(())
}
