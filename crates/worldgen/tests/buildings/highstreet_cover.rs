use std::collections::BTreeSet;

use worldgen::{
    CHUNK_SIZE, ChunkCoord, Point, Terrain,
    regional::{
        COMPACT_TRADE_REGION_GENERATOR_VERSION, HIGHSTREET_COVER_REGION_GENERATOR_VERSION,
        RegionalWorld,
    },
};

#[test]
fn fitted_highstreet_cover_changes_no_access_or_terrain_and_has_one_signed_owner() {
    let mut headings = BTreeSet::new();
    let mut compact = BTreeSet::new();
    let mut crossed_chunk_edge = false;

    for seed in [42, 731] {
        let previous =
            RegionalWorld::with_version(seed, COMPACT_TRADE_REGION_GENERATOR_VERSION).unwrap();
        let world =
            RegionalWorld::with_version(seed, HIGHSTREET_COVER_REGION_GENERATOR_VERSION).unwrap();
        let sites: Vec<_> = [false, true]
            .into_iter()
            .flat_map(|narrow| {
                let world = &world;
                [[0, -1], [0, 1]].into_iter().filter_map(move |heading| {
                    world.highstreet_compounds().find(|site| {
                        site.is_compact() == narrow
                            && site.forward == heading
                            && (site.id.x < 0 || site.id.y < 0)
                    })
                })
            })
            .collect();
        let mut chunks = BTreeSet::new();
        for site in &sites {
            assert_eq!(previous.compound_for_building(site.id), Some(*site));
            let origin = site.id.chunk();
            for dy in -2..=2 {
                for dx in -2..=2 {
                    chunks.insert(ChunkCoord::new(origin.x + dx, origin.y + dy));
                }
            }
            let frontage = site.highstreet_frontage.unwrap();
            for &point in site
                .public_approach
                .iter()
                .chain(&site.covered_landing)
                .chain(&site.receiving_apron)
                .chain(&site.service_lane)
                .chain(&site.parking_bays)
                .chain([&frontage.street, &frontage.sidewalk])
                .chain(site.side_receiving.iter().flat_map(|side| side.connector()))
            {
                let cover = world.highstreet_cover_in_chunk(point.chunk());
                assert!(!cover.manages(point), "access masked at {point:?}");
            }
        }

        let mut anchors = BTreeSet::new();
        for chunk in chunks {
            let historical = previous.highstreet_cover_in_chunk(chunk);
            let cover = world.highstreet_cover_in_chunk(chunk);
            assert!(historical.plants.is_empty());
            assert_eq!(previous.chunk(chunk), world.chunk(chunk));
            assert!(cover.plants.iter().all(|plant| cover.manages(plant.at)));
            let origin = chunk.origin();
            for dy in 0..CHUNK_SIZE {
                for dx in 0..CHUNK_SIZE {
                    let point = Point::new(origin.x + dx, origin.y + dy);
                    assert!(!historical.manages(point));
                    if cover.manages(point) {
                        let tile = world.tile(point);
                        assert_eq!(tile.terrain, Terrain::Grass);
                        assert_eq!(tile.feature, None);
                        assert!(!world.parking_pavement_at(point));
                        assert!(world.compound_tile(point).is_none());
                        assert!(world.neighborhood_park_at(point).is_none());
                        assert!(world.tract_compound_owner_on(point, 1).is_none());
                        assert!(world.tract_compound_owner_on(point, 2).is_none());
                    }
                }
            }
            for plant in cover.plants {
                assert_eq!(plant.at.chunk(), chunk);
                assert!(
                    anchors.insert(plant.at),
                    "duplicate plant at {:?}",
                    plant.at
                );
                assert!(matches!(plant.radius_dm, 1..=4));
                assert!(matches!(plant.height_dm, 1..=5));
                for offset in plant.offset_cm {
                    assert!(offset.unsigned_abs() <= 22);
                    assert!(offset.unsigned_abs() + plant.radius_dm * 10 <= 62);
                }
                let site = world.compound_for_building(plant.owner).unwrap();
                assert_eq!(plant.owner, site.id);
                let frontage = site.highstreet_frontage.unwrap();
                let [dx, dy] = site.forward;
                let depth = (plant.at.x - frontage.sidewalk.x) * dx
                    + (plant.at.y - frontage.sidewalk.y) * dy;
                assert!(depth > 0, "plant projects across the public frontage");
                for y in -1..=1 {
                    for x in -1..=1 {
                        let at = Point::new(plant.at.x + x, plant.at.y + y);
                        let tile = world.tile(at);
                        assert!(matches!(tile.terrain, Terrain::Grass | Terrain::Forest));
                        assert_eq!(tile.feature, None);
                    }
                }
                if sites.iter().any(|s| s.id == site.id) {
                    crossed_chunk_edge |= plant.at.chunk() != site.id.chunk();
                    headings.insert(site.forward);
                    compact.insert(site.is_compact());
                }
            }
        }
    }

    assert_eq!(headings, BTreeSet::from([[0, -1], [0, 1]]));
    assert_eq!(compact, BTreeSet::from([false, true]));
    assert!(crossed_chunk_edge);
}
