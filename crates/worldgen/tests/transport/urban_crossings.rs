use std::collections::{BTreeMap, BTreeSet, VecDeque};

use worldgen::{
    Point, Terrain,
    regional::{
        RegionalWorld, TAILORED_RESIDENT_REGION_GENERATOR_VERSION, TractTile,
        URBAN_CROSSING_REGION_GENERATOR_VERSION, UrbanCrossingTile, UrbanDistrict,
    },
};

fn route(site: &UrbanDistrict, start: Point, target: Point) -> Option<Vec<Point>> {
    assert!(site.pedestrian_surface(start));
    assert!(site.pedestrian_surface(target));
    let mut paths = BTreeMap::from([(start, start)]);
    let mut queue = VecDeque::from([start]);
    while let Some(p) = queue.pop_front() {
        if p == target {
            let mut path = vec![p];
            while *path.last().unwrap() != start {
                path.push(paths[path.last().unwrap()]);
            }
            path.reverse();
            return Some(path);
        }
        for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            let step = Point::new(p.x + dx, p.y + dy);
            if site.pedestrian_surface(step)
                && let std::collections::btree_map::Entry::Vacant(entry) = paths.entry(step)
            {
                entry.insert(p);
                queue.push_back(step);
            }
        }
    }
    None
}

#[test]
fn two_blocks_share_a_signed_footway_and_keep_the_same_vehicle_roads() {
    let cases = [
        (42, (112798, -285665), (112831, -285728), 101),
        (97, (44350, -228502), (44317, -228439), 101),
        (13781, (-108776, 285046), (-108713, 285079), 101),
        (731, (65612, -223812), (65703, -223741), 167),
    ];
    let mut directions = BTreeSet::new();
    let mut straddles_chunk = false;
    for (seed, (x, y), (gx, gy), steps) in cases {
        let before =
            RegionalWorld::with_version(seed, TAILORED_RESIDENT_REGION_GENERATOR_VERSION).unwrap();
        let current =
            RegionalWorld::with_version(seed, URBAN_CROSSING_REGION_GENERATOR_VERSION).unwrap();
        let access = current.urban_cinema_access(Point::new(x, y)).unwrap();
        let first_approach = access.street_to_door[access.street_to_door.len() - 2];
        let gate = Point::new(gx, gy);
        let site = current.urban_district_at(access.entrance).unwrap();
        let old_site = before.urban_district_at(access.entrance).unwrap();
        assert_eq!(site.id, old_site.id);
        assert_eq!(site.road, old_site.road);
        assert_eq!(site.accesses, old_site.accesses);
        assert_eq!(site.blocks, old_site.blocks);
        assert_eq!(site.parcels, old_site.parcels);
        assert_eq!(site.park, old_site.park);
        assert_eq!(site.street_centerline(), old_site.street_centerline());
        assert_eq!(site.street_loop(), old_site.street_loop());
        assert_eq!(site.road_approach(0), old_site.road_approach(0));
        assert_eq!(site.road_approach(1), old_site.road_approach(1));
        assert!(site.park.as_ref().unwrap().entrances.contains(&gate));
        assert!(old_site.crossings().is_empty());
        assert!(route(old_site, first_approach, gate).is_none());
        let connected = route(site, first_approach, gate).unwrap();
        assert_eq!(connected.len() - 1, steps);
        assert_eq!(
            connected
                .iter()
                .filter(|&&p| site.tile(p) == Some(TractTile::Street))
                .count(),
            7
        );
        assert_eq!(site.crossings().len(), 2);

        for district in current.urban_districts() {
            assert!(district.crossings().len() <= 2);
            let mut occupied = BTreeSet::new();
            for &crossing in district.crossings() {
                let heading = crossing.heading;
                directions.insert(heading);
                assert_eq!(heading, district.forward);
                let road: Vec<_> = crossing.road_cells().collect();
                assert_eq!(road.len(), 14);
                assert_eq!(road.iter().copied().collect::<BTreeSet<_>>().len(), 14);
                straddles_chunk |= road
                    .iter()
                    .map(|p| p.chunk())
                    .collect::<BTreeSet<_>>()
                    .len()
                    > 1;

                let mut heights = BTreeSet::new();
                for p in road {
                    assert!(occupied.insert(p));
                    assert!(district.pedestrian_surface(p));
                    assert_eq!(district.tile(p), Some(TractTile::Street));
                    assert_eq!(current.tile(p), before.tile(p));
                    assert_eq!(current.tile(p).terrain, Terrain::Road);
                    assert_eq!(current.tile(p).feature, None);
                    assert_eq!(
                        current.urban_crossing_at(p),
                        Some(UrbanCrossingTile::Road { heading })
                    );
                    assert_eq!(before.urban_crossing_at(p), None);
                    let land = current.atlas().sample(p).unwrap();
                    assert!(!land.water);
                    heights.insert(land.elevation_m);
                }
                for (edge, direction) in [
                    (crossing.entry, heading),
                    (crossing.exit(), heading.map(|d| -d)),
                ] {
                    for p in edge {
                        assert!(occupied.insert(p));
                        assert_eq!(district.tile(p), Some(TractTile::Sidewalk));
                        assert_eq!(current.tile(p), before.tile(p));
                        assert_eq!(current.tile(p).terrain, Terrain::Pavement);
                        assert_eq!(
                            current.urban_crossing_at(p),
                            Some(UrbanCrossingTile::Ramp {
                                toward_road: direction
                            })
                        );
                        let threshold = Point::new(p.x - direction[0], p.y - direction[1]);
                        assert!(district.pedestrian_surface(threshold));
                        for walk in [p, threshold] {
                            assert!(!current.parking_pavement_at(walk));
                            assert!(current.residential_drive_at(walk).is_none());
                            assert!(
                                current
                                    .frontage_yards_in_chunk(walk.chunk())
                                    .iter()
                                    .all(|yard| !yard.parking_pavement_at(walk))
                            );
                            assert!(
                                current
                                    .district_driveways_in_chunk(walk.chunk())
                                    .iter()
                                    .all(|drive| !drive.paved(walk))
                            );
                        }
                        let land = current.atlas().sample(p).unwrap();
                        assert!(!land.water);
                        heights.insert(land.elevation_m);
                    }
                }
                assert!(heights.last().unwrap() - heights.first().unwrap() <= 1);
            }
        }
    }
    assert!(straddles_chunk);
    assert_eq!(
        directions,
        BTreeSet::from([[-1, 0], [0, -1], [0, 1], [1, 0]])
    );
}
