//! Walk from a generated hospital's street to examination and inpatient bedsides.
//! Store normal playable checkpoints for native camera comparison across builds.
#[path = "../tests/common/venue_walk.rs"]
mod venue_walk;

use sandbox_world::{ActionResult, Sandbox};
use std::{error::Error, fs, path::PathBuf};
use venue_walk::{adjacent, walk};
use worldgen::{
    PropRole, PropSlot, RoomKind, Terrain,
    regional::RegionalWorld,
    storeys::{FloorCellKind, FloorPlan},
};

fn bedside(
    world: &mut Sandbox,
    floor: &FloorPlan,
    slot: &PropSlot,
    room: RoomKind,
) -> Result<(), String> {
    let residents = world.inhabitants();
    let around = adjacent(slot.point);
    let stand = std::iter::once(around[usize::from(slot.facing) % 4])
        .chain(around)
        .find(|q| {
            floor.cell(*q) == Some(FloorCellKind::Room(room))
                && !floor.props.iter().any(|s| s.point == *q)
                && !residents.iter().any(|r| r.at.point == *q)
                && world.is_walkable(*q)
        })
        .ok_or("No bedside standing space")?;
    walk(world, floor, stand);
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().ok_or("output directory")?);
    let seed = args.next().ok_or("seed")?.parse()?;
    let version = args.next().ok_or("generator version")?.parse()?;
    let region = RegionalWorld::with_version(seed, version).ok_or("region")?;
    let building = region
        .hospitals()
        .next()
        .ok_or("inpatient hospital")?
        .clone();
    let street = adjacent(building.door)
        .into_iter()
        .find(|&p| region.tile(p).terrain == Terrain::Pavement)
        .ok_or("street")?;
    let mut world = Sandbox::from_region_at(region, street).ok_or("street start")?;
    let floors = building.resolved_storeys.as_ref().ok_or("floor plan")?;
    let grade = floors.floor(0).ok_or("grade")?;
    fs::create_dir_all(&out)?;
    let capture = |w: &Sandbox, label: &str| -> Result<(), Box<dyn Error>> {
        let state = w.to_json()?;
        let restored = Sandbox::from_json(&state)?;
        assert_eq!(restored.to_json()?, state);
        fs::write(out.join(format!("{label}.json")), state)?;
        println!(
            "{label} {:?} level {} seed {seed} v{version}",
            w.player(),
            w.player_level()
        );
        Ok(())
    };
    capture(&world, "street")?;
    assert_eq!(world.interact(building.door), ActionResult::DoorOpened);
    assert!(world.step(building.door.x - street.x, building.door.y - street.y));
    let exam = grade
        .props
        .iter()
        .find(|s| {
            s.role == PropRole::Cot
                && grade.cell(s.point) == Some(FloorCellKind::Room(RoomKind::Examination))
        })
        .ok_or("exam couch")?;
    bedside(&mut world, grade, exam, RoomKind::Examination)?;
    capture(&world, "examination")?;
    let stair = floors
        .stairs
        .iter()
        .find(|s| s.lower.level == 0)
        .ok_or("grade staircase")?;
    walk(&mut world, grade, stair.lower.point);
    assert!(world.use_stairs(true));
    let patients = building.patient_rooms();
    let mut singles = false;
    let mut twins = false;
    loop {
        let floor = floors.floor(world.player_level()).ok_or("patient floor")?;
        for bay in patients.iter().filter(|b| b.entrance.level == floor.level) {
            let beds: Vec<_> = floor
                .props
                .iter()
                .filter(|s| s.role == PropRole::Cot && bay.cells.contains(&s.point))
                .collect();
            let (saved, label) = match beds.as_slice() {
                [_] => (&mut singles, "single"),
                [_, _] => (&mut twins, "twin"),
                _ => continue,
            };
            if *saved {
                continue;
            }
            walk(&mut world, floor, bay.entrance.point);
            bedside(&mut world, floor, beds[0], RoomKind::Ward)?;
            assert_eq!(world.occupied_patient_room(), Some(bay));
            capture(&world, label)?;
            *saved = true;
        }
        if singles && twins {
            break;
        }
        let Some(stair) = floors.stairs.iter().find(|s| s.lower.level == floor.level) else {
            break;
        };
        walk(&mut world, floor, stair.lower.point);
        assert!(world.use_stairs(true));
    }
    if !singles && !twins {
        return Err("No inpatient bedside reached".into());
    }
    Ok(())
}
