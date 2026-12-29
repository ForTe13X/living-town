use super::*;
use crate::agents::AgentKinematic;

#[test]
fn generated_door_approaches_stay_clear_for_town_and_grid_residents() {
    for seed in [42, 573114, 99173] {
        for version in [300, V3] {
            let w = Sandbox::new_region_version(seed, version).expect("region");
            let r = region(&w);
            let mut approaches = Vec::new();
            if version == V3 {
                approaches.extend(
                    r.non_grid_towns()
                        .iter()
                        .flat_map(|t| &t.buildings)
                        .filter(|b| b.storeys > 1)
                        .map(|b| b.approach_world)
                        .take(50),
                );
            } else {
                r.visit_neighborhood_buildings(w.player(), None, |_, b| {
                    if b.storeys > 1 {
                        for (dx, dy, _) in crate::nav::DIRS {
                            let p = Point::new(b.door.x + dx, b.door.y + dy);
                            if w.effective_building_id_at(p).is_none() && w.is_walkable(p) {
                                approaches.push(p);
                            }
                        }
                    }
                    approaches.len() < 50
                });
            }
            assert!(approaches.len() >= 25);
            for &at in &approaches {
                for kind in [VehicleKind::Bicycle, VehicleKind::Car, VehicleKind::Rv] {
                    let body = OrientedBox {
                        center: [at.x as f64, at.y as f64],
                        half_extents: kind.road_half_extents(),
                        angle_rad: 0.,
                    };
                    assert!(
                        r.obstructs_entrance(body, None),
                        "{seed} {version} {at:?} {kind:?}"
                    );
                    assert!(w.parking_exit(at, kind, 1, false).is_none());
                    for (dx, dy, _) in crate::nav::DIRS {
                        let from = Point::new(at.x + dx, at.y + dy);
                        assert!(
                            w.commute_step_cost(from, at, kind).is_none(),
                            "{seed} {version} {from:?} -> {at:?} {kind:?}"
                        );
                    }
                }
            }
            eprintln!(
                "seed {seed} v{version} {} protected approaches",
                approaches.len()
            );
        }
    }
}

#[test]
fn parking_a_bicycle_on_the_only_approach_keeps_driver_and_ledger_together() {
    let mut w = Sandbox::new_region_version(42, 300).unwrap();
    w.ensure_player_agent();
    let mut chosen = None;
    let kind = VehicleKind::Bicycle;
    region(&w).visit_neighborhood_buildings(w.player(), None, |_, b| {
        if b.storeys < 2 {
            return true;
        }
        for (dx, dy, _) in crate::nav::DIRS {
            let p = Point::new(b.door.x + dx, b.door.y + dy);
            if w.effective_building_id_at(p).is_some() || !w.is_walkable(p) {
                continue;
            }
            let open = |d| Point::new(p.x + d * dx, p.y + d * dy);
            let (a, park) = (open(1), open(2));
            let Some(facing) = worldgen::geom::facing_between(p, a) else {
                continue;
            };
            if w.can_drive_vehicle_kind_between(p, a, kind)
                && w.can_drive_vehicle_kind_between(a, park, kind)
                && let Some(exit) = w.parking_exit(park, kind, facing, true)
            {
                chosen = Some((p, park, exit, dx, dy, facing));
                return false;
            }
        }
        true
    });
    let (p, park, exit, dx, dy, facing) = chosen.expect("multistorey approach and open verge");
    let rider = w
        .agents
        .spawn(
            AgentKinematic {
                pos_x: exit.x,
                pos_y: exit.y,
                ..Default::default()
            },
            Default::default(),
        )
        .unwrap();
    let bay = w.parking.register_bay(park, facing, kind);
    let bike = w
        .parking
        .spawn_vehicle_with_facing(kind, None, Some(bay), park, facing);
    assert!(w.board_vehicle_for(rider, bike));
    let approach = Point::new(park.x - dx, park.y - dy);
    assert!(w.commute_step_cost(approach, p, kind).is_none());
    for _ in 0..2 {
        assert!(w.drive_vehicle_step_for(rider, -dx, -dy).moved());
    }
    assert_eq!(w.agent_position(rider).point, p);
    assert!(!w.alight_vehicle_for(rider, None));
    assert!(!w.alight_vehicle_for(rider, Some(bay)));
    assert_eq!(w.driving_vehicle_for(rider), Some(bike));
    assert_eq!(w.parking.vehicles[&bike].parked_at, p);
    assert!(w.parking.vehicle_at(p).is_none());
    for _ in 0..2 {
        assert!(w.drive_vehicle_step_for(rider, dx, dy).moved());
    }
    assert!(w.alight_vehicle_for(rider, Some(bay)));
    assert_eq!(w.agent_position(rider).point, exit);
    assert_eq!(w.parking.vehicle_at(park).unwrap().id, bike);
    assert!(w.is_walkable(p));
}

