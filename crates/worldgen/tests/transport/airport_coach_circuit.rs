use worldgen::regional::RegionalWorld;

#[test]
fn seed_42_has_one_closed_coach_with_the_original_boarding_contacts() {
    let world = RegionalWorld::new(42).unwrap();
    let mut services = world.airport_coach_circuits();
    let circuit = services
        .next()
        .expect("this ordinary route clears both directions");
    assert!(services.next().is_none());
    let gateway = world.airport_link(circuit.airport).unwrap();
    let bay = world.airport_coach_bay_for(circuit.airport).unwrap();
    assert_eq!(circuit.bus, bay.bus);
    assert_eq!(
        circuit.stops.map(|stop| stop.boarding),
        [gateway.stops[0].boarding, bay.boarding]
    );
    let stop_distance = circuit.stops[1].distance_mm;
    let total = circuit.length_mm();
    assert!((18_000_000..22_000_000).contains(&stop_distance));
    assert!((18_000_000..22_000_000).contains(&(total - stop_distance)));
    let [depart, arrive] = circuit.gateway_shared_mm;
    assert!(depart > 0 && depart < stop_distance && stop_distance < arrive && arrive < total);
    let [town_entry, town_exit] = circuit.town_traffic_mm;
    assert!(depart < town_entry && town_entry < stop_distance);
    assert!(stop_distance < town_exit && town_exit < arrive);
    assert!(circuit.town_refuge_stops.contains(&true));
    assert!(
        circuit
            .airport_link_gateway_shared
            .iter()
            .all(|&i| i < gateway.lane.len())
    );
    let start = circuit.pose(0.);
    assert_eq!(circuit.pose(f64::from(total)), start);
    assert_eq!(
        start.position,
        gateway.pose(gateway.stops[0].lane_index, 0.).position
    );
    let town = circuit.pose(f64::from(stop_distance));
    let berth = bay.lane_mm[bay.berth_index].map(|axis| (f64::from(axis) / 1000.) as f32);
    assert_eq!(town.position, berth);
    assert_eq!(town.forward, bay.forward.map(|axis| axis as f32));
}

#[test]
fn a_local_bay_without_a_closed_regional_route_has_no_coach_service() {
    let world = RegionalWorld::new(731).unwrap();
    assert!(world.airport_coach_bays().next().is_some());
    assert!(world.airport_coach_circuits().next().is_none());
}
