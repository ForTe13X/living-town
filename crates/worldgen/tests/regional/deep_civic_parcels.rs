use std::collections::BTreeSet;

use worldgen::{
    Point, Terrain,
    regional::{
        CIVIC_INTERIOR_REGION_GENERATOR_VERSION, DEEP_CIVIC_PARCEL_REGION_GENERATOR_VERSION,
        NeighborhoodHallProgram, RegionalWorld, TractTile,
    },
    storeys::StoreyPosition,
};

fn contains(point: Point, min: Point, max: Point) -> bool {
    (min.x..max.x).contains(&point.x) && (min.y..max.y).contains(&point.y)
}

#[test]
fn urban_halls_extend_only_into_unclaimed_rear_ground() {
    let mut extended = BTreeSet::new();
    let mut shallow = 0;
    for seed in [42, 702, 708] {
        let before = RegionalWorld::with_version(seed, CIVIC_INTERIOR_REGION_GENERATOR_VERSION)
            .expect("archived world");
        let after = RegionalWorld::with_version(seed, DEEP_CIVIC_PARCEL_REGION_GENERATOR_VERSION)
            .expect("current world");
        assert!(
            before
                .catalogued_parking_bays()
                .eq(after.catalogued_parking_bays())
        );
        assert!(before.neighborhood_parks().eq(after.neighborhood_parks()));
        for old_site in before.urban_districts() {
            let site = after.urban_district_at(old_site.id).unwrap();
            assert_eq!(old_site.id, site.id);
            assert_eq!(old_site.blocks, site.blocks);
            assert_eq!(old_site.accesses, site.accesses);
            assert_eq!(old_site.street_centerline(), site.street_centerline());
            assert_eq!(old_site.parcels.len(), site.parcels.len());
            for (old, parcel) in old_site.parcels.iter().zip(&site.parcels) {
                assert_eq!(old.id, parcel.id);
                if (old.min, old.max) == (parcel.min, parcel.max) {
                    assert_eq!(old, parcel);
                    shallow += usize::from(after.neighborhood_hall(parcel.id).is_some());
                    continue;
                }

                assert_eq!(parcel.kind, old.kind);
                assert_eq!(parcel.forward, old.forward);
                assert_eq!(parcel.approach, old.approach);
                assert_eq!(before.tile(old.approach), after.tile(old.approach));
                let [dx, dy] = parcel.forward;
                assert_eq!(
                    parcel.min,
                    Point::new(old.min.x + 2 * dx.min(0), old.min.y + 2 * dy.min(0))
                );
                assert_eq!(
                    parcel.max,
                    Point::new(old.max.x + 2 * dx.max(0), old.max.y + 2 * dy.max(0))
                );
                let mut owned = BTreeSet::new();
                for x in parcel.min.x..parcel.max.x {
                    for y in parcel.min.y..parcel.max.y {
                        let p = Point::new(x, y);
                        if contains(p, old.min, old.max) {
                            continue;
                        }
                        assert_eq!(old_site.tile(p), Some(TractTile::Meadow));
                        assert!(!before.parking_pavement_at(p));
                        assert!(before.urban_verge_plant_at(p).is_none());
                        assert!(before.building_id_at(p).is_none());
                        assert_eq!(before.tile(p).terrain, Terrain::Grass);
                        assert!(
                            old_site
                                .parcels
                                .iter()
                                .all(|other| !contains(p, other.min, other.max))
                        );
                        owned.insert(p);
                    }
                }
                assert_eq!(owned.len(), 34);

                let hall = after.neighborhood_hall(parcel.id).unwrap();
                assert_eq!(hall.program, NeighborhoodHallProgram::District);
                let old_plan = old.plan().unwrap();
                let plan = parcel.plan().unwrap();
                assert_eq!(old_plan.tiles.len(), 150);
                assert_eq!(plan.tiles.len(), 180);
                assert_eq!(plan.door, old_plan.door);
                let previous = old_plan.resolved_storeys.unwrap();
                let structure = plan.resolved_storeys.unwrap();
                assert_eq!(structure.floor(1), previous.floor(1));
                assert_eq!(structure.stairs, previous.stairs);
                let [flight] = structure.stairs.as_slice() else {
                    panic!("one public stair")
                };
                let arrival = StoreyPosition {
                    point: plan.door,
                    level: 0,
                };
                let public = structure.reachable_cells(arrival, |p| {
                    p.level != 0 || (p.point != hall.staff_door && p.point != hall.bath_door)
                });
                assert!(public.contains(&flight.lower) && public.contains(&flight.upper));
                assert!(public.contains(&StoreyPosition {
                    point: hall.reception_approach,
                    level: 0
                }));
                assert!(!public.contains(&StoreyPosition {
                    point: hall.records_shelf_approach,
                    level: 0
                }));

                let claimed_floor: Vec<_> = plan
                    .tiles
                    .iter()
                    .filter(|&&point| owned.contains(&point))
                    .collect();
                assert_eq!(claimed_floor.len(), 15);
                let chunks = claimed_floor
                    .iter()
                    .map(|p| p.chunk())
                    .collect::<BTreeSet<_>>();
                for coord in chunks.into_iter().rev() {
                    let chunk = after.chunk(coord);
                    assert!(
                        after
                            .buildings_in_chunk(coord)
                            .iter()
                            .any(|candidate| candidate.id == plan.id)
                    );
                    for &&p in claimed_floor.iter().filter(|p| p.chunk() == coord) {
                        assert_eq!(after.building_id_at(p), Some(plan.id));
                        assert_eq!(chunk.tile(p), Some(after.tile(p)));
                    }
                }
                extended.insert((seed, parcel.forward));
            }
        }
    }
    assert_eq!(extended, BTreeSet::from([(702, [0, 1]), (708, [1, 0])]));
    assert!(shallow > 0, "survey must exercise a constrained lot");
}
