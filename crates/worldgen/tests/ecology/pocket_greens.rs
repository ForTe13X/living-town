use std::collections::{BTreeSet, VecDeque};

use worldgen::{
    Feature, Point, Terrain,
    regional::{
        CURVED_URBAN_APPROACH_REGION_GENERATOR_VERSION, NeighborhoodPark,
        POCKET_BIRCH_REGION_GENERATOR_VERSION, POCKET_GREEN_REGION_GENERATOR_VERSION, ParkPlant,
        ParkPlantKind, RegionalWorld, TractTile,
    },
};

fn touches(plant: ParkPlant, p: Point) -> bool {
    let dx = (10 * i64::from(plant.at.x.abs_diff(p.x)) - 5).max(0);
    let dy = (10 * i64::from(plant.at.y.abs_diff(p.y)) - 5).max(0);
    dx * dx + dy * dy <= i64::from(plant.radius_dm).pow(2)
}

fn walk(world: &RegionalWorld, park: &NeighborhoodPark, start: Point) -> Option<u16> {
    let mut pending = VecDeque::from([(start, 0)]);
    let mut seen = BTreeSet::from([start]);
    while let Some((p, distance)) = pending.pop_front() {
        if p == park.center {
            return Some(distance);
        }
        for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            let next = Point::new(p.x + dx, p.y + dy);
            if park.tile(next) == Some(TractTile::Path)
                && world.tile(next).walkable()
                && !world.ground_detail_blocks_at(next)
                && seen.insert(next)
            {
                pending.push_back((next, distance + 1));
            }
        }
    }
    None
}

#[test]
fn compact_birches_preserve_the_two_signed_walks_and_keep_the_mature_crown_inside() {
    for (seed, center, expected) in [
        (
            42,
            Point::new(76537, -232412),
            [Point::new(76536, -232410); 2],
        ),
        (
            13781,
            Point::new(43310, -228918),
            [Point::new(43309, -228921), Point::new(43309, -228920)],
        ),
    ] {
        let old = RegionalWorld::with_version(seed, POCKET_GREEN_REGION_GENERATOR_VERSION).unwrap();
        let current =
            RegionalWorld::with_version(seed, POCKET_BIRCH_REGION_GENERATOR_VERSION).unwrap();
        let prior = old.neighborhood_park_at(center).unwrap();
        let park = current.neighborhood_park_at(center).unwrap();
        assert!(prior.compact_birch().is_none());
        assert_eq!(park.entrances, prior.entrances);
        assert_eq!(park.entrance_steps(), prior.entrance_steps());
        assert_eq!(park.entrance_steps(), [Some(6), Some(5)]);
        assert_eq!(park.pavilion, prior.pavilion);
        assert_eq!(park.frontages, prior.frontages);
        assert!(park.tiles().eq(prior.tiles()));
        assert_eq!(
            park.tiles()
                .filter(|&(_, role)| role == TractTile::Path)
                .count(),
            9
        );
        let tree = *park.compact_birch().expect("signed rear-bed birch");
        assert!(expected.contains(&tree.at), "{seed} fitted {tree:?}");
        assert_eq!(
            (tree.kind, tree.radius_dm, tree.height_dm),
            (ParkPlantKind::Birch, 14, 42)
        );
        assert_eq!(park.plants().filter(|p| p.kind.is_tree()).count(), 1);
        assert_eq!(current.tile(tree.at).feature, Some(Feature::Wall));
        assert!(!current.tile(tree.at).walkable());
        assert!(park.plants().any(|p| p.kind == ParkPlantKind::Shrub));
        assert!(park.plants().any(|p| p.kind == ParkPlantKind::Flowers));
        for dx in -2..=2 {
            for dz in -2..=2 {
                let p = Point::new(tree.at.x + dx, tree.at.y + dz);
                if touches(tree, p) {
                    assert!(matches!(
                        park.tile(p),
                        Some(TractTile::Lawn | TractTile::Planting)
                    ));
                    assert!(current.building_id_at(p).is_none());
                    assert!(!current.parking_pavement_at(p));
                    assert!(current.residential_drive_at(p).is_none());
                }
            }
        }
        assert_eq!(
            park.entrances.map(|gate| walk(&current, park, gate)),
            [Some(6), Some(5)]
        );
    }
}

