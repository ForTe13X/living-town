use std::collections::BTreeSet;

use worldgen::{
    Feature, Point, PropRole, RoomKind, Terrain,
    regional::{
        CLINICAL_PRIVACY_REGION_GENERATOR_VERSION, DUAL_BAY_WAREHOUSE_REGION_GENERATOR_VERSION,
        RegionalWorld, URBAN_CROSSING_REGION_GENERATOR_VERSION, WorksAddress, WorksDistrictKind,
        WorksSurface, WorksWarehouseZone,
    },
    storeys::{FloorCellKind, FloorEdgeKind},
};

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

fn unchanged_routes(current: &WorksAddress, old: &WorksAddress) {
    assert_eq!(current.tenant.door, old.tenant.door);
    assert_eq!(current.tenant.service_door(), old.tenant.service_door());
    assert_eq!(current.tenant.receiving_rack(), old.tenant.receiving_rack());
    assert_eq!(current.loading_bay(), old.loading_bay());
    assert_eq!(current.public_route, old.public_route);
    assert_eq!(current.service_route, old.service_route);
    assert_eq!(current.mill_delivery_route, old.mill_delivery_route);
}

#[test]
fn warehouses_fit_a_signed_receiving_partition_around_their_original_docks_and_fixtures() {
    for (seed, doors) in [
        (57241, &[Point::new(100877, 291558)][..]),
        (
            170219,
            &[Point::new(113654, 105467), Point::new(18992, 263983)][..],
        ),
    ] {
        let old =
            RegionalWorld::with_version(seed, CLINICAL_PRIVACY_REGION_GENERATOR_VERSION).unwrap();
        let new = RegionalWorld::new(seed).unwrap();
        for &door in doors {
            let old = old.works_tenant_at(door).unwrap();
            let new = new.works_tenant_at(door).unwrap();
            unchanged_routes(new, old);
            assert!(old.warehouse_layout().is_none());
            let layout = new
                .warehouse_layout()
                .unwrap_or_else(|| panic!("no fit at seed {seed} {door:?}"));
            let floor = &new.plan().resolved_storeys.as_ref().unwrap().floors[0];
            let prior = &old.plan().resolved_storeys.as_ref().unwrap().floors[0];
            assert_eq!(floor.cells, prior.cells);
            assert_eq!(floor.props, prior.props);
            let props: BTreeSet<_> = floor.props.iter().map(|slot| slot.point).collect();
            if layout.receiving.len() == 2 {
                assert!(layout.partition.len() >= 5);
            } else {
                assert!(layout.partition.is_empty());
            }
            assert_eq!(layout.partition.len(), floor.edges.len());
            for &[a, b] in &layout.partition {
                assert_eq!(distance(a, b), 1);
                assert!(!props.contains(&a) && !props.contains(&b));
                assert_eq!(floor.edge_between(a, b).unwrap().kind, FloorEdgeKind::Wall);
                assert_eq!(
                    BTreeSet::from([layout.zone_at(a), layout.zone_at(b)]),
                    BTreeSet::from([
                        Some(WorksWarehouseZone::Receiving),
                        Some(WorksWarehouseZone::BulkStorage)
                    ])
                );
            }
            for &[a, b] in &layout.openings {
                assert!(floor.edge_between(a, b).is_none());
                assert_eq!(layout.zone_at(a), Some(WorksWarehouseZone::Aisle));
                assert_eq!(layout.zone_at(b), Some(WorksWarehouseZone::Aisle));
            }
            for (dock, (route, old_route)) in layout
                .receiving
                .iter()
                .zip(new.receiving_routes().zip(old.receiving_routes()))
            {
                assert_eq!(route.route, old_route.route);
                assert_eq!(route.bay, old_route.bay);
                assert_eq!(dock.rack, route.receiver);
                assert_eq!(dock.door, route.bay.unwrap().anchor);
                assert_eq!(dock.contact, route.bay.unwrap().contact);
                assert!(dock.route.starts_with(&[dock.door, dock.contact]));
                assert!(
                    dock.route.iter().all(|&p| !props.contains(&p)
                        && floor.cell(p).is_some_and(FloorCellKind::walkable))
                );
                let mut crossings = 0;
                for segment in dock.route.windows(2) {
                    let [a, b] = [segment[0], segment[1]];
                    assert_eq!(distance(a, b), 1);
                    assert!(floor.edge_between(a, b).is_none());
                    crossings += usize::from(layout.openings.contains(&[a.min(b), a.max(b)]));
                }
                assert_eq!(crossings, 1);
            }
            assert_eq!(layout.receiving.len(), new.receiving_routes().count());
            println!(
                "seed {seed} at {door:?}: {} panels, openings {:?}, routes {:?}",
                layout.partition.len(),
                layout.openings,
                layout.receiving
            );
        }
    }
}

