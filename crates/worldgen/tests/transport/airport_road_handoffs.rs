use worldgen::{Point, Terrain, regional::RegionalWorld};

#[test]
fn ordinary_gateway_contacts_follow_paved_shuttle_geometry_on_both_legs() {
    for seed in [42, 731] {
        let world = RegionalWorld::new(seed).unwrap();
        let (line, bay) = world
            .airport_links()
            .find_map(|line| Some((line, world.airport_coach_bay_for(line.id)?)))
            .expect("existing paired airport and town");
        let handoffs = line.gateway_handoffs();
        for contacts in [&handoffs.departure, &handoffs.arrival] {
            assert!(!contacts.is_empty());
            for contact in contacts {
                assert_eq!(
                    line.lane_position_mm(contact.lane_index),
                    contact.position_mm
                );
                assert_ne!(contact.point, line.stops[0].destination);
                assert_eq!(world.tile(contact.point).terrain, Terrain::Road);
                let pose = line.pose(contact.lane_index, 0.);
                for (actual, signed) in pose.forward.into_iter().zip(contact.forward_mm) {
                    assert!((actual - signed as f32 / 1000.).abs() < 0.002);
                }
            }
        }
        let fitted: Vec<_> = (0..2)
            .filter_map(|tap| world.airport_coach_town_approach(bay.bus, tap))
            .collect();
        assert!(!fitted.is_empty(), "no swept seam found in seed {seed}");
        for fit in fitted {
            assert!(fit.metres > 15);
            assert_eq!(fit.positions_mm.len(), fit.headings.len());
            let footprint = fit.footprint_cells();
            assert!(footprint.len() > 50);
            assert!(footprint.iter().all(|&point| {
                matches!(world.tile(point).terrain, Terrain::Road | Terrain::Bridge)
                    && !world.ground_detail_blocks_at(point)
            }));
            assert!(fit.positions_mm.windows(2).all(|pair| {
                let distance = (pair[1][0] - pair[0][0]) as f32;
                let across = (pair[1][1] - pair[0][1]) as f32;
                distance.hypot(across) <= 252.
            }));
            let [x, y] =
                fit.positions_mm[0].map(|coordinate| (coordinate as f64 / 1000.).round() as i32);
            assert_eq!(world.tile(Point::new(x, y)).terrain, Terrain::Road);
        }
    }
}
