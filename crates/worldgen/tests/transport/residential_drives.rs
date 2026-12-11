use std::collections::BTreeSet;

use worldgen::{
    Feature, Point, Terrain,
    regional::{
        ParkingUse, RESIDENTIAL_DRIVE_REGION_GENERATOR_VERSION,
        RESIDENTIAL_PARCEL_FIT_REGION_GENERATOR_VERSION, RegionalWorld, TractTile,
    },
};

#[test]
fn fitted_drives_keep_the_sidewalk_and_the_separate_front_walk() {
    let mut finishes = BTreeSet::new();
    let mut headings = BTreeSet::new();
    let mut owned = 0;
    let mut occupied = 0;
    let mut seam = false;
    for seed in [42, 731, 99_173] {
        let archived =
            RegionalWorld::with_version(seed, RESIDENTIAL_PARCEL_FIT_REGION_GENERATOR_VERSION)
                .unwrap();
        let world =
            RegionalWorld::with_version(seed, RESIDENTIAL_DRIVE_REGION_GENERATOR_VERSION).unwrap();
        assert_eq!(
            archived.settlement_tracts().len(),
            world.settlement_tracts().len()
        );
        for (prior, tract) in archived
            .settlement_tracts()
            .iter()
            .zip(world.settlement_tracts())
        {
            assert_eq!(prior.id, tract.id);
            assert!(prior.residential_drives().is_empty());
            assert_eq!(prior.blocks, tract.blocks);
            assert_eq!(prior.road_approach(), tract.road_approach());
            let mut distinct = BTreeSet::new();
            for &drive in tract.residential_drives() {
                let bay = drive.bay;
                let home = tract
                    .parcels
                    .iter()
                    .find(|parcel| parcel.id == bay.site)
                    .unwrap();
                assert_eq!(home.forward, bay.forward);
                assert_eq!(bay.use_kind, ParkingUse::Residential);
                assert!(!bay.needs_paint);
                assert!(
                    world
                        .parking_bays_in_chunk(bay.center.chunk())
                        .contains(&bay)
                );
                let [dx, dy] = bay.forward;
                let tiles: Vec<_> = drive.cells().collect();
                assert_eq!(tiles.len(), 24);
                for p in tiles {
                    assert!(distinct.insert(p));
                    assert_eq!(world.residential_drive_at(p), Some(drive));
                    assert!(archived.residential_drive_at(p).is_none());
                    assert!(!home.residential_walk_contains(p));
                    let (side, along) = drive.local(p);
                    let (walk_side, _) = drive.local(home.approach);
                    assert!(side.abs() <= 1 && (-5..=2).contains(&along));
                    assert!(walk_side.abs() >= 4);
                    let tile = world.tile(p);
                    assert_eq!(tile.terrain, Terrain::Pavement);
                    assert_eq!(
                        tile.feature,
                        bay.blocks(p).then_some(Feature::ParkedVehicle)
                    );
                    assert_eq!(world.building_id_at(p), None);
                    if along < -3 {
                        assert_eq!(tract.tile(p), Some(TractTile::Sidewalk));
                        assert!(tile.walkable());
                        if along == -5 {
                            let road = Point::new(p.x - dx, p.y - dy);
                            assert_eq!(tract.tile(road), Some(TractTile::Street));
                            assert_eq!(world.tile(road).terrain, Terrain::Road);
                            assert!(world.residential_drive_at(road).is_none());
                        }
                    } else {
                        assert!((home.min.x..home.max.x).contains(&p.x));
                        assert!((home.min.y..home.max.y).contains(&p.y));
                    }
                    seam |= p.chunk() != bay.center.chunk();
                }
                assert_eq!(tract.tile(home.id), Some(TractTile::Door));
                assert!(world.tile(home.approach).walkable());
                finishes.insert(drive.finish as u8);
                headings.insert(bay.forward);
                occupied += usize::from(bay.vehicle.is_some());
                owned += 1;
            }
        }
    }
    assert!(owned >= 15 && occupied > 0 && owned > occupied);
    assert_eq!(finishes.len(), 2);
    assert_eq!(headings.len(), 4);
    assert!(seam);
    eprintln!("{owned} signed drives, {occupied} occupied, all headings and a chunk seam");
}
