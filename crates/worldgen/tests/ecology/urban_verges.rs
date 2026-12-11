use std::collections::BTreeSet;

use worldgen::{
    Point, Terrain,
    regional::{
        DUAL_BAY_WAREHOUSE_REGION_GENERATOR_VERSION, ParkPlantKind, RegionalWorld, TractTile,
        URBAN_GREEN_BELT_REGION_GENERATOR_VERSION,
    },
};

#[test]
fn layered_verges_fit_the_final_meadow_without_taking_public_space() {
    for (seed, expected) in [(42, (92, 341)), (13781, (62, 218))] {
        let before =
            RegionalWorld::with_version(seed, DUAL_BAY_WAREHOUSE_REGION_GENERATOR_VERSION).unwrap();
        let world =
            RegionalWorld::with_version(seed, URBAN_GREEN_BELT_REGION_GENERATOR_VERSION).unwrap();
        let mut forms = [false; 5];
        let mut planted_districts = 0;
        let mut positive = false;
        let mut negative = false;
        let mut seen = BTreeSet::new();
        let mut total = (0, 0);
        assert_eq!(
            world.urban_districts().len(),
            before.urban_districts().len()
        );
        for (district, old) in world.urban_districts().iter().zip(before.urban_districts()) {
            assert_eq!(district, old);
            let chunks: BTreeSet<_> = district.tiles().map(|(p, _)| p.chunk()).collect();
            let crossing_mouths: Vec<_> = district
                .crossings()
                .iter()
                .flat_map(|c| c.entry.into_iter().chain(c.exit()))
                .collect();
            let park_gates = district.park.as_ref().unwrap().entrances;
            let mut trees = Vec::new();
            let mut smaller = 0;
            for chunk in chunks {
                assert!(before.urban_verge_plants_in_chunk(chunk).is_empty());
                for plant in world.urban_verge_plants_in_chunk(chunk) {
                    let root = plant.at;
                    assert!(seen.insert(root));
                    assert_eq!(root.chunk(), chunk);
                    assert_eq!(world.urban_verge_plant_at(root), Some(plant));
                    assert!(before.urban_verge_plant_at(root).is_none());
                    assert!(district.blocks.iter().any(|block| {
                        (block.min.x..block.max.x).contains(&root.x)
                            && (block.min.y..block.max.y).contains(&root.y)
                    }));
                    positive |= root.x > 0 || root.y > 0;
                    negative |= root.x < 0 || root.y < 0;
                    forms[match plant.kind {
                        ParkPlantKind::Oak => 0,
                        ParkPlantKind::Birch => 1,
                        ParkPlantKind::Shrub => 2,
                        ParkPlantKind::Flowers => 3,
                        ParkPlantKind::GroundCover => 4,
                        ParkPlantKind::Elm => panic!("legacy verge has a mature street elm"),
                    }] = true;
                    if plant.kind.is_tree() {
                        trees.push(plant);
                    } else {
                        smaller += 1;
                    }
                    let radius = i32::from(plant.radius_dm);
                    let extent = (radius + 5) / 10;
                    for dx in -extent..=extent {
                        for dy in -extent..=extent {
                            let gap = (10 * dx.abs() - 5).max(0).pow(2)
                                + (10 * dy.abs() - 5).max(0).pow(2);
                            if gap > radius.pow(2) {
                                continue;
                            }
                            let p = Point::new(root.x + dx, root.y + dy);
                            assert_eq!(district.tile(p), Some(TractTile::Meadow));
                            assert_eq!(world.tile(p), before.tile(p));
                            assert_eq!(world.tile(p).terrain, Terrain::Grass);
                            assert_eq!(
                                world.ground_detail_blocks_at(p),
                                before.ground_detail_blocks_at(p)
                            );
                            assert!(!world.parking_pavement_at(p));
                            assert!(world.residential_drive_at(p).is_none());
                            assert!(crossing_mouths.iter().copied().chain(park_gates).all(
                                |approach| {
                                    p.x.abs_diff(approach.x).pow(2)
                                        + p.y.abs_diff(approach.y).pow(2)
                                        >= 36
                                }
                            ));
                        }
                    }
                }
            }
            assert!(trees.len() >= 4, "no viable trees at {:?}", district.id);
            assert!(smaller >= trees.len());
            total.0 += trees.len();
            total.1 += smaller;
            planted_districts += 1;
            for (i, tree) in trees.iter().enumerate() {
                assert!(trees[i + 1..].iter().all(|other| {
                    let b = tree.at.x.abs_diff(other.at.x).pow(2)
                        + tree.at.y.abs_diff(other.at.y).pow(2);
                    100 * b > (u32::from(tree.radius_dm) + u32::from(other.radius_dm)).pow(2)
                }));
            }
        }
        assert!(planted_districts >= 4);
        assert_eq!(total, expected);
        assert!(forms.into_iter().all(|formed| formed));
        assert!(positive && negative);
    }
}

