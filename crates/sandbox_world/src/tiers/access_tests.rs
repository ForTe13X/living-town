use super::*;
use crate::agents::AgentWarm;
use std::cell::Cell;

fn actor(store: &mut AgentStore, at: Point, goal: Point, tier: u8) -> AgentId {
    store
        .spawn(
            AgentKinematic {
                pos_x: at.x,
                pos_y: at.y,
                goal_x: goal.x,
                goal_y: goal.y,
                tier,
                flags: FLAG_ALIVE | FLAG_IN_TRANSIT,
                ..Default::default()
            },
            AgentWarm::default(),
        )
        .expect("spawn resident")
}

#[test]
fn filtered_crowd_keeps_the_real_agent_id_and_a_refused_latch_blocks_motion() {
    let mut agents = AgentStore::new();
    let mut sim = TierSim::new();
    let door = StoreyPosition {
        point: Point::new(5, 5),
        level: 0,
    };
    let remote = Point::new(300, 0);
    let mut distant = Vec::new();
    for _ in 0..5 {
        distant.push(actor(&mut agents, remote, remote, 1));
    }
    let owner = actor(&mut agents, Point::new(4, 5), Point::new(6, 5), 0);
    let open = Cell::new(false);
    let mut requests = Vec::new();
    for tick in 0..3 {
        if tick == 2 {
            // A newly promoted neighbor changes this actor's dense index.
            let neighbor = agents
                .get_kinematic_mut(distant[1])
                .expect("distant resident");
            neighbor.pos_x = 9;
            neighbor.pos_y = 9;
            neighbor.goal_x = 9;
            neighbor.goal_y = 9;
        }
        sim.step_with_access(
            &mut agents,
            door.point,
            tick,
            false,
            &[],
            &[],
            None,
            None,
            |id, from, to, _| {
                (id == owner
                    && from.point.y == 5
                    && to.point.y == 5
                    && from.point.x + 1 == to.point.x)
                    .then_some(SIDEWALK_BASE_STEP_COST)
            },
            &|_, _, _, _, _| None,
            |_, to| {
                (to == door).then_some(DoorState {
                    anchor: door,
                    open: open.get(),
                })
            },
            |id, _, at| {
                requests.push((id, at));
                open.set(tick > 0 && id == owner);
                open.get()
            },
            |_| {},
        );
        let k = agents.get_kinematic(owner).expect("owner");
        assert_eq!((k.pos_x, k.pos_y), (4 + tick as i32, 5));
        assert_eq!(
            sim.doors.queue_position(door, owner),
            (tick == 1).then_some(0)
        );
    }
    assert_eq!(requests, [(owner, door), (owner, door)]);
}

fn staggered_door_run(parallel: bool) -> Vec<(AgentId, StoreyPosition)> {
    let mut sim = TierSim::new();
    let mut agents = AgentStore::with_capacity(4096);
    for i in 0..4096 {
        let x = 200 + (i % 64) * 4;
        let y = (i / 64) * 4;
        actor(&mut agents, Point::new(x, y), Point::new(x + 2, y), 1);
    }
    let mut requests = Vec::new();
    // Each bucket has 512 actors. Half can open their own latch, and
    // half have a target on the far side of someone else's locked door.
    for tick in [0u64, 8] {
        let summary = sim.step_with_access(
            &mut agents,
            Point::new(0, 0),
            tick,
            parallel,
            &[],
            &[],
            None,
            None,
            |_, _, _, _| None,
            &|id, from, level, dir, goal| {
                if dir != 1 || from.y != goal.y || from.x >= goal.x {
                    return None;
                }
                if from.x + 1 == goal.x {
                    if id.0 % 16 != 0 {
                        return None;
                    }
                    if tick == 0 {
                        return Some(StepPlan::open(
                            StoreyPosition { point: goal, level },
                            SIDEWALK_BASE_STEP_COST,
                        ));
                    }
                }
                Some(StepPlan::walk(SIDEWALK_BASE_STEP_COST))
            },
            |_, _| None,
            |id, from, at| {
                assert_eq!(from.point.x + 1, at.point.x);
                assert_eq!(id.0 % 16, 0);
                requests.push((id, at));
                true
            },
            |_| {},
        );
        assert_eq!(summary.tier1_stepped, 512);
        for (slot, k) in agents.kinematics().iter().enumerate().step_by(8) {
            let arrived = tick == 8 && slot % 16 == 0;
            assert_eq!(
                k.pos_x,
                k.goal_x - i32::from(!arrived),
                "tier 1 slot {slot} on tick {tick}"
            );
            assert_eq!(k.pos_y, k.goal_y);
        }
    }
    assert_eq!(requests.len(), 256);
    requests
}

#[test]
fn staggered_workers_stop_before_a_door_and_commit_actions_in_serial_order() {
    assert_eq!(staggered_door_run(false), staggered_door_run(true));
}

