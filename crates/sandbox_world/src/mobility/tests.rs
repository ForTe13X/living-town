use super::*;
mod clearance;
mod crossings;
use crate::{VehicleBoardAction, agents::AgentId, nav::LongRouteMode};
use worldgen::{ChunkCoord, PCG_V3_REGION_GENERATOR_VERSION as V3, regional::RegionalWorld};

fn region(w: &Sandbox) -> &RegionalWorld {
    let WorldSource::Region(r) = w.worldgen() else {
        panic!("expected region")
    };
    r
}

#[test]
fn final_town_pavement_overrides_the_grid_under_it() {
    for seed in [42, 573114, 99173] {
        let w = Sandbox::new_region_version(seed, V3).unwrap();
        let r = region(&w);
        let center = r.non_grid_start_point().chunk();
        let mut hidden = 0;
        let mut walks = 0;
        let mut false_stops = 0;
        let mut curbs = 0;
        for z in -2..=2 {
            for x in -2..=2 {
                let coord = ChunkCoord::new(center.x + x, center.y + z);
                let orig = coord.origin();
                let s = r.street_surface(coord, None);
                let footprint = r.street_footprint(coord);
                for dz in 0..worldgen::CHUNK_SIZE {
                    for dx in 0..worldgen::CHUNK_SIZE {
                        let p = Point::new(orig.x + dx, orig.y + dz);
                        let c = s.contact_local(dx as f32, dz as f32);
                        if w.is_bridge_tile(p) {
                            continue;
                        }
                        if c.is_some_and(|c| {
                            matches!(
                                c.kind,
                                PavingKind::Sidewalk | PavingKind::Curb | PavingKind::Alley
                            )
                        }) {
                            walks += 1;
                            for k in [VehicleKind::Car, VehicleKind::Rv] {
                                assert!(
                                    !w.is_motor_drivable_surface_for_route(p, k),
                                    "{seed} {p:?} {c:?}"
                                );
                            }
                            if false_stops < 5
                                && [(0, -1), (1, 0), (0, 1), (-1, 0)]
                                    .into_iter()
                                    .any(|(x, y)| {
                                        w.can_drive_vehicle_kind_between(
                                            p,
                                            Point::new(p.x + x, p.y + y),
                                            VehicleKind::Car,
                                        )
                                    })
                            {
                                assert!(w.curb_access(p, VehicleKind::Car).is_none());
                                false_stops += 1;
                            }
                        } else if c.is_none()
                            && r.tile(p).terrain == Terrain::Road
                            && footprint.covers(p, Terrain::Road)
                            && r.building_id_at(p).is_none()
                        {
                            hidden += 1;
                            assert_eq!(w.tile(p).terrain, Terrain::Grass);
                            assert!(!w.is_motor_drivable_surface_for_route(p, VehicleKind::Car));
                        } else if curbs < 10
                            && c.is_some_and(|c| c.motor_margin_m >= 1.0)
                            && let Some(stop) = w.curb_access(p, VehicleKind::Car)
                        {
                            assert!(stop.directions > 0 && w.is_walkable(stop.pedestrian_exit));
                            curbs += 1;
                        }
                    }
                }
            }
        }
        eprintln!(
            "seed {seed}, {hidden} hidden, {walks} pedestrian tiles, {false_stops} false stops, {curbs} usable"
        );
        assert!(hidden > 0 && walks > 0 && curbs > 0);
    }
}

fn stop_near(world: &Sandbox, coords: [f64; 2]) -> Option<Point> {
    let p = Point::new(coords[0].round() as i32, coords[1].round() as i32);
    for rad in 0i32..=8 {
        for dz in -rad..=rad {
            for dx in -rad..=rad {
                if dx.abs().max(dz.abs()) != rad {
                    continue;
                }
                let cand = Point::new(p.x + dx, p.y + dz);
                if world
                    .curb_access(cand, VehicleKind::Car)
                    .is_some_and(|access| access.directions >= 2)
                {
                    return Some(cand);
                }
            }
        }
    }
    None
}

