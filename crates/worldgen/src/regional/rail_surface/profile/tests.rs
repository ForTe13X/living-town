use super::*;
use crate::regional::rail_surface::PassengerService;
use crate::regional::{PCG_V3_REGION_GENERATOR_VERSION as V3, contact_chunk};
use std::collections::BTreeSet;

#[test]
fn train_floors_meet_the_platform_and_real_crossings_keep_their_own_access() {
    for seed in [42, 573114, 99173] {
        let r = RegionalWorld::load_or_build_cached(seed, V3).expect("world");
        let mut stops = 0;
        let mut passages = 0;
        let mut grade_crossings = 0;
        let mut private = 0;
        let mut legacy = 0;
        let mut wet = 0;
        let mut bridges = BTreeSet::new();
        for route in r.passenger_services() {
            for (i, id) in route.stops.iter().enumerate() {
                let st = r
                    .rail_stations()
                    .iter()
                    .find(|s| s.id == *id)
                    .expect("stop");
                let d = i as f64 * route.length_m;
                let [a, b] = route.bogies(d);
                let (u, v) = (
                    r.rail_head_y(a).expect("rear"),
                    r.rail_head_y(b).expect("cab"),
                );
                assert!(
                    (length(delta(a, b)) - PassengerService::HALF_WHEELBASE_M * 2.).abs() < 0.001
                );
                let axis = unit(delta(b, a));
                for s in -10..=10 {
                    for j in [-4, -3, -2, 2, 3, 4] {
                        let p = st.at(s, j);
                        let [x, z] = at(p);
                        let h = r.ground_patch(p.chunk(), None).surface_y(x, z, 0.);
                        let t = dot(delta(at(p), a), axis) / length(delta(a, b));
                        let floor = u + (v - u) * t + PassengerService::FLOOR_ABOVE_RAIL_M;
                        assert!(
                            (floor - f64::from(h)).abs() < 0.004,
                            "{seed} {id:?} {s}/{j}: {floor} vs {h}"
                        );
                        assert!(r.is_restricted_vehicle_zone(p));
                        passages += 1;
                    }
                }
                assert_eq!(r.deck_step(st.at(0, 1), st.at(0, 2)), Some(false));
                assert_eq!(r.deck_step(st.at(0, 4), st.at(0, 5)), Some(true));
                assert_eq!(r.deck_step(st.at(3, 4), st.at(3, 5)), Some(false));
                stops += 1;
            }
            let mut previous = None;
            for s in (0..route.length_m as i32).step_by(8) {
                let [x, z] = route.at(f64::from(s));
                let p = grid([x, z]);
                if r.atlas().is_open_water(p) {
                    let c = contact_chunk(x, z);
                    let slabs = r.transport_decks_in_chunk(c);
                    let contact = slabs
                        .iter()
                        .filter(|d| d.railway)
                        .find_map(|d| d.contact(x, z))
                        .unwrap_or_else(|| panic!("rail ends over water at {seed} {p:?}"));
                    assert!(contact.motor_margin_m < 0. && contact.walkable());
                    let head = r.rail_head_y([x, z]).expect("head");
                    assert!((head - f64::from(contact.height_m) - HEAD + 0.04).abs() < 0.023);
                    if let Some(y) = previous {
                        let rise: f64 = head - y;
                        assert!(rise.abs() <= 0.08 * 8.);
                    }
                    previous = Some(head);
                    bridges.insert(c);
                    wet += 1;
                    continue;
                }
                previous = None;
                if s > 1400 && f64::from(s) < route.length_m - 1400. {
                    continue;
                }
                if let Some(id) = r.building_id_at(p) {
                    assert!(
                        r.is_legacy_building_suppressed(id, None),
                        "{seed} retained building {id:?}"
                    );
                    assert!(!r.is_legacy_building_suppressed(id, Some(id)));
                    legacy += 1;
                }
                if !r.is_restricted_vehicle_zone(p) {
                    assert!(r.road_beneath_rail(p));
                    assert!(
                        r.rail_patch(p.chunk())
                            .plates()
                            .iter()
                            .any(|q| q.finish == RailFinish::Crossing)
                    );
                    grade_crossings += 1;
                } else if !r.road_beneath_rail(p)
                    && r.atlas.sample(p).is_some_and(|a| a.road.is_some())
                {
                    private += 1;
                }
            }
        }
        eprintln!(
            "{seed} {stops} stops {passages} platform points, {legacy} suppressed, {grade_crossings} level crossings, {private} atlas aliases, {wet} wet points across {} chunks",
            bridges.len()
        );
        assert!(stops >= 8 && passages > 1000 && wet > 50 && grade_crossings > 0 && legacy > 0);
    }
}