#[test]
fn larger_shells_and_independent_receiving_share_the_old_terminal_route() {
    let witnesses = [
        (
            57241,
            Point::new(100877, 291558),
            [0, 1],
            13,
            5,
            WorksDistrictKind::ArterialBlock,
        ),
        (
            170219,
            Point::new(113654, 105467),
            [0, -1],
            12,
            6,
            WorksDistrictKind::DepotEstate,
        ),
    ];
    for (seed, door, inward, left, spacing, district_kind) in witnesses {
        let before =
            RegionalWorld::with_version(seed, URBAN_CROSSING_REGION_GENERATOR_VERSION).unwrap();
        let world =
            RegionalWorld::with_version(seed, DUAL_BAY_WAREHOUSE_REGION_GENERATOR_VERSION).unwrap();
        let district_for = |w: &RegionalWorld| {
            w.works_districts()
                .iter()
                .position(|district| district.tenants.iter().any(|a| a.tenant.door == door))
                .unwrap()
        };
        let previous = &before.works_districts()[district_for(&before)];
        let district = &world.works_districts()[district_for(&world)];
        assert_eq!(district.kind, district_kind);
        assert_eq!(
            (district.mill, district.road, district.kind),
            (previous.mill, previous.road, previous.kind)
        );
        assert_eq!(district.passages, previous.passages);
        assert_eq!(district.tenants.len(), previous.tenants.len());
        for (current, prior) in district.tenants.iter().zip(&previous.tenants) {
            unchanged_routes(current, prior);
            if current.tenant.door != door {
                assert_eq!(current.tenant, prior.tenant);
                assert_eq!(current.plan(), prior.plan());
            }
        }

        let old = before.works_tenant_at(door).unwrap();
        let current = world.works_tenant_at(door).unwrap();
        assert_eq!((old.tenant.width, old.tenant.depth), (24, 31));
        assert_eq!(
            (
                current.tenant.width,
                current.tenant.depth,
                current.tenant.left_of_aisle
            ),
            (25, 31, left)
        );
        assert_eq!(current.tenant.inward, inward);
        assert_eq!(current.plan().tiles.len() - old.plan().tiles.len(), 31);
        assert!(
            (540..=600).contains(&(current.plan().room_tiles.len() - current.plan().props.len()))
        );
        let prior_tiles: BTreeSet<_> = old.plan().tiles.iter().collect();
        for &p in current
            .plan()
            .tiles
            .iter()
            .filter(|p| !prior_tiles.contains(p))
        {
            assert!(matches!(
                before.tile(p).terrain,
                Terrain::Grass | Terrain::Field
            ));
            assert_eq!(before.works_surface_at(p), None);
            assert_eq!(world.building_id_at(p), Some(door));
            assert_eq!(world.chunk(p.chunk()).tile(p), Some(world.tile(p)));
        }

        let bays: Vec<_> = current.loading_bays().collect();
        assert_eq!(bays.len(), 2);
        assert_eq!(Some(bays[0]), old.loading_bay());
        assert_eq!(distance(bays[0].anchor, bays[1].anchor), spacing);
        let routes: Vec<_> = current.receiving_routes().collect();
        assert_eq!(routes.len(), 2);
        assert_eq!(routes[0].receiver, old.tenant.receiving_rack());
        assert_eq!(routes[0].route, &old.mill_delivery_route);
        assert_eq!(routes[0].bay, Some(bays[0]));
        let other = routes[1];
        assert_eq!(
            current.receiving_route(other.receiver).unwrap().route,
            other.route
        );
        assert!(old.receiving_route(other.receiver).is_none());
        let secondary = other.bay.unwrap();
        assert_eq!(secondary, bays[1]);
        assert_eq!(other.route.first(), routes[0].route.first());
        assert_eq!(other.route.last(), Some(&secondary.anchor));
        assert!(!other.route.contains(&bays[0].anchor));
        assert!(
            other
                .route
                .windows(2)
                .all(|pair| distance(pair[0], pair[1]) == 1)
        );
        assert!(
            other.route[1..other.route.len() - 1]
                .iter()
                .all(|&p| world.tile(p).walkable() && !world.ground_detail_blocks_at(p))
        );
        assert!(
            secondary
                .staging
                .iter()
                .all(|p| !other.route.contains(p) && !bays[0].staging.contains(p))
        );
        let signed_apron: BTreeSet<_> = secondary
            .approaches
            .into_iter()
            .chain(secondary.staging)
            .collect();
        for neighbor in world
            .works_districts()
            .iter()
            .flat_map(|district| &district.tenants)
            .flat_map(WorksAddress::loading_bays)
            .filter(|bay| bay.anchor != secondary.anchor)
        {
            assert!(
                neighbor
                    .approaches
                    .into_iter()
                    .chain(neighbor.staging)
                    .all(|p| !signed_apron.contains(&p))
            );
        }
        for p in secondary.approaches.into_iter().chain(secondary.staging) {
            assert_eq!(world.works_surface_at(p), Some(WorksSurface::Hardstand));
            assert_eq!(world.tile(p), before.tile(p));
        }
        let floor = current
            .plan()
            .resolved_storeys
            .as_ref()
            .unwrap()
            .floor(0)
            .unwrap();
        assert_eq!(
            floor.cell(other.receiver),
            Some(FloorCellKind::Room(RoomKind::Storage))
        );
        assert!(
            floor
                .props
                .iter()
                .any(|p| p.point == other.receiver && p.role == PropRole::Shelf)
        );
        assert_eq!(distance(other.receiver, secondary.contact), 1);
        assert_eq!(distance(secondary.contact, secondary.anchor), 1);
        assert!(!world.ground_detail_blocks_at(secondary.contact));
        let control = secondary.control.unwrap();
        assert_eq!(world.works_loading_control_at(control), Some(secondary));
        assert_eq!(world.tile(control).feature, Some(Feature::Wall));
        for leaf in secondary.leaves {
            assert_eq!(world.works_door_anchor(leaf), secondary.anchor);
            assert_eq!(world.works_loading_bay_at(leaf), Some(secondary));
            assert_eq!(world.tile(leaf).feature, Some(Feature::Door));
            assert_eq!(before.tile(leaf).feature, Some(Feature::Wall));
        }
        if seed == 170219 {
            let narrow = Point::new(18992, 263983);
            let old_narrow = before.works_tenant_at(narrow).unwrap();
            let current_narrow = world.works_tenant_at(narrow).unwrap();
            unchanged_routes(current_narrow, old_narrow);
            assert_eq!(current_narrow.plan(), old_narrow.plan());
            assert_eq!(current_narrow.loading_bays().count(), 1);
        }
    }
}
