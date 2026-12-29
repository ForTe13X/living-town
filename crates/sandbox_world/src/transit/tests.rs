use super::*;
use crate::{ActionResult, SaveError, WORLD_TICK};
use std::time::Duration;
use worldgen::regional::BusStopKind;

fn ticks(ticks: u64) -> Duration {
    WORLD_TICK * u32::try_from(ticks).unwrap()
}

fn setup(seed: u64) -> (Sandbox, Point, [Point; 2]) {
    fn witness(world: &RegionalWorld) -> Option<&BusLoop> {
        world
            .bus_loops()
            .find(|line| line.stops[1].kind == BusStopKind::Fieldhouse)
            .or_else(|| world.bus_loops().next())
    }
    let world = Sandbox::new_region_at(seed, |world| {
        witness(world).map(|line| line.stops[0].boarding)
    })
    .expect("ordinary region supplies a fitted bus");
    let line = witness(region(world.worldgen()).unwrap()).unwrap();
    let id = line.id;
    let contacts = std::array::from_fn(|stop| line.stops[stop].boarding);
    (world, id, contacts)
}

#[test]
fn two_ordinary_loops_keep_a_player_and_commuter_through_a_midride_save() {
    for seed in [42, 731] {
        let (mut world, line, contacts) = setup(seed);
        let clean = world.to_json().unwrap();
        assert!(!clean.contains("\"transit\""));
        assert_eq!(world.bus_arrival_ticks(line, 0), Some(0));
        {
            let fit = region(world.worldgen()).unwrap().bus_loop(line).unwrap();
            for stop in &fit.stops {
                super::commuter::assert_signed_walk(Circuit::new(fit), stop);
            }
        }
        let origin = world.bus_pose(line).unwrap();
        let mut closing = world.restore_json(&clean).unwrap();
        closing.advance_time(ticks(DWELL_TICKS - 2) + WORLD_TICK / 2);
        let closing_pose = closing.bus_pose(line).unwrap();
        assert_eq!(closing_pose.position, origin.position);
        assert_eq!(closing_pose.berth, None);
        assert_eq!(closing_pose.door_stop, Some(0));
        assert_eq!(closing_pose.door_fraction, 0.5);
        assert_eq!(closing.board_bus(line), BusAction::DoorsClosed);
        assert_eq!(world.board_bus(line), BusAction::Boarded);
        assert_eq!(world.board_bus(line), BusAction::AlreadyRiding);
        assert_eq!(world.bus_boarded_stop(), Some(0));
        assert!(!world.can_alight_bus());
        assert_eq!(world.alight_bus(), BusAction::DoorsClosed);
        assert!(!world.step(1, 0));
        assert!(!world.use_stairs(true));
        assert_eq!(world.interact(world.player()), ActionResult::OutOfReach);

        let total = world.bus_arrival_ticks(line, 1).unwrap();
        let halfway = (total + DWELL_TICKS) / 2;
        world.advance_time(ticks(halfway) + WORLD_TICK / 3);
        let pose = world.bus_pose(line).unwrap();
        let commuter = world.bus_commuter(line).unwrap();
        assert_eq!(pose.berth, None);
        assert_eq!(pose.passengers, 2);
        assert_eq!(commuter.activity, BusCommuterActivity::Aboard);
        assert_eq!(world.player(), pose.anchor);
        let save = world.to_json().unwrap();
        let mut loaded = if seed == 42 {
            Sandbox::from_json(&save).unwrap()
        } else {
            world.restore_json(&save).unwrap()
        };
        assert_eq!(loaded.to_json().unwrap(), save);
        assert_eq!(loaded.bus_pose(line), Some(pose));
        assert_eq!(loaded.bus_commuter(line), Some(commuter));
        let mut forged: serde_json::Value = serde_json::from_str(&save).unwrap();
        forged["player"] = serde_json::to_value(contacts[0]).unwrap();
        assert!(matches!(
            loaded.restore_json(&forged.to_string()),
            Err(SaveError::InvalidBusService(_))
        ));

        for _ in halfway..total {
            loaded.advance_time(WORLD_TICK);
        }
        world.advance_time(ticks(total - halfway));
        assert_eq!(world.to_json().unwrap(), loaded.to_json().unwrap());
        let arrival = loaded.bus_pose(line).unwrap();
        assert_eq!(arrival.berth, Some(1));
        assert_eq!(arrival.door_fraction, 1.0);
        let mut opening = world.restore_json(&clean).unwrap();
        opening.advance_time(ticks(total - 1) + WORLD_TICK / 2);
        let opening_pose = opening.bus_pose(line).unwrap();
        assert_eq!(opening_pose.position, arrival.position);
        assert_eq!(opening_pose.berth, None);
        assert_eq!(opening_pose.door_stop, Some(1));
        assert_eq!(opening_pose.door_fraction, 0.5);
        let boarding = StoreyPosition {
            point: contacts[1],
            level: 0,
        };
        loaded.set_resident_presence(boarding, true);
        assert!(!loaded.can_alight_bus());
        assert_eq!(loaded.alight_bus(), BusAction::PlatformOccupied);
        loaded.set_resident_presence(boarding, false);
        assert!(loaded.can_alight_bus());
        assert_eq!(loaded.alight_bus(), BusAction::Alighted);
        assert_eq!(loaded.player(), contacts[1]);
        assert!(loaded.riding_bus().is_none());
        let after_alight = loaded.to_json().unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&after_alight).unwrap();
        assert!(
            parsed
                .get("transit")
                .and_then(|transit| transit.get("rider"))
                .is_none(),
            "rider must be omitted once alighted"
        );
        if region(loaded.worldgen())
            .is_some_and(|region| region.airport_coach_circuits().next().is_none())
        {
            assert!(!after_alight.contains("\"transit\""));
        }
        assert_eq!(
            loaded
                .restore_json(&after_alight)
                .unwrap()
                .to_json()
                .unwrap(),
            after_alight
        );

        loaded.advance_time(ticks(DWELL_TICKS));
        assert_eq!(loaded.board_bus(line), BusAction::DoorsClosed);
        let traveller = loaded.bus_commuter(line).unwrap();
        assert_eq!(traveller.id, commuter.id);
        assert!(matches!(
            traveller.activity,
            BusCommuterActivity::Walking | BusCommuterActivity::Visiting
        ));
    }
}

