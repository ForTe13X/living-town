use std::collections::BTreeSet;
use worldgen::{
    Feature, Point, RoomKind, Terrain,
    regional::{
        MEDICAL_EMERGENCY_COURT_REGION_GENERATOR_VERSION,
        MEDICAL_PARKING_ISLAND_REGION_GENERATOR_VERSION, MedicalEmergencySurface, RegionalWorld,
    },
    storeys::FloorCellKind,
};

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

#[test]
fn emergency_courts_preserve_hospital_access_and_fit_static_ambulance_envelopes() {
    use MedicalEmergencySurface::{
        Aisle, Bay, Canopy, CanopyPost, Drive, RoadMouth, Staging, Walk,
    };

    let mut headings = BTreeSet::new();
    for seed in [42, 13781, 97] {
        let old =
            RegionalWorld::with_version(seed, MEDICAL_PARKING_ISLAND_REGION_GENERATOR_VERSION)
                .unwrap();
        let world =
            RegionalWorld::with_version(seed, MEDICAL_EMERGENCY_COURT_REGION_GENERATOR_VERSION)
                .unwrap();
        let [prior] = old.medical_campuses() else {
            panic!("missing archived hospital for {seed}");
        };
        let [campus] = world.medical_campuses() else {
            panic!("missing current hospital for {seed}");
        };
        assert_eq!(campus.building(), prior.building());
        assert_eq!(prior.approaches, campus.approaches);
        assert_eq!(campus.approaches.len(), 4);
        assert!(prior.emergency.is_none());
        let earlier = prior.parking.as_ref().unwrap();
        let existing = campus.parking.as_ref().unwrap();
        assert_eq!(earlier.bays, existing.bays);
        assert_eq!(earlier.driveway, existing.driveway);
        assert_eq!(earlier.walk_to_entrance, existing.walk_to_entrance);
        assert_eq!(earlier.islands, existing.islands);
        assert!(earlier.pavement().eq(existing.pavement()));

        let protected: BTreeSet<_> = existing
            .pavement()
            .chain(existing.driveway.iter().copied())
            .chain(existing.walk_to_entrance.iter().copied())
            .chain(existing.islands.iter().flat_map(|island| island.cells()))
            .chain(
                campus
                    .approaches
                    .iter()
                    .flat_map(|a| a.points.iter().copied()),
            )
            .collect();
        for &p in &protected {
            assert_eq!(world.tile(p), old.tile(p));
            assert_eq!(
                world.ground_detail_blocks_at(p),
                old.ground_detail_blocks_at(p)
            );
            assert!(old.medical_emergency_surface_at(p).is_none());
        }

        let Some(court) = &campus.emergency else {
            println!("seed {seed} declined an emergency fit");
            continue;
        };
        headings.insert(court.aisle.along);
        assert!((2..=4).contains(&court.bays.len()));
        assert!(court.bays.iter().any(|b| b.parked));
        assert!(court.bays.iter().any(|b| !b.parked));
        assert_eq!(court.aisle.width, 8);
        assert!(
            court
                .aisle
                .cells()
                .all(|p| world.tile(p).walkable() && court.surface_at(p) == Some(Aisle))
        );
        assert_eq!(court.road_mouth.len(), 8);
        if seed == 13781 {
            assert!(
                court.surfaces().any(|(p, role)| {
                    matches!(role, Drive | Aisle)
                        && [(1, 0), (-1, 0), (0, 1), (0, -1)]
                            .into_iter()
                            .map(|(dx, dy)| Point::new(p.x + dx, p.y + dy))
                            .any(|q| {
                                court.surface_at(q).is_none()
                                    && old.tile(q).terrain == Terrain::Field
                                    && world.tile(q).terrain == Terrain::Grass
                            })
                }),
                "the finished drive should reserve a maintained verge on this site"
            );
        }
        assert!(court.road_mouth.contains(&court.road));
        assert_eq!(court.driveway.first(), Some(&court.road));
        for p in &court.road_mouth {
            assert!(world.road_link_covers(campus.road_link[0], campus.road_link[1], *p));
            assert_eq!(world.tile(*p).terrain, Terrain::Road);
            assert!(!protected.contains(p));
        }
        assert_ne!(court.door, campus.entrance);
        let approach = campus
            .approaches
            .iter()
            .find(|a| a.door == court.door && !a.receiving)
            .unwrap();
        assert_eq!(approach.points[approach.points.len() - 2], court.outside);
        assert_eq!(world.tile(court.door).feature, Some(Feature::Door));
        assert_eq!(distance(court.outside, court.door), 1);
        assert_eq!(distance(court.inside, court.door), 1);
        assert!(matches!(
            campus
                .building()
                .resolved_storeys
                .as_ref()
                .unwrap()
                .floor(0)
                .unwrap()
                .cell(court.clinical),
            Some(FloorCellKind::Room(
                RoomKind::Examination | RoomKind::Nursing
            ))
        ));
        assert_eq!(court.walk_to_door.last(), Some(&court.door));
        assert_eq!(
            court.walk_to_door[court.walk_to_door.len() - 2],
            court.outside
        );
        assert!(
            court
                .walk_to_door
                .windows(2)
                .all(|p| distance(p[0], p[1]) == 1)
        );
        assert!(
            court.walk_to_door[..court.walk_to_door.len() - 1]
                .iter()
                .all(
                    |&p| matches!(court.surface_at(p), Some(Walk | Canopy | Staging))
                        && world.tile(p).walkable()
                )
        );

        for (index, bay) in court.bays.iter().enumerate() {
            assert_eq!(usize::from(bay.id), index);
            assert_eq!((bay.footprint.length, bay.footprint.width), (3, 5));
            assert_eq!(bay.forward, bay.footprint.across.map(|x| -x));
            assert_eq!(court.surface_at(bay.staging), Some(Staging));
            assert!(court.canopy.contains(bay.staging));
            assert!(world.tile(bay.staging).walkable());
            assert!(
                bay.footprint
                    .cells()
                    .all(|p| world.tile(p).feature == bay.parked.then_some(Feature::ParkedVehicle))
            );
            assert!(bay.vehicle_sweep().contains(&bay.center));
            assert!(
                bay.vehicle_sweep()
                    .iter()
                    .all(|&p| match court.surface_at(p) {
                        Some(RoadMouth | Drive | Aisle) => true,
                        Some(Bay(id)) => id == bay.id,
                        None => world.tile(p).terrain == Terrain::Road,
                        _ => false,
                    })
            );
        }
        for p in court.canopy_posts {
            assert!(court.canopy.contains(p));
            assert_eq!(court.surface_at(p), Some(CanopyPost));
            assert!(!world.tile(p).walkable());
            assert!(!court.walk_to_door.contains(&p));
        }
        let owner = court.aisle.origin.chunk();
        assert_eq!(
            world
                .medical_emergency_courts_in_chunk(owner)
                .collect::<Vec<_>>(),
            [court]
        );
        let mut chunks = std::collections::BTreeMap::new();
        for (point, surface) in court.surfaces() {
            assert_eq!(world.medical_emergency_surface_at(point), Some(surface));
            let now = world.tile(point);
            assert_eq!(now.elevation, old.tile(point).elevation);
            assert_eq!(
                chunks
                    .entry(point.chunk())
                    .or_insert_with(|| world.chunk(point.chunk()))
                    .tile(point),
                Some(now)
            );
            if point.chunk() != owner {
                assert!(
                    world
                        .medical_emergency_courts_in_chunk(point.chunk())
                        .next()
                        .is_none()
                );
            }
        }
        println!(
            "seed {seed}: road {:?}, door {:?}, clinical {:?}, {:?} bays, canopy {:?}",
            court.road,
            court.door,
            court.clinical,
            court.bays.len(),
            court.canopy
        );
    }
    assert!(headings.len() >= 2, "witness distinct signed orientations");
}