#[test]
fn ordinary_drive_reaches_street_from_both_highway_directions() {
    for seed in [42, 573114, 99173] {
        let mut w = Sandbox::new_region_version(seed, V3).unwrap();
        for forward in [false, true] {
            let g = region(&w)
                .town_gateways()
                .iter()
                .find(|g| {
                    let [x, z] = g.points[0];
                    let [a, b] = *g.points.last().unwrap();
                    (g.settlement < g.neighbor) == forward && (x - a).hypot(z - b) > 60.
                })
                .unwrap()
                .clone();
            let start = stop_near(&w, g.points[0]).unwrap_or_else(|| panic!("no entry {g:?}"));
            let goal =
                stop_near(&w, *g.points.last().unwrap()).unwrap_or_else(|| panic!("no stop {g:?}"));
            let mut route = w
                .plan_long_horizon_route(start, goal, LongRouteMode::Car)
                .expect("road connection");
            assert_eq!((route.start, route.goal), (start, goal));
            let access = w.curb_access(start, VehicleKind::Car).unwrap();
            let id = w
                .parking
                .ensure_curb_vehicle(start, access.facing, VehicleKind::Car);
            assert!(
                w.restore_position(StoreyPosition {
                    point: access.pedestrian_exit,
                    level: 0
                }),
                "validated door blocked by the parked car at {start:?} with {access:?}"
            );
            assert_eq!(w.nearby_drivable_vehicle(2).unwrap().id, id);
            assert!(w.board_vehicle_for(AgentId(0), id));
            let mut meters = 0;
            let mut on_town_street = 0;
            let mut closest = f64::INFINITY;
            while w.player() != goal && meters < 1500 {
                let p = w.player();
                let next = w.next_corridor_step(&mut route).unwrap_or_else(|| {
                    panic!("seed {seed} stalled after {meters} steps at {p:?} towards {goal:?} on {g:?}")
                });
                assert!(w.drive_vehicle_step(next.x - p.x, next.y - p.y).moved());
                let (x, z) = (f64::from(next.x), f64::from(next.y));
                let r = region(&w);
                if let Some(hit) = r.street_contact(x, z, w.pinned_legacy_building()) {
                    assert!(matches!(hit.kind, PavingKind::Asphalt | PavingKind::Gutter));
                    on_town_street += 1;
                }
                let obs = w.street_obstacles(next.chunk());
                closest = closest.min(obs.car_distance(x, z));
                let hint = [f64::from(next.x - p.x), f64::from(next.y - p.y)];
                let [tx, tz] = r.road_tangent_at(next, hint).unwrap_or(hint);
                assert!(!obs.overlaps_vehicle(
                    OrientedBox {
                        center: [x, z],
                        angle_rad: tz.atan2(tx),
                        half_extents: [2.3, 1.0]
                    },
                    0.03
                ));
                meters += 1;
            }
            assert_eq!(w.player(), goal);
            assert!(on_town_street >= 30 && closest >= 1.04);
            assert!(
                matches!(w.alight_current_vehicle(),VehicleBoardAction::Alighted{parked_at,..} if parked_at==goal)
            );
            assert!(w.is_walkable(w.player()));
            eprintln!(
                "seed {seed} link {} to {} drove {meters}m, {on_town_street}m on street, gap {closest:.2}m",
                g.neighbor, g.settlement
            );
        }
    }
}

#[test]
fn station_stops_have_an_incoming_road_and_a_walk_after_parking() {
    let mut isolated = 0;
    let kind = VehicleKind::Car;
    for seed in [42, 573114, 99173] {
        let mut w = Sandbox::new_region_version(seed, V3).unwrap();
        let portals: Vec<_> = region(&w)
            .landmarks()
            .all()
            .iter()
            .filter(|l| l.kind == worldgen::LandmarkKind::SurfaceRailStation)
            .map(|l| l.arrival_portal)
            .collect();
        let (start, _) = w
            .nearest_curb(region(&w).non_grid_start_point(), 96, kind)
            .expect("town road");
        let mut reached = 0;
        for portal in portals {
            if !w.is_walkable(portal) {
                continue;
            }
            let Some((end, access)) =
                w.trip_curb(portal, 64, kind, Some(portal), |_, _| Some((0, ())))
            else {
                continue;
            };
            assert!(w.road_endpoints_open(start, end, kind));
            assert_eq!(w.curb_access(end, kind), Some(access));
            reached += 1;

            // A driveway may admit a local manoeuvre while having no
            // incoming road. Keep local controls legal and reject the trip.
            let local = (0..=14i32).find_map(|r| {
                (-r..=r).find_map(|dy| {
                    (-r..=r)
                        .filter(|dx| dx.abs().max(dy.abs()) == r)
                        .find_map(|dx| {
                            let p = Point::new(portal.x + dx, portal.y + dy);
                            w.curb_access(p, kind).map(|_| p)
                        })
                })
            });
            if let Some(local) = local
                && local != end
                && start.x.abs_diff(local.x) + start.y.abs_diff(local.y) > 512
                && !w.road_endpoints_open(start, local, kind)
            {
                isolated += 1;
                assert!(
                    w.plan_long_horizon_route(start, local, LongRouteMode::Car)
                        .is_none()
                );
            }
        }
        eprintln!("seed {seed} connected station arrivals {reached}");
        assert!(reached >= 3);
    }
    assert!(isolated > 0, "sample at least one isolated driveway");
}

