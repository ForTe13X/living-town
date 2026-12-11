use worldgen::{
    BuildingKind, Feature, Point, Terrain,
    regional::{
        COMMERCIAL_STREET_RUN_REGION_GENERATOR_VERSION, FrontageZone,
        ROOF_SERVICE_REGION_GENERATOR_VERSION, RegionalWorld,
    },
};

#[test]
fn secondary_shops_share_a_real_junction_and_a_continuous_curb() {
    for (seed, door, former_use) in [
        (42, Point::new(62835, -211732), BuildingKind::Civic),
        (731, Point::new(17038, 9635), BuildingKind::House),
    ] {
        let old = RegionalWorld::with_version(seed, ROOF_SERVICE_REGION_GENERATOR_VERSION).unwrap();
        let world =
            RegionalWorld::with_version(seed, COMMERCIAL_STREET_RUN_REGION_GENERATOR_VERSION)
                .unwrap();
        let run = world.commercial_street_run_at(door).unwrap();
        let use_at = |world: &RegionalWorld| {
            world
                .buildings_in_chunk(door.chunk())
                .into_iter()
                .find(|b| b.door == door)
                .unwrap()
                .kind
        };
        assert_eq!(use_at(&old), former_use);
        assert_eq!(use_at(&world), BuildingKind::Shop);

        assert_eq!(old.commercial_street_run_at(door), None);
        assert_eq!(world.frontage_zone_at(door), Some(FrontageZone::HighStreet));
        assert!((run.west.x..=run.east.x).contains(&door.x));
        assert_eq!(
            (door.y - run.junction.y).signum(),
            run.sidewalk_offset.signum()
        );
        assert!(run.east.x - run.west.x <= 210);
        let mut grade = None::<(u8, u8)>;
        for x in run.west.x..=run.east.x {
            let street = Point::new(x, run.junction.y);
            let sidewalk = Point::new(x, street.y + run.sidewalk_offset);
            let road_tile = world.tile(street);
            let edge_tile = world.tile(sidewalk);
            assert_eq!(old.tile(street), road_tile);
            assert_eq!(road_tile.terrain, Terrain::Road);
            assert!(matches!(
                edge_tile.terrain,
                Terrain::Road | Terrain::Pavement
            ));
            assert!(road_tile.feature.is_none() && edge_tile.feature.is_none());
            if let Some((road, edge)) = grade {
                assert!(road.abs_diff(road_tile.elevation) <= 1);
                assert!(edge.abs_diff(edge_tile.elevation) <= 1);
            }
            grade = Some((road_tile.elevation, edge_tile.elevation));
        }
        let arms = [(-1, 0), (1, 0), (0, -1), (0, 1)];
        assert!(
            arms.into_iter()
                .filter(|&(dx, dy)| (1..=12).all(|n| {
                    world
                        .tile(Point::new(run.junction.x + dx * n, run.junction.y + dy * n))
                        .terrain
                        == Terrain::Road
                }))
                .count()
                >= 3
        );
        let beyond = Point::new(
            run.east.x + 1,
            run.junction.y + run.sidewalk_offset.signum(),
        );
        assert_ne!(world.commercial_street_run_at(beyond), Some(run));
        assert_eq!(world.tile(door).feature, Some(Feature::Door));
        let curb = run.junction.y + run.sidewalk_offset;
        for step in 1..=door.y.abs_diff(curb) {
            let point = Point::new(door.x, door.y - run.sidewalk_offset.signum() * step as i32);
            let tile = world.tile(point);
            assert_eq!(tile.terrain, Terrain::Pavement);
            assert!(tile.walkable() && !world.ground_detail_blocks_at(point));
        }
    }
}
