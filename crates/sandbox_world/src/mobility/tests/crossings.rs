//! Exercise a generated bridge through the ordinary actor and driving
//! interfaces. Only the initial survey placement is outside play.
use super::*;
use worldgen::regional::{ApproachStation, CableDeck, WorldFeatures};

fn landing_stations(world: &Sandbox, deck: CableDeck) -> [ApproachStation; 2] {
    let at = deck.anchor.chunk();
    let mut ends = [None, None];
    let radius = (deck.half_length as i32 + 500).div_euclid(worldgen::CHUNK_SIZE) + 1;
    for dz in -radius..=radius {
        for dx in -radius..=radius {
            let cc = ChunkCoord::new(at.x + dx, at.y + dz);
            for section in region(world).cable_approaches_in_chunk(cc) {
                if section.crossing == deck.id
                    && section.owner() == cc
                    && section.b.remaining < 1e-6
                {
                    assert!(
                        ends[usize::from(section.end > 0)]
                            .replace(section.b)
                            .is_none()
                    );
                }
            }
        }
    }
    let indexed = region(world).cable_banks(deck.id).unwrap();
    let surveyed = ends.map(Option::unwrap);
    assert_eq!(indexed.map(|s| s.center), surveyed.map(|s| s.center));
    surveyed
}

fn bank_stop(w: &Sandbox, end: ApproachStation) -> Point {
    let [x, z] = end.center;
    let [u, v] = end.tangent;
    (8..=54)
        .step_by(6)
        .find_map(|m| stop_near(w, [x + u * f64::from(m), z + v * f64::from(m)]))
        .unwrap_or_else(|| panic!("{} no reachable bank stop {end:?}", w.seed()))
}

fn visit_promenade(w: &mut Sandbox, deck: CableDeck) {
    let anchor = deck.anchor;
    assert!(!w.is_walkable(anchor), "median");
    let mut rail = false;
    let mut walked = false;
    for i in -24..=24 {
        for side in [-1., 1.] {
            let [x, z] = deck.world(side * 7.25, f64::from(i));
            let pos = Point::new(x.round() as i32, z.round() as i32);
            let Some(on_walk) = region(w).cable_at(pos) else {
                continue;
            };
            if !on_walk.promenade || !on_walk.walkable() {
                continue;
            }
            assert!(w.is_walkable(pos));
            assert!(!w.is_motor_drivable_surface_for_route(pos, VehicleKind::Car));
            for (dx, dz) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                let next = Point::new(pos.x + dx, pos.y + dz);
                let other = region(w).cable_at(next);
                if other.is_none_or(|hit| !hit.walkable()) {
                    assert!(!w.can_step_terrain(pos, next));
                    assert!(w.agent_ground_step_cost_for_goal(pos, next, next).is_none());
                    rail = true;
                } else if !walked && other.is_some_and(|hit| hit.promenade) {
                    assert!(w.restore_position(StoreyPosition {
                        point: pos,
                        level: 0
                    }));
                    assert!(w.agent_ground_step_cost_for_goal(pos, next, next).is_some());
                    assert!(w.step(dx, dz) && w.player() == next);
                    walked = true;
                }
            }
        }
    }
    assert!(rail && walked);
}

