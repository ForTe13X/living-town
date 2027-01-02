use super::*;
use crate::{agents::AgentKinematic, walkability::WalkingCosts};
use std::collections::{BTreeSet, HashMap, VecDeque};
use worldgen::{
    BuildingPlan, PCG_V3_REGION_GENERATOR_VERSION as V3,
    regional::{NonGridBuildingRole as Role, RegionalWorld},
};

fn step_to(world: &mut Sandbox, p: Point) {
    let here = world.player();
    assert!(
        world.step(p.x - here.x, p.y - here.y),
        "blocked from {here:?} to {p:?} on level {}",
        world.player_level()
    );
}

/// Follow ordinary cardinal actions to a target in the current building.
/// The search can only use the building's actual connected interior.
fn walk_to(world: &mut Sandbox, target: Point) {
    let start = world.player();
    let fx = world.active_non_grid_fixtures().unwrap();
    let mut previous = HashMap::from([(start, start)]);
    let mut queue = VecDeque::from([start]);
    while let Some(point) = queue.pop_front() {
        if point == target {
            break;
        }
        for (dx, dy, _) in nav::DIRS {
            let q = Point::new(point.x + dx, point.y + dy);
            if !previous.contains_key(&q)
                && fx.interior_tiles.contains(&q)
                && world.can_step_between(point, q)
            {
                previous.insert(q, point);
                queue.push_back(q);
            }
        }
    }
    let mut current = target;
    let mut path = Vec::new();
    while current != start {
        path.push(current);
        current = *previous
            .get(&current)
            .unwrap_or_else(|| panic!("no route in {:?} on level {} from {start:?} to {target:?}, reached {}/{} interior tiles, target walkable {}, owner {:?}, expected {:?}",
                fx.role, world.player_level(), previous.len(), fx.interior_tiles.len(),
                world.is_walkable(target), world.resolve_non_grid_at(target).map(|(b,_)| b.id),
                world.active_non_grid_building().map(|b| b.id)));
    }
    for point in path.into_iter().rev() {
        step_to(world, point);
    }
}

#[test]
fn ordinary_street_to_room_walks_use_the_local_building_across_signed_storeys_and_reload() {
    for seed in [42, 573114, 99173] {
        let mut world = Sandbox::new_region_version(seed, V3).unwrap();
        let handle = world.shared_worldgen();
        let WorldSource::Region(region) = handle.as_ref() else {
            unreachable!()
        };
        let mut roles = BTreeSet::new();
        let mut upstairs = 0;
        let mut returned = 0;
        for b in region.non_grid_towns().iter().flat_map(|t| &t.buildings) {
            let role = b.role();
            if roles.contains(&role) {
                continue;
            }
            let fx = region.shared_town_interior(b.id).unwrap();
            if !world.teleport_to_storey(StoreyPosition {
                point: fx.approach,
                level: 0,
            }) {
                continue;
            }
            assert_eq!(world.active_non_grid_building(), None);
            step_to(&mut world, fx.door);
            assert_eq!(world.active_non_grid_building().map(|x| x.id), Some(b.id));
            step_to(&mut world, fx.entry);
            let prompts = fx
                .anchors
                .iter()
                .map(|anchor| {
                    let at = StoreyPosition {
                        point: anchor.point,
                        level: anchor.level,
                    };
                    let prompt = world
                        .player_usable_fixture_at_storey(at)
                        .unwrap_or_else(|| panic!("missing prompt for {anchor:?} in {role:?}"));
                    assert_eq!((prompt.at, prompt.building), (at, fx.door));
                    let kind =
                        crate::ai::affordances::AffordanceKind::town_service(&fx, at).unwrap();
                    (prompt, kind)
                })
                .collect::<Vec<_>>();
            assert_eq!(
                world.index_non_grid_interior_affordances(b.id),
                prompts.len()
            );
            assert_eq!(world.index_non_grid_interior_affordances(b.id), 0);
            assert_eq!(
                world
                    .ai_affordances()
                    .affordances_in_building(fx.door)
                    .count(),
                prompts.len()
            );
            for (prompt, kind) in prompts {
                assert_eq!(
                    world.player_usable_fixture_at_storey(prompt.at),
                    Some(prompt)
                );
                assert!(
                    world
                        .ai_affordances()
                        .at_position(prompt.at)
                        .any(|a| a.kind == kind && a.building == b.door_world)
                );
                if prompt.at.level == 0 {
                    walk_to(&mut world, prompt.at.point);
                }
            }
            if b.storeys > 1 {
                walk_to(&mut world, fx.stair_tile);
                assert!(world.use_stairs(true));
                assert_eq!(world.player_level(), 1);
                assert!(!world.can_step_between(fx.entry, fx.door));
                for anchor in fx.anchors.iter().filter(|a| a.level == 1) {
                    walk_to(&mut world, anchor.point);
                }
                if upstairs == 0 {
                    let bytes = world.to_binary().unwrap();
                    let json = world.to_json().unwrap();
                    for restored in [
                        world.restore_matching_binary(&bytes).unwrap(),
                        world.restore_matching_json(&json).unwrap(),
                    ] {
                        assert_eq!(restored.player_level(), 1);
                        assert_eq!(restored.player(), world.player());
                        assert_eq!(restored.active_non_grid_fixtures(), Some(fx.as_ref()));
                    }
                }
                walk_to(&mut world, fx.stair_tile);
                assert!(world.use_stairs(false));
                upstairs += 1;
            }
            walk_to(&mut world, fx.entry);
            step_to(&mut world, fx.door);
            step_to(&mut world, fx.approach);
            assert_eq!(world.active_non_grid_building(), None);
            roles.insert(role);
            returned += 1;
            if returned == 11 {
                break;
            }
        }
        eprintln!(
            "seed {seed} returned to the street from {roles:?} with {upstairs} upstairs visits"
        );
        assert_eq!(returned, 11);
        assert!(upstairs >= 4);
    }
}

