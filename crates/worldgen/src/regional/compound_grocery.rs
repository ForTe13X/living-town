//! Grocery operations fitted to retained compound shop thresholds and supports.
use std::collections::{BTreeMap, BTreeSet, VecDeque, btree_map::Entry};

use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    storeys::{FloorCellKind as Cell, FloorEdgeKind as Edge, FloorPlan},
};

use super::{
    COMPOUND_GROCERY_REGION_GENERATOR_VERSION, RegionalWorld, ShopDisplayKind, TractShopKind,
};

pub(super) const SIDES: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];
const RETAIL: Cell = Cell::Room(RoomKind::Retail);
const STORAGE: Cell = Cell::Room(RoomKind::Storage);
const STAFF: Cell = Cell::Room(RoomKind::Staff);
// Six contiguous clear one-metre cells admit the wider stock and circulation layout.
const EXTENDED_CROSS_AISLE: usize = 6;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CompoundGroceryKind {
    Compact,
    Extended,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CompoundGroceryFixture {
    pub point: Point,
    pub stand: Point,
    pub facing: u8,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompoundGrocery {
    pub kind: CompoundGroceryKind,
    pub receiving: CompoundGroceryFixture,
    pub reserve: CompoundGroceryFixture,
    pub sales: CompoundGroceryFixture,
    pub checkout: CompoundGroceryFixture,
    /// An existing perimeter support beside the extended plan's island.
    pub secondary_sales: Option<CompoundGroceryFixture>,
    pub rear_door: Point,
    pub sales_door: Point,
    /// Receiving apron to rear work stand through the independent rear door.
    pub receiving_route: Vec<Point>,
    /// Rear work stand to reserve stand within the service rooms.
    pub reserve_route: Vec<Point>,
    /// Reserve stand to public sales contact through the stockroom door.
    pub replenishment_route: Vec<Point>,
    /// Public door to sales stand. The checkout leg starts at that stand.
    pub public_route: Vec<Point>,
    pub checkout_route: Vec<Point>,
    /// A clear public cross aisle beside the island of an extended shop.
    pub cross_aisle: Option<Vec<Point>>,
    /// Stock replenishment cells shared with sales or checkout travel, in restocking order.
    pub shared_sales_contacts: Vec<Point>,
}

impl RegionalWorld {
    pub fn compound_grocery(
        &self,
        plan: &BuildingPlan,
        floor: &FloorPlan,
    ) -> Option<CompoundGrocery> {
        if self.version() < COMPOUND_GROCERY_REGION_GENERATOR_VERSION
            || plan.kind != BuildingKind::Shop
            || floor.level != 0
        {
            return None;
        }
        let compound = self.compound_for_building(plan.id)?;
        if compound.shop_kind(plan.id) != Some(TractShopKind::Produce) {
            return None;
        }
        let shop = compound.produce;
        let reserve_plan = self.retail_reserve(plan, floor)?;
        let rear_door = reserve_plan.receiving.as_ref()?.door;
        let sales_door = reserve_plan.sales.door;
        let apron = step(rear_door, compound.forward, 1);
        if rear_door != shop.receiving
            || compound.receiving_apron.binary_search(&apron).is_err()
            || [shop.entrance, rear_door, sales_door]
                .into_iter()
                .any(|door| floor.cell(door) != Some(Cell::Door))
            || !open_edge(floor, apron, rear_door)
        {
            return None;
        }

        let occupied: BTreeSet<_> = floor.props.iter().map(|slot| slot.point).collect();
        let clear_retail = |point| floor.cell(point) == Some(RETAIL) && !occupied.contains(&point);
        let clear_service = |point| {
            matches!(floor.cell(point), Some(STORAGE | STAFF)) && !occupied.contains(&point)
        };
        let signed = |point, role| {
            floor
                .props
                .iter()
                .find(|s| s.point == point && s.role == role)
        };
        let reserve = fixture(floor, signed(shop.stock, PropRole::Shelf)?)?;
        let checkout = fixture(floor, signed(shop.counter, PropRole::Counter)?)?;
        if reserve.stand != shop.stock_side
            || checkout.stand != shop.counter_side
            || !clear_retail(checkout.stand)
            || !clear_service(reserve.stand)
            || occupied.contains(&shop.entrance)
            || occupied.contains(&rear_door)
            || occupied.contains(&sales_door)
        {
            return None;
        }

        let from_rear = walk(floor, rear_door, clear_service);
        let receiving = floor
            .props
            .iter()
            .filter(|s| s.role == PropRole::Counter && floor.cell(s.point) == Some(STAFF))
            .filter_map(|s| fixture(floor, s))
            .filter(|s| from_rear.contains_key(&s.stand))
            .min_by_key(|s| (distance(s.stand, rear_door), s.point))?;
        let mut receiving_route = vec![apron];
        receiving_route.extend(trace(&from_rear, receiving.stand)?);
        let reserve_route = trace(&walk(floor, receiving.stand, clear_service), reserve.stand)?;

        let from_public = walk(floor, shop.entrance, clear_retail);
        let from_stockroom = walk(floor, sales_door, clear_retail);
        let eligible_sales = |fixture: &CompoundGroceryFixture| {
            clear_retail(fixture.stand)
                && from_public.contains_key(&fixture.stand)
                && from_stockroom.contains_key(&fixture.stand)
        };
        let perimeter = floor
            .props
            .iter()
            .filter(|s| s.role == PropRole::Table && floor.cell(s.point) == Some(RETAIL))
            .filter_map(|s| fixture(floor, s))
            .filter(eligible_sales)
            .filter(|s| {
                let [dx, dy] = SIDES[usize::from(s.facing)];
                let [fx, fy] = compound.forward;
                dx * fx + dy * fy == 0
                    && floor.cell(step(s.point, [dx, dy], -1)) == Some(Cell::Wall)
            })
            .min_by_key(|s| (distance(s.stand, shop.entrance), s.point))?;
        let extended = compound
            .displays
            .iter()
            .filter(|display| {
                display.shop == plan.id && display.kind == ShopDisplayKind::ProduceIsland
            })
            .find_map(|display| {
                let support = fixture(floor, signed(display.point, PropRole::Table)?)?;
                if !eligible_sales(&support)
                    || support.stand != display.approach
                    || support.facing != display.facing
                {
                    return None;
                }
                let [dx, dy] = compound.forward;
                let depth = (support.point.x - shop.entrance.x) * dx
                    + (support.point.y - shop.entrance.y) * dy;
                [-1, 1].into_iter().find_map(|offset| {
                    let center = step(shop.entrance, [dx, dy], depth + offset);
                    cross_aisle(floor, center, [dy, -dx], &from_public)
                        .map(|aisle| (support, aisle))
                })
            });
        let (kind, sales, secondary_sales, cross_aisle) = match extended {
            Some((island, aisle)) => (
                CompoundGroceryKind::Extended,
                island,
                Some(perimeter),
                Some(aisle),
            ),
            None => (CompoundGroceryKind::Compact, perimeter, None, None),
        };

        let public_route = trace(&from_public, sales.stand)?;
        let checkout_route = trace(&walk(floor, sales.stand, clear_retail), checkout.stand)?;
        let mut replenishment_route = reserve_plan.sales.route;
        replenishment_route.reverse();
        replenishment_route.extend(trace(&from_stockroom, sales.stand)?.into_iter().skip(1));
        let shared_sales_contacts = replenishment_route
            .iter()
            .copied()
            .filter(|p| public_route.contains(p) || checkout_route.contains(p))
            .collect();
        Some(CompoundGrocery {
            kind,
            receiving,
            reserve,
            sales,
            checkout,
            secondary_sales,
            rear_door,
            sales_door,
            receiving_route,
            reserve_route,
            replenishment_route,
            public_route,
            checkout_route,
            cross_aisle,
            shared_sales_contacts,
        })
    }
}

fn fixture(floor: &FloorPlan, slot: &PropSlot) -> Option<CompoundGroceryFixture> {
    let stand = step(slot.point, *SIDES.get(usize::from(slot.facing))?, 1);
    floor
        .edge_between(slot.point, stand)
        .is_none()
        .then_some(CompoundGroceryFixture {
            point: slot.point,
            stand,
            facing: slot.facing,
        })
}

fn cross_aisle(
    floor: &FloorPlan,
    center: Point,
    side: [i32; 2],
    reachable: &BTreeMap<Point, Point>,
) -> Option<Vec<Point>> {
    if !reachable.contains_key(&center) {
        return None;
    }
    let ray = |sign| {
        (1..).scan(center, move |previous, n| {
            let next = step(center, side, sign * n);
            if !reachable.contains_key(&next) || !open_edge(floor, *previous, next) {
                return None;
            }
            *previous = next;
            Some(next)
        })
    };
    let mut aisle: Vec<_> = ray(-1).collect();
    aisle.reverse();
    aisle.push(center);
    aisle.extend(ray(1));
    (aisle.len() >= EXTENDED_CROSS_AISLE).then_some(aisle)
}

pub(super) fn walk(
    floor: &FloorPlan,
    root: Point,
    clear: impl Fn(Point) -> bool,
) -> BTreeMap<Point, Point> {
    let mut parents = BTreeMap::from([(root, root)]);
    let mut queue = VecDeque::from([root]);
    while let Some(current) = queue.pop_front() {
        for side in SIDES {
            let next = step(current, side, 1);
            if let Entry::Vacant(parent) = parents.entry(next)
                && clear(next)
                && open_edge(floor, current, next)
            {
                parent.insert(current);
                queue.push_back(next);
            }
        }
    }
    parents
}

pub(super) fn trace(parents: &BTreeMap<Point, Point>, mut end: Point) -> Option<Vec<Point>> {
    let mut path = vec![end];
    loop {
        let prior = *parents.get(&end)?;
        if prior == end {
            path.reverse();
            return Some(path);
        }
        end = prior;
        path.push(end);
    }
}

pub(super) fn open_edge(floor: &FloorPlan, a: Point, b: Point) -> bool {
    !matches!(
        floor.edge_between(a, b).map(|edge| edge.kind),
        Some(Edge::Wall | Edge::Window)
    )
}

pub(super) fn step(point: Point, [dx, dy]: [i32; 2], n: i32) -> Point {
    Point::new(point.x + dx * n, point.y + dy * n)
}

pub(super) fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}
