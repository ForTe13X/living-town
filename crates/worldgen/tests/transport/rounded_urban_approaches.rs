use std::collections::{BTreeMap, BTreeSet};

use worldgen::{
    Point, Terrain,
    region::LandUse,
    regional::{ROUNDED_URBAN_APPROACH_REGION_GENERATOR_VERSION, RegionalWorld, TractTile},
};

#[test]
fn rounded_approaches_change_the_swept_road_without_moving_its_gates() {
    let version = ROUNDED_URBAN_APPROACH_REGION_GENERATOR_VERSION;
    let witnesses = [
        (42, Point::new(76473, -232379), 0),
        (13781, Point::new(-108746, 285027), 1),
    ];
    for (seed, id, tap) in witnesses {
        let previous = RegionalWorld::with_version(seed, version - 1).unwrap();
        let world = RegionalWorld::with_version(seed, version).unwrap();
        let old = previous.urban_district_at(id).unwrap();
        let district = world.urban_district_at(id).unwrap();
        let old_curve = old.approach_curves().iter().find(|c| c.tap == tap).unwrap();
        let curve = district
            .approach_curves()
            .iter()
            .find(|c| c.tap == tap)
            .unwrap();
        assert!(!old_curve.is_rounded());
        assert!(curve.is_rounded());
        assert_ne!(curve.asphalt_cells(), old_curve.asphalt_cells());
        assert_ne!(curve.retired_cells(), old_curve.retired_cells());
        assert_ne!(curve.reserved_cells(), old_curve.reserved_cells());
        assert_eq!(district.road, old.road);
        assert_eq!(district.accesses, old.accesses);
        assert_eq!(district.street_loop(), old.street_loop());
        assert_eq!(district.crossings(), old.crossings());
        assert_eq!(district.parcels, old.parcels);
        assert_eq!(district.park, old.park);
        assert_eq!(district.road_approach(tap), old.road_approach(tap));
        assert!(world.road_link_covers(district.road[0], district.road[1], district.accesses[tap]));

        let old_route = old.road_connection(tap).unwrap();
        let route = district.road_connection(tap).unwrap();
        assert_eq!(route, curve.centerline());
        assert_ne!(route, old_route);
        assert_eq!(route[..13], old_route[..13]);
        assert_eq!(route[route.len() - 13..], old_route[old_route.len() - 13..]);
        let mut last = district.accesses[tap];
        for p in route {
            assert_eq!(last.x.abs_diff(p.x) + last.y.abs_diff(p.y), 1);
            assert_eq!(world.tile(p).terrain, Terrain::Road);
            assert!(world.tile(p).feature.is_none() && !world.ground_detail_blocks_at(p));
            last = p;
        }

        let [dx, dy] = district.forward;
        let mut stations = BTreeMap::<i32, usize>::new();
        let mut checked_chunks = BTreeSet::new();
        let mut added_since_archive = 0;
        let owned: BTreeMap<_, _> = district.tiles().collect();
        assert_eq!(owned.len(), district.tiles().count());
        for &p in curve.asphalt_cells() {
            *stations.entry(p.x * dx + p.y * dy).or_default() += 1;
            assert_eq!(owned.get(&p), Some(&TractTile::Street));
            assert_eq!(world.urban_approach_curve_at(p), Some(curve));
            assert_eq!(world.tile(p).terrain, Terrain::Road);
            if checked_chunks.insert(p.chunk()) {
                assert_eq!(world.chunk(p.chunk()).tile(p), Some(world.tile(p)));
            }
            assert!(curve.reserved_cells().binary_search(&p).is_ok());
            assert!(curve.project(p).lateral_metres.abs() <= 3.502);
            if previous.tile(p).terrain != Terrain::Road {
                added_since_archive += 1;
                assert_eq!(previous.tile(p).terrain, Terrain::Grass);
                assert_eq!(world.atlas().sample(p).unwrap().land_use, LandUse::Pasture);
            }
        }
        assert!(added_since_archive > 0);
        assert!(checked_chunks.len() > 1);
        assert!(stations.values().all(|width| (7..=8).contains(width)));
        assert!(curve.retired_cells().iter().all(|&p| {
            !owned.contains_key(&p)
                && world.urban_approach_curve_at(p).is_none()
                && matches!(world.tile(p).terrain, Terrain::Grass | Terrain::Field)
                && world.tile(p).feature.is_none()
        }));
        let mut low = u16::MAX;
        let mut high = u16::MIN;
        for &p in curve.reserved_cells() {
            let land = world.atlas().sample(p).unwrap();
            low = low.min(land.elevation_m);
            high = high.max(land.elevation_m);
            assert!(!land.water);
            assert!(world.building_id_at(p).is_none());
            assert!(world.residential_drive_at(p).is_none());
            assert!(world.works_surface_at(p).is_none());
            assert!(!world.parking_pavement_at(p) && !world.ground_detail_blocks_at(p));
            assert!(world.tile(p).feature.is_none());
        }
        assert!(high - low <= 1);

        let [start, _, _, end] = curve.waypoints;
        assert_eq!(start, old_curve.waypoints[0]);
        assert_eq!(end, old_curve.waypoints[3]);
        let forward = district.forward.map(|d| d as f32);
        assert_eq!(curve.project(start).tangent, forward);
        assert_eq!(curve.project(end).tangent, forward);
        let gate_steps = [forward.map(|d| 0.25 * d), forward.map(|d| -0.25 * d)];
        for (gate, step) in [(start, gate_steps[0]), (end, gate_steps[1])] {
            let inner = curve.project_offset(gate, step);
            assert!((inner.tangent[0] - forward[0]).hypot(inner.tangent[1] - forward[1]) < 0.02);
        }
        let apex = Point::new(
            (start.x + end.x) / 2 - 6 * dy,
            (start.y + end.y) / 2 + 6 * dx,
        );
        let middle = curve.project(apex);
        assert_eq!(middle.tangent, forward);
        assert!(middle.lateral_metres.abs() < 1e-5);
        assert!((2.0 * middle.along_metres - curve.project(end).along_metres).abs() < 1e-4);

        for &p in curve.centerline() {
            for (step, [a, b]) in [((1, 0), [0.5, 0.0]), ((0, 1), [0.0, 0.5])] {
                let next = Point::new(p.x + step.0, p.y + step.1);
                if next.chunk() != p.chunk() {
                    let current = curve.project_offset(p, [a, b]);
                    let across = curve.project_offset(next, [-a, -b]);
                    assert_eq!(current.along_metres, across.along_metres);
                    assert_eq!(current.lateral_metres, across.lateral_metres);
                    assert_eq!(current.tangent, across.tangent);
                }
            }
        }
        println!(
            "seed {seed} gate {start:?} -> {end:?}, apex {apex:?}, length {:.3} m, asphalt {}, retired {}, reserve {}, archive asphalt additions {added_since_archive}",
            curve.project(end).along_metres,
            curve.asphalt_cells().len(),
            curve.retired_cells().len(),
            curve.reserved_cells().len()
        );
        if seed == 42 {
            let control = Point::new(112779, -285695);
            let short = world.urban_district_at(control).unwrap();
            assert!(short.approach_curves().iter().all(|c| c.tap != 1));
            assert_eq!(
                short.road_connection(1),
                previous
                    .urban_district_at(control)
                    .unwrap()
                    .road_connection(1)
            );
        }
    }
}
