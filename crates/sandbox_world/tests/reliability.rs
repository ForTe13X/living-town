use sandbox_world::{
    AirportAction, BusAction, MAX_INTERACTIVE_TICKS, PlayerActivity, Sandbox, SaveError,
    TrainAction, WORLD_LIMIT, WORLD_TICK, WorldSource,
    hospital_lift::LiftAction,
    stock::{ItemKind, ItemStack, StockContainer},
};
use serde_json::{Value, json};
use std::time::Duration;
use worldgen::{
    Point, PropRole, RoomKind,
    furnishing::{
        activity::{ActivityKind, ActivityRole, activity_groups},
        domestic::DomesticRole,
    },
    regional::SiteKind,
    storeys::StoreyPosition,
};

fn move_via_save(base: &Sandbox, clean_json: &str, pos: StoreyPosition) -> Sandbox {
    let mut v: Value = serde_json::from_str(clean_json).unwrap();
    v["player"] = json!(pos.point);
    if pos.level == 0 {
        v.as_object_mut().unwrap().remove("player_level");
    } else {
        v["player_level"] = json!(pos.level);
    }
    base.restore_json(&v.to_string()).unwrap()
}

#[test]
fn corrupt_truncated_oversized_and_nan_json_saves_return_save_error_without_panic() {
    let world = Sandbox::new(42);
    let valid = world.to_json().unwrap();
    let baseline: Value = serde_json::from_str(&valid).unwrap();

    // 1. Corrupt / malformed JSON payloads.
    for bad in [
        "",
        " ",
        "{",
        "{not json",
        "null",
        "[]",
        "123",
        "\"hello\"",
        "{}",
        r#"{"schema_version":1}"#,
        r#"{"schema_version":1,"generator_version":1,"seed":42,"player":{"x":0,"y":0},"opened_doors":[],"emptied_caches":[],"relay_active":false,"unknown_extra":1}"#,
    ] {
        assert!(
            matches!(Sandbox::from_json(bad), Err(SaveError::Json(_))),
            "expected Err(SaveError::Json) for {bad:?}"
        );
        assert!(
            matches!(world.restore_json(bad), Err(SaveError::Json(_))),
            "expected restore_json Err(SaveError::Json) for {bad:?}"
        );
    }

    // 2. Truncated prefixes along valid UTF-8 boundaries.
    let mut cuts = vec![1, 2, 8, 32, valid.len() / 4, valid.len() / 2];
    if valid.len() >= 2 {
        cuts.push(valid.len() - 1);
        cuts.push(valid.len() - 2);
    }
    for cut in cuts {
        if cut < valid.len() && valid.is_char_boundary(cut) {
            let truncated = &valid[..cut];
            assert!(
                matches!(Sandbox::from_json(truncated), Err(SaveError::Json(_))),
                "truncated save at {cut} bytes should return Err(SaveError::Json)"
            );
            assert!(
                matches!(world.restore_json(truncated), Err(SaveError::Json(_))),
                "restore_json on truncated save at {cut} bytes should return Err(SaveError::Json)"
            );
        }
    }

    // 3. Oversized JSON saves (large whitespace / giant unknown field / huge invalid arrays).
    let oversized_whitespace = format!("{}{}", " ".repeat(8 * 1024 * 1024), "{bad");
    assert!(matches!(
        world.restore_json(&oversized_whitespace),
        Err(SaveError::Json(_))
    ));
    let mut huge_unknown = baseline.clone();
    huge_unknown["padding"] = json!("x".repeat(4 * 1024 * 1024));
    assert!(matches!(
        world.restore_json(&huge_unknown.to_string()),
        Err(SaveError::Json(_))
    ));
    let mut huge_doors = baseline.clone();
    huge_doors["opened_doors"] = json!(vec![Point::new(0, 0); 10_000]);
    assert!(world.restore_json(&huge_doors.to_string()).is_err());

    // 4. NaN / Infinity / -Infinity tokens in JSON.
    for token in ["NaN", "Infinity", "-Infinity"] {
        let with_player_nan = valid.replace("\"x\":", &format!("\"bad\": {token}, \"x\":"));
        assert!(matches!(
            Sandbox::from_json(&with_player_nan),
            Err(SaveError::Json(_))
        ));
        let mut with_coord_token = valid.clone();
        if let Some(idx) = with_coord_token.find("\"seed\":") {
            let tail = &with_coord_token[idx..];
            if let Some(comma) = tail.find(',') {
                with_coord_token.replace_range(idx..idx + comma, &format!("\"seed\": {token}"));
            }
        }
        assert!(matches!(
            world.restore_json(&with_coord_token),
            Err(SaveError::Json(_))
        ));
    }

    // 5. Unsupported schema and generator versions.
    for schema in [0, 2, u32::MAX] {
        let mut v = baseline.clone();
        v["schema_version"] = json!(schema);
        assert!(matches!(
            world.restore_json(&v.to_string()),
            Err(SaveError::UnsupportedSchema(s)) if s == schema
        ));
    }
    for gen_ver in [0, u32::MAX] {
        let mut v = baseline.clone();
        v["generator_version"] = json!(gen_ver);
        assert!(matches!(
            world.restore_json(&v.to_string()),
            Err(SaveError::UnsupportedGenerator(g)) if g == gen_ver
        ));
    }
}

