use super::*;

fn road(tier: RoadTier, points: &[[f64; 2]]) -> NonGridRoadEdge {
    NonGridRoadEdge {
        id: 0,
        from: 0,
        to: 1,
        tier,
        points: points.to_vec(),
        allow_heavy_freight: false,
        has_bike_lane: false,
    }
}

#[test]
fn fitting_crosses_signed_cell_boundaries_without_losing_candidates() {
    let roads = [
        road(
            RoadTier::Arterial,
            &[[-110.0, -91.0], [17.5, 46.0], [128.0, 43.0]],
        ),
        road(
            RoadTier::Alley,
            &[[-7.5, 64.0], [-7.5, 64.0], [-7.5, -106.0]],
        ),
        road(RoadTier::Local, &[[42.0, 15.99], [60.0, -96.0]]),
        road(RoadTier::Collector, &[[-42.0, -16.01], [38.0, -16.0]]),
    ];
    let mut grid = FitGrid::new(&roads);
    for (x, y, angle) in [
        (-32., -16., 0.7),
        (31.9, -16., -1.1),
        (-32.1, 4., 2.0),
        (0., 24., 0.),
    ] {
        grid.insert(OrientedBox {
            center: [x, y],
            half_extents: [21.3, 7.6],
            angle_rad: angle,
        });
    }
    // Compare with exact geometry without a spatial index.
    for y in -65..=65 {
        for x in -65..=65 {
            let p = Point::new(x, y);
            let xy = [f64::from(x), f64::from(y)];
            for skip in [None, Some(0)] {
                let blocked = grid.buildings.iter().enumerate().any(|(i, &b)| {
                    Some(i) != skip && contains_padded_obb(b, xy[0], xy[1], DOOR_CLEARANCE)
                });
                assert_eq!(grid.blocked(p, skip), blocked, "occupancy {p:?}");
            }
            let sidewalk = grid
                .streets
                .iter()
                .any(|s| s.distance_sq(xy) <= (s.width + WALK_REACH).powi(2));
            assert_eq!(grid.sidewalk(p), sidewalk, "sidewalk {p:?}");
            if (x * 37 + y) % 11 != 0 {
                continue;
            }
            let candidate = OrientedBox {
                center: xy,
                half_extents: [6.7, 12.3],
                angle_rad: xy[0] * 0.1,
            };
            let collision = grid
                .buildings
                .iter()
                .any(|&b| obb_overlaps(candidate, b, 0.35));
            assert_eq!(grid.collides(candidate, 0.35), collision, "lots {p:?}");
            let touches = obb_perimeter_samples(candidate).iter().any(|&sample| {
                grid.streets.iter().any(|s| {
                    let width = s.width + if s.alley { 0.55 } else { 0.25 };
                    s.distance_sq(sample) < width * width
                })
            });
            assert_eq!(
                grid.clears_streets(candidate, 0.25),
                !touches,
                "clearance {p:?}"
            );
        }
    }
}

#[test]
fn doorway_search_respects_blockers_and_the_v400_expansion_limit() {
    // A single-file lane exercises the distance limit. Opening up both
    // sides consumes the expansion budget before the same exit is found.
    let street = road(RoadTier::Alley, &[[27., -20.], [27., 20.]]);
    let mut grid = FitGrid::new(&[street]);
    assert!(!grid.reaches_street(Point::new(0, 0)));
    for y in [-2., 2.] {
        grid.insert(OrientedBox {
            center: [12., y],
            half_extents: [13., 1.],
            angle_rad: 0.,
        });
    }
    grid.insert(OrientedBox {
        center: [-2., 0.],
        half_extents: [1., 3.],
        angle_rad: 0.,
    });
    assert!(grid.reaches_street(Point::new(0, 0)));
    assert!(!grid.reaches_street(Point::new(-1, 0)));
    grid.insert(OrientedBox {
        center: [12., 0.],
        half_extents: [0.5, 1.],
        angle_rad: 0.,
    });
    assert!(!grid.reaches_street(Point::new(0, 0)));
}
