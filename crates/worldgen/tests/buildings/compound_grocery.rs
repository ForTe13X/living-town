use std::collections::BTreeSet;

use worldgen::{
    BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    regional::{
        COMPOUND_GROCERY_REGION_GENERATOR_VERSION, CompoundGrocery, CompoundGroceryKind,
        MARKET_PORTER_REGION_GENERATOR_VERSION, RegionalWorld, ShopDisplayKind, TractCompound,
    },
    storeys::{FloorCellKind as Cell, FloorEdgeKind as Edge, FloorPlan},
};

const RETAIL: Cell = Cell::Room(RoomKind::Retail);
const STORAGE: Cell = Cell::Room(RoomKind::Storage);
const STAFF: Cell = Cell::Room(RoomKind::Staff);

#[test]
fn compound_groceries_fit_signed_operations_on_archived_shop_plates() {
    let mut totals = [0; 2];
    let mut blocked_checked = false;
    let mut fallback_checked = false;
    for seed in [42, 731, 99_173] {
        let world =
            RegionalWorld::with_version(seed, COMPOUND_GROCERY_REGION_GENERATOR_VERSION).unwrap();
        let archived =
            RegionalWorld::with_version(seed, MARKET_PORTER_REGION_GENERATOR_VERSION).unwrap();
        let mut families = [0; 2];
        let mut representatives = [None; 2];
        let mut distinct = BTreeSet::new();
        for compound in world.tract_compounds().chain(world.highstreet_compounds()) {
            let id = compound.produce.entrance;
            if !distinct.insert(id) {
                continue;
            }
            let plan = building(&world, id);
            let grade = floor(&plan);
            let Some(fitted) = world.compound_grocery(&plan, grade) else {
                continue;
            };
            let old_plan = building(&archived, id);
            assert_eq!(plan, old_plan);
            assert_eq!(
                world.retail_reserve(&plan, grade),
                archived.retail_reserve(&old_plan, grade)
            );
            assert!(archived.compound_grocery(&old_plan, grade).is_none());
            assert_eq!(world.compound_grocery(&plan, grade), Some(fitted.clone()));
            audit(&world, compound, grade, &fitted);

            let kind = usize::from(fitted.kind == CompoundGroceryKind::Extended);
            families[kind] += 1;
            representatives[kind].get_or_insert((
                id,
                fitted.rear_door,
                fitted.receiving.point,
                fitted.reserve.point,
                fitted.sales.point,
                fitted.sales.stand,
                fitted.sales.facing,
                fitted.cross_aisle.as_ref().map(Vec::len),
            ));

            if !blocked_checked {
                let mut closed = grade.clone();
                closed
                    .cells
                    .iter_mut()
                    .find(|c| c.point == fitted.rear_door)
                    .unwrap()
                    .kind = Cell::Wall;
                assert!(world.compound_grocery(&plan, &closed).is_none());
                let mut obstructed = grade.clone();
                obstructed.props.push(PropSlot {
                    point: fitted.receiving.stand,
                    role: PropRole::Shelf,
                    facing: 0,
                });
                assert!(world.compound_grocery(&plan, &obstructed).is_none());
                let adjacent = building(&world, compound.stationery.entrance);
                assert!(
                    world
                        .compound_grocery(&adjacent, floor(&adjacent))
                        .is_none()
                );
                blocked_checked = true;
            }
            if !fallback_checked && fitted.kind == CompoundGroceryKind::Extended {
                let mut obstructed = grade.clone();
                obstructed
                    .props
                    .retain(|slot| slot.point != fitted.sales.point);
                let fallback = world.compound_grocery(&plan, &obstructed).unwrap();
                assert_eq!(fallback.kind, CompoundGroceryKind::Compact);
                assert_eq!(fallback.sales, fitted.secondary_sales.unwrap());
                assert_eq!(fallback.receiving_route, fitted.receiving_route);
                fallback_checked = true;
            }
        }
        for (total, count) in totals.iter_mut().zip(families) {
            *total += count;
        }
        println!(
            "seed {seed}: compact {}, extended {}, signed samples {representatives:?}",
            families[0], families[1]
        );
    }
    assert!(totals.into_iter().all(|count| count > 0));
    assert!(blocked_checked && fallback_checked);
}