#[test]
fn conflicting_multi_occupation_json_loads_return_save_error() {
    let base = Sandbox::new_region(42).expect("seed 42 region");
    let clean = base.to_json().unwrap();
    let WorldSource::Region(region) = base.worldgen() else {
        unreachable!();
    };

    let mut checkpoints: Vec<(&str, String)> = Vec::new();

    // 1. bed_rest (rest_on_bed)
    let (bed_stand, bed_point) = region
        .find_site(region.spawn(), SiteKind::Home, 512, |b| {
            b.domestic_rooms(1)
                .iter()
                .flat_map(|r| &r.fixtures)
                .find(|f| f.role == DomesticRole::Bed && f.footprint == [f.point])
                .and_then(|f| {
                    Some((
                        StoreyPosition {
                            point: *f.working.first()?,
                            level: 1,
                        },
                        f.point,
                    ))
                })
        })
        .expect("domestic bed");
    let mut w = move_via_save(&base, &clean, bed_stand);
    assert!(w.rest_on_bed(bed_point));
    assert!(matches!(w.activity(), PlayerActivity::BedRest(_)));
    checkpoints.push(("bed_rest", w.to_json().unwrap()));

    // 2. home_activity
    let home_id = Point::new(63027, -212303);
    let home = region
        .buildings_in_chunk(home_id.chunk())
        .into_iter()
        .find(|b| b.id == home_id)
        .expect("known study home on seed 42");
    let (approach, chair) = activity_groups(&home, 1)
        .find_map(|g| {
            (g.kind == ActivityKind::Study).then(|| {
                g.fixtures
                    .iter()
                    .find(|f| f.role == ActivityRole::DeskChair)
                    .map(|f| {
                        (
                            StoreyPosition {
                                point: f.approach,
                                level: 1,
                            },
                            StoreyPosition {
                                point: f.point,
                                level: 1,
                            },
                        )
                    })
            })?
        })
        .expect("study desk chair");
    let mut w = move_via_save(&base, &clean, approach);
    let _ = w.use_home_activity(chair, None);
    assert!(matches!(w.activity(), PlayerActivity::HomeActivity(_)));
    checkpoints.push(("home_activity", w.to_json().unwrap()));

    // 3. stretcher_edits (held_stretcher)
    let campus = &region.medical_campuses()[0];
    let transfer = campus
        .emergency
        .as_ref()
        .unwrap()
        .transfer
        .as_ref()
        .unwrap();
    let mut w = move_via_save(
        &base,
        &clean,
        StoreyPosition {
            point: transfer.start_control,
            level: 0,
        },
    );
    assert!(w.take_stretcher(campus.entrance));
    assert_eq!(
        w.activity(),
        PlayerActivity::CarryingStretcher(campus.entrance)
    );
    checkpoints.push(("stretcher_edits", w.to_json().unwrap()));

    // 4. hospital_lifts
    let (hospital, landing) = region
        .medical_campuses()
        .iter()
        .find_map(|c| {
            let lift = region.hospital_lift(c.entrance)?;
            Some((c.entrance, lift.landing(0)?.landing))
        })
        .expect("hospital lift");
    let mut w = move_via_save(
        &base,
        &clean,
        StoreyPosition {
            point: landing,
            level: 0,
        },
    );
    assert!(w.operate_hospital_lift(LiftAction::Call));
    w.advance_time(WORLD_TICK);
    assert!(w.operate_hospital_lift(LiftAction::Board));
    assert_eq!(w.activity(), PlayerActivity::HospitalLift(hospital));
    checkpoints.push(("hospital_lifts", w.to_json().unwrap()));

    // 5. subway_lifts
    let station = region.subway_stations().next().expect("subway station");
    let mut w = move_via_save(&base, &clean, station.lift.stop(0).unwrap().landing);
    assert!(w.operate_subway_lift(LiftAction::Call));
    w.advance_time(WORLD_TICK);
    assert!(w.operate_subway_lift(LiftAction::Board));
    assert_eq!(w.activity(), PlayerActivity::SubwayLift(station.id));
    checkpoints.push(("subway_lifts", w.to_json().unwrap()));

    // 6. escalator_ride
    let layout = region
        .find_site(region.spawn(), SiteKind::Hotel, 4096, |b| {
            region.hotel_building_at(b.id)?.escalator()
        })
        .expect("hotel escalator");
    let mut w = move_via_save(&base, &clean, layout.lower);
    assert!(w.board_hotel_escalator());
    assert!(matches!(w.activity(), PlayerActivity::Escalator(_)));
    checkpoints.push(("escalator_ride", w.to_json().unwrap()));

    // 7. transit (bus)
    let bus = region.bus_loops().next().expect("bus loop");
    let mut w = move_via_save(
        &base,
        &clean,
        StoreyPosition {
            point: bus.stops[0].boarding,
            level: 0,
        },
    );
    assert_eq!(w.board_bus(bus.id), BusAction::Boarded);
    checkpoints.push(("transit", w.to_json().unwrap()));

    // 8. train_ride
    let line = region.subway_rail_lines().next().expect("rail line");
    let contact = region.subway_rail_stop(line.stops[0].station).unwrap();
    let mut w = move_via_save(&base, &clean, contact.boarding);
    assert_eq!(w.board_train(line.id), TrainAction::Boarded);
    checkpoints.push(("train_ride", w.to_json().unwrap()));

    // 9. airport_link
    let link = region.airport_links().next().expect("airport link");
    let mut w = move_via_save(
        &base,
        &clean,
        StoreyPosition {
            point: link.stops[0].boarding,
            level: 0,
        },
    );
    assert_eq!(w.board_airport_link(link.id), BusAction::Boarded);
    checkpoints.push(("airport_link", w.to_json().unwrap()));

    // 10. airport_coach
    let coach = region
        .airport_coach_circuits()
        .find(|c| c.town_traffic_mm == [0, 0] || c.town_refuge_stops.contains(&true))
        .expect("airport coach");
    let mut w = move_via_save(
        &base,
        &clean,
        StoreyPosition {
            point: coach.stops[1].boarding,
            level: 0,
        },
    );
    assert_eq!(w.board_airport_coach(coach.airport), BusAction::Boarded);
    checkpoints.push(("airport_coach", w.to_json().unwrap()));

    // 11. airport_trip (Flying)
    let terminal = &region.airports()[0];
    let mut w = move_via_save(
        &base,
        &clean,
        StoreyPosition {
            point: terminal.check_in.stand,
            level: 0,
        },
    );
    assert_eq!(w.airport_check_in(), AirportAction::CheckedIn);
    let checked_in_json = w.to_json().unwrap();
    let mut w = move_via_save(
        &base,
        &checked_in_json,
        StoreyPosition {
            point: terminal.gate.stand,
            level: 0,
        },
    );
    assert_eq!(w.board_airport_flight(), AirportAction::Boarded);
    assert_eq!(w.activity(), PlayerActivity::Flying);
    checkpoints.push(("airport_trip", w.to_json().unwrap()));

    // Verify every pair of conflicting occupations is rejected with Err(SaveError).
    for i in 0..checkpoints.len() {
        for j in (i + 1)..checkpoints.len() {
            let (key_a, json_a) = &checkpoints[i];
            let (key_b, json_b) = &checkpoints[j];
            let mut merged: Value = serde_json::from_str(json_a).unwrap();
            let val_b: Value = serde_json::from_str(json_b).unwrap();
            merged[key_b] = val_b[key_b].clone();
            assert!(
                base.restore_json(&merged.to_string()).is_err(),
                "conflicting multi-occupation ({key_a} + {key_b}) must return Err(SaveError)"
            );
        }
    }

    // Explicitly verify CheckedIn custody allows riding airport_link across save/load.
    let link_val: Value = serde_json::from_str(&checkpoints[8].1).unwrap();
    let mut checked_in_and_link: Value = serde_json::from_str(&checked_in_json).unwrap();
    checked_in_and_link["player"] = link_val["player"].clone();
    checked_in_and_link["airport_link"] = link_val["airport_link"].clone();
    let valid_combo = base.restore_json(&checked_in_and_link.to_string()).unwrap();
    assert!(matches!(
        valid_combo.activity(),
        PlayerActivity::AirportLink(_)
    ));
    assert!(valid_combo.airport_trip().is_some());
}