#[test]
fn ordinary_bank_to_bank_driving_and_footway_access() {
    for seed in [42, 573114, 99173] {
        let mut f = WorldFeatures::for_version(V3);
        f.megaprojects = true;
        let mut w = Sandbox::new_region_with_features(seed, V3, f).unwrap();
        let decks: Vec<_> = region(&w)
            .megaprojects()
            .iter()
            .filter_map(|m| m.cable_deck())
            .collect();
        assert!(!decks.is_empty());
        for deck in decks {
            visit_promenade(&mut w, deck);
            let ends = landing_stations(&w, deck);
            let [a, b] = ends.map(|r| StoreyPosition {
                point: Point::new(r.center[0].round() as i32, r.center[1].round() as i32),
                level: 0,
            });
            let chain = w
                .hpa_graph()
                .find_route(a, b, LongRouteMode::Car.allowed_hpa_mask())
                .unwrap();
            assert_eq!(chain.iter().map(|s| s.pos).collect::<Vec<_>>(), [a, b]);
            let [start, goal] = ends.map(|r| bank_stop(&w, r));
            let access = w.curb_access(start, VehicleKind::Car).unwrap();
            let mut route = w
                .plan_long_horizon_route(start, goal, LongRouteMode::Car)
                .unwrap_or_else(|| {
                    panic!(
                        "{seed} no route between {start:?} and {goal:?} via {:?}",
                        deck.anchor
                    )
                });
            assert_eq!((start, goal), (route.start, route.goal));
            // A stale final waypoint in the divider must not silently
            // become the last reachable road cell, even a few metres away.
            let [x, z] = deck.world(3., 0.);
            let lane = Point::new(x.round() as i32, z.round() as i32);
            let mut blocked = route.clone();
            blocked.goal = deck.anchor;
            blocked.macro_waypoints = vec![lane, deck.anchor];
            blocked.macro_cursor = 1;
            blocked.local_window.clear();
            w.refill_corridor_window(&mut blocked, lane);
            assert_eq!(blocked.goal, deck.anchor);
            assert!(!blocked.is_finished(lane));
            assert!(w.restore_position(StoreyPosition {
                point: access.pedestrian_exit,
                level: 0
            }));
            let id = w
                .parking
                .ensure_curb_vehicle(start, access.facing, VehicleKind::Car);
            assert!(w.board_vehicle_for(AgentId(0), id));
            let mut driven = 0;
            let mut elevated = 0;
            let mut crossed = false;
            let mut prev = None;
            let mut min_margin = f32::INFINITY;
            let mut visited = std::collections::BTreeSet::from([w.player()]);
            while w.player() != goal && driven < 1500 {
                let p = w.player();
                let q=w.next_corridor_step(&mut route).unwrap_or_else(||panic!(
                    "{seed} via {:?} from {start:?} to {goal:?} stalled at {p:?} after {driven} m, route target {:?}",deck.anchor,route.goal));
                let result = w.drive_vehicle_step(q.x - p.x, q.y - p.y);
                assert!(result.moved(), "{seed} {p:?} -> {q:?} {result:?}");
                assert_eq!(w.player(), q);
                assert!(
                    visited.insert(q),
                    "{seed} doubled back to {q:?} after {driven} m"
                );
                assert_eq!(route.goal, goal);
                if let Some(hit) = region(&w).cable_at(q) {
                    assert_eq!(w.tile(q).terrain, worldgen::Terrain::Bridge);
                    assert_eq!(w.effective_building_id_at(q), None);
                    let (lat, s) = deck.local(f64::from(q.x), f64::from(q.y));
                    crossed |= s.abs() < 1. && lat.abs() < deck.road_half_width();
                    if let Some((id, side)) = hit.divider {
                        assert_eq!(deck.id, id);
                        if let Some(earlier) = prev {
                            assert_eq!(side, earlier, "crossed the median");
                        }
                        prev = Some(side);
                    }
                    min_margin = min_margin.min(hit.motor_margin_m);
                    assert!(!hit.promenade && hit.motor_margin_m >= 1.06);
                    elevated += 1;
                }
                driven += 1;
            }
            assert_eq!(w.player(), goal);
            assert_eq!(route.remaining_distance_m(goal), 0);
            assert!(
                crossed && elevated > 200,
                "{seed} missed the span ({driven}m, {elevated} on deck)"
            );
            assert!(
                matches!(w.alight_current_vehicle(), VehicleBoardAction::Alighted{vehicle_id,parked_at,..} if vehicle_id==id && parked_at==goal)
            );
            assert!(w.is_walkable(w.player()));
            eprintln!(
                "{seed} via {:?} drove {driven} m, deck {elevated} m, minimum motorway margin {min_margin:.3} m",
                deck.anchor
            );
        }
    }
}