fn audit(
    world: &RegionalWorld,
    compound: &TractCompound,
    floor: &FloorPlan,
    fit: &CompoundGrocery,
) {
    let shop = compound.produce;
    let occupied: BTreeSet<_> = floor.props.iter().map(|s| s.point).collect();
    assert_eq!(fit.rear_door, shop.receiving);
    assert_eq!(
        (fit.reserve.point, fit.reserve.stand),
        (shop.stock, shop.stock_side)
    );
    assert_eq!(
        (fit.checkout.point, fit.checkout.stand),
        (shop.counter, shop.counter_side)
    );
    let mut anchors = BTreeSet::new();
    for (fixture, role, cell) in [
        (fit.receiving, PropRole::Counter, STAFF),
        (fit.reserve, PropRole::Shelf, STORAGE),
        (fit.sales, PropRole::Table, RETAIL),
        (fit.checkout, PropRole::Counter, RETAIL),
    ] {
        assert!(anchors.insert(fixture.point));
        assert_eq!(floor.cell(fixture.point), Some(cell));
        assert!(!occupied.contains(&fixture.stand));
        assert!(floor.edge_between(fixture.point, fixture.stand).is_none());
        assert!(floor.props.contains(&PropSlot {
            point: fixture.point,
            role,
            facing: fixture.facing
        }));
        let [dx, dy] = [[0, -1], [1, 0], [0, 1], [-1, 0]][usize::from(fixture.facing)];
        assert_eq!(
            fixture.stand,
            Point::new(fixture.point.x + dx, fixture.point.y + dy)
        );
    }

    let apron = fit.receiving_route[0];
    assert!(compound.receiving_apron.binary_search(&apron).is_ok());
    assert!(world.tile(apron).walkable());
    assert!(!world.ground_detail_blocks_at(apron));
    assert_eq!(fit.receiving_route[1], fit.rear_door);
    assert_eq!(fit.receiving_route.last(), Some(&fit.receiving.stand));
    assert_eq!(fit.reserve_route.first(), Some(&fit.receiving.stand));
    assert_eq!(fit.reserve_route.last(), Some(&fit.reserve.stand));
    assert_eq!(fit.public_route.first(), Some(&shop.entrance));
    assert_eq!(fit.public_route.last(), Some(&fit.sales.stand));
    assert_eq!(fit.checkout_route.first(), Some(&fit.sales.stand));
    assert_eq!(fit.checkout_route.last(), Some(&fit.checkout.stand));
    assert_eq!(fit.replenishment_route.first(), Some(&fit.reserve.stand));
    assert_eq!(fit.replenishment_route.last(), Some(&fit.sales.stand));
    assert!(fit.shared_sales_contacts.contains(&fit.sales.stand));
    let (back, front) = fit.replenishment_route.split_at(
        fit.replenishment_route
            .iter()
            .position(|&p| p == fit.sales_door)
            .unwrap(),
    );
    assert!(back.iter().all(|&p| floor.cell(p) == Some(STORAGE)));
    assert_eq!(floor.cell(front[0]), Some(Cell::Door));
    assert!(front[1..].iter().all(|&p| floor.cell(p) == Some(RETAIL)));
    assert!(
        fit.receiving_route[2..]
            .iter()
            .chain(&fit.reserve_route)
            .all(|&p| matches!(floor.cell(p), Some(STORAGE | STAFF)))
    );
    assert!(
        fit.public_route[1..]
            .iter()
            .chain(&fit.checkout_route)
            .all(|&p| floor.cell(p) == Some(RETAIL))
    );
    assert!(
        fit.shared_sales_contacts
            .iter()
            .all(|p| front[1..].contains(p)
                && (fit.public_route.contains(p) || fit.checkout_route.contains(p)))
    );
    for route in [
        &fit.receiving_route,
        &fit.reserve_route,
        &fit.replenishment_route,
        &fit.public_route,
        &fit.checkout_route,
    ]
    .into_iter()
    .chain(fit.cross_aisle.as_ref())
    {
        assert!(route.iter().all(|p| !occupied.contains(p)));
        for pair in route.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            assert_eq!(a.x.abs_diff(b.x) + a.y.abs_diff(b.y), 1);
            assert!(
                floor
                    .edge_between(a, b)
                    .is_none_or(|edge| matches!(edge.kind, Edge::Door { .. }))
            );
        }
    }
    if fit.kind == CompoundGroceryKind::Extended {
        assert!(
            compound
                .displays
                .iter()
                .any(|display| display.shop == shop.entrance
                    && display.kind == ShopDisplayKind::ProduceIsland
                    && display.point == fit.sales.point)
        );
        let supplemental = fit.secondary_sales.unwrap();
        assert!(anchors.insert(supplemental.point));
        let aisle = fit.cross_aisle.as_ref().unwrap();
        assert!(aisle.len() >= 6);
        assert!(aisle.iter().all(|&p| floor.cell(p) == Some(RETAIL)));
    } else {
        let [dx, dy] = [
            fit.sales.point.x - fit.sales.stand.x,
            fit.sales.point.y - fit.sales.stand.y,
        ];
        assert_eq!(
            floor.cell(Point::new(fit.sales.point.x + dx, fit.sales.point.y + dy)),
            Some(Cell::Wall)
        );
        assert!(fit.secondary_sales.is_none());
        assert!(fit.cross_aisle.is_none());
    }
}

fn building(world: &RegionalWorld, id: Point) -> BuildingPlan {
    world
        .buildings_in_chunk(id.chunk())
        .into_iter()
        .find(|building| building.id == id)
        .unwrap()
}

fn floor(plan: &BuildingPlan) -> &FloorPlan {
    plan.resolved_storeys.as_ref().unwrap().floor(0).unwrap()
}
