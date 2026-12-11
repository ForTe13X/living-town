use sandbox_world::{Sandbox, WorldSource};
use std::collections::{BTreeMap, BTreeSet};
use worldgen::{
    ChunkCoord, Point, Terrain,
    ecology::CoverKind,
    regional::{
        CLIMATE_SURFACES_REGION_GENERATOR_VERSION, HABITAT_COVER_REGION_GENERATOR_VERSION,
        LANDSCAPE_TURF_REGION_GENERATOR_VERSION, PRESERVES_MARKET_REGION_GENERATOR_VERSION,
    },
};

#[test]
fn ordinary_habitats_keep_their_terrain_and_restore_signed_cover_from_the_save() {
    let cases = [
        (
            20261117,
            Point::new(94984, 133000),
            CoverKind::Bunchgrass,
            270,
        ),
        (42, Point::new(-10518, -260500), CoverKind::Fern, 270),
        (731, Point::new(-39366, 129694), CoverKind::Sedge, 6),
    ];
    for (seed, point, kind, minimum) in cases {
        let coord = point.chunk();
        let candidate =
            Sandbox::new_region_at_version(seed, HABITAT_COVER_REGION_GENERATOR_VERSION, point)
                .expect("ordinary habitat cover region");
        let legacy =
            Sandbox::new_region_at_version(seed, CLIMATE_SURFACES_REGION_GENERATOR_VERSION, point)
                .expect("ordinary archived region");
        let cover = candidate.habitat_cover_in_chunk(coord);
        assert!(cover.patches.len() >= minimum, "seed {seed}");
        assert!(
            cover.patches.iter().any(|patch| patch.kind == kind),
            "seed {seed}"
        );
        for patch in &cover.patches {
            assert_eq!(patch.at.chunk(), coord);
            let tile = candidate.tile(patch.at);
            assert_eq!(tile, legacy.tile(patch.at));
            assert!(tile.feature.is_none());
            assert!(matches!(
                tile.terrain,
                Terrain::Grass | Terrain::Forest | Terrain::Sand
            ));
        }
        assert_eq!(candidate.ecology_chunk(coord), legacy.ecology_chunk(coord));
        let restored = candidate.restore_json(&legacy.to_json().unwrap()).unwrap();
        assert!(restored.habitat_cover_in_chunk(coord).patches.is_empty());
        assert_eq!(restored.to_json().unwrap(), legacy.to_json().unwrap());
        let restored = legacy.restore_json(&candidate.to_json().unwrap()).unwrap();
        assert_eq!(restored.habitat_cover_in_chunk(coord), cover);
    }
}

#[test]
fn rough_cover_increases_on_ordinary_land_without_claiming_the_grocery_route() {
    for (seed, point, grocer, archived_count) in [
        (
            42,
            Point::new(-113670, -296444),
            Some(Point::new(-113656, -296457)),
            Some(86),
        ),
        (
            81,
            Point::new(-1950, 292463),
            Some(Point::new(-1936, 292473)),
            Some(84),
        ),
        (20261117, Point::new(94992, 133000), None, None),
    ] {
        let archived =
            Sandbox::new_region_at_version(seed, PRESERVES_MARKET_REGION_GENERATOR_VERSION, point)
                .expect("ordinary v196 region");
        let current =
            Sandbox::new_region_at_version(seed, LANDSCAPE_TURF_REGION_GENERATOR_VERSION, point)
                .expect("ordinary v197 region");
        let (WorldSource::Region(old_region), WorldSource::Region(region)) =
            (archived.worldgen(), current.worldgen())
        else {
            panic!("expected regional sources");
        };
        let market = grocer.map(|id| {
            let market = region.preserves_market(id).expect("ordinary fitted grocer");
            assert_eq!(Some(market), old_region.preserves_market(id));
            market
        });

        let window = |p: Point| p.x.abs_diff(point.x) <= 12 && p.y.abs_diff(point.y) <= 12;
        let chunks: BTreeSet<_> = (point.y - 12..=point.y + 12)
            .flat_map(|y| (point.x - 12..=point.x + 12).map(move |x| Point::new(x, y).chunk()))
            .collect();
        let mut before = BTreeMap::new();
        let mut after = BTreeMap::new();
        for coord in chunks {
            assert_eq!(archived.ecology_chunk(coord), current.ecology_chunk(coord));
            let signed = region.highstreet_cover_in_chunk(coord);
            for patch in archived.habitat_cover_in_chunk(coord).patches {
                if window(patch.at) {
                    before.insert(patch.at, patch);
                }
            }
            for patch in current.habitat_cover_in_chunk(coord).patches {
                if !window(patch.at) {
                    continue;
                }
                assert!(!signed.manages(patch.at));
                assert_eq!(current.tile(patch.at), archived.tile(patch.at));
                assert!(current.tile(patch.at).feature.is_none());
                if let Some(market) = market {
                    assert!(region.grocery_service_court_at(patch.at).is_none());
                    assert!(!market.delivery.bay_cells.contains(&patch.at));
                    assert!(!market.receiving.contains(&patch.at));
                    assert!(!market.public.contains(&patch.at));
                }
                after.insert(patch.at, patch);
            }
        }
        if let Some(count) = archived_count {
            assert_eq!(before.len(), count, "v196 cover on seed {seed}");
        }
        eprintln!(
            "seed {seed} at {point:?}: {} to {} roots",
            before.len(),
            after.len()
        );
        assert!(after.len() * 5 >= before.len() * 6, "seed {seed}");
        assert!(before.keys().all(|point| after.contains_key(point)));
    }
}