#[test]
fn successive_vehicle_visits_leave_two_distinct_reusable_bays() {
    use crate::VehicleCutawayKind::{Car, Rv};
    for seed in [573114, 42, 99173, 731, 13] {
        let mut world = Sandbox::new(seed);
        world.populate_regional_living_world(32);
        for kind in [Car, Rv, Car, Rv] {
            assert!(world.board_showcase_vehicle(kind), "{seed} {kind:?}");
            assert_eq!(world.vehicle_cutaway_target(), Some(kind));
            let active = world
                .parking
                .vehicles
                .values()
                .filter(|v| v.in_use_by.is_some())
                .count();
            assert_eq!(active, 1);
        }
        world.exit_showcase_vehicle();
        assert_eq!(world.vehicle_cutaway_target(), None);
        let survey: Vec<_> = world
            .parking
            .vehicles
            .values()
            .filter(|v| v.owner_household.is_none())
            .copied()
            .collect();
        assert_eq!(survey.len(), 2);
        let body = |v: &crate::nav::ParkedVehicle| {
            let (center, forward) = world.curb_frame(v.parked_at, v.kind, v.facing, true);
            OrientedBox {
                center,
                half_extents: v.kind.road_half_extents(),
                angle_rad: forward[1].atan2(forward[0]),
            }
        };
        assert!(!worldgen::obb_overlaps_sat(
            body(&survey[0]),
            body(&survey[1]),
            0.25
        ));
        for mut loaded in [
            world
                .restore_matching_json(&world.to_json().unwrap())
                .unwrap(),
            world
                .restore_matching_binary(&world.to_binary().unwrap())
                .unwrap(),
        ] {
            for &v in &survey {
                assert_eq!(
                    v.bay_id.map(|id| loaded.parking.bays[&id].at),
                    Some(v.parked_at)
                );
                let door = loaded.vehicle_entrance(v).expect("exit remains open");
                assert!(loaded.move_near_outdoor(door, 0));
                assert!(loaded.board_vehicle_for(loaded.active_protagonist_id(), v.id));
                assert!(matches!(loaded.alight_current_vehicle(),
                    VehicleBoardAction::Alighted { player_at, .. } if player_at == door));
                assert_eq!(loaded.parking.vehicles[&v.id].bay_id, v.bay_id);
            }
        }
    }
}

#[test]
fn a_blocked_exit_cannot_drop_vehicle_custody_or_start_a_second_ride() {
    use crate::VehicleCutawayKind::{Car, Rv};
    let mut world = Sandbox::new(42);
    assert!(world.board_showcase_vehicle(Car));
    let driver = world.active_protagonist_id();
    let id = world.active_car().unwrap();
    let stop = world.player();
    let bike = world.parking.spawn_vehicle(
        VehicleKind::Bicycle,
        None,
        None,
        Point::new(stop.x + 1, stop.y),
    );
    assert_eq!(
        world.alight_current_vehicle(),
        VehicleBoardAction::BlockedExit
    );
    assert!(!world.board_showcase_vehicle(Rv));
    world.exit_showcase_vehicle();
    assert_eq!(world.active_car(), Some(id));
    assert_eq!(world.player(), stop);
    assert_eq!(world.parking.vehicles[&id].in_use_by, Some(driver));
    assert_eq!(world.parking.vehicles.len(), 2);
    assert!(
        world
            .parking
            .alight_vehicle(bike, Point::new(stop.x + 12, stop.y), None)
    );
    world.exit_showcase_vehicle();
    assert_eq!(world.vehicle_cutaway_target(), None);
    assert_eq!(world.parking.vehicles[&id].in_use_by, None);
}
