//! Write three cold-start bank saves from one ordinary walk and two door actions.
use sandbox_world::{ActionResult, Sandbox};
use std::{
    collections::{BTreeMap, VecDeque},
    error::Error,
    fs,
    path::PathBuf,
};
use worldgen::{Point, regional::SiteKind, storeys::FloorCellKind};

fn main() -> Result<(), Box<dyn Error>> {
    let output = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("supply an output directory")?,
    );
    let mut world = Sandbox::new_site_visit(42, SiteKind::Bank).ok_or("bank")?;
    let floor = world
        .active_interior()
        .and_then(|s| s.floor(0))
        .ok_or("floor")?;
    let entrance = world.active_building_plan().ok_or("building")?.door;
    let start = world.player();
    let mut route = BTreeMap::from([(start, start)]);
    let mut queue = VecDeque::from([start]);
    let (stand, door) = 'walk: loop {
        let at = queue.pop_front().ok_or("no reachable internal door")?;
        for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let next = Point::new(at.x + dx, at.y + dy);
            if floor.cell(next) == Some(FloorCellKind::Door) && next != entrance {
                break 'walk (at, next);
            }
            if matches!(floor.cell(next), Some(FloorCellKind::Room(_)))
                && !route.contains_key(&next)
                && world.can_step_between(at, next)
            {
                route.insert(next, at);
                queue.push_back(next);
            }
        }
    };
    let mut path = vec![stand];
    while *path.last().unwrap() != start {
        path.push(route[path.last().unwrap()]);
    }
    for p in path.into_iter().rev().skip(1) {
        let at = world.player();
        assert!(world.step(p.x - at.x, p.y - at.y));
    }
    fs::create_dir_all(&output)?;
    fs::write(output.join("closed.json"), world.to_json()?)?;
    assert_eq!(world.interact(door), ActionResult::DoorOpened);
    fs::write(output.join("open.json"), world.to_json()?)?;
    assert_eq!(world.interact(door), ActionResult::DoorClosed);
    fs::write(output.join("reclosed.json"), world.to_json()?)?;
    println!("Player {stand:?}, door {door:?}");
    Ok(())
}
