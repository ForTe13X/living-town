use super::*;
use crate::{WorldSource, agents::AgentKinematic, tiers::SimEventKind};
use worldgen::{PCG_V3_REGION_GENERATOR_VERSION as V3, regional::NonGridBuildingRole as Role};

fn trip(goal: StoreyPosition, now: u64) -> Trip {
    Trip {
        goal,
        home: goal,
        venue: None,
        household: None,
        vehicle: VehicleMode::Walk,
        ticks: 1,
        now,
    }
}

#[test]
fn residents_follow_the_same_floor_legs_across_detail_changes_and_backoff() {
    for (seed, role) in [
        (42, Role::ApartmentBlock),
        (573114, Role::ClinicApothecary),
        (99173, Role::HotelLodging),
    ] {
        let mut w = Sandbox::new_region_version(seed, V3).expect("town");
        w.ensure_player_agent();
        w.tiers.set_routines_manage_needs(true);
        let handle = w.shared_worldgen();
        let WorldSource::Region(r) = handle.as_ref() else {
            unreachable!()
        };
        let (fx, goal) = r
            .non_grid_towns()
            .iter()
            .flat_map(|t| &t.buildings)
            .filter(|b| b.role() == role && b.storeys > 1)
            .find_map(|b| {
                let fx = r.shared_town_interior(b.id)?;
                let destination = fx
                    .toilets
                    .iter()
                    .filter(|a| a.level > 0 && a.point != fx.stair_tile)
                    .max_by_key(|a| a.level.min(3))?;
                let goal = StoreyPosition {
                    point: destination.point,
                    level: destination.level,
                };
                let p = fx.approach;
                (w.move_near_outdoor(Point::new(p.x + 6, p.y + 3), 5)
                    && w.player() != p
                    && w.is_walkable(p)
                    && w.can_step_between(p, fx.door))
                .then_some((fx, goal))
            })
            .expect("accessible building with upstairs service");
        let start = StoreyPosition {
            point: fx.approach,
            level: 0,
        };
        let walker = w
            .agents
            .spawn(
                AgentKinematic {
                    pos_x: start.point.x,
                    pos_y: start.point.y,
                    goal_x: start.point.x,
                    goal_y: start.point.y,
                    ..Default::default()
                },
                Default::default(),
            )
            .expect("spawn walker");
        w.routines.agents.entry(walker).or_default();
        // Simulate a congested doorway which rejects several reservations.
        for tick in 1..=14 {
            w.advance_journey(walker, trip(goal, tick), |_, p| p == goal);
            assert_eq!(w.agent_position(walker), start);
        }
        let mut tick = 15;
        let mut edges = 0;
        let mut flights = 0;
        let mut thresholds = 0;
        for destination in [goal, start] {
            while w.agent_position(walker) != destination {
                assert!(
                    tick < 450,
                    "{seed} stalled at {:?} towards {destination:?}",
                    w.agent_position(walker)
                );
                let here = w.agent_position(walker);
                let tier = (tick / 4 % 3) as u8;
                w.agents
                    .get_kinematic_mut(walker)
                    .expect("live walker")
                    .tier = tier;
                w.advance_journey(walker, trip(destination, tick), |_, p| p == destination);
                w.step_crowd_tiers(tick.is_multiple_of(2));
                tick += 1;
                let there = w.agent_position(walker);
                if there == here {
                    continue;
                }
                if there.level != here.level {
                    assert_eq!(here.level.abs_diff(there.level), 1);
                    assert_eq!((here.point, there.point), (fx.stair_tile, fx.stair_tile));
                    flights += 1;
                } else {
                    assert!(crate::cardinal_neighbors(here.point, there.point));
                    if here.point == fx.approach || there.point == fx.approach {
                        assert!(here.point == fx.door || there.point == fx.door);
                        thresholds += 1;
                    } else {
                        assert!(fx.allows_step(here.level, here.point, there.point));
                    }
                    edges += 1;
                }
            }
        }
        // Input owns its tile across tier updates, even if a stale goal
        // would send that slot elsewhere.
        let controller = w.active_protagonist_id();
        for at in [
            goal,
            StoreyPosition {
                point: fx.entry,
                level: 0,
            },
        ] {
            assert!(w.teleport_to_storey(at));
            let next = if at == goal {
                fx.reachable_tiles(goal.level)
                    .find(|&p| {
                        fx.allows_step(goal.level, at.point, p)
                            && crate::cardinal_neighbors(at.point, p)
                    })
                    .expect("an adjacent stair route")
            } else {
                fx.door
            };
            for parallel in [true, false] {
                let k = w
                    .agents
                    .get_kinematic_mut(controller)
                    .expect("controller state");
                k.goal_x = next.x;
                k.goal_y = next.y;
                k.sub_x = 50;
                w.step_crowd_tiers(parallel);
                let k = w
                    .agents
                    .get_kinematic(controller)
                    .expect("controller state after tick");
                assert_eq!(
                    (k.pos_x, k.pos_y, k.level),
                    (at.point.x, at.point.y, at.level)
                );
                assert_eq!(
                    (k.goal_x, k.goal_y, k.sub_x, k.sub_y),
                    (k.pos_x, k.pos_y, 0, 0)
                );
            }
        }
        assert_eq!(flights, 2 * goal.level);
        assert_eq!(thresholds, 2);
        eprintln!("seed {seed} {role:?} {edges} steps + {flights} stair transitions");
    }
}

