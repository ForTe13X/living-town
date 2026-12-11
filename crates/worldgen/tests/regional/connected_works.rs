use worldgen::{
    BuildingKind, Point, Terrain,
    regional::{
        CONNECTED_WORKS_REGION_GENERATOR_VERSION, FrontageZone,
        RESIDENTIAL_FRONT_WALK_REGION_GENERATOR_VERSION, RegionalWorld,
    },
};

#[test]
fn a_retained_freight_gate_serves_the_works_street_and_skips_the_parallel_frontage() {
    let archived =
        RegionalWorld::with_version(42, RESIDENTIAL_FRONT_WALK_REGION_GENERATOR_VERSION).unwrap();
    let connected =
        RegionalWorld::with_version(42, CONNECTED_WORKS_REGION_GENERATOR_VERSION).unwrap();
    let former_workshop = Point::new(44486, -221112);
    let retained_workshop = Point::new(44501, -221173);
    let kind = |world: &RegionalWorld, door: Point| {
        world
            .frontage_buildings_in(door, Point::new(door.x + 1, door.y + 1))
            .into_iter()
            .find(|site| site.door == door)
            .unwrap()
            .kind
    };
    assert_eq!(
        archived.frontage_zone_at(former_workshop),
        Some(FrontageZone::Works)
    );
    assert_eq!(kind(&archived, former_workshop), BuildingKind::Workshop);
    assert_eq!(
        connected.frontage_zone_at(former_workshop),
        Some(FrontageZone::Residential)
    );
    assert_eq!(kind(&connected, former_workshop), BuildingKind::House);
    assert!(connected.works_frontage_at(former_workshop).is_none());
    assert!(archived.works_frontage_at(retained_workshop).is_none());
    assert_eq!(
        connected.frontage_zone_at(retained_workshop),
        Some(FrontageZone::Works)
    );
    assert_eq!(kind(&connected, retained_workshop), BuildingKind::Workshop);
    assert_eq!(archived.industrial_sites(), connected.industrial_sites());
    let route = connected.works_frontage_at(retained_workshop).unwrap();
    assert_eq!(route.street, Point::new(44501, -221184));
    assert_eq!(route.local_metres, 89);
    assert_eq!(route.metres, 437);
    assert_eq!(route.road_route.len(), usize::from(route.metres) + 1);
    assert_eq!(
        route.road_route[usize::from(route.local_metres)],
        route.gateway_contact
    );
    assert!(
        connected
            .industrial_sites()
            .iter()
            .any(|works| works.access == route.industry_access)
    );
    for &p in &route.road_route {
        let tile = connected.tile(p);
        assert!(matches!(tile.terrain, Terrain::Road | Terrain::Bridge));
        assert!(tile.feature.is_none());
        assert_eq!(archived.tile(p), tile);
    }
    for pair in route.road_route.windows(2) {
        assert_eq!(
            pair[0].x.abs_diff(pair[1].x) + pair[0].y.abs_diff(pair[1].y),
            1
        );
        let a = connected.atlas().sample(pair[0]).unwrap().elevation_m;
        let b = connected.atlas().sample(pair[1]).unwrap().elevation_m;
        assert!(a.abs_diff(b) <= 1);
    }
}
