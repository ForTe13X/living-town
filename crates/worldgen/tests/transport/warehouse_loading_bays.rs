use worldgen::{
    Feature, Point, PropRole, RoomKind, Terrain,
    regional::{
        CIVIC_PLANTING_REGION_GENERATOR_VERSION, HIGHSTREET_FACADE_REGION_GENERATOR_VERSION,
        HIGHSTREET_UPPER_STUDY_REGION_GENERATOR_VERSION, RegionalWorld,
        WAREHOUSE_LOADING_BAY_REGION_GENERATOR_VERSION,
        WORKS_BAY_INTEGRATION_REGION_GENERATOR_VERSION, WorksAddress, WorksDistrictKind,
        WorksSurface, WorksTenantKind,
    },
    storeys::FloorCellKind,
};

#[test]
fn the_bay_preserves_old_addresses_routes_racks_and_workshop_doors() {
    let old = RegionalWorld::with_version(170219, HIGHSTREET_UPPER_STUDY_REGION_GENERATOR_VERSION)
        .unwrap();
    let new = RegionalWorld::with_version(170219, WORKS_BAY_INTEGRATION_REGION_GENERATOR_VERSION)
        .unwrap();
    assert_eq!(old.works_districts().len(), new.works_districts().len());
    let mut arterial = 0;
    let mut estates = 0;
    let mut ordinary = 0;
    for (before, after) in old.works_districts().iter().zip(new.works_districts()) {
        assert_eq!(
            (before.mill, before.road, before.kind),
            (after.mill, after.road, after.kind)
        );
        assert_eq!(before.tenants.len(), after.tenants.len());
        for (prior, live) in before.tenants.iter().zip(&after.tenants) {
            assert_eq!(prior.tenant, live.tenant);
            assert_eq!(prior.public_route, live.public_route);
            assert_eq!(prior.service_route, live.service_route);
            assert_eq!(prior.mill_delivery_route, live.mill_delivery_route);
            assert!(prior.loading_bay().is_none());
            let mut expected = prior.plan().clone();
            let Some(bay) = live.loading_bay() else {
                assert_eq!(live.plan(), &expected);
                let p = live.tenant.service_door();
                assert_eq!(new.tile(p).feature, Some(Feature::Door));
                assert_eq!(new.works_door_anchor(p), p);
                if live.tenant.kind != WorksTenantKind::Warehouse {
                    ordinary += 1;
                }
                continue;
            };

            assert_bay(&new, live);
            match after.kind {
                WorksDistrictKind::ArterialBlock => {
                    assert_eq!(live.tenant.door, Point::new(18992, 263983));
                    assert_eq!(bay.inward, [0, -1]);
                    assert_eq!(bay.control, Some(Point::new(18990, 264006)));
                    arterial += 1;
                }
                WorksDistrictKind::DepotEstate => estates += 1,
            }
            let floor = &mut expected.resolved_storeys.as_mut().unwrap().floors[0];
            for leaf in bay.leaves {
                assert!(old.works_loading_bay_at(leaf).is_none());
                assert_eq!(old.works_door_anchor(leaf), leaf);
                let index = floor
                    .cells
                    .binary_search_by_key(&leaf, |cell| cell.point)
                    .unwrap();
                if leaf == bay.anchor {
                    assert_eq!(old.tile(leaf).feature, Some(Feature::Door));
                } else {
                    assert_eq!(old.tile(leaf).feature, Some(Feature::Wall));
                    assert_eq!(floor.cells[index].kind, FloorCellKind::Wall);
                    floor.cells[index].kind = FloorCellKind::Door;
                    expected.room_tiles.push((leaf, RoomKind::Circulation));
                }
            }
            expected
                .room_tiles
                .sort_unstable_by_key(|(p, _)| (p.y, p.x));
            assert_eq!(live.plan(), &expected);
            for p in bay.approaches.into_iter().chain(bay.staging) {
                assert_eq!(old.tile(p), new.tile(p));
                assert_eq!(old.works_surface_at(p), new.works_surface_at(p));
            }
            if let Some(p) = bay.control {
                let stand = Point::new(p.x - bay.inward[0], p.y - bay.inward[1]);
                for at in [p, stand] {
                    assert_eq!(old.tile(at), new.tile(at));
                    assert_eq!(old.works_surface_at(at), new.works_surface_at(at));
                }
            }
        }
    }
    assert_eq!(arterial, 1);
    assert!(estates > 0 && ordinary > 0);
}

