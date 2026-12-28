//! Exercise both Bevy systems with a simulation clock. Rendering,
//! rebases, streaming and camera coverage are checked by native captures.
use super::*;
use bevy::{app::ScheduleRunnerPlugin, ecs::system::RunSystemOnce};
use std::time::Duration;

fn run_trip(seed: u64, version: u32, odyssey: bool) {
    let mut world = Sandbox::new_region_with_features(
        seed,
        version,
        worldgen::regional::WorldFeatures::for_version(version),
    )
    .expect("regional itinerary world");
    world.ensure_player_agent();
    world.set_clock_minute_of_day(8 * 60 + 30);
    if odyssey {
        world.populate_regional_living_world(64);
    }
    let plan = if odyssey {
        plan_odyssey_tour(&mut world, false)
    } else {
        plan_expedition_tour(&mut world, false)
    }
    .expect("reachable trip");
    assert!(world.is_walkable(world.player()));
    assert_ne!(world.player(), plan.car_curb_pt);
    assert_ne!(world.player(), plan.boarding_point);
    let estimated = plan.drive_route.total_distance_m
        + plan
            .mid_stop
            .as_ref()
            .map_or(0, |m| m.leg2_route.total_distance_m);
    let range = if odyssey {
        5_000..=10_000
    } else {
        2_000..=5_000
    };
    assert!(range.contains(&estimated));
    assert!(world.curb_serves(
        plan.arrival_curb_pt,
        VehicleKind::Car,
        plan.entrance_goal_pt
    ));
    let mut exp = Expedition::test_instance(world);
    let label = if odyssey { "odyssey" } else { "expedition" };
    let dir = std::env::temp_dir().join(format!(
        "sl-bevy-{label}-{version}-{seed}-{}",
        std::process::id()
    ));
    exp.capture_dir = dir.clone();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins.set(ScheduleRunnerPlugin::run_once()));
    app.insert_resource(exp)
        .insert_resource(ExpeditionTourState::new(plan, 335.0))
        .init_resource::<HorizonNavState>()
        .init_resource::<StreamTelemetry>()
        .init_resource::<ExplorerLocomotion>()
        .init_resource::<CameraTrauma>()
        .init_resource::<ButtonInput<KeyCode>>();
    let mut previous = None;
    let mut event_log = Vec::new();
    for _ in 0..36_000 {
        let ecs = app.world_mut();
        ecs.resource_mut::<Time>()
            .advance_by(Duration::from_millis(50));
        ecs.resource_mut::<Time<Real>>()
            .advance_by(Duration::from_millis(120));
        ecs.run_system_once(advance).expect("advance tour");
        ecs.run_system_once(crate::move_explorer)
            .expect("move explorer");
        let st = ecs.resource::<ExpeditionTourState>();
        let e = ecs.resource::<Expedition>();
        let phase = (st.phase, st.mid_stop_stage);
        if previous != Some(phase) {
            event_log.push(format!(
                "{:.1} {:?} {:?} {}",
                st.elapsed_secs,
                phase,
                e.world.player(),
                e.status
            ));
            previous = Some(phase);
        }
        if st.report_written {
            break;
        }
    }
    let st = app.world().resource::<ExpeditionTourState>();
    let e = app.world().resource::<Expedition>();
    eprintln!(
        "{label} {seed}  {}\n{}\n{}",
        st.stop_reason,
        event_log.join("\n"),
        st.report_json(e)
    );
    assert!(st.report_written);
    let report: serde_json::Value = serde_json::from_slice(
        &fs::read(dir.join("expedition-tour-report.json")).expect("read trip report"),
    )
    .expect("parse trip report");
    assert!(
        st.arrived && st.reached_goal_curb,
        "{} via {:?}",
        st.stop_reason,
        event_log
    );
    assert_eq!(e.world.player(), st.plan.entrance_goal_pt);
    assert!(e.world.driving_vehicle().is_none());
    assert_eq!(report["remaining_distance_m"], 0);
    assert_eq!(st.legs.len(), if odyssey { 2 } else { 1 });
    assert!(
        st.legs
            .iter()
            .all(|leg| leg.arrived_curb && leg.distance_m > 0)
    );
    assert_eq!(
        estimated,
        st.legs.iter().map(|leg| leg.distance_m).sum::<u32>()
    );
    if odyssey {
        assert!(
            report["mid_stop_receipt"]["cost_cents"]
                .as_i64()
                .is_some_and(|x| x > 0)
        );
        let mid = st
            .plan
            .mid_stop
            .as_ref()
            .expect("planned intermediate stop");
        assert_eq!(
            st.mid_stop_parked_curb.expect("parked at the stop").0,
            mid.curb_pt
        );
        assert!(st.mid_stop_indoor_verified);
        assert!(st.mid_stop_fixture_action.is_some());
        assert_eq!(
            report["mid_stop_receipt"]["player_point"],
            json!(mid.interior_target_pt)
        );
        assert_eq!(
            report["mid_stop_receipt"]["at"]["point"],
            json!(mid.interior_target_pt)
        );
        assert_eq!(report["mid_stop_receipt"]["address"], json!(mid.door_pt));
        assert_eq!(
            report["mid_stop_receipt"]["building_id"],
            json!(mid.building_id)
        );
        assert_eq!(st.reboarded_vehicle, Some(st.plan.car_vehicle_id));
    }
    fs::remove_file(dir.join("expedition-tour-report.json")).expect("remove completed trip report");
    fs::remove_dir(dir).expect("remove empty test directory");
}

#[test]
fn an_odyssey_buys_a_real_service_and_reboards_the_same_vehicle() {
    for seed in [42, 573_114, 99_173] {
        run_trip(seed, 400, true);
    }
}

#[test]
fn arrival_finishes_on_the_entrance_after_both_walks() {
    run_trip(42, 400, false);
}

#[test]
fn district_road_trip_uses_a_generated_retail_counter() {
    run_trip(42, 300, true);
}