#[test]
fn old_waypoint_events_cannot_move_a_walker_through_a_building() {
    let mut world = Sandbox::new(42);
    let id = world
        .agents
        .spawn(
            AgentKinematic {
                pos_x: 45,
                pos_y: 45,
                tier: 2,
                goal_x: 68,
                goal_y: 45,
                ..Default::default()
            },
            Default::default(),
        )
        .expect("spawn tier-two walker");
    world.tiers.schedule_event(
        12,
        id,
        SimEventKind::ArriveWaypoint {
            dest_x: 68,
            dest_y: 45,
            level: 2,
        },
    );
    world.tiers.set_routines_manage_needs(true);
    assert_eq!(world.tiers.fast_forward_tier2(&mut world.agents, 13), 1);
    let k = world
        .agents
        .get_kinematic(id)
        .expect("state after stale event");
    assert_eq!((k.pos_x, k.pos_y, k.level), (45, 45, 0));
}

#[test]
fn walkers_stop_on_the_arrival_boundary_even_if_the_marker_is_beyond_it() {
    for seed in [42, 573114, 99173] {
        let mut w = Sandbox::new(seed);
        w.ensure_player_agent();
        w.tiers.set_routines_manage_needs(true);
        let start = (-20..20)
            .flat_map(|y| (-20..20).map(move |x| Point::new(x, y)))
            .find(|p| {
                (0..=4).all(|d| {
                    let q = Point::new(p.x + d, p.y);
                    w.place_to_wait(q) && (d == 0 || w.outdoor_edge(Point::new(q.x - 1, q.y), q))
                })
            })
            .expect("a walk along an open verge");
        let at = |d| StoreyPosition {
            point: Point::new(start.x + d, start.y),
            level: 0,
        };
        let actor = |w: &mut Sandbox, d, tier| {
            let p = at(d).point;
            let id = w
                .agents
                .spawn(
                    AgentKinematic {
                        pos_x: p.x,
                        pos_y: p.y,
                        goal_x: p.x,
                        goal_y: p.y,
                        tier,
                        ..Default::default()
                    },
                    Default::default(),
                )
                .expect("walker");
            w.routines.agents.entry(id).or_default();
            id
        };
        // A batched walk must also stop at the first reachable position.
        let seated = actor(&mut w, 0, 2);
        let mut outing = trip(at(4), 1);
        outing.ticks = 15;
        w.advance_journey(seated, outing, |s, p| s.near_idle_stop(seated, p, at(4)));
        assert_eq!(w.agent_position(seated), at(0));
        w.step_crowd_tiers(false);
        assert_eq!(w.agent_position(seated), at(2));
        w.agents.get_kinematic_mut(seated).expect("arrived").tier = 0;
        let incoming = actor(&mut w, 1, 0);
        for tick in 2..22 {
            if w.near_idle_stop(incoming, w.agent_position(incoming), at(4)) {
                w.rest_at_current_position(incoming);
            } else {
                w.advance_journey(incoming, trip(at(4), tick), |s, p| {
                    s.near_idle_stop(incoming, p, at(4))
                });
            }
            w.step_crowd_tiers(tick.is_multiple_of(2));
            assert_eq!(w.agent_position(seated), at(2), "{seed} tick {tick}");
            assert_ne!(w.agent_position(incoming), at(2));
        }
        assert!(w.near_idle_stop(incoming, w.agent_position(incoming), at(4)));
    }
}

