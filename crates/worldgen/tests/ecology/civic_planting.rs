use std::collections::BTreeSet;

use worldgen::{
    CivicTile, Feature, Point,
    regional::{
        CIVIC_PLANTING_FIT_REGION_GENERATOR_VERSION, CIVIC_PLANTING_REGION_GENERATOR_VERSION,
        DOMESTIC_ROOM_REGION_GENERATOR_VERSION, ParkPlant, ParkPlantKind, RegionalWorld,
        WORKS_BAY_INTEGRATION_REGION_GENERATOR_VERSION,
    },
};

#[test]
fn civic_planting_fits_signed_grounds_and_preserves_library_access() {
    let mut headings = BTreeSet::new();
    let mut roles = BTreeSet::new();
    let mut stems = 0;
    let mut wings = 0;
    let mut seam = false;
    for seed in [42, 731, 20261117] {
        let previous =
            RegionalWorld::with_version(seed, DOMESTIC_ROOM_REGION_GENERATOR_VERSION).unwrap();
        let world =
            RegionalWorld::with_version(seed, CIVIC_PLANTING_REGION_GENERATOR_VERSION).unwrap();
        assert_eq!(world.civic_sites(), previous.civic_sites());
        for &site in world.civic_sites() {
            headings.insert(site.forward);
            wings += usize::from(site.meeting_entrance.is_some());
            let mut across = BTreeSet::new();
            let site_tiles: Vec<_> = site.tiles().collect();
            let chunks: BTreeSet<_> = site_tiles.iter().map(|(point, _)| point.chunk()).collect();
            for chunk in chunks.iter().copied().rev() {
                let plants = world.civic_plants_in_chunk(chunk);
                assert!(previous.civic_plants_in_chunk(chunk).is_empty());
                assert!(plants.windows(2).all(|pair| pair[0].at < pair[1].at));
                assert!(plants.iter().all(|plant| plant.at.chunk() == chunk));
            }

            assert_eq!(world.tile(site.access), previous.tile(site.access));
            for (point, class) in site_tiles {
                let old = previous.tile(point);
                let mut expected = old;
                if let Some(plant) = world.civic_plant_at(point) {
                    roles.insert(plant.kind as u8);
                    assert_eq!(plant.at, point);
                    assert!(matches!(class, CivicTile::Lawn | CivicTile::Planting));
                    assert!(plant.radius_dm > 0 && plant.height_dm > 0);
                    if plant.kind.is_tree() {
                        assert_eq!(class, CivicTile::Lawn);
                        assert_eq!(old.feature, None);
                        expected.feature = Some(Feature::Wall);
                        assert!(world.ground_detail_blocks_at(point));
                        stems += 1;
                        let [x, y] = site.forward;
                        let flank = (point.x - site.id.x) * y - (point.y - site.id.y) * x;
                        assert!(across.insert(flank.signum()));
                    } else {
                        assert_eq!(
                            world.ground_detail_blocks_at(point),
                            previous.ground_detail_blocks_at(point)
                        );
                    }

                    // Use the closest point on a cell's square, including
                    // corner contact, to verify the entire projected envelope.
                    let radius = i32::from(plant.radius_dm);
                    for dy in -3_i32..=3 {
                        for dx in -3_i32..=3 {
                            let x = (dx.abs() * 10 - 5).max(0);
                            let y = (dy.abs() * 10 - 5).max(0);
                            if x * x + y * y <= radius * radius {
                                let covered = Point::new(point.x + dx, point.y + dy);
                                assert!(matches!(
                                    site.tile(covered),
                                    Some(CivicTile::Lawn | CivicTile::Planting)
                                ));
                                seam |= point.chunk() != covered.chunk();
                            }
                        }
                    }
                } else {
                    assert_ne!(class, CivicTile::Planting);
                }
                assert_eq!(world.tile(point), expected);
            }
        }
    }
    assert_eq!(headings, BTreeSet::from([[-1, 0], [1, 0], [0, -1], [0, 1]]));
    assert!(stems > 60 && wings > 10);
    assert!(
        seam,
        "the survey must include a crown straddling a chunk seam"
    );
    for kind in [
        ParkPlantKind::Shrub,
        ParkPlantKind::Flowers,
        ParkPlantKind::GroundCover,
    ] {
        assert!(roles.contains(&(kind as u8)));
    }
}

fn civic_planting(world: &RegionalWorld) -> Vec<ParkPlant> {
    world
        .civic_sites()
        .iter()
        .flat_map(|site| site.tiles())
        .filter_map(|(p, _)| world.civic_plant_at(p).copied())
        .collect()
}

