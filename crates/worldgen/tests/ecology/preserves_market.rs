use worldgen::{
    BuildingPlan, Point, PropRole, RoomKind, Terrain,
    regional::{
        CorrugatedTier, HOSPITAL_ADMISSIONS_REGION_GENERATOR_VERSION, HighStreetFacadeOpening,
        IndustryTile, PRESERVES_MARKET_REGION_GENERATOR_VERSION, RegionalWorld,
    },
    storeys::{FloorCellKind, FloorEdgeKind, StoreyPosition},
};

fn building(world: &RegionalWorld, id: Point) -> BuildingPlan {
    world
        .buildings_in_chunk(id.chunk())
        .into_iter()
        .find(|building| building.id == id)
        .unwrap()
}

fn cardinal(path: &[Point]) {
    assert!(!path.is_empty());
    assert!(
        path.windows(2)
            .all(|pair| { pair[0].x.abs_diff(pair[1].x) + pair[0].y.abs_diff(pair[1].y) == 1 })
    );
}

#[test]
fn factory_preserves_fit_reuses_roads_and_separates_existing_produce_fixtures() {
    let mut tiers = Vec::new();
    for seed in [42, 81] {
        let archived =
            RegionalWorld::with_version(seed, HOSPITAL_ADMISSIONS_REGION_GENERATOR_VERSION)
                .unwrap();
        let world =
            RegionalWorld::with_version(seed, PRESERVES_MARKET_REGION_GENERATOR_VERSION).unwrap();

        assert_eq!(archived.preserves_markets().count(), 0);
        assert_eq!(archived.industrial_sites(), world.industrial_sites());
        assert_eq!(
            archived.corrugated_links().collect::<Vec<_>>(),
            world.corrugated_links().collect::<Vec<_>>()
        );
        let markets: Vec<_> = world.preserves_markets().collect();
        assert!(
            !markets.is_empty(),
            "seed {seed} must admit an ordinary grocer"
        );
        for market in markets {
            let plant = world
                .industrial_sites()
                .iter()
                .find(|plant| plant.id == market.factory)
                .unwrap();
            let packer = world.corrugated_link(market.factory).unwrap();
            tiers.push(packer.tier);
            let factory = building(&world, market.factory);
            let factory_floor = factory.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
            assert_eq!(factory, building(&archived, market.factory));
            assert_ne!(market.dispatch, packer.packing.stand);
            cardinal(&[market.dispatch, plant.loading_door]);
            assert!(matches!(
                factory_floor.cell(market.dispatch),
                Some(FloorCellKind::Room(_))
            ));
            assert!(
                factory_floor
                    .props
                    .iter()
                    .all(|slot| slot.point != market.dispatch)
            );
            for id in [market.converter, market.factory, market.grocer] {
                assert_eq!(world.preserves_market(id), Some(market));
                assert!(archived.preserves_market(id).is_none());
            }

            cardinal(&market.road);
            assert_eq!(market.road.first(), packer.truck_route.last());
            assert_eq!(
                market.road.last(),
                market.delivery.route.first().map(|pose| &pose.point)
            );
            assert!(market.road.len() > 30);
            let road_grades: Vec<_> = market
                .road
                .iter()
                .map(|&p| {
                    let tile = world.tile(p);
                    let land = world.atlas().sample(p).unwrap();
                    assert!(tile.feature.is_none());
                    assert!(!land.water || tile.terrain == Terrain::Bridge);
                    assert!(
                        matches!(tile.terrain, Terrain::Road | Terrain::Bridge)
                            || (tile.terrain == Terrain::Pavement
                                && matches!(
                                    plant.tile(p),
                                    Some(IndustryTile::Drive | IndustryTile::Yard)
                                ))
                    );
                    assert_eq!(tile, archived.tile(p));
                    land.elevation_m
                })
                .collect();
            assert!(
                road_grades
                    .windows(2)
                    .all(|pair| pair[0].abs_diff(pair[1]) <= 1)
            );

            let mut shop = building(&world, market.grocer);
            let old_shop = building(&archived, market.grocer);
            let floor = shop.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
            let old_floor = old_shop
                .resolved_storeys
                .as_ref()
                .unwrap()
                .floor(0)
                .unwrap();
            let fitted = world.compound_grocery(&shop, floor).unwrap();
            let old_fit = archived.compound_grocery(&old_shop, old_floor).unwrap();
            assert_eq!(fitted, old_fit);
            assert_eq!(
                world.compound_grocery_delivery(&shop, &fitted).as_ref(),
                Some(&market.delivery)
            );
            assert_eq!(
                archived
                    .compound_grocery_delivery(&old_shop, &old_fit)
                    .as_ref(),
                Some(&market.delivery)
            );

            let fixtures = [
                (market.receiver, PropRole::MachineFrame),
                (market.sales, PropRole::Shelf),
            ];
            let footprint = fixtures.map(|(fixture, _)| fixture.point);
            for (fixture, role) in fixtures {
                cardinal(&[fixture.point, fixture.stand]);
                assert!(floor.props.iter().any(|slot| slot.point == fixture.point
                    && slot.facing == fixture.facing
                    && slot.role == role));
                assert!(world.ground_detail_blocks_at(fixture.point));
                assert!(!world.ground_detail_blocks_at(fixture.stand));
                assert!(!archived.ground_detail_blocks_at(fixture.point));
                assert!(
                    old_floor
                        .props
                        .iter()
                        .all(|slot| slot.point != fixture.point)
                );
            }
            assert_eq!(
                floor.cell(market.sales.point),
                Some(FloorCellKind::Room(RoomKind::Retail))
            );
            assert!(matches!(
                floor.cell(market.receiver.point),
                Some(FloorCellKind::Room(RoomKind::Staff | RoomKind::Storage))
            ));
            let wall = Point::new(
                2 * market.sales.point.x - market.sales.stand.x,
                2 * market.sales.point.y - market.sales.stand.y,
            );
            assert_eq!(floor.cell(wall), Some(FloorCellKind::Wall));
            assert!(
                floor
                    .edge_between(market.sales.point, wall)
                    .is_none_or(|edge| edge.kind == FloorEdgeKind::Wall)
            );
            let facade = world.highstreet_facade(market.grocer).unwrap();
            let bay = facade.bay(
                StoreyPosition {
                    point: wall,
                    level: 0,
                },
                [wall.x - market.sales.point.x, wall.y - market.sales.point.y],
            );
            assert!(bay.is_none_or(|bay| bay.opening == HighStreetFacadeOpening::Blank));
            assert_eq!(Some(facade), archived.highstreet_facade(market.grocer));
            if seed == 42 {
                assert_eq!(market.sales.point, Point::new(-113653, -296456));
                assert_eq!(market.sales.stand, Point::new(-113654, -296456));
            }

            for route in [&market.receiving, &market.replenishment, &market.public] {
                cardinal(route);
                assert!(route.iter().all(|p| !footprint.contains(p)));
            }
            assert_eq!(
                market.receiving.first(),
                Some(&market.delivery.unload_stand)
            );
            assert!(market.receiving.contains(&fitted.rear_door));
            assert_eq!(market.receiving.last(), Some(&market.receiver.stand));
            assert_eq!(market.replenishment.first(), Some(&market.receiver.stand));
            assert!(market.replenishment.contains(&fitted.sales_door));
            assert_eq!(market.replenishment.last(), Some(&market.sales.stand));
            assert_eq!(market.public.first(), Some(&market.grocer));
            assert_eq!(market.public.last(), Some(&market.sales.stand));

            shop.props.retain(|slot| !footprint.contains(&slot.point));
            shop.resolved_storeys.as_mut().unwrap().floors[0]
                .props
                .retain(|slot| !footprint.contains(&slot.point));
            assert_eq!(shop, old_shop);
            println!(
                "seed {seed}: {:?} factory {:?} to {:?} grocer {:?}, {} m from {:?} to {:?}, dry {:?}, shelf {:?}",
                packer.tier,
                market.factory,
                fitted.kind,
                market.grocer,
                market.road.len() - 1,
                market.road.first(),
                market.road.last(),
                market.receiver,
                market.sales,
            );
        }
    }
    assert!(tiers.contains(&CorrugatedTier::Compact));
    assert!(tiers.contains(&CorrugatedTier::Extended));
}
