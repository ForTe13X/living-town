use std::collections::BTreeSet;
use worldgen::{
    BuildingKind, Point, PropRole, RoomKind,
    regional::{
        COMMERCIAL_STREET_RUN_REGION_GENERATOR_VERSION, RegionalWorld,
        STREET_SHOP_SALES_REGION_GENERATOR_VERSION, ShopGoods,
    },
    storeys::{FloorCellKind, FloorPlan},
};

const DIRECTIONS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
const SALES: FloorCellKind = FloorCellKind::Room(RoomKind::Retail);

fn access(grade: &FloorPlan, door: Point) -> BTreeSet<Point> {
    let blocked: BTreeSet<_> = grade.props.iter().map(|prop| prop.point).collect();
    let mut connected = BTreeSet::from([door]);
    let mut remaining = vec![door];
    while let Some(point) = remaining.pop() {
        for (dx, dy) in DIRECTIONS {
            let next = Point::new(point.x + dx, point.y + dy);
            if grade.cell(next).is_some_and(FloorCellKind::walkable)
                && !blocked.contains(&next)
                && grade.edge_between(point, next).is_none()
                && connected.insert(next)
            {
                remaining.push(next);
            }
        }
    }
    connected
}

#[test]
fn shop_displays_keep_the_public_aisle_and_reserve_connected() {
    for (seed, door, goods) in [
        (42, Point::new(62835, -211732), ShopGoods::Clothing),
        (731, Point::new(17038, 9635), ShopGoods::Groceries),
    ] {
        let prior =
            RegionalWorld::with_version(seed, COMMERCIAL_STREET_RUN_REGION_GENERATOR_VERSION)
                .unwrap();
        let world =
            RegionalWorld::with_version(seed, STREET_SHOP_SALES_REGION_GENERATOR_VERSION).unwrap();
        let at_door = |world: &RegionalWorld| {
            world
                .buildings_in_chunk(door.chunk())
                .into_iter()
                .find(|plan| plan.door == door)
                .unwrap()
        };
        let before = at_door(&prior);
        let after = at_door(&world);
        assert_eq!(after.kind, BuildingKind::Shop);
        assert_eq!(after.storeys, 1);
        assert_eq!(before.supply, after.supply);
        let old = before.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
        let new = after.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
        assert_eq!(old.cells, new.cells);
        assert_eq!(old.edges, new.edges);
        assert_eq!(new.props, after.props);
        assert!(
            old.props
                .iter()
                .filter(|slot| {
                    slot.role == PropRole::Counter || old.cell(slot.point) != Some(SALES)
                })
                .all(|slot| new.props.contains(slot))
        );
        assert_eq!(
            prior
                .retail_sales_shelves(&before, old)
                .unwrap()
                .slots
                .len(),
            2
        );

        let display = world.retail_sales_shelves(&after, new).unwrap();
        assert_eq!(display.goods, goods);
        assert!(display.slots.len() >= 10 && !display.islands.is_empty());
        let reached = access(new, door);
        assert!(reached.contains(&after.supply));
        for slot in &display.slots {
            let (dx, dy) = DIRECTIONS[usize::from(slot.facing)];
            let stand = Point::new(slot.point.x + dx, slot.point.y + dy);
            assert!(reached.contains(&stand) && !world.ground_detail_blocks_at(stand));
            assert!(world.ground_detail_blocks_at(slot.point));
        }
        // Both lot programs send their signed central aisle directly to the reserve door.
        let stockroom = new
            .cells
            .iter()
            .find(|cell| {
                cell.kind == FloorCellKind::Door && cell.point.x == door.x && cell.point != door
            })
            .unwrap()
            .point;
        assert!(
            (door.y.min(stockroom.y)..=door.y.max(stockroom.y))
                .all(|y| reached.contains(&Point::new(door.x, y)))
        );
    }
}