#[test]
fn huge_durations_in_advance_time_and_budgeted_are_bounded_and_preserve_state() {
    let mut world = Sandbox::new(42);
    assert_eq!(world.advance_time_budgeted(Duration::ZERO, 4), 0);
    assert_eq!(world.inhabitant_tick(), 0);

    assert_eq!(
        world.advance_time_budgeted(Duration::MAX, 0),
        0,
        "zero tick budget must execute zero ticks"
    );
    assert_eq!(world.inhabitant_tick(), 0);

    let budgeted = world.advance_time_budgeted(Duration::from_secs(86_400), MAX_INTERACTIVE_TICKS);
    assert_eq!(budgeted, MAX_INTERACTIVE_TICKS);
    assert_eq!(world.inhabitant_tick(), MAX_INTERACTIVE_TICKS);

    let before_day = world.inhabitant_tick();
    world.advance_time(Duration::from_secs(86_400));
    let after_day = world.inhabitant_tick();
    assert!(after_day > before_day);
    assert!(after_day - before_day <= 4_096);

    let before_max = after_day;
    world.advance_time(Duration::MAX);
    let after_max = world.inhabitant_tick();
    assert!(after_max > before_max);
    assert!(after_max - before_max <= 4_096);
    assert!(world.tick_fraction().is_finite());
    assert!((0.0..1.0).contains(&world.tick_fraction()));

    let saved = world.to_json().unwrap();
    let restored = Sandbox::from_json(&saved).unwrap();
    assert_eq!(restored.inhabitant_tick(), after_max);
    assert_eq!(restored.to_json().unwrap(), saved);
}

