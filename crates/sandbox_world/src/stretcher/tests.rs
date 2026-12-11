use super::*;
use crate::ActionResult;
use std::collections::{BTreeSet, VecDeque};
use worldgen::{
    Feature,
    regional::{MEDICAL_EMERGENCY_COURT_REGION_GENERATOR_VERSION, RegionalWorld},
};

const HEADINGS: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

fn fixture(seed: u64) -> (Sandbox, Point, MedicalStretcherTransfer) {
    let world = RegionalWorld::new(seed).unwrap();
    let campus = &world.medical_campuses()[0];
    let site = campus.entrance;
    let transfer = campus.emergency.as_ref().unwrap().transfer.clone().unwrap();
    let sandbox = Sandbox::from_region_at(world, transfer.start_control).unwrap();
    (sandbox, site, transfer)
}

fn walking_dist(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

fn walk(world: &mut Sandbox, trail: impl IntoIterator<Item = Point>) {
    for p in trail {
        let from = world.player();
        if from != p {
            assert!(
                world.step(p.x - from.x, p.y - from.y),
                "could not walk from {from:?} to {p:?}"
            );
        }
    }
}

fn prepare_operating_contact(world: &mut Sandbox, trail: &[Point]) -> Vec<Point> {
    let mut opened = Vec::new();
    for &p in trail {
        let from = world.player();
        if from == p {
            continue;
        }
        if !world.can_step_between(from, p) {
            assert_eq!(
                world.interaction_feature_between(from, p),
                Some(Feature::Door)
            );
            assert_eq!(world.interact(p), ActionResult::DoorOpened);
            opened.push(p);
        }
        walk(world, [p]);
    }
    opened
}

fn ordinary_walk(
    world: &mut Sandbox,
    goal: impl Fn(Point, &Sandbox) -> bool,
    limit: u32,
) -> Option<Point> {
    let start = world.player();
    let mut seen = BTreeMap::from([(start, start)]);
    let mut queue = VecDeque::from([start]);
    let end = loop {
        let p = queue.pop_front()?;
        if goal(p, world) {
            break p;
        }
        for [dx, dy] in HEADINGS {
            let q = Point::new(p.x + dx, p.y + dy);
            if walking_dist(start, q) <= limit
                && !seen.contains_key(&q)
                && world.can_step_between(p, q)
            {
                seen.insert(q, p);
                queue.push_back(q);
            }
        }
    };
    let mut route = vec![end];
    while *route.last().unwrap() != start {
        route.push(seen[route.last().unwrap()]);
    }
    walk(world, route.into_iter().rev());
    Some(end)
}

fn open_transfer_doors(world: &mut Sandbox, plan: &MedicalStretcherTransfer) {
    let mut closed: BTreeSet<_> = plan
        .steps
        .iter()
        .flat_map(|s| s.doors.iter().copied())
        .collect();
    while !closed.is_empty() {
        let contact = |p: Point, w: &Sandbox| {
            closed.iter().copied().find(|&door| {
                walking_dist(p, door) == 1
                    && w.interaction_feature_between(p, door) == Some(Feature::Door)
            })
        };
        let stand = ordinary_walk(world, |p, w| contact(p, w).is_some(), 92).unwrap();
        let door = contact(stand, world).unwrap();
        if !world.door_open_at(grade(door)) {
            assert_eq!(world.interact(door), ActionResult::DoorOpened);
        }
        closed.remove(&door);
    }
    assert_eq!(
        ordinary_walk(world, |p, _| p == plan.start_control, 92),
        Some(plan.start_control)
    );
}

fn take_if_needed(world: &mut Sandbox, site: Point) {
    if world.held_stretcher().is_none() {
        assert_eq!(world.stretcher_in_reach().unwrap().site, site);
        assert!(world.take_stretcher(site));
    }
}

fn assert_pose(world: &Sandbox, site: Point, step: usize, plan: &MedicalStretcherTransfer) {
    let current = &plan.steps[step];
    let pose = world.stretcher_pose(site).unwrap();
    assert_eq!(pose.at, current.at);
    assert_eq!(pose.heading, current.heading);
    assert_eq!(usize::from(pose.step), step);
    assert_eq!(usize::from(pose.steps), plan.steps.len());
    assert_eq!(pose.finished, step + 1 == plan.steps.len());
    assert_eq!(
        world
            .stretchers_in_chunk(pose.at.chunk())
            .collect::<Vec<_>>(),
        [pose]
    );
    for &p in current.footprint_cells() {
        assert_ne!(p, world.player());
        assert!(!world.is_walkable(p));
    }
}

#[test]
fn the_stretcher_checks_doors_and_round_trips_ordinary_reversible_handoffs() {
    let (mut world, hospital, plan) = fixture(42);
    let initial = world.to_json().unwrap();
    assert!(!initial.contains("stretcher_edits"));
    assert_pose(&world, hospital, 0, &plan);
    assert_eq!(world.drive_stretcher(true), StretcherMove::NotHeld);
    let release_at =
        ordinary_walk(&mut world, |p, _| !plan.contacts_at(0).contains(&p), 2).unwrap();
    assert_ne!(release_at, plan.start_control);
    assert!(!world.take_stretcher(hospital));
    world = world.restore_json(&initial).unwrap();
    assert!(world.take_stretcher(hospital));
    assert_eq!(world.drive_stretcher(false), StretcherMove::EndOfRoute);
    let holding = world.to_json().unwrap();
    let recovered = world.restore_json(&holding).unwrap();
    assert_eq!(recovered.to_json().unwrap(), holding);
    assert_eq!(recovered.held_stretcher(), Some(hospital));
    assert_eq!(recovered.player(), plan.start_control);

    let mut doors_seen = BTreeSet::new();
    for (step, next) in plan.steps.iter().enumerate().skip(1) {
        // A reposition can reach a door before the stretcher does.
        doors_seen.extend(prepare_operating_contact(&mut world, &next.operator_path));
        take_if_needed(&mut world, hospital);
        let save = world.to_json().unwrap();
        if step == 1 {
            let occupied = grade(
                *next
                    .swept_cells()
                    .iter()
                    .find(|&&p| p != world.player())
                    .unwrap(),
            );
            world.set_resident_presence(occupied, true);
            assert_eq!(world.drive_stretcher(true), StretcherMove::Blocked);
            world.set_resident_presence(occupied, false);
            assert_eq!(world.to_json().unwrap(), save);
        }
        match world.drive_stretcher(true) {
            StretcherMove::Moved(_) => assert_pose(&world, hospital, step, &plan),
            StretcherMove::DoorClosed(p) => {
                assert!(next.doors.contains(&p));
                assert_eq!(world.to_json().unwrap(), save);
                doors_seen.insert(p);
                break;
            }
            other => panic!("unexpected movement failure at {step}: {other:?}"),
        }
    }
    assert!(doors_seen.contains(&plan.entry) || doors_seen.contains(&plan.room_door));
    assert!(
        doors_seen
            .iter()
            .all(|&p| p == plan.entry || p == plan.room_door)
    );

    world = world.restore_json(&initial).unwrap();
    open_transfer_doors(&mut world, &plan);
    let mut tried_to_close = false;
    for (step, next) in plan.steps.iter().enumerate().skip(1) {
        assert!(prepare_operating_contact(&mut world, &next.operator_path).is_empty());
        take_if_needed(&mut world, hospital);
        let before = world.player();
        assert!(matches!(
            world.drive_stretcher(true),
            StretcherMove::Moved(_)
        ));
        assert!(walking_dist(before, world.player()) <= 1);
        assert!(next.controls.contains(&[before, world.player()]));
        assert_pose(&world, hospital, step, &plan);
        if world.stretcher_blocks_ground(plan.entry)
            && walking_dist(world.player(), plan.entry) == 1
            && !tried_to_close
        {
            assert_eq!(world.interact(plan.entry), ActionResult::DoorOccupied);
            assert!(world.door_open_at(grade(plan.entry)));
            tried_to_close = true;
        }
        if step == plan.steps.len() / 2 {
            assert!(world.release_stretcher());
            let paused = world.to_json().unwrap();
            world = Sandbox::from_json(&paused).unwrap();
            assert_eq!(world.to_json().unwrap(), paused);
            assert_eq!(world.held_stretcher(), None);
            assert_pose(&world, hospital, step, &plan);
        }
    }
    assert!(world.stretcher_pose(hospital).unwrap().finished);
    assert!(tried_to_close);
    assert_eq!(world.drive_stretcher(true), StretcherMove::EndOfRoute);
    assert_eq!(
        world.worldgen().building_id_at(world.player()),
        Some(hospital)
    );
    assert!(
        plan.steps
            .last()
            .unwrap()
            .footprint_cells()
            .contains(&plan.bedside)
    );

    for (step, link) in plan.steps.iter().enumerate().skip(1).rev() {
        take_if_needed(&mut world, hospital);
        let before = world.player();
        assert!(matches!(
            world.drive_stretcher(false),
            StretcherMove::Moved(_)
        ));
        assert!(walking_dist(before, world.player()) <= 1);
        assert!(link.controls.contains(&[world.player(), before]));
        assert_pose(&world, hospital, step - 1, &plan);
        walk(&mut world, link.operator_path.iter().copied().rev());
    }
    world.release_stretcher();
    assert_eq!(world.player(), plan.start_control);
    assert_pose(&world, hospital, 0, &plan);
    assert!(!world.to_json().unwrap().contains("stretcher_edits"));
}

#[test]
fn the_rotated_transfer_reaches_examination_and_archived_saves_omit_state() {
    let (mut world, site, plan) = fixture(13781);
    let mut edit: serde_json::Value = serde_json::from_str(&world.to_json().unwrap()).unwrap();
    edit["stretcher_edits"] = serde_json::json!([{"site":site, "step":65535, "held":false}]);
    assert!(matches!(
        world.restore_json(&edit.to_string()),
        Err(SaveError::InvalidStretcher(at)) if at == site
    ));
    let prior = Sandbox::new_region_at_version(
        13781,
        MEDICAL_EMERGENCY_COURT_REGION_GENERATOR_VERSION,
        plan.start_control,
    )
    .unwrap();
    assert!(prior.stretcher_pose(site).is_none());
    let snapshot = prior.to_json().unwrap();
    assert!(!snapshot.contains("stretcher_edits"));
    assert_eq!(
        prior.restore_json(&snapshot).unwrap().to_json().unwrap(),
        snapshot
    );
    let mut fake: serde_json::Value = serde_json::from_str(&snapshot).unwrap();
    fake["stretcher_edits"] = serde_json::json!([{"site":site, "step":1, "held":true}]);
    assert!(matches!(
        prior.restore_json(&fake.to_string()),
        Err(SaveError::InvalidStretcher(at)) if at == site
    ));
    open_transfer_doors(&mut world, &plan);
    for (step, link) in plan.steps.iter().enumerate().skip(1) {
        assert!(prepare_operating_contact(&mut world, &link.operator_path).is_empty());
        take_if_needed(&mut world, site);
        assert!(matches!(
            world.drive_stretcher(true),
            StretcherMove::Moved(_)
        ));
        assert_pose(&world, site, step, &plan);
    }
    assert!(world.stretcher_pose(site).unwrap().finished);
    let docked = world.to_json().unwrap();
    assert_eq!(
        world.restore_json(&docked).unwrap().to_json().unwrap(),
        docked
    );
}