#[test]
fn only_an_arriving_or_departing_footprint_needs_a_yield_decision() {
    // Cover stationary, arriving, departing and clear tiles without
    // needing another generated region. Exercise both yielding outcomes.
    for origin in [false, true] {
        for destination in [false, true] {
            for progress in [0.0, 0.125, 0.75] {
                let covers = |at: f32| if at == 0.0 { origin } else { destination };
                for held in [false, true] {
                    let mut queried = false;
                    let blocked = vehicle_blocks(progress, covers, || {
                        queried = true;
                        held
                    });
                    assert_eq!(blocked, covers(if held { 0. } else { progress }));
                    assert_eq!(queried, progress != 0. && origin != destination);
                }
            }
        }
    }
}

#[test]
fn an_occupied_swept_cell_holds_the_bus_across_chunks_of_elapsed_time_and_restores() {
    let (mut world, id, contacts) = setup(42);
    let source = world.generator.clone();
    let region = region(&source).unwrap();
    let line = region.bus_loop(id).unwrap();
    let run = Circuit::new(line);
    for phase in 0..run.cycle {
        let here = run.index(phase);
        let next = run.index(phase + 1);
        assert!(next == here || next == (here + 1) % line.lane.len());
    }
    let road_cells: std::collections::BTreeSet<_> = region
        .urban_districts()
        .iter()
        .flat_map(|district| district.crossings())
        .flat_map(|crossing| crossing.road_cells())
        .collect();
    let (when, crossing) = (0..run.cycle / METRES_PER_TICK)
        .find_map(|tick| {
            let phase = world.transit.phase(run, tick);
            (phase..phase + METRES_PER_TICK)
                .flat_map(|subphase| line.road_footprint(run.index(subphase)))
                .copied()
                .find(|point| {
                    road_cells.contains(point)
                        && run.yields_to(phase, *point)
                        && !run.covers(phase, 0.0, *point)
                })
                .map(|point| (tick, point))
        })
        .expect("swept signed public crossing");
    world.advance_time(ticks(when));
    assert!(world.restore_position(StoreyPosition {
        point: crossing,
        level: 0
    }));
    let held = world.bus_pose(id).unwrap();
    assert!(held.yielding);
    let initial = world.to_json().unwrap();
    let mut incremental = world.restore_json(&initial).unwrap();
    world.advance_time(ticks(7));
    for _ in 0..7 {
        incremental.advance_time(WORLD_TICK);
    }
    assert_eq!(world.bus_pose(id), Some(held));
    let saved_hold = world.to_json().unwrap();
    assert_eq!(saved_hold, incremental.to_json().unwrap());
    let mut loaded = world.restore_json(&saved_hold).unwrap();
    assert_eq!(loaded.bus_pose(id), Some(held));

    for world in [&mut world, &mut loaded] {
        assert!(world.restore_position(StoreyPosition {
            point: contacts[0],
            level: 0
        }));
        world.advance_time(WORLD_TICK);
        assert_ne!(world.bus_pose(id).unwrap().anchor, held.anchor);
    }
    assert_eq!(world.to_json().unwrap(), loaded.to_json().unwrap());
}

#[test]
fn archived_fieldhouse_saves_do_not_gain_transit_state() {
    let world = Sandbox::new_region_version(42, BUS_REGION_GENERATOR_VERSION - 1).unwrap();
    assert!(
        region(world.worldgen())
            .unwrap()
            .bus_loops()
            .next()
            .is_none()
    );
    let archived = world.to_json().unwrap();
    assert!(!archived.contains("\"transit\""));
    assert_eq!(
        world.restore_json(&archived).unwrap().to_json().unwrap(),
        archived
    );
}
