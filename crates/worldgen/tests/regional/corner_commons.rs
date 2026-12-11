use std::collections::BTreeMap;

use worldgen::{
    Point, Terrain,
    regional::{
        CONNECTED_WORKS_REGION_GENERATOR_VERSION, CORNER_COMMONS_REGION_GENERATOR_VERSION,
        CornerCommonsTile, RegionalWorld,
    },
};

#[test]
fn ordinary_corner_commons_follow_their_existing_sidewalks_in_both_world_views() {
    for (seed, center) in [
        (42, Point::new(63071, -212454)),
        (731, Point::new(16709, 9653)),
    ] {
        let old =
            RegionalWorld::with_version(seed, CONNECTED_WORKS_REGION_GENERATOR_VERSION).unwrap();
        let world =
            RegionalWorld::with_version(seed, CORNER_COMMONS_REGION_GENERATOR_VERSION).unwrap();
        let other = Point::new(center.x + 6, center.y).chunk();
        let (first, second) = std::thread::scope(|scope| {
            let a = scope.spawn(|| world.chunk(center.chunk()));
            let b = scope.spawn(|| world.chunk(other));
            (a.join().unwrap(), b.join().unwrap())
        });
        let (site, role) = world
            .corner_commons_at(center)
            .expect("ordinary corner should fit");
        assert_eq!(role, CornerCommonsTile::Paving);
        assert_eq!(site.bench_stand, center);
        assert!(old.corner_commons_at(center).is_none());

        let mut chunks = BTreeMap::from([(first.coord, first), (second.coord, second)]);
        for (point, role) in site.cells() {
            let coord = point.chunk();
            let chunk = chunks.entry(coord).or_insert_with(|| world.chunk(coord));
            let (found, found_role) = world.corner_commons_at(point).unwrap();
            assert_eq!(site, found);
            assert_eq!(role, found_role);
            assert_eq!(chunk.tile(point), Some(world.tile(point)));
            assert_eq!(old.tile(point).terrain, Terrain::Grass);
            assert_eq!(
                world.tile(point).terrain,
                match role {
                    CornerCommonsTile::Paving | CornerCommonsTile::Bench => Terrain::Pavement,
                    _ => Terrain::Grass,
                }
            );
            assert_eq!(old.tile(point).elevation, world.tile(point).elevation);
            assert!(old.tile(point).feature.is_none());
            assert_eq!(world.building_id_at(point), old.building_id_at(point));
            assert!(!old.ground_detail_blocks_at(point));
            assert_eq!(world.ground_detail_blocks_at(point), role.blocks());
        }
        for point in site.entrances {
            assert!(world.corner_commons_at(point).is_none());
            assert_eq!(world.tile(point), old.tile(point));
            assert_eq!(world.tile(point).terrain, Terrain::Pavement);
            assert!(!world.ground_detail_blocks_at(point));
        }
    }
}
