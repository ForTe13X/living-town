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