fn places(region: &RegionalWorld) -> Vec<(&'static str, BuildingPlan)> {
    let mut plans = Vec::new();
    if let Some(site) = region.first_hotel() {
        plans.push(("hotel", site.plan().clone()));
    }
    if let Some(site) = region.medical_campuses().first() {
        plans.push(("hospital", site.building().clone()));
    }
    if let Some(site) = region
        .industrial_sites()
        .iter()
        .find(|s| s.mill_gallery().is_some())
    {
        let plan = region
            .buildings_in_chunk(site.id.chunk())
            .into_iter()
            .find(|p| p.id == site.id)
            .unwrap();
        plans.push(("mill", plan));
    }
    if let Some(station) = region.subway_stations().next() {
        plans.push(("station", station.building.clone()));
    }
    plans
}

#[test]
fn remote_hotel_hospital_mill_and_subway_routes_respect_real_floor_edges() {
    let mut covered = BTreeSet::new();
    let mut signed_levels = BTreeSet::new();
    for seed in [42, 573114] {
        let mut world = Sandbox::new_region(seed).unwrap();
        let actor = world.ensure_player_agent();
        let mut costs = WalkingCosts::default();
        costs.sync(&world);
        let handle = world.shared_worldgen();
        let WorldSource::Region(region) = handle.as_ref() else {
            unreachable!()
        };
        let original = world.player();
        for (name, building) in places(region) {
            let plan = building.resolved_storeys.as_deref().unwrap();
            let mut open = 0;
            let mut blocked = 0;
            let mut boundary = 0;
            let mut floors = 0;
            for floor in plan.floors.iter().filter(|f| f.level != 0) {
                let level = floor.level;
                let mut sampled = 0;
                let mut chunks = HashMap::new();
                for cell in floor
                    .cells
                    .iter()
                    .filter(|c| matches!(c.kind, FloorCellKind::Room(_)))
                {
                    let start = StoreyPosition {
                        point: cell.point,
                        level,
                    };
                    if !world.storey_is_walkable(plan, start) {
                        continue;
                    }
                    let map = chunks
                        .entry(cell.point.chunk())
                        .or_insert_with(|| world.build_nav_chunk(cell.point.chunk(), level));
                    let origin = cell.point.chunk().origin();
                    let x = (cell.point.x - origin.x) as usize;
                    let y = (cell.point.y - origin.y) as usize;
                    assert!(
                        map.is_walkable(x, y),
                        "{name} {seed} {start:?} missing from remote floor"
                    );
                    for (i, (dx, dy, _)) in nav::DIRS.into_iter().enumerate() {
                        let next = Point::new(cell.point.x + dx, cell.point.y + dy);
                        let cell_ok =
                            world.storey_is_walkable(plan, StoreyPosition { point: next, level });
                        let edge = floor.edge_between(cell.point, next);
                        let wall = edge.is_some_and(|e| {
                            matches!(e.kind, FloorEdgeKind::Wall | FloorEdgeKind::Window)
                        });
                        let door = edge
                            .is_some_and(|e| matches!(e.kind, FloorEdgeKind::Door { .. }))
                            || floor.cell(next) == Some(FloorCellKind::Door);
                        // Reuse one cache across buildings, chunks and signed
                        // levels. Hits and misses must see the same legal step.
                        let price = world.signed_step_cost(Some(actor), cell.point, next, level);
                        for _ in 0..2 {
                            assert_eq!(
                                costs.floor_cost(&world, actor, cell.point, next, level),
                                price,
                                "{seed} {name} {start:?} to {next:?}"
                            );
                        }
                        let guard = Sandbox::stair_side_blocks_on(plan, cell.point, next, level);
                        let passable = world
                            .signed_step_cost(None, cell.point, next, level)
                            .is_some();
                        if !door || wall {
                            assert_eq!(
                                passable,
                                cell_ok && !wall && !guard,
                                "{seed} {name} {start:?} to {next:?}"
                            );
                            assert_eq!(
                                map.can_step_dir(x, y, i),
                                passable,
                                "sealed partition map mismatch"
                            );
                        }
                        if passable {
                            open += 1;
                        } else {
                            blocked += 1;
                        }
                        if matches!(
                            floor.cell(next),
                            None | Some(FloorCellKind::Wall | FloorCellKind::Opening)
                        ) {
                            boundary += 1;
                            assert!(!passable);
                        }
                    }
                    sampled += 1;
                }
                if sampled > 0 {
                    signed_levels.insert(level);
                    floors += 1;
                }
            }
            if floors > 0 {
                assert!(
                    open > 0 && blocked > 0 && boundary > 0,
                    "{seed} {name}: {open} open, {blocked} blocked, {boundary} boundary edges"
                );
                covered.insert(name);
                eprintln!(
                    "seed {seed}, {name}, {floors} signed levels, {open} open and {blocked} blocked edges, including {boundary} floor boundaries"
                );
            }
            assert_eq!((world.player(), world.player_level()), (original, 0));
        }
    }
    for required in ["hotel", "hospital", "mill", "station"] {
        assert!(
            covered.contains(required),
            "missed {required} in {covered:?}"
        );
    }
    assert!(signed_levels.contains(&-1) && signed_levels.contains(&1));
}

