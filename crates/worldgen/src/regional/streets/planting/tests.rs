use super::*;
use crate::{
    CHUNK_SIZE, PCG_V3_REGION_GENERATOR_VERSION as V3, Terrain,
    regional::nav_topology::{self, StaticObstacleKind},
};
use std::collections::BTreeSet;

#[test]
fn trunks_share_navigation_clearance_and_do_not_compete_over_chunk_borders() {
    for seed in [42, 573114, 99173] {
        let w = RegionalWorld::load_or_build_cached(seed, V3).expect("world");
        let mut trees = Vec::new();
        let mut types = BTreeSet::new();
        let mut beds = 0;
        let mut cross_chunk = 0;
        let mut trunks = 0;
        let c = w.non_grid_start_point().chunk();
        for dz in -5..=5 {
            for dx in -5..=5 {
                let key = ChunkCoord::new(c.x + dx, c.y + dz);
                let candidates = w.planting_candidates(key, None);
                let walks = w.walks_touching(key, None);
                for t in &candidates.trees {
                    let at = t.plant.at;
                    assert_eq!(
                        w.walk_touches_tile(at, None),
                        walks.iter().any(|walk| walk.reaches(at, 0.5))
                    );
                }
                let planting = w.town_planting(key, None);
                let o = key.origin();
                for y in 0..CHUNK_SIZE {
                    for x in 0..CHUNK_SIZE {
                        let q = Point::new(o.x + x, o.y + y);
                        assert_eq!(w.town_trunk_at(q, None), planting.trunk_at(q));
                    }
                }
                assert!(Arc::ptr_eq(&planting, &w.town_planting(key, None)));
                if planting.trees.is_empty() {
                    beds += planting.beds.len();
                    continue;
                }
                let near = nav_topology::chunk_structures_with_pinned(&w, key, None);
                for &t in &planting.trees {
                    let p = t.plant.at;
                    assert_eq!(p.chunk(), key);
                    assert!(planting.trunk_at(p));
                    assert!(!w.rail_reserves_point(p, f64::from(t.plant.radius_dm) * 0.1));
                    assert!(!w.point_inside_non_grid_vehicle_lane(p));
                    assert!(!w.atlas().is_open_water(p));
                    if t.site != TreeSite::StreetPit {
                        assert!(
                            near.iter()
                                .any(|o| o.kind == StaticObstacleKind::StreetTreePit
                                    && o.signed_distance(f64::from(p.x), f64::from(p.y)) < 0.)
                        );
                        trunks += 1;
                    }
                    for &other in &trees {
                        assert!(!t.crowded_by(other) && !other.crowded_by(t));
                        let q = other.plant.at;
                        assert_ne!(p, q);
                        if q.chunk() != key && p.x.abs_diff(q.x) <= 8 && p.y.abs_diff(q.y) <= 8 {
                            cross_chunk += 1;
                        }
                    }
                    trees.push(t);
                    types.insert(t.site);
                }
                beds += planting.beds.len();
            }
        }
        eprintln!(
            "{seed}: {} trees in {types:?}, {trunks} additional obstacles, {cross_chunk} nearby pairs across seams, {beds} beds",
            trees.len()
        );
        assert!(!trees.is_empty() && trunks > 0 && beds > 0 && cross_chunk > 0);
    }
}

#[test]
fn stations_keep_stairs_off_roads_and_crowns_clear_of_the_railway() {
    for seed in [42, 573114, 99173] {
        let w = RegionalWorld::load_or_build_cached(seed, V3).expect("world");
        let mut checked = BTreeSet::new();
        let mut samples = 0;
        for a in w.station_accesses() {
            let station = a.station;
            for s in -22..=22 {
                for u in -10_i32..=10 {
                    let p = station.at(s, u);
                    checked.insert(p.chunk());
                    if u.abs() > 4 && !(s.abs() <= 1 && u.abs() <= 7) {
                        continue;
                    }
                    let (tile, id) = w.project_ground(p, w.tile(p), None);
                    assert!(
                        id.is_none()
                            && !matches!(
                                tile.terrain,
                                Terrain::Road | Terrain::Bridge | Terrain::Water
                            ),
                        "{seed} {p:?} {tile:?} {id:?}"
                    );
                    assert!(
                        w.street_contact(f64::from(p.x), f64::from(p.y), None)
                            .is_none()
                    );
                    if u.abs() <= 4 || station.on_stairs(p) {
                        assert!(w.rail_reserves_point(p, 0.));
                    }
                    samples += 1;
                }
            }
        }
        for &coord in &checked {
            let plan = w.street_plan(coord, None);
            assert!(
                plan.fixtures
                    .iter()
                    .all(|f| !w.rail_space_reserved(f.center, f.radius_m))
            );
            assert!(
                plan.cars
                    .iter()
                    .all(|c| !w.rail_space_reserved(c.center, 2.45))
            );
            for tree in &w.town_planting(coord, None).trees {
                assert!(
                    !w.rail_reserves_point(tree.plant.at, f64::from(tree.plant.radius_dm) * 0.1)
                );
            }
            assert!(
                w.utilities_in_chunk(coord)
                    .iter()
                    .all(|u| !w.rail_reserves_point(u.point, 0.8))
            );
        }
        eprintln!(
            "{seed}: {samples} rail and stair points, {} rail-side chunks",
            checked.len()
        );
        assert!(samples > 4000);
    }
}
