use std::collections::BTreeSet;

use worldgen::{
    Feature, Point, Terrain,
    regional::{
        CIVIC_FORECOURT_REGION_GENERATOR_VERSION, DEEP_CIVIC_PARCEL_REGION_GENERATOR_VERSION,
        NeighborhoodHallProgram, RegionalWorld, TractParcel, TractTile,
    },
};

fn parcel(world: &RegionalWorld, id: Point) -> &TractParcel {
    world
        .settlement_tract_at(id)
        .into_iter()
        .flat_map(|site| &site.parcels)
        .chain(
            world
                .urban_district_at(id)
                .into_iter()
                .flat_map(|site| &site.parcels),
        )
        .find(|p| p.id == id)
        .expect("signed hall parcel")
}

fn ground(world: &RegionalWorld, point: Point) -> Option<TractTile> {
    world
        .settlement_tract_tile_at(point)
        .or_else(|| world.urban_district_tile_at(point))
}

#[test]
fn forecourts_pave_only_clear_owned_frontage() {
    let mut fitted = BTreeSet::new();
    for seed in [42, 731, 20261117] {
        let before = RegionalWorld::with_version(seed, DEEP_CIVIC_PARCEL_REGION_GENERATOR_VERSION)
            .expect("archived world");
        let after = RegionalWorld::with_version(seed, CIVIC_FORECOURT_REGION_GENERATOR_VERSION)
            .expect("current world");
        assert_eq!(before.neighborhood_forecourts().count(), 0);
        assert!(before.neighborhood_halls().eq(after.neighborhood_halls()));
        assert!(before.neighborhood_parks().eq(after.neighborhood_parks()));
        assert!(
            before
                .catalogued_parking_bays()
                .eq(after.catalogued_parking_bays())
        );
        for case in after.neighborhood_forecourts() {
            let hall = before.neighborhood_hall(case.hall).unwrap();
            let old = parcel(&before, case.hall);
            let new = parcel(&after, case.hall);
            assert_eq!(old.plan(), new.plan());
            assert_eq!(
                (old.min, old.max, old.approach),
                (new.min, new.max, new.approach)
            );
            assert_eq!(case.forward, hall.forward);
            assert_eq!(before.tile(case.hall), after.tile(case.hall));
            assert_eq!(after.tile(case.hall).feature, Some(Feature::Door));
            if hall.program == NeighborhoodHallProgram::Local {
                assert_eq!(case.width, 5);
            } else {
                assert!(matches!(case.width, 5 | 7));
            }
            let [dx, dy] = case.forward;
            let mut centre_depth = 0;
            let mut added = 0;
            let mut lanes = BTreeSet::new();
            let mut chunks = BTreeSet::new();
            for x in case.min.x..case.max.x {
                for y in case.min.y..case.max.y {
                    let at = Point::new(x, y);
                    let (a, b) = (x - case.hall.x, y - case.hall.y);
                    let across = dy * a - dx * b;
                    let depth = dx * a + dy * b;
                    let axis = Point::new(case.hall.x + depth * dx, case.hall.y + depth * dy);
                    assert!(
                        (old.min.x..old.max.x).contains(&x) && (old.min.y..old.max.y).contains(&y)
                    );
                    assert!(depth < 0 && across.abs() <= 3);
                    lanes.insert(across);
                    assert_eq!(ground(&after, at), Some(TractTile::Path));
                    assert_eq!(after.tile(at).terrain, Terrain::Pavement);
                    assert!(after.tile(at).walkable());
                    assert!(after.building_id_at(at).is_none());
                    assert!(!before.parking_pavement_at(at));
                    if across.abs() <= 1 {
                        assert_eq!(ground(&before, at), Some(TractTile::Path));
                        assert_eq!(before.tile(at), after.tile(at));
                        centre_depth += usize::from(across == 0);
                    } else {
                        assert!(matches!(
                            ground(&before, at),
                            Some(TractTile::Lawn | TractTile::Meadow)
                        ));
                        assert_eq!(before.tile(at).terrain, Terrain::Grass);
                        assert!(before.urban_verge_plant_at(at).is_none());
                        assert_eq!(
                            before.atlas().sample(at).unwrap().elevation_m,
                            before.atlas().sample(axis).unwrap().elevation_m
                        );
                        added += 1;
                    }
                    chunks.insert(at.chunk());
                }
            }
            assert_eq!(lanes.len(), usize::from(case.width));
            if case.hall == Point::new(47974, 218758) {
                assert_eq!(lanes, BTreeSet::from([-1, 0, 1, 2, 3]));
                assert_eq!(centre_depth, 6);
            }
            if case.hall == Point::new(102708, 292802) {
                assert_eq!(lanes, BTreeSet::from([-3, -2, -1, 0, 1, 2, 3]));
                assert_eq!(centre_depth, 2);
            }
            assert_eq!(added, centre_depth * usize::from(case.width - 3));
            let curb = Point::new(
                case.hall.x - dx * (centre_depth as i32 + 1),
                case.hall.y - dy * (centre_depth as i32 + 1),
            );
            assert_eq!(ground(&after, curb), Some(TractTile::Sidewalk));
            for coord in chunks.into_iter().rev() {
                let chunk = after.chunk(coord);
                assert!(
                    after
                        .neighborhood_forecourts_in_chunk(coord)
                        .contains(&case)
                );
                for x in case.min.x..case.max.x {
                    for y in case.min.y..case.max.y {
                        let at = Point::new(x, y);
                        if at.chunk() == coord {
                            assert_eq!(after.tile(at), chunk.tile(at).unwrap());
                        }
                    }
                }
            }
            fitted.insert((seed, case.hall));
        }
    }
    assert!(fitted.contains(&(731, Point::new(47974, 218758))));
    assert!(fitted.contains(&(20261117, Point::new(102708, 292802))));
}