#[test]
fn neither_park_lawns_nor_their_signed_approaches_receive_wild_cover() {
    let world = Sandbox::new_region(13781).expect("ordinary park region");
    let WorldSource::Region(region) = world.worldgen() else {
        panic!("expected region source");
    };
    let park = region
        .neighborhood_park_at(Point::new(43311, -228922))
        .expect("authored pocket");
    assert!(
        park.entrance_steps()
            .into_iter()
            .all(|steps| steps.is_some())
    );
    assert!(
        park.tiles()
            .any(|(point, _)| world.tile(point).terrain == Terrain::Grass)
    );
    let owned_chunks: BTreeSet<_> = park.tiles().map(|(p, _)| p.chunk()).collect();
    let mut visited = false;
    for coord in owned_chunks {
        for patch in world.habitat_cover_in_chunk(coord).patches {
            visited = true;
            assert!(park.tile(patch.at).is_none());
        }
    }
    assert!(visited, "the surroundings also exercise eligible habitat");
    assert!(
        world
            .habitat_cover_in_chunk(ChunkCoord::new(i32::MAX, i32::MIN))
            .patches
            .is_empty()
    );
}

#[test]
fn a_signed_street_tree_blocks_its_grass_cell_during_play() {
    use worldgen::regional::{DISTRICT_CANOPY_REGION_GENERATOR_VERSION, RegionalWorld};

    let region = RegionalWorld::with_version(42, DISTRICT_CANOPY_REGION_GENERATOR_VERSION)
        .expect("ordinary district canopy region");
    let (trunk, approach) = region
        .settlement_tracts()
        .iter()
        .flat_map(|site| {
            let a = site.min.chunk();
            let b = site.max.chunk();
            (a.y..=b.y).flat_map(move |y| (a.x..=b.x).map(move |x| ChunkCoord::new(x, y)))
        })
        .flat_map(|coord| region.public_canopy_in_chunk(coord))
        .find_map(|tree| {
            let root = tree.at;
            let approach = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .into_iter()
                .map(|(dx, dy)| Point::new(root.x + dx, root.y + dy))
                .find(|&p| {
                    let tile = region.tile(p);
                    tile.terrain == Terrain::Grass
                        && tile.feature.is_none()
                        && !region.ground_detail_blocks_at(p)
                });
            approach.map(|p| (root, p))
        })
        .expect("signed trunk with open grass beside it");

    let mut world = Sandbox::from_region_at(region, approach).expect("clear approach");
    assert_eq!(world.tile(trunk).terrain, Terrain::Grass);
    assert!(world.is_walkable(approach));
    assert!(!world.is_walkable(trunk));
    assert!(!world.can_step_between(approach, trunk));
    assert!(!world.step(trunk.x - approach.x, trunk.y - approach.y));
    assert_eq!(world.player(), approach);
}
