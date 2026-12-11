use worldgen::{
    Feature, Point,
    regional::{
        PUBLIC_VENUE_REGION_GENERATOR_VERSION, ParkedBody, ParkedVehicle, ParkingBay, ParkingUse,
        RegionalWorld,
    },
};

#[test]
fn vehicle_footprints_follow_rotation_and_lateral_position() {
    for forward in [[1, 0], [0, 1], [-1, 0], [0, -1]] {
        for body in [
            ParkedBody::Sedan,
            ParkedBody::CargoVan,
            ParkedBody::Wagon,
            ParkedBody::Compact,
        ] {
            for offset_cm in [-18, 18] {
                let bay = ParkingBay {
                    center: Point::new(-32, 31),
                    forward,
                    site: Point::new(-35, 30),
                    use_kind: ParkingUse::Retail,
                    needs_paint: true,
                    vehicle: Some(ParkedVehicle {
                        body,
                        offset_cm,
                        paint: 1,
                        reversed: true,
                    }),
                };
                let q = |s, d| {
                    Point::new(
                        bay.center.x + forward[0] * d + forward[1] * s,
                        bay.center.y + forward[1] * d - forward[0] * s,
                    )
                };
                for d in -2..=2 {
                    assert!(bay.blocks(q(0, d)));
                    assert!(bay.blocks(q(i32::from(offset_cm.signum()), d)));
                    assert!(!bay.blocks(q(-i32::from(offset_cm.signum()), d)));
                }
                assert!(!bay.blocks(q(0, -3)));
                assert!(!bay.blocks(q(0, 3)));
                assert!(!bay.blocks(bay.aisle_point()));
                assert!(
                    !ParkingBay {
                        vehicle: None,
                        ..bay
                    }
                    .blocks(bay.center)
                );
            }
        }
    }
}

#[test]
fn roads_reach_seeded_courts_and_archived_regions_keep_their_bays_empty() {
    let seed = 21911;
    let old = RegionalWorld::with_version(seed, PUBLIC_VENUE_REGION_GENERATOR_VERSION).unwrap();
    let current = RegionalWorld::new(seed).unwrap();
    assert_eq!(old.catalogued_parking_bays().count(), 0);
    for kind in [
        ParkingUse::Residential,
        ParkingUse::Workplace,
        ParkingUse::Lodging,
    ] {
        let bay = current
            .catalogued_parking_bays()
            .find(|b| {
                b.use_kind == kind
                    && b.vehicle.is_some()
                    && current.tile(b.aisle_point()).walkable()
            })
            .unwrap();
        assert!(
            current
                .parking_bays_in_chunk(bay.center.chunk())
                .contains(&bay)
        );
        assert_eq!(
            current.tile(bay.center).feature,
            Some(Feature::ParkedVehicle)
        );
        assert_eq!(
            current.chunk(bay.center.chunk()).tile(bay.center),
            Some(current.tile(bay.center))
        );
        assert_ne!(old.tile(bay.center).feature, Some(Feature::ParkedVehicle));
    }
}