#[test]
fn out_of_bounds_coordinates_and_extreme_stock_deltas_do_not_overflow_or_panic() {
    let mut world = Sandbox::new(42);
    let clean = world.to_json().unwrap();

    // Out-of-bounds player / door / cache edits rejected with Err(SaveError::OutOfBounds).
    for bad_point in [
        Point::new(WORLD_LIMIT + 1, 0),
        Point::new(-WORLD_LIMIT - 1, 0),
        Point::new(0, WORLD_LIMIT + 1),
        Point::new(0, -WORLD_LIMIT - 1),
        Point::new(i32::MAX, i32::MIN),
    ] {
        let mut oob_player: Value = serde_json::from_str(&clean).unwrap();
        oob_player["player"] = json!(bad_point);
        assert!(matches!(
            world.restore_json(&oob_player.to_string()),
            Err(SaveError::OutOfBounds(p)) if p == bad_point
        ));

        let mut oob_door: Value = serde_json::from_str(&clean).unwrap();
        oob_door["opened_doors"] = json!([bad_point]);
        assert!(matches!(
            world.restore_json(&oob_door.to_string()),
            Err(SaveError::OutOfBounds(p)) if p == bad_point
        ));

        let mut oob_cache: Value = serde_json::from_str(&clean).unwrap();
        oob_cache["emptied_caches"] = json!([bad_point]);
        assert!(matches!(
            world.restore_json(&oob_cache.to_string()),
            Err(SaveError::OutOfBounds(p)) if p == bad_point
        ));

        assert!(!world.is_walkable(bad_point));
        assert!(!world.can_step_between(world.player(), bad_point));
        assert_eq!(
            world.interact(bad_point),
            sandbox_world::ActionResult::OutOfReach
        );
    }

    // Non-cardinal or extreme step deltas leave player in place without panic.
    let origin = world.player();
    assert!(!world.step(i32::MAX, 0));
    assert!(!world.step(i32::MIN, i32::MIN));
    assert!(!world.step(2, 0));
    assert_eq!(world.player(), origin);

    // StockContainer stack sums exceeding u16::MAX must not overflow in has_space().
    let huge_container = StockContainer {
        at: StoreyPosition {
            point: Point::new(0, 0),
            level: 0,
        },
        room: RoomKind::Storage,
        role: PropRole::Shelf,
        facing: 0,
        stacks: vec![
            ItemStack {
                item: ItemKind::Bread,
                quantity: u16::MAX,
            },
            ItemStack {
                item: ItemKind::Apple,
                quantity: u16::MAX,
            },
            ItemStack {
                item: ItemKind::Beans,
                quantity: 1,
            },
        ],
        display_capacity: Some(24),
        weight_limit: None,
        wall_mounted: false,
    };
    assert!(!huge_container.has_space());
    assert_eq!(huge_container.capacity(), 24);

    // Extreme stock change deltas in JSON saves must be rejected cleanly with Err(SaveError).
    let outpost = world.first_outpost();
    for extreme_delta in [i16::MAX, i16::MIN, 10_000, -10_000] {
        let mut v: Value = serde_json::from_str(&clean).unwrap();
        v["stock"] = json!({
            "recipe": "departments",
            "changes": [{
                "building": outpost,
                "at": { "point": outpost, "level": 0 },
                "quantities": { "bread": extreme_delta }
            }],
            "meals": 0
        });
        assert!(
            matches!(
                world.restore_json(&v.to_string()),
                Err(SaveError::InvalidStock)
            ),
            "extreme stock delta {extreme_delta} must return Err(SaveError::InvalidStock)"
        );
    }

    // Invalid weather season_day or unknown weather override in JSON saves must return Err(SaveError).
    for bad_day in [365u16, 999, u16::MAX] {
        let mut v: Value = serde_json::from_str(&clean).unwrap();
        v["weather"] = json!({ "season_day": bad_day });
        assert!(matches!(
            world.restore_json(&v.to_string()),
            Err(SaveError::InvalidWeather)
        ));
    }
    let mut bad_kind: Value = serde_json::from_str(&clean).unwrap();
    bad_kind["weather"] = json!({ "season_day": 10, "override_kind": "hurricane" });
    assert!(matches!(
        world.restore_json(&bad_kind.to_string()),
        Err(SaveError::Json(_))
    ));
}
