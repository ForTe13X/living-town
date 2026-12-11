use std::collections::{BTreeMap, BTreeSet};

use worldgen::{
    Point, Terrain,
    region::LandUse,
    regional::{
        CURVED_URBAN_APPROACH_REGION_GENERATOR_VERSION, RegionalWorld, TractTile,
        URBAN_GREEN_BELT_REGION_GENERATOR_VERSION,
    },
};

#[test]
fn opposite_world_axes_keep_fixed_gates_and_stream_the_exact_bend() {
    let witnesses = [
        (
            42,
            (76473, -232379),
            0,
            [
                (76407, -232329),
                (76425, -232323),
                (76443, -232323),
                (76461, -232329),
            ],
            (228, 204, 715),
        ),
        (
            13781,
            (-108746, 285027),
            1,
            [
                (-108708, 284959),
                (-108714, 284977),
                (-108714, 284996),
                (-108708, 285015),
            ],
            (234, 216, 735),
        ),
    ];
    let mut new_chunk = false;
    for (seed, (x, y), tap, expected_points, sizes) in witnesses {
        let before =
            RegionalWorld::with_version(seed, URBAN_GREEN_BELT_REGION_GENERATOR_VERSION).unwrap();
        let world =
            RegionalWorld::with_version(seed, CURVED_URBAN_APPROACH_REGION_GENERATOR_VERSION)
                .unwrap();
        let id = Point::new(x, y);
        let old = before.urban_district_at(id).unwrap();
        let district = world.urban_district_at(id).unwrap();
        assert!(old.approach_curves().is_empty());
        assert_eq!(district.road, old.road);
        assert_eq!(district.blocks, old.blocks);
        assert_eq!(district.accesses, old.accesses);
        assert_eq!(district.street_loop(), old.street_loop());
        assert_eq!(district.crossings(), old.crossings());
        assert_eq!(district.parcels, old.parcels);
        assert_eq!(district.park, old.park);
        assert_eq!(district.road_approach(0), old.road_approach(0));
        assert_eq!(district.road_approach(1), old.road_approach(1));
        let old_road = old.road_connection(tap).unwrap();
        let route = district.road_connection(tap).unwrap();
        let curve = district
            .approach_curves()
            .iter()
            .find(|road| road.tap == tap)
            .unwrap();
        assert_eq!(
            curve.waypoints,
            expected_points.map(|(x, y)| Point::new(x, y))
        );
        assert_eq!(route, curve.centerline());
        assert_eq!(route.len(), old_road.len() + 12);
        assert_eq!(route[..13], old_road[..13]);
        assert_eq!(route[route.len() - 13..], old_road[old_road.len() - 13..]);
        assert!(world.road_link_covers(district.road[0], district.road[1], district.accesses[tap]));
        let mut previous = district.accesses[tap];
        for p in route {
            assert_eq!(previous.x.abs_diff(p.x) + previous.y.abs_diff(p.y), 1);
            assert_eq!(world.tile(p).terrain, Terrain::Road);
            assert!(world.tile(p).feature.is_none() && !world.ground_detail_blocks_at(p));
            previous = p;
        }
        let old_tiles: BTreeSet<_> = old.tiles().map(|(p, _)| p).collect();
        let owned: BTreeMap<_, _> = district.tiles().collect();
        assert_eq!(owned.len(), district.tiles().count());
        let mut slices = BTreeMap::<i32, usize>::new();
        let mut additions = 0;
        for &p in curve.asphalt_cells() {
            assert_eq!(owned.get(&p), Some(&TractTile::Street));
            assert_eq!(world.urban_district_at(p).unwrap().id, district.id);
            assert_eq!(world.urban_approach_curve_at(p), Some(curve));
            assert_eq!(world.tile(p).terrain, Terrain::Road);
            assert!(curve.reserved_cells().binary_search(&p).is_ok());
            if !old_tiles.contains(&p) {
                additions += 1;
                assert_eq!(before.tile(p).terrain, Terrain::Grass);
                if !before
                    .urban_districts_in_chunk(p.chunk())
                    .iter()
                    .any(|d| d.id == district.id)
                {
                    new_chunk = true;
                    assert!(
                        world
                            .urban_districts_in_chunk(p.chunk())
                            .iter()
                            .any(|d| d.id == district.id)
                    );
                    assert_eq!(world.chunk(p.chunk()).tile(p), Some(world.tile(p)));
                }
            }
            let station = p.x * district.forward[0] + p.y * district.forward[1];
            *slices.entry(station).or_default() += 1;
            let projected = curve.project(p);
            assert!(projected.lateral_metres.abs() <= 3.501);
            assert!((projected.tangent[0].hypot(projected.tangent[1]) - 1.).abs() < 1e-5);
        }
        assert!(slices.values().all(|width| (7..=8).contains(width)));
        assert_eq!(
            (
                additions,
                curve.retired_cells().len(),
                curve.reserved_cells().len()
            ),
            sizes
        );
        for &p in curve.retired_cells() {
            assert_eq!(before.tile(p).terrain, Terrain::Road);
            assert!(!owned.contains_key(&p));
            assert!(world.urban_district_at(p).is_none());
            assert!(world.urban_approach_curve_at(p).is_none());
            let land = world.atlas().sample(p).unwrap();
            let ground = if land.land_use == LandUse::Cropland {
                Terrain::Field
            } else {
                land.terrain
            };
            assert_eq!(world.tile(p).terrain, ground);
            assert_eq!(world.tile(p).feature, None);
        }
        for &p in curve.reserved_cells() {
            if !old_tiles.contains(&p) {
                assert_eq!(world.atlas().sample(p).unwrap().land_use, LandUse::Pasture);
            }
        }
        let p = curve.waypoints[1];
        let a = curve.project_offset(p, [0.5, 0.]);
        let b = curve.project_offset(Point::new(p.x + 1, p.y), [-0.5, 0.]);
        assert_eq!(a.along_metres, b.along_metres);
        assert_eq!(a.lateral_metres, b.lateral_metres);
        assert_eq!(a.tangent, b.tangent);

        if seed == 42 {
            let control = Point::new(112779, -285695);
            let old = before.urban_district_at(control).unwrap();
            let short = world.urban_district_at(control).unwrap();
            assert_eq!(short.road_connection(1), old.road_connection(1));
            assert!(short.approach_curves().iter().all(|curve| curve.tap != 1));
        }
    }
    assert!(new_chunk);
}
