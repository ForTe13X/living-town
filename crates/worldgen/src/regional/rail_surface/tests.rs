use super::*;
use crate::regional::{PCG_V3_REGION_GENERATOR_VERSION as V3, RegionalWorld};
use std::collections::BTreeSet;

#[test]
fn passenger_tracks_reach_both_platforms_and_keep_clear_of_fitted_buildings() {
    for seed in [42, 573114, 99173] {
        let r = RegionalWorld::load_or_build_cached(seed, V3).expect("rail world");
        let services = r.passenger_services();
        let stations = r.station_accesses();
        assert_eq!(r.rail_stations(), r.surface_rail_stops());
        assert!(stations.len() > 4);
        assert_eq!(stations.len() - 1, services.len());
        let mut lines = BTreeSet::new();
        let mut platforms = BTreeSet::new();
        let mut metres = 0.;
        let mut samples = 0;
        for service in services {
            assert!(lines.insert(service.id));
            assert_eq!(
                r.passenger_service(service.id).expect("service").stops,
                service.stops
            );
            let path = service.path();
            assert_eq!(path.first(), Some(&service.stops[0]));
            assert_eq!(path.last(), Some(&service.stops[1]));
            let mut total = 0.;
            for pair in path.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let (x, z) = (f64::from(b.x - a.x), f64::from(b.y - a.y));
                let length = x.hypot(z);
                assert!(length >= 1.);
                let steps = (length / 91.).ceil() as i32;
                for i in 0..steps {
                    let t = f64::from(i) / f64::from(steps);
                    let pose = service.position(total + t * length);
                    let [px, pz] = pose.point;
                    assert!(
                        (px - f64::from(a.x) - x * t).abs() < 1e-6
                            && (pz - f64::from(a.y) - z * t).abs() < 1e-6
                    );
                    let point = Point::new(px.round() as i32, pz.round() as i32);
                    assert_eq!(
                        r.surface_rail_role_at(point),
                        Some(RailTileKind::Track),
                        "{seed} {point:?}"
                    );
                    assert!(
                        r.rail_segments_in_chunk(point.chunk())
                            .iter()
                            .any(|s| s.kind == RailLineKind::Mainline
                                && in_corridor(point, s.from, s.to, 1)
                                && i64::from(s.to.x - s.from.x) * i64::from(b.y - a.y)
                                    == i64::from(s.to.y - s.from.y) * i64::from(b.x - a.x))
                    );
                    samples += 1;
                }
                total += length;
            }
            assert!((total - service.length_m).abs() < 1e-6);
            metres += total;
            for (i, id) in service.stops.iter().enumerate() {
                platforms.insert(*id);
                let st = stations
                    .iter()
                    .find(|a| a.station.id == *id)
                    .expect("stop")
                    .station;
                let [dx, dz] = service.position(total * i as f64).tangent;
                let [x, z] = st.tangent();
                assert!((x * dz - z * dx).abs() < 1e-8);
            }
        }
        assert_eq!(platforms.len(), stations.len());

        for access in stations {
            let st = access.station;
            assert!(st.boarding_strip(access.boarding));
            assert!(!st.boarding_strip(st.id));
            let [s, u] = st.local(access.street);
            assert!(s * s + u * u < 65 * 65);
            for fixture in st.restroom_fixtures() {
                assert_eq!(
                    r.surface_rail_role_at(fixture.point),
                    Some(RailTileKind::Platform)
                );
                assert!(!st.boarding_strip(fixture.point));
            }
            for x in st.platform_min.x..st.platform_max.x {
                for y in st.platform_min.y..st.platform_max.y {
                    let p = Point::new(x, y);
                    let [s, u] = st.local(p);
                    assert_eq!(st.at(s, u), p);
                    assert!(!r.atlas().is_open_water(p));
                    assert!(r.active_town_building_at(p, None).is_none());
                    if let Some(id) = r.building_id_at(p) {
                        assert!(
                            r.is_legacy_building_suppressed(id, None),
                            "{seed} {p:?} touches {id:?}"
                        );
                    }
                    assert_eq!(
                        r.surface_rail_role_at(p),
                        Some(if u.abs() <= 1 {
                            RailTileKind::Track
                        } else {
                            RailTileKind::Platform
                        })
                    );
                }
            }
        }

        // Independent support function for the length of a carriage
        // against the oriented exterior of every active street block.
        for town in r.non_grid_towns() {
            for b in &town.buildings {
                if b.storeys == 0 {
                    continue;
                }
                let [x, z] = b.obb.center;
                let [hw, hd] = b.obb.half_extents;
                for seg in r.rail_segments_in_chunk(b.door_world.chunk()) {
                    let dx = f64::from(seg.to.x - seg.from.x);
                    let dz = f64::from(seg.to.y - seg.from.y);
                    let d = dx.hypot(dz);
                    let (u, v) = (dx / d, dz / d);
                    let (a, c) = (x - f64::from(seg.from.x), z - f64::from(seg.from.y));
                    let s = (a * u + c * v).clamp(0., d);
                    if (a - s * u).hypot(c - s * v) > hw.hypot(hd) + 2. {
                        continue;
                    }
                    let (sin, cos) = b.obb.angle_rad.sin_cos();
                    let lateral = hw * (-cos * v + sin * u).abs() + hd * (cos * u + sin * v).abs();
                    if s > 0. && s < d && r.active_town_building_at(b.door_world, None).is_some() {
                        assert!(
                            (a * v - c * u).abs() > lateral + 1.8,
                            "{seed} {seg:?} reaches {}",
                            b.id
                        );
                    }
                }
            }
        }
        eprintln!(
            "{seed} {} unique services, {} clear platforms, {metres:.0}m aligned, {samples} samples",
            lines.len(),
            platforms.len()
        );
    }
}