#[test]
fn a_resident_uses_the_hotel_stairs_without_moving_the_observer() {
    let mut world = Sandbox::new_region(42).unwrap();
    let handle = world.shared_worldgen();
    let WorldSource::Region(region) = handle.as_ref() else {
        unreachable!()
    };
    let hotel = region.first_hotel().unwrap().plan();
    let plan = hotel.resolved_storeys.as_deref().unwrap();
    let flight = plan
        .stairs
        .iter()
        .find(|f| f.lower.level == 0 && f.upper.level == 1)
        .unwrap();
    let start = flight.lower.point;
    world.ensure_player_agent();
    let actor = world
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
        .unwrap();
    let original = (world.player(), world.player_level());
    assert!(!world.is_active_protagonist(actor));
    assert_eq!(world.agent_position(actor), flight.lower);
    assert_eq!(
        world.floor_leg(flight.lower, flight.upper),
        Some(FloorLeg::Stairs {
            landing: start,
            ascending: true
        })
    );
    world.set_resident_presence(flight.upper, true);
    assert!(!world.step_toward_fixture(actor, flight.upper));
    assert_eq!(world.agent_position(actor), flight.lower);
    world.set_resident_presence(flight.upper, false);
    assert!(world.step_toward_fixture(actor, flight.upper));
    let at = world.agent_position(actor);
    assert_eq!(at, flight.upper);
    let mut open = 0;
    for (dx, dy, _) in nav::DIRS {
        let next = Point::new(at.point.x + dx, at.point.y + dy);
        let cost = world.actor_step_cost(actor, at.point, next, next);
        assert_eq!(cost, world.signed_step_cost(Some(actor), at.point, next, 1));
        open += usize::from(cost.is_some());
    }
    assert!(open > 0);
    assert_eq!(
        world.operate_door_for(actor, at.point, true),
        crate::ActionResult::NoFeature
    );
    assert!(!world.door_open_at(at));
    let hospital = region.medical_campuses().first().unwrap().building();
    let other = hospital
        .resolved_storeys
        .as_ref()
        .unwrap()
        .stairs
        .iter()
        .find(|f| f.lower.level == 0)
        .unwrap()
        .upper;
    assert_eq!(
        world.floor_leg(at, other),
        Some(FloorLeg::Stairs {
            landing: at.point,
            ascending: false
        })
    );
    assert!(world.step_toward_fixture(actor, other));
    assert_eq!(world.agent_position(actor), flight.lower);
    assert_eq!((world.player(), world.player_level()), original);
}

