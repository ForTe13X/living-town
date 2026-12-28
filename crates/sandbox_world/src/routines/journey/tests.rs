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
            w.advance_journey(walker, trip(goal, tick));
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
                w.advance_journey(walker, trip(destination, tick));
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