#[test]
fn a_clock_batch_cannot_settle_a_managed_recipe_or_warp_a_distant_resident() {
    use crate::agents::WorkOrder;
    let mut w = Sandbox::new(42);
    w.populate_regional_living_world(16);
    let id = w.households()[0].members[0].agent;
    let from = w.agent_position(id);
    w.agents.get_kinematic_mut(id).expect("walker").tier = 2;
    w.agents.set_work_order(
        id,
        Some(WorkOrder {
            target: from,
            started_tick: 0,
            due_tick: 1,
            work_buffer: Default::default(),
        }),
    );
    w.tiers
        .schedule_event(1, id, SimEventKind::CompleteWorkOrder);
    w.tiers.schedule_event(
        1,
        id,
        SimEventKind::ArriveWaypoint {
            dest_x: from.point.x + 300,
            dest_y: from.point.y + 300,
            level: 5,
        },
    );
    w.advance_time(crate::WORLD_TICK);
    let after = w.agent_position(id);
    assert!(from.point.x.abs_diff(after.point.x) + from.point.y.abs_diff(after.point.y) <= 1);
    assert!(w.agents.work_order(id).is_some());
}

#[test]
fn an_idle_neighbour_yields_the_service_position_but_a_current_user_keeps_it() {
    use crate::ai::utility::AiGoal;
    for (seed, minutes, intent) in [
        (42, 1, AiGoal::UseRestroom),
        (573114, 5, AiGoal::EatMeal),
        (99173, 15, AiGoal::WashUp),
    ] {
        let mut w = Sandbox::new(seed);
        w.ensure_player_agent();
        w.tiers.set_routines_manage_needs(true);
        let cell = (-15..15)
            .flat_map(|y| (-15..15).map(move |x| Point::new(x, y)))
            .find(|&p| {
                let other = Point::new(p.x + 1, p.y);
                w.place_to_wait(p)
                    && w.place_to_wait(other)
                    && w.outdoor_edge(p, other)
                    && w.outdoor_edge(other, p)
            })
            .expect("clear adjacent cells");
        let at = |x| StoreyPosition {
            point: Point::new(cell.x + x, cell.y),
            level: 0,
        };
        let mut spawn = |x, goal| {
            let p = at(x).point;
            let id = w
                .agents
                .spawn(
                    AgentKinematic {
                        pos_x: p.x,
                        pos_y: p.y,
                        goal_x: p.x,
                        goal_y: p.y,
                        ..Default::default()
                    },
                    Default::default(),
                )
                .expect("resident");
            w.routines.agents.entry(id).or_default().active_goal = Some(goal);
            id
        };
        let waiting = spawn(0, intent);
        let neighbour = spawn(1, AiGoal::Idle);
        for t in 1..=8 {
            if t <= 4 {
                w.tiers.hold_position(neighbour, at(1));
            }
            let mut request = trip(at(1), t * minutes);
            request.ticks = minutes;
            w.advance_journey(waiting, request, |_, p| p == at(1));
            w.step_crowd_tiers(t.is_multiple_of(2));
            if t <= 4 {
                assert_eq!(w.agent_position(neighbour), at(1));
            }
            if w.agent_position(waiting) == at(1) {
                break;
            }
        }
        assert_eq!(w.agent_position(waiting), at(1));
        assert_eq!(w.agent_position(neighbour), at(0));
    }
}

#[test]
fn a_detour_goes_around_the_queue_on_the_same_floor() {
    for seed in [42, 573114, 99173] {
        let mut w = Sandbox::new(seed);
        w.ensure_player_agent();
        let start = (-20..20)
            .flat_map(|y| (-20..20).map(move |x| Point::new(x, y)))
            .find(|p| {
                (0..=4).all(|dx| {
                    (-1..=1).all(|dy| {
                        let q = Point::new(p.x + dx, p.y + dy);
                        w.place_to_wait(q)
                            && (dx == 0 || w.outdoor_edge(Point::new(q.x - 1, q.y), q))
                            && (dy == 0 || w.outdoor_edge(q, Point::new(q.x, p.y)))
                    })
                })
            })
            .expect("room to pass on either side");
        let a = Point::new(start.x + 2, start.y);
        let end = Point::new(start.x + 4, start.y);
        let b = Point::new(a.x, a.y + 1);
        let c = Point::new(a.x, a.y - 1);
        let mut spawn = |point: Point, level| {
            w.agents
                .spawn(
                    AgentKinematic {
                        pos_x: point.x,
                        pos_y: point.y,
                        goal_x: point.x,
                        goal_y: point.y,
                        level,
                        ..Default::default()
                    },
                    Default::default(),
                )
                .expect("room in the actor store")
        };
        let walker = spawn(start, 0);
        spawn(a, 0);
        spawn(b, 0);
        spawn(c, 1);
        w.mark_standing_room();
        let route = w.route_on_floor(
            walker,
            StoreyPosition {
                point: start,
                level: 0,
            },
            end,
            &[a],
        );
        assert_eq!(route.last(), Some(&end));
        assert!(!route.contains(&a) && !route.contains(&b), "{route:?}");
        assert!(route.contains(&c), "{route:?}");
    }
}

