use super::*;
use crate::{PCG_V3_REGION_GENERATOR_VERSION as V3, regional::WorldFeatures};
use rustc_hash::FxHashSet;

#[test]
fn street_cars_keep_one_owner_and_clear_entrances_on_both_sides_of_seams() {
    for seed in [42, 573114, 99173] {
        let world = RegionalWorld::load_or_build_cached(seed, V3).expect("regional streets");
        let focus = world.non_grid_start_point().chunk();
        let mut cells = FxHashSet::default();
        let mut cars = Vec::<PlannedCar>::new();
        let mut crossings = Vec::new();
        let now = std::time::Instant::now();
        for dy in -4..=4 {
            for dx in -4..=4 {
                let coord = ChunkCoord::new(focus.x + dx, focus.y + dy);
                let plan = world.street_plan(coord, None);
                assert!(Arc::ptr_eq(&plan, &world.street_plan(coord, None)));
                for cw in &plan.crossings {
                    if Point::new(cw.center[0].floor() as i32, cw.center[1].floor() as i32).chunk()
                        == coord
                    {
                        crossings.push(*cw);
                    }
                }
                for fx in &plan.fixtures {
                    assert!(
                        plan.clearance
                            .iter()
                            .all(|p| (p[0] - fx.center[0]).hypot(p[1] - fx.center[1]) >= 4.5)
                    );
                }
                for car in &plan.cars {
                    assert_eq!(car.cell.chunk(), coord);
                    assert!(cells.insert(car.cell));
                    assert!(!world.is_restricted_vehicle_zone(car.cell));
                    assert!(
                        plan.clearance
                            .iter()
                            .all(|p| (p[0] - car.center[0]).hypot(p[1] - car.center[1]) >= 6.0)
                    );
                    if car.curb_id.is_some() {
                        for other in cars.iter().filter(|c| c.curb_id.is_some()) {
                            let gap = (other.center[0] - car.center[0])
                                .hypot(other.center[1] - car.center[1]);
                            assert!(
                                gap >= 5.8,
                                "{seed} gap {gap} m between {car:?} and {other:?}"
                            );
                        }
                    }
                    cars.push(*car);
                }
                for rv in &plan.rv_sites {
                    assert_eq!(rv.center.chunk(), coord);
                    assert!(cells.insert(rv.center));
                }
            }
        }
        eprintln!(
            "seed {seed}, 81 plans, {} parked vehicles in {:?}",
            cells.len(),
            now.elapsed()
        );
        assert!(cars.iter().any(|c| c.curb_id.is_some()));
        assert!(!crossings.is_empty());
        for car in &cars {
            let envelope = OrientedBox {
                center: car.center,
                angle_rad: car.angle_rad,
                half_extents: [2.30, 1.],
            };
            assert!(!world.obstructs_entrance(envelope, None), "{seed} {car:?}");
            for cw in &crossings {
                assert!(
                    !cw.overlaps_vehicle(envelope, 0.50),
                    "{seed} parked {car:?} on {cw:?}"
                );
            }
        }
        let cc = cars[0].cell.chunk();
        let reference = world.street_plan(cc, None);
        let pinned = world.street_plan(cc, Some(cars[0].cell));
        assert!(!Arc::ptr_eq(&reference, &pinned));
        std::thread::scope(|group| {
            for _ in 0..4 {
                group.spawn(|| assert!(Arc::ptr_eq(&world.street_plan(cc, None), &reference)));
            }
        });
        // Rebuild without relying on a warmed plan or a specific traversal order.
        assert_eq!(*reference, StreetPlan::build(&world, cc, None));
    }
}

/// Cross-check the survey against the full fitted building authority, including
/// storefronts that share an address but open into the next street chunk.
fn check_thresholds(world: &RegionalWorld, coord: ChunkCoord, pinned: Option<Point>) -> usize {
    let mut expected = Vec::new();
    let mut shops = 0;
    for plan in world.active_buildings_in_chunk(coord, pinned) {
        if plan.door.chunk() == coord {
            expected.push(plan.door);
        }
        if let Some(shop) = plan.storefront
            && shop.entrance.chunk() == coord
        {
            expected.push(shop.entrance);
            shops += 1;
        }
    }
    let mut surveyed = Vec::new();
    world.visit_grid_thresholds(coord, pinned, |p| surveyed.push(p));
    expected.sort_unstable();
    surveyed.sort_unstable();
    assert_eq!(surveyed, expected, "{coord:?} pin {pinned:?}");
    shops
}

#[test]
fn door_survey_matches_fitted_districts() {
    for seed in [42, 573114] {
        let world =
            RegionalWorld::load_or_build_cached(seed, crate::PCG_V2_REGION_GENERATOR_VERSION)
                .expect("grid districts");
        let mut shops = 0;
        for town in world
            .atlas()
            .settlements()
            .iter()
            .filter(|s| s.kind >= crate::regional::SettlementKind::Town)
            .take(3)
        {
            let center = town.center.chunk();
            for dx in -2..=2 {
                for dy in -2..=2 {
                    shops += check_thresholds(
                        &world,
                        ChunkCoord::new(center.x + dx, center.y + dy),
                        None,
                    );
                }
            }
        }
        assert!(shops > 0, "storefronts missing for {seed}");
    }
}