#[test]
fn the_archived_bay_and_current_fit_agree_across_a_signed_chunk_boundary() {
    let old =
        RegionalWorld::with_version(57241, WAREHOUSE_LOADING_BAY_REGION_GENERATOR_VERSION).unwrap();
    let new =
        RegionalWorld::with_version(57241, WORKS_BAY_INTEGRATION_REGION_GENERATOR_VERSION).unwrap();
    let entrance = Point::new(-71231, -19584);
    let archived = old.works_tenant_at(entrance).unwrap();
    let current = new.works_tenant_at(entrance).unwrap();
    assert_eq!(archived.tenant, current.tenant);
    assert_eq!(archived.plan(), current.plan());
    assert_eq!(archived.public_route, current.public_route);
    assert_eq!(archived.service_route, current.service_route);
    assert_eq!(archived.mill_delivery_route, current.mill_delivery_route);
    assert_eq!(archived.loading_bay(), current.loading_bay());
    let bay = current.loading_bay().unwrap();
    assert_eq!(bay.anchor, Point::new(-71201, -19584));
    assert_eq!(bay.inward, [-1, 0]);
    assert_eq!(bay.control, Some(Point::new(-71201, -19582)));
    assert_ne!(bay.leaves[0].chunk(), bay.leaves[2].chunk());
    assert_bay(&old, archived);
    assert_bay(&new, current);
    for p in bay
        .leaves
        .into_iter()
        .chain(bay.approaches)
        .chain(bay.staging)
        .chain(bay.control)
    {
        assert_eq!(old.tile(p), new.tile(p));
    }
}

#[test]
fn the_intervening_archives_keep_original_warehouse_walls_and_addresses() {
    let door = Point::new(18992, 263983);
    let leaves = [18991, 18992, 18993].map(|x| Point::new(x, 264006));
    let mut prior = None;
    for version in [
        CIVIC_PLANTING_REGION_GENERATOR_VERSION,
        HIGHSTREET_FACADE_REGION_GENERATOR_VERSION,
        HIGHSTREET_UPPER_STUDY_REGION_GENERATOR_VERSION,
    ] {
        let world = RegionalWorld::with_version(170219, version).unwrap();
        let address = world.works_tenant_at(door).unwrap();
        assert!(address.loading_bay().is_none());
        assert_eq!(
            leaves.map(|p| world.tile(p).feature),
            [
                Some(Feature::Wall),
                Some(Feature::Door),
                Some(Feature::Wall)
            ]
        );
        assert_eq!(leaves.map(|p| world.works_door_anchor(p)), leaves);
        for x in [18990, 18994] {
            let mount = Point::new(x, 264006);
            assert_eq!(world.tile(mount).feature, Some(Feature::Wall));
            assert!(world.works_loading_control_at(mount).is_none());
        }
        if let Some(previous) = prior.replace(address.plan().clone()) {
            assert_eq!(address.plan(), &previous);
        }
    }
}

