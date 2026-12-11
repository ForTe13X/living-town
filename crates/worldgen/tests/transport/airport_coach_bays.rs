use worldgen::{
    Point, Terrain,
    regional::{
        AIRPORT_COACH_REGION_GENERATOR_VERSION, AIRPORT_PASSENGER_HALL_REGION_GENERATOR_VERSION,
        CoachBaySurface, RegionalWorld,
    },
};

#[test]
fn paired_towns_keep_the_existing_bus_and_fit_a_separate_boarding_approach() {
    for seed in [42, 731] {
        let world =
            RegionalWorld::with_version(seed, AIRPORT_COACH_REGION_GENERATOR_VERSION).unwrap();
        let paired: Vec<_> = world
            .airport_links()
            .filter_map(|line| world.airport_coach_bay_for(line.id).map(|bay| (line, bay)))
            .collect();
        assert!(
            !paired.is_empty(),
            "no ordinary airport-to-bus fit on seed {seed}"
        );
        for (airport, bay) in paired {
            let district = world
                .urban_districts()
                .iter()
                .find(|district| district.id == bay.bus)
                .unwrap();
            assert_eq!(airport.municipality, district.settlement);
            let local_bus = world.bus_loop(bay.bus).unwrap();
            let local_berth = local_bus.stops[bay.stop].lane_index;
            assert!(local_bus.road_footprint(local_berth).iter().all(|&point| {
                world.tile(point).terrain == Terrain::Road
                    && world.airport_coach_surface_at(point).is_none()
            }));
            assert_eq!(bay.walk.first(), Some(&bay.boarding));
            assert_eq!(bay.walk.last(), Some(&local_bus.stops[bay.stop].boarding));
            assert!(bay.walk.windows(2).all(|pair| {
                pair[0].x.abs_diff(pair[1].x) + pair[0].y.abs_diff(pair[1].y) == 1
            }));
            assert!(
                bay.walk
                    .iter()
                    .all(|&point| !world.ground_detail_blocks_at(point))
            );
            assert_eq!(
                world.airport_coach_surface_at(bay.boarding),
                Some(CoachBaySurface::Landing)
            );
            assert_eq!(
                world.airport_coach_surface_at(bay.marker),
                Some(CoachBaySurface::Marker)
            );
            assert!(world.ground_detail_blocks_at(bay.marker));
            assert!(!world.ground_detail_blocks_at(bay.marker_stand));
            let [x, y] = bay.marker_facing;
            assert_eq!(
                bay.marker_stand,
                Point::new(bay.marker.x + x, bay.marker.y + y)
            );
            let shelter = bay
                .shelter
                .expect("the paired town has a covered waiting area");
            assert!([6, 8].contains(&shelter.width));
            assert_eq!(
                world.airport_coach_surface_at(shelter.anchor),
                Some(CoachBaySurface::Shelter)
            );
            for (&point, position) in bay
                .joins
                .iter()
                .zip([bay.lane_mm.first().unwrap(), bay.lane_mm.last().unwrap()])
            {
                assert_eq!(position, &[point.x * 1000, point.y * 1000]);
                assert_eq!(world.tile(point).terrain, Terrain::Road);
            }
            let result = world.survey_airport_coach_route(airport.id).unwrap();
            for leg in result {
                match leg {
                    Ok(fit) => assert!(fit.metres >= 1_000 && fit.positions_mm.len() > 100),
                    Err(failure) => assert!(
                        failure
                            .candidate_metres
                            .is_some_and(|length| length >= 1_000)
                    ),
                }
            }
        }
    }
}

#[test]
fn archived_airport_hall_worlds_keep_their_original_town_bus_stops() {
    let world =
        RegionalWorld::with_version(42, AIRPORT_PASSENGER_HALL_REGION_GENERATOR_VERSION).unwrap();
    assert!(world.airport_coach_bays().next().is_none());
    assert!(world.bus_loops().next().is_some());
    let link = world.airport_links().next().unwrap();
    assert!(world.airport_coach_bay_for(link.id).is_none());
    assert!(world.survey_airport_coach_route(link.id).is_none());
}
