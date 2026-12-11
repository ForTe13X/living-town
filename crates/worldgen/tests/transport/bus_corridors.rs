use std::collections::BTreeSet;

use worldgen::{
    Feature, Point, Terrain,
    regional::{BusStopKind, PARK_FIELDHOUSE_REGION_GENERATOR_VERSION, RegionalWorld, TractTile},
};

fn chebyshev(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x).max(a.y.abs_diff(b.y))
}

fn adjacent(a: Point, b: Point) -> bool {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y) == 1
}

#[test]
fn ordinary_districts_fit_ridable_circuits_and_retain_existing_streets() {
    for seed in [42, 731] {
        let world = RegionalWorld::new(seed).unwrap();
        let routes: Vec<_> = world.bus_loops().collect();
        assert!(!routes.is_empty(), "no service on seed {seed}");
        let archived =
            RegionalWorld::with_version(seed, PARK_FIELDHOUSE_REGION_GENERATOR_VERSION).unwrap();
        assert!(archived.bus_loops().next().is_none());
        assert_eq!(
            world.urban_districts().len(),
            archived.urban_districts().len()
        );
        for (current, old) in world
            .urban_districts()
            .iter()
            .zip(archived.urban_districts())
        {
            assert_eq!(
                (
                    current.id,
                    current.settlement,
                    current.tier,
                    current.road,
                    &current.accesses
                ),
                (old.id, old.settlement, old.tier, old.road, &old.accesses)
            );
        }
        let mut shelters = 0;
        for route in routes {
            let district = world
                .urban_districts()
                .iter()
                .find(|d| d.id == route.id)
                .unwrap();
            assert_eq!(
                route.lane.iter().copied().collect::<BTreeSet<_>>().len(),
                route.lane.len()
            );
            let [home, destination] = &route.stops;
            assert_eq!(home.kind, BusStopKind::Homes);
            assert_ne!(destination.kind, BusStopKind::Homes);
            assert!(route.road_footprint(0).len() > 20);
            let separation = home.lane_index.abs_diff(destination.lane_index);
            assert!(separation.min(route.lane.len() - separation) >= 24);
            let mut signed_crossings = BTreeSet::new();
            for index in 0..route.lane.len() {
                let next = (index + 1) % route.lane.len();
                assert!(adjacent(route.lane[index], route.lane[next]));
                let pose = route.pose(index);
                assert!(pose.center.iter().all(|axis| axis.is_finite()));
                let end = route.sample_pose(index, 1.0);
                let start = route.pose(next);
                assert!(
                    (0..2).all(|axis| (end.center[axis] - start.center[axis]).abs() <= 0.05
                        && (end.forward[axis] - start.forward[axis]).abs() <= 0.001)
                );
                for &p in route.road_footprint(index) {
                    assert_eq!(world.tile(p).terrain, Terrain::Road);
                    assert_eq!(world.tile(p), archived.tile(p));
                    assert!(world.tile(p).feature.is_none());
                    assert!(!world.ground_detail_blocks_at(p));
                    if world.urban_crossing_at(p).is_some() {
                        signed_crossings.insert(p);
                    }
                }
            }
            for stop in &route.stops {
                let pose = route.pose(stop.lane_index);
                assert_eq!(pose.forward, stop.forward.map(|axis| axis as f32));
                let [fx, fy] = pose.forward;
                let door = [
                    pose.center[0] + 2.45 * fx - 1.175 * fy,
                    pose.center[1] + 2.45 * fy + 1.175 * fx,
                ];
                let difference = [
                    stop.boarding.x as f32 - door[0],
                    stop.boarding.y as f32 - door[1],
                ];
                assert!(
                    (difference[0] * fx + difference[1] * fy).abs() <= 0.04,
                    "door misses contact at {stop:?}"
                );
                assert!((0.80..=0.85).contains(&(difference[1] * fx - difference[0] * fy)));
                assert_eq!(stop.walk.first(), Some(&stop.destination));
                assert_eq!(stop.walk.last(), Some(&stop.boarding));
                assert!(stop.walk.windows(2).all(|p| adjacent(p[0], p[1])));
                assert!(stop.walk.len() <= 100);
                assert_eq!(
                    world.building_id_at(stop.destination),
                    Some(stop.destination)
                );
                assert_eq!(world.tile(stop.destination).feature, Some(Feature::Door));
                for &p in &stop.walk[1..] {
                    assert!(world.tile(p).walkable());
                    assert_eq!(world.tile(p), archived.tile(p));
                    assert!(!world.ground_detail_blocks_at(p));
                }
                assert_eq!(district.tile(stop.boarding), Some(TractTile::Sidewalk));
                assert_eq!(world.tile(stop.pole).terrain, Terrain::Grass);
                assert!(world.ground_detail_blocks_at(stop.pole));
                assert!(chebyshev(stop.boarding, stop.pole) <= 4);
                if let Some(shelter) = stop.shelter {
                    shelters += 1;
                    assert_eq!(shelter.forward, [stop.forward[1], -stop.forward[0]]);
                    let chunk = world.chunk(shelter.center.chunk());
                    for (i, p) in shelter.pad.into_iter().enumerate() {
                        assert_eq!(archived.tile(p).terrain, Terrain::Grass);
                        assert_eq!(world.tile(p).terrain, Terrain::Pavement);
                        if let Some(loaded) = chunk.tile(p) {
                            assert_eq!(loaded, world.tile(p));
                        }
                        assert_eq!(world.ground_detail_blocks_at(p), i >= 3);
                    }
                }
            }
            println!(
                "seed {seed} route {:?} {} m, {} crossing tiles: {:?} {:?} ({:?}, {} m walk, shelter {}), {:?} {:?} ({:?}, {} m walk, shelter {})",
                route.id,
                route.lane.len(),
                signed_crossings.len(),
                home.boarding,
                home.destination,
                home.kind,
                home.walk.len() - 1,
                home.shelter.is_some(),
                destination.boarding,
                destination.destination,
                destination.kind,
                destination.walk.len() - 1,
                destination.shelter.is_some()
            );
        }
        assert!(
            shelters > 0,
            "seed {seed} did not exercise the covered stop"
        );
    }
}