#[test]
fn a_second_park_reuses_the_published_walk_and_does_not_take_verge_plants() {
    let controls = [
        (42, Point::new(112779, -285695)),
        (13781, Point::new(-108746, 285027)),
    ];
    for (seed, control) in controls {
        let baseline =
            RegionalWorld::with_version(seed, CURVED_URBAN_APPROACH_REGION_GENERATOR_VERSION)
                .unwrap();
        let world =
            RegionalWorld::with_version(seed, POCKET_GREEN_REGION_GENERATOR_VERSION).unwrap();
        assert_eq!(
            baseline.urban_districts().len(),
            world.urban_districts().len()
        );
        assert!(
            baseline
                .urban_districts()
                .iter()
                .all(|site| site.pocket_green().is_none())
        );
        let mut admitted = 0;
        for (old, site) in baseline
            .urban_districts()
            .iter()
            .zip(world.urban_districts())
        {
            assert_eq!(old.id, site.id);
            assert_eq!(old.blocks, site.blocks);
            assert_eq!(old.parcels, site.parcels);
            assert_eq!(old.crossings(), site.crossings());
            assert_eq!(old.approach_curves(), site.approach_curves());
            assert_eq!(old.street_centerline(), site.street_centerline());
            assert_eq!(old.park, site.park);

            let chunks: BTreeSet<_> = site.tiles().map(|(p, _)| p.chunk()).collect();
            let plants: Vec<_> = chunks
                .into_iter()
                .flat_map(|c| {
                    let old = baseline.urban_verge_plants_in_chunk(c);
                    assert_eq!(old, world.urban_verge_plants_in_chunk(c));
                    old.iter().copied()
                })
                .collect();
            let Some(park) = site.pocket_green() else {
                continue;
            };
            admitted += 1;
            assert_eq!(site.parks().count(), 2);
            assert_ne!(site.id, control);
            assert_ne!(park.entrances[0], park.entrances[1]);
            assert!(park.frontages.len() >= 2);
            assert!(world.neighborhood_parks().any(|p| p == park));
            assert_eq!(world.neighborhood_park_at(park.center), Some(park));
            assert!(park.has_managed_planting());
            let block = site.blocks[0];
            let prior_mouths: Vec<_> = old
                .crossings()
                .iter()
                .flat_map(|crossing| crossing.entry.into_iter().chain(crossing.exit()))
                .chain(old.park.as_ref().unwrap().entrances)
                .chain(old.accesses)
                .collect();
            let open_sight = |p: Point| {
                prior_mouths
                    .iter()
                    .any(|gate| p.x.abs_diff(gate.x).pow(2) + p.y.abs_diff(gate.y).pow(2) < 36)
            };
            let mut benches = 0;
            let mut path = 0;
            let mut lawn = 0;
            let mut beds = 0;
            let mut heights = BTreeSet::new();
            for (p, role) in park.tiles() {
                assert!(
                    (block.min.x..block.max.x).contains(&p.x)
                        && (block.min.y..block.max.y).contains(&p.y)
                );
                assert_eq!(old.tile(p), Some(TractTile::Meadow));
                assert_eq!(site.tile(p), Some(role));
                assert_eq!(site.park_at(p), Some(park));
                assert_eq!(baseline.tile(p).terrain, Terrain::Grass);
                assert!(baseline.tile(p).feature.is_none());
                assert!(plants.iter().all(|plant| !touches(*plant, p)));
                assert!(!world.parking_pavement_at(p));
                assert!(world.residential_drive_at(p).is_none());
                assert!(world.building_id_at(p).is_none());
                heights.insert(world.atlas().sample(p).unwrap().elevation_m);
                if open_sight(p) {
                    assert!(matches!(role, TractTile::Path | TractTile::Lawn));
                    assert!(park.pavilion.is_none_or(|roof| roof.roof_cell(p).is_none()));
                    assert!(park.plants().all(|plant| !touches(*plant, p)));
                }
                if matches!(role, TractTile::ParkBench { .. }) {
                    benches += 1;
                }
                path += usize::from(role == TractTile::Path);
                lawn += usize::from(role == TractTile::Lawn);
                beds += usize::from(role == TractTile::Planting);
            }
            assert!(benches > 0);
            assert!(path < lawn + beds);
            assert!(beds > 0);
            assert!(park.plants().count() >= 3);
            for gate in park.entrances {
                assert_eq!(site.park_at(gate), Some(park));
                assert_eq!(site.tile(gate), Some(TractTile::Sidewalk));
                assert_eq!(world.tile(gate), baseline.tile(gate));
                heights.insert(world.atlas().sample(gate).unwrap().elevation_m);
            }
            assert!(heights.last().unwrap() - heights.first().unwrap() <= 1);
            let steps = park.entrances.map(|gate| walk(&world, park, gate));
            assert_eq!(park.entrance_steps(), steps);
            assert!(steps.into_iter().all(|steps| steps.is_some_and(|n| n > 0)));
            println!(
                "seed {seed}, district {:?}, {:?} center {:?}, gates {:?}, walks {steps:?}, {benches} benches, {path} path, {lawn} lawn, {beds} bed, {} canopy, {} plants, {} surfaces",
                site.id,
                park.kind,
                park.center,
                park.entrances,
                park.plants().filter(|p| p.kind.is_tree()).count(),
                park.plants().count(),
                park.tiles().count()
            );
        }
        assert!(admitted > 0, "no park fits for seed {seed}");
        assert_eq!(
            world.neighborhood_parks().count(),
            baseline.neighborhood_parks().count() + admitted
        );
    }
}