#[test]
fn grid_level_crossings_follow_built_roads_even_where_the_atlas_line_diverges() {
    for seed in [42, 573114] {
        let w = RegionalWorld::load_or_build_cached(seed, crate::PCG_V2_REGION_GENERATOR_VERSION)
            .expect("regional rail");
        let mut tested = 0;
        // Discover actual intersections, including ballast alongside the rails.
        for link in w.atlas().roads() {
            let Some(road) = w.road_link_route(link.from, link.to) else {
                continue;
            };
            for p in road {
                if w.surface_rail_role_at(p).is_none()
                    || w.surface_rail_stations().iter().any(|s| s.contains(p, 1))
                    || w.atlas().sample(p).is_none_or(|s| s.road.is_some())
                    || w.street_reserved_by_megaproject(f64::from(p.x), f64::from(p.y))
                    || w.airport_at(p).is_some()
                {
                    continue;
                }
                assert!(
                    !w.is_restricted_vehicle_zone(p),
                    "seed {seed} crossing {p:?}"
                );
                tested += 1;
            }
            if tested >= 8 {
                break;
            }
        }
        assert!(tested > 0, "no displaced crossings exercised for {seed}");
    }
}

#[test]
fn regional_frontages_respect_real_doors_and_reserve_cross_chunk_paths() {
    for seed in [42, 573114, 99173] {
        let mut features = WorldFeatures::for_version(V3);
        features.urban_planning_v1 = true;
        features.modular_variants_v1 = true;
        features.nts_micro = true;
        let world = RegionalWorld::load_or_build_cached_features(seed, V3, features)
            .expect("region with urban sites");
        let mut entrances = Vec::new();
        for s in world.third_places().iter().take(3) {
            let door = if s.kind.is_open_air() {
                assert!(!s.contains(s.plan.door));
                Point::new(s.center().x, s.max.y - 1)
            } else {
                s.plan.door
            };
            entrances.push((s.min, s.id, (door, 0)));
        }
        for s in world.modular_variants().iter().take(5) {
            entrances.push((s.min, s.id, (s.plan.door, s.facing)));
        }
        for s in world.nts_micro_units().iter().take(2) {
            entrances.push((s.min, s.id, (s.plan.door, 0)));
        }
        let mut connected = 0;
        let mut seams = 0;
        let now = std::time::Instant::now();
        for &(min, id, pose) in &entrances {
            check_thresholds(&world, pose.0.chunk(), Some(id));
            let plan = world.street_plan(min.chunk(), Some(id));
            let site = plan
                .frontages
                .iter()
                .find(|p| p.entrance.site == id)
                .expect("site has a landing");
            assert_eq!((site.entrance.door, site.entrance.facing), pose);
            let road = site
                .road
                .unwrap_or_else(|why| panic!("{seed} {id:?} blocked by {why:?}"));
            connected += 1;
            assert_eq!(
                site.path.last(),
                Some(&[f64::from(road.x), f64::from(road.y)])
            );
            assert!(!world.is_restricted_vehicle_zone(road));
            let mut previous = site.entrance.door;
            for &[x, z] in &site.path {
                let to = Point::new(x.round() as i32, z.round() as i32);
                assert!(previous.x == to.x || previous.y == to.y);
                while previous != to {
                    previous = Point::new(
                        previous.x + (to.x - previous.x).signum(),
                        previous.y + (to.y - previous.y).signum(),
                    );
                    let (tile, building) =
                        world.project_ground(previous, world.tile(previous), Some(id));
                    assert!(
                        building.is_none(),
                        "{seed} {id:?} walked through {building:?}"
                    );
                    assert!(!matches!(
                        tile.terrain,
                        crate::Terrain::Water | crate::Terrain::Floor | crate::Terrain::Rock
                    ));
                    assert!(!world.point_blocked_by_non_grid_building(previous, Some(id)));
                }
            }
            for &p in &site.clearance {
                let cc = Point::new(p[0].round() as i32, p[1].round() as i32).chunk();
                let nearby = world.street_plan(cc, Some(id));
                if cc != min.chunk() {
                    seams += 1;
                    assert!(!nearby.frontages.iter().any(|fp| fp.entrance.site == id));
                }
                assert!(nearby.clearance.contains(&p));
                assert!(
                    nearby
                        .cars
                        .iter()
                        .all(|c| (p[0] - c.center[0]).hypot(p[1] - c.center[1]) >= 6.0)
                );
            }
        }
        eprintln!(
            "seed {seed}, {connected}/{} entrances, {seams} off-chunk samples in {:?}",
            entrances.len(),
            now.elapsed()
        );
        assert_eq!(connected, entrances.len());
        assert!(connected >= 8 && seams > 0);
    }
}