#[test]
fn a_busy_door_redirects_the_driver_without_crossing_the_queue() {
    use worldgen::storeys::StoreyPosition;
    let mut cases = 0;
    let mut intermediate = 0;
    for (seed, version) in [(42, 300), (99173, V3), (573114, 300)] {
        for kind in [VehicleKind::Bicycle, VehicleKind::Car, VehicleKind::Rv] {
            let mut w = Sandbox::new_region_version(seed, version).expect("region");
            w.ensure_player_agent();
            let home = w.player();
            let mut pair = None;
            'survey: for d in 3..=52 {
                for step in -d..=d {
                    for (dx, dy) in [(d, step), (step, d), (-d, step), (step, -d)] {
                        let at = Point::new(home.x + dx, home.y + dy);
                        if !w.is_motor_drivable_surface_for_route(at, kind) {
                            continue;
                        }
                        for facing in [0, 1] {
                            let Some(first) = w.parking_exit(at, kind, facing, true) else {
                                continue;
                            };
                            let ground = StoreyPosition {
                                point: first,
                                level: 0,
                            };
                            w.set_resident_presence(ground, true);
                            let alternative = w.parking_exit(at, kind, facing, true);
                            w.set_resident_presence(ground, false);
                            if let Some(other) = alternative {
                                pair = Some((at, facing, first, other));
                                break 'survey;
                            }
                        }
                    }
                }
            }
            let Some((at, facing, first, other)) = pair else {
                continue;
            };
            let driver = w
                .agents
                .spawn(
                    AgentKinematic {
                        pos_x: first.x,
                        pos_y: first.y,
                        ..Default::default()
                    },
                    Default::default(),
                )
                .expect("driver");
            let bay = w.parking.register_bay(at, facing, kind);
            let vehicle = w
                .parking
                .spawn_vehicle_with_facing(kind, None, Some(bay), at, facing);
            assert!(w.board_vehicle_for(driver, vehicle));
            let pedestrian = w
                .agents
                .spawn(
                    AgentKinematic {
                        pos_x: first.x,
                        pos_y: first.y,
                        level: 1,
                        ..Default::default()
                    },
                    Default::default(),
                )
                .expect("neighbor");
            let exit = |w: &Sandbox| w.parking_exit_for(at, kind, facing, true, Some(driver));
            assert_eq!(exit(&w), Some(first));
            w.agents.get_kinematic_mut(pedestrian).unwrap().level = 0;
            assert_eq!(exit(&w), Some(other));
            assert!(w.alight_vehicle_for(driver, Some(bay)));
            assert_eq!(w.agent_position(driver).point, other);
            assert_eq!(w.agent_position(pedestrian).point, first);
            assert_eq!(w.parking.vehicle_at(at).unwrap().id, vehicle);
            assert!(w.board_vehicle_for(driver, vehicle));
            // Compare each possible intermediate step to the same obstruction
            // reported by the background population instead of a live actor.
            for (dx, dy, _) in crate::nav::DIRS {
                let via = Point::new(at.x + dx, at.y + dy);
                if via == first || via == other {
                    continue;
                }
                let k = w.agents.get_kinematic_mut(pedestrian).unwrap();
                (k.pos_x, k.pos_y) = (via.x, via.y);
                let ground = StoreyPosition {
                    point: via,
                    level: 0,
                };
                if w.resident_at(ground) {
                    continue;
                }
                let actual = exit(&w);
                w.set_resident_presence(ground, true);
                let expected = w.parking_exit(at, kind, facing, true);
                w.set_resident_presence(ground, false);
                assert_eq!(actual, expected);
                intermediate += usize::from(expected != Some(first));
            }
            cases += 1;
        }
    }
    eprintln!("{cases} vehicle and road pairs, {intermediate} blocked intermediate steps");
    assert!(cases >= 6 && intermediate > 0);
}