#[test]
fn remote_guest_cannot_use_a_nearby_room_key_and_can_leave_from_inside() {
    let mut world = Sandbox::new_region(42).unwrap();
    world.ensure_player_agent();
    let handle = world.shared_worldgen();
    let WorldSource::Region(region) = handle.as_ref() else {
        unreachable!()
    };
    let site = &region.first_hotel().unwrap().site;
    let (door, outside) = (1..=7)
        .find_map(|level| {
            site.guest_rooms(42, level).into_iter().find_map(|room| {
                let at = StoreyPosition {
                    point: room.entrance,
                    level,
                };
                let out = StoreyPosition {
                    point: room.outside,
                    level,
                };
                (world.generated_private_lock(at) == Some((room.entrance, true))
                    && world.door_on_step(out, at) == Some(at)
                    && world.door_on_step(at, out) == Some(at))
                .then_some((at, out))
            })
        })
        .expect("a suite with a private latch");
    let visitor = world
        .agents
        .spawn(
            AgentKinematic {
                pos_x: outside.point.x,
                pos_y: outside.point.y,
                level: door.level,
                goal_x: door.point.x,
                goal_y: door.point.y,
                ..Default::default()
            },
            Default::default(),
        )
        .unwrap();
    let mut costs = WalkingCosts::default();
    costs.sync(&world);
    let price = |world: &Sandbox, costs: &mut WalkingCosts| {
        costs.floor_cost(world, visitor, outside.point, door.point, door.level)
    };
    assert_eq!(price(&world, &mut costs), None);
    assert_eq!(
        world.actor_step_cost(visitor, outside.point, door.point, door.point),
        None
    );
    assert_eq!(
        world.operate_door_for(visitor, door.point, true),
        crate::ActionResult::DoorLocked
    );
    assert!(!world.step_toward_fixture(visitor, door));
    assert_eq!(world.agent_position(visitor), outside);
    assert!(world.door_locked_at(door));
    // Put the same actor on the private side and verify the ordinary exit action.
    let km = world.agents.get_kinematic_mut(visitor).unwrap();
    km.pos_x = door.point.x;
    km.pos_y = door.point.y;
    let plan = world
        .signed_step_plan(Some(visitor), door.point, outside.point, door.level)
        .unwrap();
    assert_eq!(plan.closed_door, Some(door));
    assert!(world.step_toward_fixture(visitor, outside));
    assert!(world.door_open_at(door));
    assert!(!world.door_locked_at(door));
    assert_eq!(world.agent_position(visitor), outside);
    // A previous rejection must not survive the genuine inside exit.
    assert_eq!(
        price(&world, &mut costs),
        Some(nav::SIDEWALK_BASE_STEP_COST)
    );
}