fn assert_bay(world: &RegionalWorld, address: &WorksAddress) {
    let bay = address.loading_bay().unwrap();
    let tenant = address.tenant;
    let depth = tenant.depth - 1;
    let [dx, dy] = bay.inward;
    let inward = |p: Point| Point::new(p.x + dx, p.y + dy);
    let floor = address
        .plan()
        .resolved_storeys
        .as_ref()
        .unwrap()
        .floor(0)
        .unwrap();
    assert_eq!(bay.anchor, tenant.service_door());
    assert_eq!(
        bay.leaves,
        [-1, 0, 1].map(|across| tenant.point(across, depth))
    );
    assert_eq!(bay.leaves[1], bay.anchor);
    assert_eq!(bay.approaches.map(inward), bay.leaves);
    assert_eq!(bay.contact, inward(bay.anchor));
    assert_eq!(address.plan().supply, tenant.receiving_rack());
    assert_eq!(tenant.receiving_rack(), inward(bay.leaves[0]));
    assert!(
        floor
            .props
            .iter()
            .any(|prop| prop.role == PropRole::Shelf && prop.point == address.plan().supply)
    );
    assert_eq!(
        floor.cell(bay.contact),
        Some(FloorCellKind::Room(RoomKind::Storage))
    );
    assert!(
        !floor
            .props
            .iter()
            .any(|prop| prop.point == bay.contact || prop.point == inward(bay.leaves[2]))
    );
    assert!(floor.edge_between(bay.leaves[0], bay.anchor).is_none());
    assert!(floor.edge_between(bay.leaves[2], bay.anchor).is_none());
    assert_eq!(
        address.service_route.iter().rev().nth(1),
        Some(&bay.approaches[1])
    );
    assert_eq!(
        address.mill_delivery_route.iter().rev().nth(1),
        Some(&bay.approaches[1])
    );
    for leaf in bay.leaves {
        assert_eq!(world.works_loading_bay_at(leaf), Some(bay));
        assert!(world.works_loading_control_at(leaf).is_none());
        assert_eq!(world.works_door_anchor(leaf), bay.anchor);
        assert_eq!(world.building_id_at(leaf), Some(tenant.door));
        assert_eq!(floor.cell(leaf), Some(FloorCellKind::Door));
        assert_eq!(world.tile(leaf).feature, Some(Feature::Door));
        assert_eq!(world.chunk(leaf.chunk()).tile(leaf), Some(world.tile(leaf)));
        assert_eq!(
            world
                .buildings_in_chunk(leaf.chunk())
                .iter()
                .find(|b| b.id == tenant.door),
            Some(address.plan()),
        );
    }
    for p in bay.approaches.into_iter().chain(bay.staging) {
        assert_eq!(world.works_surface_at(p), Some(WorksSurface::Hardstand));
        assert_eq!(world.tile(p).terrain, Terrain::Pavement);
        assert!(world.tile(p).walkable());
        assert!(!world.ground_detail_blocks_at(p));
        assert!(world.works_fence_at(p).is_none());
        assert!(world.works_loading_bay_at(p).is_none());
    }
    let side = if bay.staging[0] == tenant.point(-4, depth + 1) {
        -1
    } else {
        1
    };
    assert_eq!(
        bay.staging,
        [(4, 1), (5, 1), (4, 2), (5, 2)]
            .map(|(across, out)| tenant.point(side * across, depth + out))
    );
    let heights = bay
        .staging
        .map(|p| world.atlas().sample(p).unwrap().elevation_m);
    assert_eq!(heights, [heights[0]; 4]);
    let control_stand = bay.control.map(|control| {
        let stand = Point::new(control.x - dx, control.y - dy);
        let (side, approach) = [(-2, bay.approaches[0]), (2, bay.approaches[2])]
            .into_iter()
            .find(|(side, _)| control == tenant.point(*side, depth))
            .unwrap();
        assert_eq!(stand, tenant.point(side, depth + 1));
        assert_eq!(world.works_loading_control_at(control), Some(bay));
        assert_eq!(world.works_door_anchor(control), control);
        assert!(world.works_loading_control_at(stand).is_none());
        assert_eq!(floor.cell(control), Some(FloorCellKind::Wall));
        assert_eq!(world.building_id_at(control), Some(tenant.door));
        assert_eq!(world.tile(control).feature, Some(Feature::Wall));
        assert!(floor.cell(stand).is_none());
        assert!(world.tile(stand).walkable());
        assert_eq!(world.works_surface_at(stand), Some(WorksSurface::Hardstand));
        assert!(!world.ground_detail_blocks_at(stand));
        assert!(world.works_fence_at(stand).is_none());
        let [standing_height, approach_height] =
            [stand, approach].map(|p| world.atlas().sample(p).unwrap().elevation_m);
        assert!(standing_height.abs_diff(approach_height) <= 1);
        stand
    });
    for tenant in world.works_districts().iter().flat_map(|d| &d.tenants) {
        if let (Some(p), Some(other)) = (control_stand, tenant.loading_bay()) {
            assert!(!other.approaches.contains(&p));
            assert!(!other.staging.contains(&p));
        }
        for path in [
            &tenant.public_route,
            &tenant.service_route,
            &tenant.mill_delivery_route,
        ] {
            assert!(bay.staging.iter().all(|p| !path.contains(p)));
            assert!(bay.control.is_none_or(|p| !path.contains(&p)));
            assert!(control_stand.is_none_or(|p| !path.contains(&p)));
        }
    }
}