#[test]
fn distant_walkers_react_between_decisions_to_urgency_or_a_blocked_step() {
    use crate::ai::utility::AiGoal;
    let mut w = Sandbox::new_region_version(42, 300).expect("district");
    w.populate_regional_living_world(544);
    assert!(w.agents.len() > 512);
    w.step_environment(5);
    let phase = w.world_clock().total_ticks / 5;
    let residents: Vec<_> = w
        .households()
        .iter()
        .flat_map(|h| h.members.iter())
        .map(|m| m.agent)
        .filter(|&id| {
            !w.is_active_protagonist(id)
                && !(u64::from(id.0) + phase).is_multiple_of(3)
                && w.agent_position(id).level > 0
                && w.agent_routine(id).is_some_and(|s| {
                    s.chain.is_some() && s.active_atomic.is_none() && s.active_procedure.is_none()
                })
        })
        .take(12)
        .collect();
    assert!(residents.len() >= 6);
    for (i, &id) in residents.iter().enumerate() {
        let k = w.agents.get_kinematic_mut(id).expect("walker");
        k.tier = 2;
        k.blocked_ticks = u8::from(i % 3 == 1);
        let mut drives = w.agents.drives_of(id);
        drives.bladder = if i % 3 == 0 { 94 } else { 12 };
        w.agents.set_drives(id, drives);
        let n = w.agents.needs_of(id);
        assert!(!n.has_critical_emergency(w.agents.conditions_of(id)));
    }
    w.step_circadian_routines(5);
    for (i, &id) in residents.iter().enumerate() {
        let state = w.agent_routine(id).expect("routine");
        match i % 3 {
            0 => {
                assert_eq!(state.active_goal, Some(AiGoal::UseRestroom), "{id:?}");
                assert!(state.committed_restroom.is_some() || w.agents.drives_of(id).bladder < 25);
            }
            1 => assert_eq!(state.last_trajectory_tick, 5, "waiting {id:?}"),
            _ => assert_eq!(state.last_trajectory_tick, 0, "unimpeded {id:?}"),
        }
    }
}

#[test]
fn walkers_rejoin_beyond_an_occupied_row_without_displacing_its_users() {
    for (seed, tier, minutes, changing_stop) in [
        (42, 0, 1, false),
        (573114, 1, 5, false),
        (99173, 2, 15, false),
        (573114, 0, 1, true),
    ] {
        let mut w = Sandbox::new(seed);
        w.ensure_player_agent();
        w.tiers.set_routines_manage_needs(true);
        // A row between the walker and a nearby door. Either way around
        // is much longer than the direct route through another resident.
        let base = (-48..48)
            .flat_map(|y| (-48..48).map(move |x| Point::new(x, y)))
            .find(|p| {
                (0..=3).all(|x| {
                    (-4..=4).all(|y| {
                        let q = Point::new(p.x + x, p.y + y);
                        w.place_to_wait(q)
                            && (x == 0 || w.outdoor_edge(Point::new(q.x - 1, q.y), q))
                            && (y == 0 || w.outdoor_edge(q, Point::new(q.x, q.y - y.signum())))
                    })
                })
            })
            .expect("connected space around the row");
        let at = |x, y| StoreyPosition {
            point: Point::new(base.x + x, base.y + y),
            level: 0,
        };
        let mut spawn = |p: StoreyPosition| {
            w.agents
                .spawn(
                    AgentKinematic {
                        pos_x: p.point.x,
                        pos_y: p.point.y,
                        goal_x: p.point.x,
                        goal_y: p.point.y,
                        tier,
                        ..Default::default()
                    },
                    Default::default(),
                )
                .expect("walkable court")
        };
        let walker = spawn(at(0, 0));
        let row: Vec<_> = (-3..=3).map(|y| (spawn(at(1, y)), at(1, y))).collect();
        let end = at(3, 0);
        w.routines
            .agents
            .entry(walker)
            .or_default()
            .transit_stall_ticks = 13;
        let mut distance = 0;
        let mut trail = Vec::new();
        for tick in 1..=30 {
            w.mark_standing_room();
            for &(id, place) in &row {
                w.tiers.hold_position(id, place);
            }
            let before = w.agent_position(walker);
            w.agents
                .get_kinematic_mut(walker)
                .expect("walker position")
                .tier = tier;
            // Alternate two available stops behind the same queue. A new
            // destination must not lure the walker back into the occupied row.
            let stop = if changing_stop && before.point.x < base.x + 2 && ((tick - 1) / 3) % 2 == 1
            {
                at(2, 0)
            } else {
                end
            };
            let mut request = trip(stop, tick * minutes);
            request.ticks = minutes;
            w.advance_journey(walker, request, |_, p| p == stop);
            w.step_crowd_tiers(tick.is_multiple_of(2));
            for &(id, p) in &row {
                assert_eq!(w.agent_position(id), p);
            }
            let now = w.agent_position(walker);
            trail.push(now.point);
            let moved = before.point.x.abs_diff(now.point.x) + before.point.y.abs_diff(now.point.y);
            assert!(u64::from(moved) <= minutes);
            distance += moved;
            if now == end {
                w.rest_at_current_position(walker);
                break;
            }
        }
        assert_eq!(
            w.agent_position(walker),
            end,
            "{seed} tier {tier} {trail:?}"
        );
        assert_eq!(
            w.agent_routine(walker)
                .expect("retained route")
                .transit_stall_ticks,
            0
        );
        if minutes == 1 {
            assert!(distance >= 11);
        }
    }
}

