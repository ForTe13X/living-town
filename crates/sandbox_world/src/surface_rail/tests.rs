#![allow(clippy::unwrap_used)]
use super::*;
use crate::{
    WORLD_TICK,
    agents::AgentKinematic,
    nav::{HpaGraph, PortalKind, TravelMode},
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use worldgen::{
    PCG_V3_REGION_GENERATOR_VERSION as V3,
    regional::{RegionalWorld, StationAccess},
};

fn district(seed: u64) -> RegionalWorld {
    RegionalWorld::load_or_build_cached(seed, V3).unwrap()
}

fn walk_to(w: &mut Sandbox, target: Point) -> usize {
    let start = w.player();
    let mut queue = VecDeque::from([start]);
    let mut from = BTreeMap::from([(start, start)]);
    while let Some(p) = queue.pop_front() {
        if p == target {
            break;
        }
        for (x, z, _) in crate::nav::DIRS {
            let q = Point::new(p.x + x, p.y + z);
            if q.x.abs_diff(target.x).max(q.y.abs_diff(target.y)) > 65 {
                continue;
            }
            if !from.contains_key(&q) && w.can_step_between(p, q) {
                queue.push_back(q);
                from.insert(q, p);
            }
        }
    }
    assert!(
        from.contains_key(&target),
        "{} {start:?} cannot reach platform {target:?}",
        w.seed()
    );
    let mut back = Vec::new();
    let mut p = target;
    while p != start {
        back.push(p);
        p = from[&p];
    }
    for q in back.iter().rev() {
        let here = w.player();
        assert!(w.step(q.x - here.x, q.y - here.y));
    }
    back.len()
}

fn stop(r: &RegionalWorld, id: Point) -> StationAccess {
    *r.station_accesses()
        .iter()
        .find(|a| a.station.id == id)
        .unwrap()
}

#[test]
fn every_passenger_edge_serves_a_walkable_platform_on_a_distinct_schedule() {
    for seed in [42, 573114, 99173] {
        let r = district(seed);
        let access = r.station_accesses().to_vec();
        let graph = HpaGraph::build_from_region(&r);
        let mut stations = BTreeSet::new();
        let mut edges = BTreeSet::new();
        for i in 0..graph.node_count() as u32 {
            let here = graph.node(i).unwrap();
            if here.kind != PortalKind::SurfaceRailStation {
                continue;
            }
            assert!(stations.insert(here.pos.point));
            assert!(access.iter().any(|a| a.boarding == here.pos.point));
            for e in graph.edges_from(i) {
                assert!(!matches!(e.mode, TravelMode::Car | TravelMode::Rv));
                if e.mode != TravelMode::Rail {
                    continue;
                }
                let there = graph.node(e.to).unwrap();
                assert_eq!(there.kind, PortalKind::SurfaceRailStation);
                edges.insert((here.pos.point, there.pos.point, e.cost));
            }
        }
        assert_eq!(stations.len(), access.len());
        let services = r.passenger_services();
        assert_eq!(edges.len(), 2 * services.len());
        for s in services {
            let points = s.stops.map(|p| stop(&r, p).boarding);
            let ticks = service_ticks(s.length_m, services.len()) as u32;
            for i in 0..=1 {
                assert!(edges.remove(&(points[i], points[1 - i], ticks)));
                let [a, b] =
                    [points[i], points[1 - i]].map(|point| StoreyPosition { point, level: 0 });
                let route = graph.find_route(a, b, TravelMode::Rail.bit()).unwrap();
                assert_eq!(route.len(), 2);
                assert_eq!(route[1].cumulative_cost, ticks);
            }
        }
        drop(graph);
        let mut w = Sandbox::from_region_near_outdoor(r, access[0].street, 0).unwrap();
        let mut steps = 0;
        let mut calls = 0;
        for a in &access {
            let id = a.station.id;
            assert!(
                w.move_near_outdoor(a.street, 0),
                "{seed} street {:?}",
                a.street
            );
            steps += walk_to(&mut w, a.boarding);
            let (line, slot) = w.nearby_surface_rail().unwrap();
            let WorldSource::Region(r) = w.worldgen() else {
                unreachable!()
            };
            let services: Vec<_> = r
                .passenger_services()
                .iter()
                .filter(|s| s.stops.contains(&id))
                .collect();
            let eta = w.surface_rail_eta(line, slot).unwrap();
            let mut departures = BTreeSet::new();
            for service in &services {
                let trip = SurfaceTrip::resolve(w.worldgen(), service.id).unwrap();
                let i = trip.stops.iter().position(|p| *p == id).unwrap();
                let wait = trip.arrival_ticks(0, i);
                assert!(wait >= eta);
                assert_eq!(trip.anchor(wait), id);
                assert_eq!(trip.berth(wait), Some(i));
                assert_eq!(trip.arrival_ticks(wait, i), 0);
                let next = trip.arrival_ticks(wait, 1 - i);
                assert_eq!(
                    next,
                    service_ticks(service.length_m, r.passenger_services().len())
                );
                assert_eq!(trip.anchor(wait + next), service.stops[1 - i]);
                assert_eq!(trip.berth(wait + next), Some(1 - i));
                for repeat in 0..=3 {
                    let opens = wait + repeat * next * 2;
                    for tick in opens..opens + 8 {
                        assert!(
                            departures.insert(tick),
                            "{seed} simultaneous trains {tick} {id:?}"
                        );
                        assert_eq!(trip.berth(tick), Some(i));
                    }
                    assert_eq!(trip.berth(opens + 8), None);
                }
                calls += 1;
            }
            assert_eq!(r.passenger_service(line).unwrap().stops[slot], id);
        }
        eprintln!(
            "{seed} {} platforms, {steps} walked steps, {calls} directed passenger edges",
            stations.len()
        );
    }
}

fn elapse(w: &mut Sandbox, mut ticks: u64) {
    let now = w.inhabitant_tick();
    let target = now + ticks;
    while ticks > 0 {
        let dt = ticks.min(2048);
        w.advance_time(WORLD_TICK * (dt as u32));
        ticks -= dt;
    }
    assert_eq!(w.inhabitant_tick(), target);
}

fn visitor(w: &mut Sandbox, p: Point) -> AgentId {
    w.agents
        .spawn(
            AgentKinematic {
                pos_x: p.x,
                pos_y: p.y,
                ..Default::default()
            },
            Default::default(),
        )
        .unwrap()
}

fn assert_riding(world: &Sandbox, line: Point, other: AgentId) {
    let pose = world.surface_rail_pose(line).unwrap();
    assert_eq!(world.player(), pose.anchor);
    assert_eq!(world.riding_surface_rail(), Some(line));
    assert_eq!(pose.passengers, 2);
    for id in [world.active_protagonist_id(), other] {
        let k = world.agents.get_kinematic(id).unwrap();
        assert_eq!(
            k.flags & (FLAG_IN_TRANSIT | FLAG_SEATED),
            FLAG_IN_TRANSIT | FLAG_SEATED
        );
        assert_eq!(Point::new(k.pos_x, k.pos_y), pose.anchor);
    }
}

#[test]
fn ride_a_branch_and_return_to_the_street_without_losing_passengers_on_save() {
    use SurfaceRailAction::*;
    for (seed, ordinal) in [(42, 0), (573114, 3), (99173, 7)] {
        let r = district(seed);
        let service = &r.passenger_services()[ordinal];
        let [origin, destination] = service.stops.map(|s| stop(&r, s));
        let (line, original) = (service.id, service.original);
        let mut w = Sandbox::from_region_near_outdoor(r, origin.street, 0).unwrap();
        w.ensure_player_agent();
        assert_eq!(w.board_surface_rail_at(line, 0, true), NotAtStop);
        assert_eq!(w.player(), origin.street);
        let steps = walk_to(&mut w, origin.boarding);
        assert_eq!(w.board_surface_rail_at(line, 1, false), NotAtStop);
        assert_eq!(w.board_surface_rail_at(line, 42, true), NotAtStop);
        let wait = w.surface_rail_eta(line, 0).unwrap();
        if wait > 0 {
            assert_eq!(w.board_surface_rail(line), DoorsClosed);
            elapse(&mut w, wait);
        }
        let p = origin
            .station
            .at(1, origin.station.local(origin.boarding)[1]);
        let other = visitor(&mut w, p);
        assert_eq!(w.nearby_surface_rail(), Some((line, 0)));
        assert_eq!(w.board_surface_rail(line), Boarded);
        assert_eq!(w.board_surface_rail_for(other, line), Boarded);
        assert_eq!(w.board_surface_rail_for(other, line), AlreadyRiding);
        assert_riding(&w, line, other);
        assert!(!w.step(1, 0));
        w.set_district_utilities(false, true);
        let running = w.surface_rail_eta(line, 1).unwrap() / 2;
        elapse(&mut w, running);
        w.advance_time(WORLD_TICK / 2);
        assert!(!w.can_alight_surface_rail());
        assert_eq!(w.alight_surface_rail(), DoorsClosed);
        assert_eq!(w.alight_surface_rail_for(other), DoorsClosed);
        assert_riding(&w, line, other);
        let pose = w.surface_rail_pose(line).unwrap();
        assert_ne!(pose.anchor, origin.station.id);
        let json = w.to_json().unwrap();
        let binary = w.to_binary().unwrap();
        for loaded in [
            w.restore_matching_json(&json).unwrap(),
            w.restore_matching_binary(&binary).unwrap(),
        ] {
            assert_riding(&loaded, line, other);
            assert_eq!(loaded.surface_rail_pose(line), Some(pose));
        }
        let mut invalid: serde_json::Value = serde_json::from_str(&json).unwrap();
        invalid["surface_rail_ride"]["boarded_at"] = serde_json::json!(2);
        assert!(w.restore_matching_json(&invalid.to_string()).is_err());
        let legacy = SurfaceTrip::new(original).anchor(w.inhabitant_tick());
        assert_ne!(legacy, w.player());
        invalid["surface_rail_ride"]["boarded_at"] = serde_json::json!(0);
        invalid["player"] = serde_json::json!(legacy);
        let refitted = w.restore_matching_json(&invalid.to_string()).unwrap();
        assert_riding(&refitted, line, other);

        let mut loaded = w.restore_matching_binary(&binary).unwrap();
        let left = loaded.surface_rail_eta(line, 1).unwrap();
        elapse(&mut loaded, left - 1);
        assert_eq!(loaded.alight_surface_rail(), DoorsClosed);
        elapse(&mut loaded, 1);
        assert_riding(&loaded, line, other);
        assert_eq!(loaded.player(), destination.station.id);
        assert!(loaded.can_alight_surface_rail());
        assert_eq!(loaded.alight_surface_rail_for(other), Alighted);
        assert_eq!(loaded.alight_surface_rail(), Alighted);
        assert!(destination.station.boarding_strip(loaded.player()));
        let k = loaded.agents.get_kinematic(other).unwrap();
        let npc = Point::new(k.pos_x, k.pos_y);
        assert!(destination.station.boarding_strip(npc));
        assert_ne!(npc, loaded.player());
        assert_eq!(k.flags & (FLAG_IN_TRANSIT | FLAG_SEATED), 0);
        assert_eq!(loaded.nearby_surface_rail(), Some((line, 1)));
        let end = walk_to(&mut loaded, destination.street);
        assert_eq!(loaded.surface_rail_pose(line).unwrap().passengers, 0);
        eprintln!(
            "{seed} branch {ordinal}: {steps}+{end} steps, {wait} ticks waiting and {} travelling, one NPC, two formats",
            running + left
        );
    }
}

#[test]
fn full_platform_does_not_eject_passengers_and_remote_rail_blocks_follow_the_clock() {
    use SurfaceRailAction::*;
    let r = district(42);
    let service = &r.passenger_services()[0];
    let line = service.id;
    let [a, b] = service.stops.map(|id| stop(&r, id));
    let mut w = Sandbox::from_region_near_outdoor(r, a.boarding, 0).unwrap();
    w.ensure_player_agent();
    let agent = visitor(&mut w, a.boarding);
    assert_eq!(w.board_surface_rail_for(agent, line), Boarded);
    assert_eq!(w.board_surface_rail(line), Boarded);
    for x in -6..=6 {
        for z in [-4, -3, -2, 2, 3, 4] {
            visitor(&mut w, a.station.at(x, z));
        }
    }
    assert!(!w.can_alight_surface_rail());
    assert_eq!(w.alight_surface_rail(), PlatformOccupied);
    assert_eq!(w.alight_surface_rail_for(agent), PlatformOccupied);
    assert_riding(&w, line, agent);
    let ticks = w.surface_rail_eta(line, 1).unwrap();
    elapse(&mut w, ticks);
    assert_eq!(w.alight_surface_rail(), Alighted);
    assert_eq!(w.player(), b.boarding);
    elapse(&mut w, ticks / 2);
    let mut loaded = w.restore_matching_binary(&w.to_binary().unwrap()).unwrap();
    assert!(loaded.lazy_chunk_count() > 0);
    assert!(loaded.agents.is_alive(agent));
    let before = loaded.surface_rail_pose(line).unwrap().anchor;
    elapse(&mut loaded, 61);
    let now = loaded.surface_rail_pose(line).unwrap().anchor;
    let k = loaded.agents.get_kinematic(agent).unwrap();
    assert_ne!(before, now);
    assert_eq!(Point::new(k.pos_x, k.pos_y), now);
}
