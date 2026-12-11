use worldgen::{
    BuildingKind, Feature, Point, Terrain,
    design::DesignSchool,
    regional::{
        LANDSCAPE_TURF_REGION_GENERATOR_VERSION, RESIDENTIAL_FRONT_WALK_REGION_GENERATOR_VERSION,
        RegionalWorld, ResidentialWalkFinish,
    },
};

#[test]
fn ordinary_village_walks_connect_the_door_to_existing_sidewalk_at_grade() {
    for (seed, door, outward, distance, storeys) in [
        (20261117, Point::new(-41510, -66975), 1, 4, 2),
        (731, Point::new(87318, 116363), -1, 3, 1),
    ] {
        let old =
            RegionalWorld::with_version(seed, LANDSCAPE_TURF_REGION_GENERATOR_VERSION).unwrap();
        let current =
            RegionalWorld::with_version(seed, RESIDENTIAL_FRONT_WALK_REGION_GENERATOR_VERSION)
                .unwrap();
        let building = |world: &RegionalWorld| {
            world
                .buildings_in_chunk(door.chunk())
                .into_iter()
                .find(|plan| plan.id == door)
                .unwrap()
        };
        let plan = building(&current);
        assert_eq!(plan.kind, BuildingKind::House);
        assert_eq!(plan.storeys, storeys);
        assert_eq!(plan, building(&old));
        assert_eq!(current.tile(door), old.tile(door));
        assert_eq!(current.tile(door).feature, Some(Feature::Door));
        let at = |depth| Point::new(door.x, door.y + outward * depth);
        let sidewalk = at(distance);
        assert_eq!(current.tile(sidewalk), old.tile(sidewalk));
        assert_eq!(current.tile(sidewalk).terrain, Terrain::Pavement);
        assert!(current.residential_front_walk_at(sidewalk).is_none());
        assert!(current.residential_front_walk_at(door).is_none());
        assert_eq!(current.tile(at(distance + 2)).terrain, Terrain::Road);

        let finish = match current.design_school_at(door) {
            DesignSchool::ArtsAndCrafts => ResidentialWalkFinish::Limestone,
            DesignSchool::ArtDeco | DesignSchool::Bauhaus => ResidentialWalkFinish::BroomConcrete,
        };
        for depth in 1..distance {
            let point = at(depth);
            let cell = current.residential_front_walk_at(point).unwrap();
            assert_eq!(cell.door, door);
            assert_eq!(cell.previous, at(depth - 1));
            assert_eq!(cell.next, at(depth + 1));
            assert_eq!(cell.finish, finish);
            assert!(old.residential_front_walk_at(point).is_none());
            let before = old.tile(point);
            let after = current.tile(point);
            assert_eq!(before.terrain, Terrain::Grass);
            assert_eq!(after.terrain, Terrain::Pavement);
            assert_eq!(before.feature, after.feature);
            assert_eq!(before.elevation, after.elevation);
            assert_eq!(current.chunk(point.chunk()).tile(point), Some(after));
            for x in [point.x - 1, point.x + 1] {
                let verge = Point::new(x, point.y);
                assert!(current.residential_front_walk_at(verge).is_none());
                assert_eq!(current.tile(verge), old.tile(verge));
            }
        }
        eprintln!(
            "seed {seed}, {storeys} storeys, door {door:?}, sidewalk {sidewalk:?}, {finish:?}"
        );
    }
}