#[test]
fn layered_library_cohorts_keep_archives_canopy_and_paths() {
    let mut headings = BTreeSet::new();
    let mut signed_bed_seam = false;
    for seed in [42, 99173] {
        let archived =
            RegionalWorld::with_version(seed, WORKS_BAY_INTEGRATION_REGION_GENERATOR_VERSION)
                .unwrap();
        let original = civic_planting(&archived);
        if seed == 42 {
            for version in CIVIC_PLANTING_REGION_GENERATOR_VERSION
                ..WORKS_BAY_INTEGRATION_REGION_GENERATOR_VERSION
            {
                let world = RegionalWorld::with_version(seed, version).unwrap();
                assert_eq!(world.civic_sites(), archived.civic_sites());
                assert_eq!(civic_planting(&world), original, "archived v{version}");
            }
        }
        let world =
            RegionalWorld::with_version(seed, CIVIC_PLANTING_FIT_REGION_GENERATOR_VERSION).unwrap();
        assert_eq!(world.civic_sites(), archived.civic_sites());
        let layered = civic_planting(&world);
        assert_ne!(
            original, layered,
            "seed {seed} should receive new understory"
        );
        let trees = |plants: &[ParkPlant]| {
            plants
                .iter()
                .copied()
                .filter(|plant| plant.kind.is_tree())
                .collect::<Vec<_>>()
        };
        assert_eq!(trees(&original), trees(&layered));

        let mut ground_cover = 0;
        let mut lawn_flowers_in_front = 0;
        for &site in world.civic_sites() {
            headings.insert(site.forward);
            assert_eq!(world.tile(site.access), archived.tile(site.access));
            let mut chunks = BTreeSet::new();
            let mut shrubs: Vec<Point> = Vec::new();
            let mut bed_flowers = 0;
            let mut bed_cells = 0;
            let mut lawn_flowers = 0;
            for (point, class) in site.tiles() {
                chunks.insert(point.chunk());
                assert_eq!(world.tile(point), archived.tile(point));
                assert_eq!(
                    world.ground_detail_blocks_at(point),
                    archived.ground_detail_blocks_at(point)
                );
                let Some(plant) = world.civic_plant_at(point) else {
                    assert_ne!(class, CivicTile::Planting);
                    continue;
                };
                let radius_squared = i32::from(plant.radius_dm).pow(2);
                for dy in -3_i32..=3 {
                    for dx in -3_i32..=3 {
                        let gap =
                            (dx.abs() * 10 - 5).max(0).pow(2) + (dy.abs() * 10 - 5).max(0).pow(2);
                        if gap <= radius_squared {
                            let covered = Point::new(point.x + dx, point.y + dy);
                            assert!(matches!(
                                site.tile(covered),
                                Some(CivicTile::Lawn | CivicTile::Planting)
                            ));
                        }
                    }
                }
                match plant.kind {
                    ParkPlantKind::Shrub => {
                        assert_eq!(class, CivicTile::Planting);
                        assert!(shrubs.iter().all(|&s| s.x.abs_diff(point.x).pow(2)
                            + s.y.abs_diff(point.y).pow(2)
                            >= 2));
                        shrubs.push(point);
                    }
                    ParkPlantKind::Flowers if class == CivicTile::Planting => bed_flowers += 1,
                    ParkPlantKind::Flowers => lawn_flowers += 1,
                    ParkPlantKind::GroundCover => ground_cover += 1,
                    _ => (),
                }
                if class == CivicTile::Planting {
                    bed_cells += 1;
                    for next in [
                        Point::new(point.x + 1, point.y),
                        Point::new(point.x, point.y + 1),
                    ] {
                        if site.tile(next) == Some(CivicTile::Planting) {
                            let peer = world.civic_plant_at(next).unwrap();
                            assert_eq!(peer.variant, plant.variant);
                            signed_bed_seam |=
                                next.chunk() != point.chunk() && (point.x < 0 || point.y < 0);
                        }
                    }
                }
            }
            assert_eq!(shrubs.len(), 4, "{site:?}");
            assert_eq!(bed_flowers, bed_cells - shrubs.len(), "{site:?}");
            lawn_flowers_in_front += usize::from(lawn_flowers > 0);

            let ordered = |coords: Vec<_>| {
                coords
                    .into_iter()
                    .map(|chunk| (chunk, world.civic_plants_in_chunk(chunk)))
                    .collect::<std::collections::BTreeMap<_, _>>()
            };
            assert_eq!(
                ordered(chunks.iter().copied().collect()),
                ordered(chunks.iter().copied().rev().collect())
            );
        }
        assert!(ground_cover > world.civic_sites().len());
        assert!(lawn_flowers_in_front * 4 >= world.civic_sites().len() * 3);
    }
    assert_eq!(headings.len(), 4);
    assert!(
        signed_bed_seam,
        "at least one negative-coordinate bed crosses a seam"
    );
}