#[test]
fn mature_canopy_owns_clear_signed_roots_after_the_public_layout() {
    use worldgen::regional::DISTRICT_CANOPY_REGION_GENERATOR_VERSION;

    let world = RegionalWorld::with_version(42, DISTRICT_CANOPY_REGION_GENERATOR_VERSION).unwrap();
    let mut chunks = BTreeSet::new();
    for (min, max) in world
        .settlement_tracts()
        .iter()
        .map(|site| (site.min, site.max))
        .chain(
            world
                .urban_districts()
                .iter()
                .map(|site| (site.min, site.max)),
        )
    {
        let (min, max) = (min.chunk(), max.chunk());
        for y in min.y..=max.y {
            for x in min.x..=max.x {
                chunks.insert(worldgen::ChunkCoord::new(x, y));
            }
        }
    }
    let trees: Vec<_> = chunks
        .into_iter()
        .rev()
        .flat_map(|coord| {
            let trees = world.public_canopy_in_chunk(coord);
            assert!(trees.len() <= 8);
            assert!(trees.windows(2).all(|pair| pair[0].at < pair[1].at));
            trees
        })
        .collect();
    assert!(trees.len() >= 24);
    assert!(trees.iter().any(|tree| tree.kind == ParkPlantKind::Elm));
    assert!(
        trees
            .iter()
            .any(|tree| world.neighborhood_park_at(tree.at).is_some())
    );
    assert!(
        trees
            .iter()
            .any(|tree| world.neighborhood_park_at(tree.at).is_none())
    );
    for (i, &tree) in trees.iter().enumerate() {
        assert_eq!(world.public_tree_at(tree.at), Some(tree));
        assert_eq!(world.tile(tree.at).terrain, Terrain::Grass);
        assert!(world.ground_detail_blocks_at(tree.at));
        assert!(world.residential_front_garden_at(tree.at).is_none());
        assert!(world.residential_front_walk_at(tree.at).is_none());
        assert!(world.park_fieldhouse_surface_at(tree.at).is_none());
        let radius = i32::from(tree.radius_dm);
        let extent = (radius + 5) / 10;
        for dy in -extent..=extent {
            for dx in -extent..=extent {
                let gap = (10 * dx.abs() - 5).max(0).pow(2) + (10 * dy.abs() - 5).max(0).pow(2);
                if gap <= radius.pow(2) {
                    let tile = world.tile(Point::new(tree.at.x + dx, tree.at.y + dy));
                    assert!(matches!(tile.terrain, Terrain::Grass | Terrain::Pavement));
                    assert!(tile.feature.is_none());
                }
            }
        }
        for other in &trees[i + 1..] {
            let x = tree.at.x.abs_diff(other.at.x);
            let y = tree.at.y.abs_diff(other.at.y);
            let limit = u32::from(tree.radius_dm) + u32::from(other.radius_dm) + 6;
            if x < 10 && y < 10 {
                assert!(100 * (x.pow(2) + y.pow(2)) >= limit.pow(2));
            }
        }
    }
}
