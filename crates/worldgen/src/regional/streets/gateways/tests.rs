use super::*;
use crate::PCG_V3_REGION_GENERATOR_VERSION as V3;

#[test]
fn approach_covers_endpoint_crossings_and_reverse_overlaps() {
    let (a, b) = ([-10., 4.], [10., 4.]);
    for (c, d, t) in [
        ([-4., 0.], [-4., 8.], Some(0.3)),
        ([10., 4.], [10., 8.], Some(1.0)),
        ([6., 4.], [-2., 4.], Some(0.4)),
        ([15., 4.], [-18., 4.], Some(0.0)),
        ([-20., 3.], [14., 3.], None),
        ([12., 4.], [13., 4.], None),
        ([0., 2.], [0., 3.9], None),
    ] {
        assert_eq!(intersection(a, b, c, d), t);
        assert_eq!(intersection(a, b, d, c), t);
    }
}

#[test]
fn both_ends_of_regional_links_join_actual_motor_streets() {
    for seed in [42, 573114, 99173] {
        let world = RegionalWorld::load_or_build_cached(seed, V3).unwrap();
        let routes = world.town_gateways();
        let mut forward = 0;
        let mut reverse = 0;
        let mut bins = 0;
        let mut seen = std::collections::BTreeSet::new();
        assert_eq!(GatewayIndex::build(&world).routes, routes);
        for g in routes {
            assert!(seen.insert((g.settlement, g.neighbor)));
            if g.settlement < g.neighbor {
                forward += 1;
            } else {
                reverse += 1;
            }
            let town = world.non_grid_town_for(g.settlement).unwrap();
            let edge = &town.edges[g.road];
            let [x, z] = *g.points.last().unwrap();
            assert_ne!(edge.tier, RoadTier::Alley);
            assert!(
                edge.points
                    .windows(2)
                    .any(|p| super::super::point_to_seg_dist_sq_2d(
                        x, z, p[0][0], p[0][1], p[1][0], p[1][1]
                    ) < 1e-8)
            );
            for pair in g.points.windows(2) {
                let d = minus(pair[1], pair[0]);
                let count = (dot(d, d).sqrt() / 6.).ceil() as usize;
                assert!(count > 0);
                for i in 0..=count {
                    let [x, z] = station(pair[0], pair[1], i as f64 / count as f64);
                    let pt = Point::new(x.round() as i32, z.round() as i32);
                    assert!(
                        world.road_link_covers(g.settlement, g.neighbor, pt),
                        "{g:?} left its surveyed right of way at {pt:?}"
                    );
                    assert!(
                        world
                            .town_gateways_in_chunk(pt.chunk())
                            .any(|other| std::ptr::eq(g, other))
                    );
                    assert!(world.point_inside_non_grid_vehicle_lane(pt));
                    bins += 1;
                }
            }
        }
        eprintln!(
            "seed {seed} {} gateways on {} links ({forward} forward, {reverse} reverse, {bins} stations)",
            routes.len(),
            world.atlas().roads().len()
        );
        assert!(forward > 0 && reverse > 0);
        assert!(routes.len() >= world.atlas().roads().len());
    }
}