#[test]
fn a_five_minute_walk_is_resolved_cell_by_cell_at_every_detail_level() {
    for (distance, tier) in [(10, 0), (300, 1), (1200, 2)] {
        for (refuse, occupied, expected) in [(false, false, 5), (true, false, 2), (false, true, 3)]
        {
            let mut sim = TierSim::new();
            let mut agents = AgentStore::new();
            sim.set_routines_manage_needs(true);
            let place = |x| StoreyPosition {
                point: Point::new(distance + x, 0),
                level: 0,
            };
            let id = actor(&mut agents, place(0).point, place(0).point, tier);
            let latch = place(3);
            let neighbor = if occupied {
                let id = actor(&mut agents, place(4).point, place(4).point, tier);
                agents.get_kinematic_mut(id).expect("neighbour").flags |=
                    crate::agents::FLAG_HOUSEHOLD;
                sim.hold_position(id, place(4));
                Some(id)
            } else {
                None
            };
            sim.reserve_route_edge(&mut agents, id, place(1), false, 5);
            sim.follow_route(
                id,
                (2..=5)
                    .map(|x| RouteMinute {
                        to: place(x),
                        toward: place(6).point,
                    })
                    .collect(),
                5,
            );
            let open = Cell::new(false);
            let mut requests = Vec::new();
            sim.step_with_access(
                &mut agents,
                Point::new(0, 0),
                5,
                false,
                &[],
                &[],
                None,
                None,
                |actor, from, to, goal| {
                    if actor != id || !crate::cardinal_neighbors(from.point, to.point) {
                        return None;
                    }
                    if from.point.x > distance {
                        assert_eq!(goal, place(6));
                    }
                    (to != latch || open.get()).then_some(SIDEWALK_BASE_STEP_COST)
                },
                &|_, _, _, _, _| None,
                |_, to| {
                    (to == latch).then_some(DoorState {
                        anchor: latch,
                        open: open.get(),
                    })
                },
                |person, from, door| {
                    requests.push((person, from, door));
                    open.set(!refuse);
                    open.get()
                },
                |_| {},
            );
            assert_eq!(requests, [(id, place(2), latch)]);
            let k = agents.get_kinematic(id).expect("walker");
            assert_eq!(
                Point::new(k.pos_x, k.pos_y),
                place(expected).point,
                "tier {tier} refused {refuse} occupied {occupied}"
            );
            if let Some(other) = neighbor {
                assert_eq!(
                    agents.get_kinematic(other).expect("occupant").pos_x,
                    distance + 4
                );
            }
            assert!(sim.continuations.is_empty());
        }
    }
}

#[test]
fn an_open_threshold_passes_one_queue_member_per_minute_without_spending_anyone_elses_turn() {
    // At the start of the batch one resident stands in the doorway.
    // Three branches feed into it in the opposite order to agent IDs.
    for (distance, tier) in [(10, 0), (300, 1), (1200, 2)] {
        for blocked in [false, true] {
            let mut sim = TierSim::new();
            sim.set_routines_manage_needs(true);
            let mut agents = AgentStore::new();
            let cell = |x, y| StoreyPosition {
                point: Point::new(distance + x, y),
                level: 0,
            };
            let door = cell(0, 0);
            let mut line = vec![];
            for (index, start) in [door, cell(-1, 0), cell(0, -1), cell(0, 1)]
                .into_iter()
                .enumerate()
            {
                let id = actor(&mut agents, start.point, start.point, tier);
                let next = i32::from(index == 0);
                sim.reserve_route_edge(&mut agents, id, cell(next, 0), false, 5);
                sim.follow_route(
                    id,
                    (1..=4)
                        .map(|i| RouteMinute {
                            to: cell(next + i, 0),
                            toward: cell(6, 0).point,
                        })
                        .collect(),
                    5,
                );
                line.push((id, start));
            }
            for &i in &[0, 3, 2, 1] {
                assert_eq!(sim.doors.request_slot(door, line[i].0), i == 0);
            }
            if blocked {
                let p = cell(1, 0);
                let occupant = actor(&mut agents, p.point, p.point, tier);
                agents
                    .get_kinematic_mut(occupant)
                    .expect("blocking resident")
                    .flags |= crate::agents::FLAG_HOUSEHOLD;
                sim.hold_position(occupant, p);
            }
            sim.step_with_access(
                &mut agents,
                Point::new(0, 0),
                5,
                false,
                &[],
                &[],
                None,
                None,
                |_, from, to, _| {
                    (crate::cardinal_neighbors(from.point, to.point)
                        && (to == door || to.point.x == from.point.x + 1 && to.point.y == 0))
                        .then_some(SIDEWALK_BASE_STEP_COST)
                },
                &|_, _, _, _, _| None,
                |_, to| {
                    (to == door).then_some(DoorState {
                        anchor: door,
                        open: true,
                    })
                },
                |_, _, _| panic!("already open"),
                |_| {},
            );
            for (i, (id, start)) in line.into_iter().enumerate() {
                let k = agents.get_kinematic(id).expect("waiting resident");
                let expected = if blocked {
                    start
                } else {
                    cell([5, 2, 3, 4][i], 0)
                };
                assert_eq!(
                    Point::new(k.pos_x, k.pos_y),
                    expected.point,
                    "tier {tier} blocked {blocked} index {i}"
                );
            }
        }
    }
}