#[test]
fn a_batched_trip_uses_only_as_many_real_landings_as_the_clock_allows() {
    for (seed, role) in [
        (42, Role::ApartmentBlock),
        (573114, Role::HotelLodging),
        (99173, Role::ClinicApothecary),
    ] {
        let mut w = Sandbox::new_region_version(seed, V3).expect("district");
        w.ensure_player_agent();
        w.tiers.set_routines_manage_needs(true);
        let handle = w.shared_worldgen();
        let WorldSource::Region(r) = handle.as_ref() else {
            unreachable!()
        };
        let (landing, start, goal) = r
            .non_grid_towns()
            .iter()
            .flat_map(|t| &t.buildings)
            .filter(|b| b.role() == role && b.storeys >= 3)
            .find_map(|b| {
                let fx = r.shared_town_interior(b.id)?;
                let landing = fx.stair_tile;
                let neighbour = |level| {
                    fx.reachable_tiles(level).find(|&p| {
                        p != fx.door
                            && crate::cardinal_neighbors(p, landing)
                            && fx.allows_step(level, p, landing)
                            && fx.allows_step(level, landing, p)
                    })
                };
                let start = neighbour(0)?;
                let goal = StoreyPosition {
                    point: neighbour(2)?,
                    level: 2,
                };
                let floor = |level| StoreyPosition {
                    point: landing,
                    level,
                };
                (w.stair_destination_at(floor(0), true) == Some(floor(1))
                    && w.stair_destination_at(floor(1), true) == Some(floor(2))
                    && w.ground_is_walkable(start)
                    && w.ground_is_walkable(landing)
                    && w.signed_step_cost(None, landing, goal.point, 2).is_some())
                .then_some((landing, start, goal))
            })
            .expect("accessible stack");
        let walker = w
            .agents
            .spawn(
                AgentKinematic {
                    pos_x: start.x,
                    pos_y: start.y,
                    goal_x: start.x,
                    goal_y: start.y,
                    ..Default::default()
                },
                Default::default(),
            )
            .expect("resident");
        w.routines.agents.entry(walker).or_default();
        let origin = StoreyPosition {
            point: start,
            level: 0,
        };
        let stair = |level| StoreyPosition {
            point: landing,
            level,
        };
        for (tick, (to, minutes, expected)) in [
            (goal, 2, stair(1)),
            (goal, 2, goal),
            (origin, 3, stair(0)),
            (origin, 1, origin),
            (goal, 5, goal),
        ]
        .into_iter()
        .enumerate()
        {
            let before = w.agent_position(walker);
            w.advance_journey(
                walker,
                Trip {
                    ticks: minutes,
                    ..trip(to, tick as u64 + 1)
                },
                |_, p| p == to,
            );
            assert_eq!(w.agent_position(walker), before);
            w.step_crowd_tiers(tick % 2 == 1);
            assert_eq!(
                w.agent_position(walker),
                expected,
                "{seed} {role:?} segment {tick}"
            );
        }
    }
}