#[test]
fn fitted_room_routes_turn_around_walls_and_actions_recheck_floor_capacity_and_utilities() {
    use crate::interaction_fx::InteractionVerb;
    use crate::routines::player_parity::PlayerFixtureActionKind;
    for seed in [42, 573114, 99173] {
        let mut world = Sandbox::new_region_version(seed, V3).unwrap();
        let handle = world.shared_worldgen();
        let WorldSource::Region(region) = handle.as_ref() else {
            unreachable!()
        };
        let mut exercised = 0;
        let mut detours = 0;
        for b in region.non_grid_towns().iter().flat_map(|t| &t.buildings) {
            if b.storeys < 2
                || !matches!(
                    b.role(),
                    Role::ApartmentBlock | Role::HotelLodging | Role::ClinicApothecary
                )
            {
                continue;
            }
            let fx = region.shared_town_interior(b.id).unwrap();
            let Some(toilet) = fx
                .toilets
                .iter()
                .find(|a| a.level == 1 && a.point != fx.stair_tile)
            else {
                continue;
            };
            if !world.move_near_outdoor(fx.approach, 0)
                || !world.can_step_between(fx.approach, fx.door)
            {
                continue;
            }
            let target = StoreyPosition {
                point: toilet.point,
                level: 1,
            };
            let prompt = world.player_usable_fixture_at_storey(target).unwrap();
            assert_eq!(prompt.kind, PlayerFixtureActionKind::Toilet);
            let player = world.ensure_player_agent();
            let mut drives = world.agents.drives_of(player);
            drives.bladder = 85;
            world.agents.set_drives(player, drives);
            assert!(!world.start_player_fixture_action(prompt).accepted);
            assert_eq!(world.agents.drives_of(player), drives);

            let visitor = world
                .agents
                .spawn(
                    AgentKinematic {
                        pos_x: fx.entry.x,
                        pos_y: fx.entry.y,
                        ..Default::default()
                    },
                    Default::default(),
                )
                .unwrap();
            let mut here = world.agent_position(visitor);
            for goal in fx
                .anchors
                .iter()
                .filter(|a| a.level == 1)
                .map(|a| StoreyPosition {
                    point: a.point,
                    level: 1,
                })
                .chain([target])
            {
                let mut visited = BTreeSet::new();
                while here != goal {
                    assert!(
                        visited.insert(here),
                        "loop towards {goal:?} in {:?}",
                        b.role()
                    );
                    assert!(
                        world.step_toward_fixture(visitor, goal),
                        "stalled at {here:?} approaching {goal:?} in {:?}",
                        b.role()
                    );
                    let next = world.agent_position(visitor);
                    if next.level == here.level {
                        assert!(fx.allows_step(here.level, here.point, next.point));
                        let dist =
                            |p: Point| p.x.abs_diff(goal.point.x) + p.y.abs_diff(goal.point.y);
                        detours += usize::from(
                            here.level == goal.level && dist(next.point) > dist(here.point),
                        );
                    } else {
                        assert_eq!((here.point, next.point), (fx.stair_tile, fx.stair_tile));
                    }
                    here = next;
                }
            }
            step_to(&mut world, fx.door);
            step_to(&mut world, fx.entry);
            walk_to(&mut world, fx.stair_tile);
            assert!(!world.start_player_fixture_action(prompt).accepted);
            assert!(world.use_stairs(true));
            let adjacent = fx
                .reachable_tiles(1)
                .filter(|&p| fx.allows_step(1, p, target.point))
                .min_by_key(|p| p.x.abs_diff(fx.stair_tile.x) + p.y.abs_diff(fx.stair_tile.y))
                .unwrap();
            walk_to(&mut world, adjacent);
            world.set_district_water(None, false);
            assert!(!world.start_player_fixture_action(prompt).accepted);
            assert_eq!(world.agents.drives_of(player).bladder, 85);
            world.set_district_water(None, true);
            assert!(world.start_fixture_action(visitor, prompt).accepted);
            let key = world
                .agent_routine(visitor)
                .unwrap()
                .claimed_affordance
                .unwrap();
            assert!(!world.start_player_fixture_action(prompt).accepted);
            assert!(
                world
                    .ai_affordances()
                    .get(key)
                    .unwrap()
                    .claimed_by
                    .contains(&visitor)
            );
            use crate::actions::{ActionOutcome, ActionVerb::MoveStep};
            let delta = (adjacent.x - target.point.x, adjacent.y - target.point.y);
            assert!(
                !world
                    .execute_actor_action(visitor, MoveStep { dx: 0, dy: 0 })
                    .is_ok()
            );
            assert_eq!(world.agent_fixture_use(visitor).unwrap().at, target);
            assert_eq!(
                world.execute_actor_action(
                    visitor,
                    MoveStep {
                        dx: delta.0,
                        dy: delta.1
                    }
                ),
                ActionOutcome::Moved(adjacent)
            );
            assert!(world.agent_fixture_use(visitor).is_none());
            assert_eq!(
                world.execute_actor_action(
                    visitor,
                    MoveStep {
                        dx: -delta.0,
                        dy: -delta.1
                    }
                ),
                ActionOutcome::Moved(target.point)
            );
            assert_eq!(world.agent_position(visitor), target);
            assert_eq!((world.player(), world.player_level()), (adjacent, 1));
            assert!(world.ai_affordances().get(key).unwrap().is_available());
            let outcome = world.start_player_fixture_action(prompt);
            assert!(outcome.accepted, "{outcome:?}");
            assert_eq!(world.agents.drives_of(player).bladder, 85);
            assert_eq!(world.agent_fixture_use(player).unwrap().at, target);
            let uses = world.agent_routine(player).unwrap().toiletry_uses;
            assert!(
                !world
                    .drain_interaction_fx()
                    .any(|e| e.verb == InteractionVerb::Flush)
            );
            assert!(!world.start_fixture_action(visitor, prompt).accepted);
            for mut loaded in [
                world
                    .restore_matching_json(&world.to_json().unwrap())
                    .unwrap(),
                world
                    .restore_matching_binary(&world.to_binary().unwrap())
                    .unwrap(),
            ] {
                assert_eq!(loaded.player_level(), 1);
                assert_eq!(loaded.player(), adjacent);
                assert_eq!(
                    loaded.agent_routine(player).unwrap().claimed_affordance,
                    Some(key)
                );
                assert!(!loaded.start_fixture_action(visitor, prompt).accepted);
                let duration = loaded
                    .agent_fixture_use(player)
                    .expect("occupied fitting")
                    .total_ticks;
                assert_eq!(
                    duration,
                    crate::routines::atomic::atomic_spec(
                        crate::routines::atomic::AtomicKind::UseToilet
                    )
                    .duration_ticks
                        + 2
                );
                for _ in 1..duration {
                    loaded.step_agent_routine_tick(player);
                }
                // Keep the stall until the operator has stood back up.
                assert_eq!(
                    loaded
                        .agent_fixture_use(player)
                        .expect("occupied fitting")
                        .remaining_ticks,
                    1
                );
                assert!(!loaded.start_fixture_action(visitor, prompt).accepted);
                loaded.step_agent_routine_tick(player);
                assert!(loaded.agent_fixture_use(player).is_none());
                assert!(loaded.player_active_fixture_action().is_none());
                assert_eq!(loaded.agents.drives_of(player).bladder, 0);
                let state = loaded.agent_routine(player).unwrap();
                assert_eq!(state.toiletry_uses, uses + 1);
                assert!(state.pending_wash_hands);
                let flushes: Vec<_> = loaded
                    .drain_interaction_fx()
                    .filter(|e| e.verb == InteractionVerb::Flush)
                    .map(|e| (e.actor, e.pos))
                    .collect();
                assert_eq!(flushes, [(player, target)]);
                assert!(loaded.ai_affordances().get(key).unwrap().is_available());
                assert!(loaded.start_fixture_action(visitor, prompt).accepted);
            }
            assert!(world.abort_agent_atomic(player, true));
            assert!(
                !world
                    .drain_interaction_fx()
                    .any(|e| e.verb == InteractionVerb::Flush)
            );
            assert_eq!(world.agents.drives_of(player).bladder, 85);
            assert_eq!(world.agent_routine(player).unwrap().toiletry_uses, uses);
            walk_to(&mut world, fx.stair_tile);
            assert!(world.use_stairs(false));
            walk_to(&mut world, fx.entry);
            step_to(&mut world, fx.door);
            step_to(&mut world, fx.approach);
            assert!(!world.start_player_fixture_action(prompt).accepted);
            exercised += 1;
            if exercised == 3 {
                break;
            }
        }
        eprintln!(
            "seed {seed} exercised {exercised} fitted interiors with {detours} steps away from the target"
        );
        assert_eq!(exercised, 3);
        assert!(detours > 0);
    }
}

mod setbacks;