#[test]
fn each_reserved_flight_has_to_win_its_own_landing_before_walking_on() {
    for (distance, tier) in [(10, 0), (300, 1), (1200, 2)] {
        for level in [-1, 1] {
            let place = |x, level| StoreyPosition {
                point: Point::new(distance + x, 0),
                level,
            };
            let start = place(0, 0);
            let path = [
                place(1, 0),
                place(2, 0),
                place(5, level),
                place(6, level),
                place(7, level),
            ];
            for (blocked, deny, expected) in [
                (None, false, path[4]),
                (None, true, path[1]),
                (Some(path[1]), false, path[0]),
                (Some(path[2]), false, path[1]),
                (Some(path[3]), false, path[2]),
            ] {
                let mut sim = TierSim::new();
                sim.set_routines_manage_needs(true);
                let mut agents = AgentStore::new();
                let id = actor(&mut agents, start.point, start.point, tier);
                if let Some(position) = blocked {
                    let bystander = actor(&mut agents, position.point, position.point, tier);
                    let k = agents.get_kinematic_mut(bystander).expect("bystander");
                    k.level = position.level;
                    k.flags |= crate::agents::FLAG_HOUSEHOLD;
                    sim.hold_position(bystander, position);
                }
                sim.reserve_route_edge(&mut agents, id, path[0], false, 5);
                sim.follow_route(
                    id,
                    path[1..]
                        .iter()
                        .map(|&to| RouteMinute {
                            to,
                            toward: if to.level == 0 {
                                path[1].point
                            } else {
                                path[4].point
                            },
                        })
                        .collect(),
                    5,
                );
                assert_eq!(sim.stair_reservations().next(), Some((id, 0)));
                sim.step_with_access(
                    &mut agents,
                    Point::new(0, 0),
                    5,
                    false,
                    &[],
                    &[],
                    None,
                    None,
                    |who, from, to, _| {
                        (who == id
                            && if from.level == to.level {
                                crate::cardinal_neighbors(from.point, to.point)
                            } else {
                                !deny && from == path[1] && to == path[2]
                            })
                        .then_some(SIDEWALK_BASE_STEP_COST)
                    },
                    &|_, _, _, _, _| None,
                    |_, _| None,
                    |_, _, _| false,
                    |_| {},
                );
                let k = agents.get_kinematic(id).expect("walker");
                assert_eq!(
                    (k.pos_x, k.pos_y, k.level),
                    (expected.point.x, expected.point.y, expected.level),
                    "tier {tier}, denied {deny}, occupied {blocked:?}"
                );
            }
        }
    }
}

/// Two streams meet on a narrow return corridor. The front pair pass
/// on minute one. Each wave behind them must wait its own turn without
/// losing the remainder of the time slice or borrowing a later minute.
#[test]
fn queues_keep_their_remaining_time_after_a_head_on_pass() {
    for (distance, tier) in [(10, 0), (300, 1), (1200, 2)] {
        for minutes in 1..=7u8 {
            let mut sim = TierSim::new();
            sim.set_routines_manage_needs(true);
            let mut agents = AgentStore::new();
            let at = |x: i32| StoreyPosition {
                point: Point::new(distance + x, 4),
                level: 2,
            };
            let mut walkers = vec![];
            for start in [-1, 0, 1, 2] {
                let dir = if start <= 0 { 1 } else { -1 };
                let id = actor(&mut agents, at(start).point, at(start).point, tier);
                let k = agents.get_kinematic_mut(id).expect("waiting resident");
                k.level = 2;
                k.flags |= crate::agents::FLAG_HOUSEHOLD;
                sim.reserve_route_edge(&mut agents, id, at(start + dir), false, u64::from(minutes));
                sim.follow_route(
                    id,
                    (2..=minutes)
                        .map(|n| RouteMinute {
                            to: at(start + dir * i32::from(n)),
                            toward: at(start + dir * 8).point,
                        })
                        .collect(),
                    minutes,
                );
                walkers.push((id, start, dir));
            }
            sim.step_with_access(
                &mut agents,
                Point::new(0, 0),
                u64::from(minutes),
                false,
                &[],
                &[],
                None,
                None,
                |_, from, to, _| {
                    (from.level == to.level
                        && from.point.y == to.point.y
                        && crate::cardinal_neighbors(from.point, to.point))
                    .then_some(SIDEWALK_BASE_STEP_COST)
                },
                &|_, _, _, _, _| None,
                |_, _| None,
                |_, _, _| false,
                |_| {},
            );
            for (id, start, dir) in walkers {
                // The outer two wait for the first swap. All four have
                // unopposed destinations once both pairs have passed.
                let waiting = if matches!(start, -1 | 2) { 1 } else { 0 };
                let expected = at(start + dir * (i32::from(minutes) - waiting));
                let k = agents
                    .get_kinematic(id)
                    .expect("resident after the time slice");
                assert_eq!(
                    (k.pos_x, k.pos_y, k.level),
                    (expected.point.x, expected.point.y, 2),
                    "tier {tier} actor {id:?} minute {minutes}"
                );
            }
        }
    }
}
