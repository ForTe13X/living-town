use std::collections::HashMap;
use std::time::Instant;

use worldgen::{
    Point, Terrain,
    regional::{
        COUNTY_REGION_GENERATOR_VERSION, CountyJoinStatus, LEGACY_REGION_GENERATOR_VERSION,
        REGION_GENERATOR_VERSION, RegionalWorld, STITCHED_REGION_GENERATOR_VERSION,
    },
};

fn drivable(terrain: Terrain) -> bool {
    matches!(terrain, Terrain::Road | Terrain::Bridge)
}

#[test]
fn county_approaches_join_streets_without_taking_existing_lots_or_forging_bridges() {
    for seed in [42, 731, 20261117] {
        let start = Instant::now();
        let world = RegionalWorld::with_version(seed, COUNTY_REGION_GENERATOR_VERSION).unwrap();
        let build_time = start.elapsed();
        let archived =
            RegionalWorld::with_version(seed, STITCHED_REGION_GENERATOR_VERSION).unwrap();
        let joins = world.county_connections();
        assert!(!joins.is_empty());
        let mut served = 0;
        let mut direct_paths = 0;
        let mut entry_before = 0;
        let mut entry_after = 0;
        let mut road_tiles = 0;
        let mut chunks = HashMap::new();
        let mut old_chunks = HashMap::new();
        for connection in joins {
            let entry = world.atlas().sample(connection.entry).unwrap();
            assert_eq!(entry.settlement.unwrap().id, connection.settlement);
            assert_eq!(
                world.atlas().sample(connection.outside).unwrap().settlement,
                None
            );
            assert!(world.atlas().county_road(connection.outside));
            entry_before += usize::from(drivable(archived.tile(connection.entry).terrain));
            entry_after += usize::from(drivable(world.tile(connection.entry).terrain));

            let Some(route) = connection.route() else {
                assert_eq!(connection.status, CountyJoinStatus::Unserved);
                continue;
            };
            served += 1;
            direct_paths += usize::from(connection.status == CountyJoinStatus::Direct);
            assert!((2..=241).contains(&route.len()));
            let from = route[0];
            let to = *route.last().unwrap();
            assert!(world.atlas().county_road(from));
            assert_eq!(world.atlas().sample(from).unwrap().settlement, None);
            assert_eq!(
                world.atlas().sample(to).unwrap().settlement.unwrap().id,
                connection.settlement
            );
            assert!(drivable(archived.tile(from).terrain));
            assert!(drivable(archived.tile(to).terrain));
            assert!(route.windows(2).all(|pair| {
                pair[0].x.abs_diff(pair[1].x) + pair[0].y.abs_diff(pair[1].y) == 1
            }));
            for point in route {
                for (dx, dy) in [(0, 0), (0, 1), (0, -1), (1, 0), (-1, 0)] {
                    let point = Point::new(point.x + dx, point.y + dy);
                    let coord = point.chunk();
                    let tile = chunks
                        .entry(coord)
                        .or_insert_with(|| world.chunk(coord))
                        .tile(point)
                        .unwrap();
                    let old_tile = old_chunks
                        .entry(coord)
                        .or_insert_with(|| archived.chunk(coord))
                        .tile(point)
                        .unwrap();
                    assert!(drivable(tile.terrain), "seed {seed}, {point:?}");
                    assert_eq!(tile, world.tile(point));
                    assert_ne!(old_tile.terrain, Terrain::Floor);
                    if old_tile.terrain == Terrain::Water || tile.terrain == Terrain::Bridge {
                        assert_eq!(old_tile.terrain, tile.terrain);
                    }
                    road_tiles += 1;
                }
            }
        }
        eprintln!(
            "seed {seed}, join inventory {} in {build_time:?}, served {served}, direct paths {direct_paths}, original entry tiles drivable {entry_before} -> {entry_after}, audited {road_tiles} approach tile visits",
            joins.len()
        );
        assert!(served * 100 >= joins.len() * 95);
        assert!(entry_after >= entry_before);
    }
}

#[test]
fn archived_regions_keep_their_networks_and_new_joins_repeat() {
    let seed = 731;
    let world = RegionalWorld::new(seed).unwrap();
    let repeated = RegionalWorld::new(seed).unwrap();
    let archived = RegionalWorld::with_version(seed, STITCHED_REGION_GENERATOR_VERSION).unwrap();
    assert_eq!(world.version(), REGION_GENERATOR_VERSION);
    assert_eq!(archived.version(), STITCHED_REGION_GENERATOR_VERSION);
    assert!(archived.county_connections().is_empty());
    assert_eq!(world.county_connections(), repeated.county_connections());
    let county_archive =
        RegionalWorld::with_version(seed, COUNTY_REGION_GENERATOR_VERSION).unwrap();
    assert_eq!(county_archive.survey_route(), archived.survey_route());
    assert!(county_archive.atlas().lakes().is_empty());
    assert!(county_archive.farmsteads().is_empty());
    for version in [
        LEGACY_REGION_GENERATOR_VERSION,
        STITCHED_REGION_GENERATOR_VERSION,
    ] {
        let saved = RegionalWorld::with_version(seed, version).unwrap();
        assert_eq!(version, saved.version());
        assert!(saved.county_connections().is_empty());
    }
}

#[test]
fn current_county_routes_remain_drivable_after_farm_and_lake_overlays() {
    for seed in [42, 731, 20261117] {
        let world = crate::survey(seed);
        let connections = world.county_connections();
        let mut served = 0;
        let mut visits = 0;
        for route in connections
            .iter()
            .filter_map(|connection| connection.route())
        {
            // Check every route point through the finished overlays. A full
            // chunk would also fit public spaces on unrelated blocks.
            // The archived comparison above checks both access paths.
            for point in route {
                assert!(
                    drivable(world.tile(point).terrain),
                    "seed {seed}, point {point:?}"
                );
                visits += 1;
            }
            served += 1;
        }
        assert!(!connections.is_empty());
        assert!(served * 100 >= connections.len() * 95);
        eprintln!(
            "seed {seed}, {served}/{} county approaches, {visits} drivable tile visits",
            connections.len()
        );
    }
}
