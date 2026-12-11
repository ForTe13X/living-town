use super::*;
use crate::{ActionResult, SaveError, cardinal_neighbors};
use std::collections::VecDeque;
use worldgen::regional::RegionalWorld;

fn reachable(world: &Sandbox) -> BTreeMap<Point, Point> {
    let start = world.player();
    let floor = world.active_interior().unwrap().floor(0).unwrap();
    let mut route = BTreeMap::from([(start, start)]);
    let mut queue = VecDeque::from([start]);
    while let Some(at) = queue.pop_front() {
        for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let next = Point::new(at.x + dx, at.y + dy);
            if floor.cell(next).is_some()
                && !route.contains_key(&next)
                && world.can_step_between(at, next)
            {
                route.insert(next, at);
                queue.push_back(next);
            }
        }
    }
    route
}

fn walk_to(world: &mut Sandbox, target: Point) {
    let start = world.player();
    let waiting_since = world.inhabitant_tick();
    for _ in 0..64 {
        let paths = reachable(world);
        if paths.contains_key(&target) {
            let mut route = vec![target];
            while *route.last().unwrap() != start {
                route.push(paths[route.last().unwrap()]);
            }
            for step in route.iter().rev().skip(1) {
                let at = world.player();
                assert!(world.step(step.x - at.x, step.y - at.y));
            }
            if world.inhabitant_tick() > waiting_since {
                eprintln!(
                    "print-room walk {start:?} to {target:?} cleared at tick {} (blocked at {waiting_since})",
                    world.inhabitant_tick()
                );
            }
            return;
        }
        world.advance_inhabitants();
    }
    panic!(
        "no print-room walk from {start:?} to {target:?} during ticks {waiting_since}–{}",
        world.inhabitant_tick()
    );
}

fn wait_ticks(world: &mut Sandbox, ticks: u64) {
    for _ in 0..ticks {
        world.advance_inhabitants();
    }
}

