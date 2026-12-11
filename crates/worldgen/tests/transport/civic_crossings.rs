use std::collections::{BTreeMap, BTreeSet, VecDeque};

use worldgen::{
    Point, Terrain,
    regional::{
        CIVIC_CROSSING_REGION_GENERATOR_VERSION, RegionalWorld,
        STITCHED_EDGE_REGION_GENERATOR_VERSION, UrbanCrossingTile, UrbanDistrict,
    },
};

fn signed_walk(
    world: &RegionalWorld,
    district: &UrbanDistrict,
    from: Point,
    to: Point,
) -> Vec<Point> {
    let mut steps = VecDeque::from([from]);
    let mut parent = BTreeMap::from([(from, from)]);
    while let Some(current) = steps.pop_front() {
        if current == to {
            let mut route = vec![current];
            while *route.last().unwrap() != from {
                route.push(parent[route.last().unwrap()]);
            }
            route.reverse();
            return route;
        }
        let level = world.atlas().sample(current).unwrap().elevation_m;
        for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let next = Point::new(current.x + dx, current.y + dy);
            if parent.contains_key(&next) || !district.pedestrian_surface(next) {
                continue;
            }
            let tile = world.tile(next);
            if tile.feature.is_none()
                && matches!(tile.terrain, Terrain::Road | Terrain::Pavement)
                && !world.ground_detail_blocks_at(next)
                && world
                    .atlas()
                    .sample(next)
                    .is_some_and(|land| level.abs_diff(land.elevation_m) <= 1)
            {
                parent.insert(next, current);
                steps.push_back(next);
            }
        }
    }
    panic!("no signed route: {from:?} to {to:?}");
}

#[test]
fn postal_fieldhouse_and_bus_share_the_real_separator_crossing() {
    let before = RegionalWorld::with_version(731, STITCHED_EDGE_REGION_GENERATOR_VERSION).unwrap();
    let world = RegionalWorld::with_version(731, CIVIC_CROSSING_REGION_GENERATOR_VERSION).unwrap();
    let postal = Point::new(113007, -290248);
    let district = world.urban_district_at(postal).unwrap();
    let old_district = before.urban_district_at(postal).unwrap();
    let cross = district.civic_crossing().expect("separated civic cluster");
    assert!(old_district.civic_crossing().is_none());
    assert_eq!(old_district.crossings().len(), 2);
    assert_eq!(
        district.crossings(),
        [old_district.crossings(), &[cross.crossing]].concat()
    );
    assert_eq!(cross.postal_branch, postal);
    assert_eq!(
        cross.postal_sidewalk,
        world.postal_branch(postal).unwrap().street_to_entrance[0]
    );
    assert_eq!(cross.fieldhouse, Point::new(112982, -290255));
    assert_eq!(
        cross.fieldhouse_sidewalk,
        world
            .park_fieldhouse_access(cross.fieldhouse)
            .unwrap()
            .sidewalk_mouth
    );
    assert_eq!(cross.bus_boarding, Point::new(112989, -290241));
    assert_eq!(
        world.bus_loop(district.id).unwrap().stops,
        before.bus_loop(district.id).unwrap().stops
    );
    assert_eq!(
        district.street_centerline(),
        old_district.street_centerline()
    );
    assert_eq!(district.parcels, old_district.parcels);

    let road_cells: BTreeSet<_> = cross.crossing.road_cells().collect();
    assert_eq!(road_cells.len(), 14);
    let ramp_cells: BTreeSet<_> = cross
        .crossing
        .entry
        .into_iter()
        .chain(cross.crossing.exit())
        .collect();
    let mut grades = BTreeSet::new();
    for &p in road_cells.union(&ramp_cells) {
        let tile = world.tile(p);
        assert_eq!(tile, before.tile(p));
        assert_eq!(
            tile.terrain,
            if road_cells.contains(&p) {
                Terrain::Road
            } else {
                Terrain::Pavement
            }
        );
        assert_eq!(world.civic_crossing_at(p), Some(cross));
        assert!(before.civic_crossing_at(p).is_none());
        assert!(world.urban_crossing_at(p).is_some());
        assert!(before.urban_crossing_at(p).is_none());
        assert!(!world.ground_detail_blocks_at(p));
        grades.insert(world.atlas().sample(p).unwrap().elevation_m);
    }
    assert!(grades.last().unwrap() - grades.first().unwrap() <= 1);

    for m in cross.markers.iter().flatten() {
        assert!(world.ground_detail_blocks_at(m.point));
        assert_eq!(world.tile(m.point), before.tile(m.point));
        assert_eq!(world.tile(m.point).terrain, Terrain::Grass);
        assert_eq!(world.civic_crossing_marker_at(m.point), Some(m));
        assert!(before.civic_crossing_marker_at(m.point).is_none());
        assert!(world.urban_crossing_at(m.point).is_none());
        assert!(!district.pedestrian_surface(m.point));
    }

    eprintln!("seed 731 district {:?} crossing {:?}", district.id, cross);
    for (name, endpoint, change) in [
        (
            "fieldhouse",
            cross.fieldhouse_sidewalk,
            cross.fieldhouse_walk,
        ),
        ("bus", cross.bus_boarding, cross.bus_walk),
    ] {
        let old_walk = signed_walk(&before, old_district, cross.postal_sidewalk, endpoint);
        let shorter = signed_walk(&world, district, cross.postal_sidewalk, endpoint);
        assert_eq!(old_walk.len() - 1, change.before_metres);
        assert_eq!(shorter.len() - 1, change.after_metres);
        assert!(shorter.iter().any(|p| road_cells.contains(p)));
        assert!(change.before_metres >= change.after_metres + 12);
        assert!(
            shorter
                .iter()
                .all(|&p| world.tile(p).terrain != Terrain::Road
                    || matches!(
                        world.urban_crossing_at(p),
                        Some(UrbanCrossingTile::Road { .. })
                    ))
        );
        eprintln!("{name} v188 {}m {:?}", old_walk.len() - 1, old_walk);
        eprintln!("{name} v189 {}m {:?}", shorter.len() - 1, shorter);
    }
}

#[test]
fn same_bank_civic_cluster_keeps_existing_walk_and_crossings() {
    let world = RegionalWorld::with_version(42, CIVIC_CROSSING_REGION_GENERATOR_VERSION).unwrap();
    let postal = Point::new(76560, -232380);
    let fieldhouse = Point::new(76556, -232357);
    let district = world.urban_district_at(postal).unwrap();
    let postal = world.postal_branch(postal).unwrap();
    let fieldhouse = world.park_fieldhouse_access(fieldhouse).unwrap();
    let route = signed_walk(
        &world,
        district,
        postal.street_to_entrance[0],
        fieldhouse.sidewalk_mouth,
    );
    assert!(district.civic_crossing().is_none());
    assert_eq!(district.crossings().len(), 2);
    assert_eq!(route.len() - 1, 23);
    assert!(
        route
            .into_iter()
            .all(|p| world.tile(p).terrain == Terrain::Pavement)
    );
}
