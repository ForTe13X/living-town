use worldgen::{
    Feature, Point, PropRole, RoomKind,
    furnishing::{
        SupplyFamily,
        service_landing::{ServiceLanding, ServiceLandingKind},
    },
    hotel::HotelKitchenStation,
    regional::{RegionalWorld, SERVICE_LANDING_REGION_GENERATOR_VERSION as VERSION},
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan, StoreyPosition},
};

fn assert_usable(landing: &ServiceLanding, floor: &FloorPlan) {
    assert_eq!(
        landing.route[..4],
        [
            landing.outside,
            landing.door,
            landing.inside,
            landing.landing[0]
        ]
    );
    assert_eq!(landing.route.last(), Some(&landing.working));
    assert!(!landing.landing.contains(&landing.working));
    let [dx, dy] = landing.inward;
    assert_eq!(
        landing.inside,
        Point::new(landing.door.x + dx, landing.door.y + dy)
    );
    assert_eq!(
        landing.landing[0],
        Point::new(landing.inside.x + dx, landing.inside.y + dy)
    );
    let [main, wing] = landing.landing;
    assert_eq!(main.x.abs_diff(wing.x) + main.y.abs_diff(wing.y), 1);
    assert_eq!((wing.x - main.x) * dx + (wing.y - main.y) * dy, 0);
    for point in landing
        .landing
        .into_iter()
        .flat_map(|p| [p, Point::new(p.x + dx, p.y + dy)])
    {
        assert!(matches!(floor.cell(point), Some(FloorCellKind::Room(_))));
        assert!(!floor.props.iter().any(|slot| slot.point == point));
    }
    for pair in landing.route.windows(2) {
        let [from, to] = [pair[0], pair[1]];
        assert_eq!(from.x.abs_diff(to.x) + from.y.abs_diff(to.y), 1);
        assert!(!floor.props.iter().any(|slot| slot.point == to));
        assert!(!matches!(
            floor.edge_between(from, to).map(|edge| edge.kind),
            Some(FloorEdgeKind::Wall | FloorEdgeKind::Window)
        ));
    }
    assert!(!landing.route.contains(&landing.fixture.point));
    assert!(floor.props.contains(&landing.fixture));
    assert!(
        floor
            .edge_between(landing.working, landing.fixture.point)
            .is_none()
    );
}

#[test]
fn signed_hospital_and_hotel_service_landings_preserve_existing_plans() {
    let seed = 42;
    let current = RegionalWorld::with_version(seed, VERSION).unwrap();
    let archived = RegionalWorld::with_version(seed, VERSION - 1).unwrap();
    let hospital_id = Point::new(55635, -192124);
    let hotel_id = Point::new(-86880, -171076);
    let medical = current
        .service_landing(hospital_id)
        .expect("valid hospital receiving landing");
    let service = current
        .service_landing(hotel_id)
        .expect("valid hotel rear service landing");
    println!("medical={medical:?}\nhotel={service:?}");

    let campus = current
        .medical_campuses()
        .iter()
        .find(|campus| campus.entrance == hospital_id)
        .unwrap();
    let old_campus = archived
        .medical_campuses()
        .iter()
        .find(|campus| campus.entrance == hospital_id)
        .unwrap();
    assert_eq!(campus.building(), old_campus.building());
    assert_eq!(campus.approaches, old_campus.approaches);
    let floor = campus
        .building()
        .resolved_storeys
        .as_ref()
        .unwrap()
        .floor(0)
        .unwrap();
    assert_usable(medical, floor);
    assert_eq!(medical.kind, ServiceLandingKind::MedicalReceiving);
    assert_eq!(medical.door, Point::new(55599, -192215));
    assert_eq!(medical.outside, Point::new(55598, -192215));
    assert_eq!(medical.fixture.role, PropRole::Shelf);
    assert_eq!(medical.fixture.point, Point::new(55600, -192213));
    assert_eq!(medical.working, Point::new(55600, -192214));
    assert!(campus.approaches.iter().any(|a| a.receiving
        && a.door == medical.door
        && a.points.ends_with(&[medical.outside, medical.door])));
    assert_eq!(
        current.clinical_reserve(StoreyPosition {
            level: 0,
            point: medical.fixture.point
        }),
        Some(SupplyFamily::Medical)
    );
    assert_eq!(current.tile(medical.door).feature, Some(Feature::Door));

    let hotel = current
        .hotel_buildings()
        .iter()
        .find(|hotel| hotel.site.entrance == hotel_id)
        .unwrap();
    let old_hotel = archived
        .hotel_buildings()
        .iter()
        .find(|hotel| hotel.site.entrance == hotel_id)
        .unwrap();
    assert_eq!(hotel.plan(), old_hotel.plan());
    assert!(hotel.street_to_lobby().eq(old_hotel.street_to_lobby()));
    let floor = hotel
        .plan()
        .resolved_storeys
        .as_ref()
        .unwrap()
        .floor(0)
        .unwrap();
    assert_usable(service, floor);
    assert_eq!(service.kind, ServiceLandingKind::HotelService);
    assert_eq!(service.door, Point::new(-86854, -171037));
    assert_eq!(service.outside, Point::new(-86854, -171036));
    assert_eq!(service.fixture.role, PropRole::Counter);
    assert_eq!(
        hotel.site.kitchen_station(service.fixture.point),
        Some(HotelKitchenStation::Prep)
    );
    assert!(matches!(
        floor.cell(service.working),
        Some(FloorCellKind::Room(RoomKind::Kitchen))
    ));
    assert_eq!(
        floor
            .edge_between(service.door, service.outside)
            .map(|edge| edge.kind),
        Some(FloorEdgeKind::Door {
            anchor: service.door
        })
    );
    assert!(current.tile(service.outside).walkable());

    assert!(archived.service_landing(hospital_id).is_none());
    assert!(archived.service_landing(hotel_id).is_none());
    assert!(current.service_landing(service.door).is_none());
    let clinic = current
        .clinics()
        .next()
        .expect("separate outpatient clinic");
    assert!(current.service_landing(clinic.id).is_none());
}