#[test]
fn fitted_print_room_keeps_finite_paper_and_reloads_a_running_job() {
    use LibraryPrintAction::*;
    let region = RegionalWorld::new(42).unwrap();
    let fit = region
        .library_print_rooms()
        .next()
        .expect("ordinary print room")
        .clone();
    let [intake, press, output, supply] = [
        PrintFixtureKind::Intake,
        PrintFixtureKind::Press,
        PrintFixtureKind::Output,
        PrintFixtureKind::Supply,
    ]
    .map(|kind| fit.fixture(kind).unwrap());
    let id = fit.entrance;
    let mut world = Sandbox::from_region_at(region, intake.approach).unwrap();
    let initial = world.to_json().unwrap();
    assert!(!initial.contains("\"library_print\""));
    assert_eq!(
        world.library_print_status(id).unwrap().supplies,
        LIBRARY_PRINT_INITIAL_SHEETS
    );
    assert_eq!(world.library_print_status(id).unwrap().output, 0);
    let bins = world.active_stock();
    for (fixture, capacity) in [
        (supply, LIBRARY_PRINT_SUPPLY_CAPACITY),
        (output, LIBRARY_PRINT_OUTPUT_CAPACITY),
    ] {
        let bin = bins.iter().find(|bin| bin.at == grade(fixture.at)).unwrap();
        assert_eq!(bin.capacity(), capacity);
        assert_eq!(bin.facing, fixture.facing);
    }
    assert!(
        !bins
            .iter()
            .any(|bin| [intake.at, press.at].contains(&bin.at.point))
    );
    assert_eq!(
        world.operate_library_print(Point::new(id.x + 1, id.y), intake.at),
        WrongSite
    );
    assert_eq!(world.operate_library_print(id, press.at), NotAtFixture);
    assert_eq!(world.operate_library_print(id, intake.at), RequestQueued);
    assert_eq!(
        world.operate_library_print(id, intake.at),
        RequestAlreadyQueued
    );

    let paths = reachable(&world);
    assert!(
        !paths.contains_key(&press.approach),
        "press is beyond the closed threshold"
    );
    let door_contact = paths
        .keys()
        .copied()
        .find(|&p| cardinal_neighbors(p, fit.production_door))
        .unwrap();
    walk_to(&mut world, door_contact);
    assert_eq!(
        world.interact(fit.production_door),
        ActionResult::DoorOpened
    );
    walk_to(&mut world, press.approach);
    assert_eq!(world.operate_library_print(id, press.at), PressStarted);
    assert_eq!(
        world.operate_library_print(id, press.at),
        PrintPending {
            ready_in_ticks: LIBRARY_PRINT_TICKS
        }
    );
    let first = world.library_print_status(id).unwrap();
    assert_eq!(first.supplies, LIBRARY_PRINT_INITIAL_SHEETS - 1);
    assert!(!first.queued);
    assert_eq!(first.completed, 0);
    wait_ticks(&mut world, 2);
    let running = world.to_json().unwrap();
    let status = world.library_print_status(id);
    world = Sandbox::from_json(&running).unwrap();
    assert_eq!(world.to_json().unwrap(), running);
    assert_eq!(world.library_print_status(id), status);
    assert_eq!(
        world.operate_library_print(id, press.at),
        PrintPending {
            ready_in_ticks: LIBRARY_PRINT_TICKS - 2
        }
    );

    walk_to(&mut world, output.approach);
    let remaining = world
        .library_print_status(id)
        .unwrap()
        .press
        .unwrap()
        .ready_in_ticks;
    if remaining > 0 {
        assert_eq!(
            world.operate_library_print(id, output.at),
            PrintPending {
                ready_in_ticks: remaining
            }
        );
    }
    wait_ticks(&mut world, remaining);
    assert_eq!(world.operate_library_print(id, output.at), GuideDeposited);
    assert_eq!(world.operate_library_print(id, output.at), NoJob);
    assert!(world.take_item(grade(output.at), ItemKind::ReadingGuide));
    assert_eq!(world.library_print_status(id).unwrap().output, 0);
    assert!(
        world
            .inventory()
            .iter()
            .any(|stack| stack.item == ItemKind::ReadingGuide && stack.quantity == 1)
    );

    for _ in 1..LIBRARY_PRINT_INITIAL_SHEETS {
        walk_to(&mut world, intake.approach);
        assert_eq!(world.operate_library_print(id, intake.at), RequestQueued);
        walk_to(&mut world, press.approach);
        assert_eq!(world.operate_library_print(id, press.at), PressStarted);
        wait_ticks(&mut world, LIBRARY_PRINT_TICKS);
        assert_eq!(world.operate_library_print(id, press.at), PrintReady);
        walk_to(&mut world, output.approach);
        assert_eq!(world.operate_library_print(id, output.at), GuideDeposited);
    }
    walk_to(&mut world, supply.approach);
    assert_eq!(
        world.operate_library_print(id, supply.at),
        Supplies { sheets: 0 }
    );
    assert!(!world.take_item(grade(supply.at), ItemKind::BlankPaper));
    assert!(!world.put_item(grade(supply.at), ItemKind::ReadingGuide));
    walk_to(&mut world, intake.approach);
    assert_eq!(world.operate_library_print(id, intake.at), RequestQueued);
    walk_to(&mut world, press.approach);
    assert_eq!(world.operate_library_print(id, press.at), OutOfPaper);
    assert_eq!(
        world.library_print_status(id).unwrap(),
        LibraryPrintStatus {
            queued: true,
            press: None,
            supplies: 0,
            output: LIBRARY_PRINT_INITIAL_SHEETS - 1,
            completed: u32::from(LIBRARY_PRINT_INITIAL_SHEETS),
        }
    );

    let packed = world.to_json().unwrap();
    assert_eq!(
        world.restore_json(&packed).unwrap().to_json().unwrap(),
        packed
    );
    let mut forged = serde_json::from_str::<serde_json::Value>(&packed).unwrap();
    forged.as_object_mut().unwrap().remove("library_print");
    assert!(matches!(
        world.restore_json(&forged.to_string()),
        Err(SaveError::InvalidStock)
    ));
}

#[test]
fn print_snapshot_rejects_future_and_impossible_jobs() {
    let entrance = Point::new(5, -7);
    let running = RoomEdits {
        completed: 2,
        job: Some(Job::Running { started_at: 14 }),
    };
    let snapshot = |room, edit| LibraryPrintSnapshot {
        rooms: vec![(room, edit)],
    };
    let fitted = |at| at == entrance;
    assert!(LibraryPrintState::restore(snapshot(entrance, running), 13, fitted).is_none());
    assert!(LibraryPrintState::restore(snapshot(entrance, running), 14, fitted).is_some());
    assert!(LibraryPrintState::restore(snapshot(Point::new(0, 0), running), 14, fitted).is_none());
    let early = RoomEdits {
        job: Some(Job::Running { started_at: 13 }),
        ..running
    };
    assert!(LibraryPrintState::restore(snapshot(entrance, early), 14, fitted).is_none());
    assert!(
        LibraryPrintState::restore(
            LibraryPrintSnapshot {
                rooms: vec![(entrance, running), (entrance, running)]
            },
            14,
            fitted
        )
        .is_none()
    );
}
