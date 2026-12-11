use std::collections::BTreeSet;

use crate::{
    BuildingPlan, Point, RoomKind,
    storeys::{FloorCellKind as Cell, FloorEdgeKind, FloorPlan, StoreyPosition},
};

use super::super::{
    CompoundGroceryDelivery, CompoundGroceryFixture, HighStreetFacade, HighStreetFacadeOpening,
    RegionalWorld, TractCompound,
    compound_grocery::{SIDES, distance, open_edge, step, trace, walk},
};

pub(super) struct Grocery {
    pub receiver: CompoundGroceryFixture,
    pub sales: CompoundGroceryFixture,
    pub delivery: CompoundGroceryDelivery,
    pub receiving: Vec<Point>,
    pub replenishment: Vec<Point>,
    pub public: Vec<Point>,
}

fn service(cell: Cell) -> bool {
    matches!(cell, Cell::Room(RoomKind::Staff | RoomKind::Storage))
}

fn retail(cell: Cell) -> bool {
    cell == Cell::Room(RoomKind::Retail)
}

pub(super) fn dispatch(
    floor: &FloorPlan,
    door: Point,
    inward: [i32; 2],
    packing: Point,
) -> Option<Point> {
    let clear = |point| {
        matches!(floor.cell(point), Some(Cell::Room(_) | Cell::Door))
            && floor.props.iter().all(|prop| prop.point != point)
    };
    let landing = step(door, inward, 1);
    (clear(landing)
        && landing != packing
        && open_edge(floor, door, landing)
        && walk(floor, landing, clear).contains_key(&packing))
    .then_some(landing)
}

pub(super) fn grocery(world: &RegionalWorld, plan: &BuildingPlan) -> Option<Grocery> {
    let floor = plan.resolved_storeys.as_ref()?.floor(0)?;
    let compound = world.compound_for_building(plan.id)?;
    let facade = world.highstreet_facade(plan.id);
    let former = world.compound_grocery(plan, floor)?;
    let delivery = world.compound_grocery_delivery(plan, &former)?;
    let rear = former.rear_door;
    let stockroom = former.sales_door;
    let unload = delivery
        .unload_route
        .iter()
        .position(|&point| point == rear)?;
    let load_walk = delivery.unload_route.get(..=unload)?;
    if load_walk.first().copied()? != delivery.unload_stand || floor.cell(rear) != Some(Cell::Door)
    {
        return None;
    }

    let occupied: BTreeSet<_> = floor.props.iter().map(|prop| prop.point).collect();
    let mut reserved = occupied.clone();
    for route in [
        &former.receiving_route,
        &former.reserve_route,
        &former.replenishment_route,
        &former.public_route,
        &former.checkout_route,
        &former.shared_sales_contacts,
        &delivery.unload_route,
    ] {
        reserved.extend(route);
    }
    if let Some(aisle) = &former.cross_aisle {
        reserved.extend(aisle);
    }
    let old_stands: BTreeSet<_> = [
        former.receiving,
        former.reserve,
        former.sales,
        former.checkout,
    ]
    .into_iter()
    .chain(former.secondary_sales)
    .map(|fixture| fixture.stand)
    .collect();
    reserved.extend(&old_stands);

    let mut receivers = contacts(floor, &reserved, &old_stands, service);
    receivers.sort_unstable_by_key(|c| {
        (
            !backed(floor, c),
            distance(c.stand, rear),
            c.point,
            c.facing,
        )
    });
    let mut shelves = contacts(floor, &reserved, &old_stands, retail);
    shelves.retain(|c| opaque_shelf_backing(floor, compound, facade, c));
    shelves.sort_unstable_by_key(|c| (distance(c.stand, plan.door), c.point, c.facing));

    for receiver in receivers {
        let clear_service =
            |p| floor.cell(p).is_some_and(service) && !occupied.contains(&p) && p != receiver.point;
        let from_rear = walk(floor, rear, clear_service);
        let Some(inside) = trace(&from_rear, receiver.stand) else {
            continue;
        };
        let from_stockroom = walk(floor, stockroom, clear_service);
        let Some(mut to_stockroom) = trace(&from_stockroom, receiver.stand) else {
            continue;
        };
        to_stockroom.reverse();

        for sales in &shelves {
            let clear_retail =
                |p| floor.cell(p).is_some_and(retail) && !occupied.contains(&p) && p != sales.point;
            let Some(to_sales) = trace(&walk(floor, stockroom, clear_retail), sales.stand) else {
                continue;
            };
            let Some(public) = trace(&walk(floor, plan.door, clear_retail), sales.stand) else {
                continue;
            };
            let mut receiving = load_walk.to_vec();
            receiving.extend(inside.into_iter().skip(1));
            let mut replenishment = to_stockroom;
            replenishment.extend(to_sales.into_iter().skip(1));
            return Some(Grocery {
                receiver,
                sales: *sales,
                delivery,
                receiving,
                replenishment,
                public,
            });
        }
    }
    None
}

fn contacts(
    floor: &FloorPlan,
    reserved: &BTreeSet<Point>,
    forbidden_stands: &BTreeSet<Point>,
    belongs: fn(Cell) -> bool,
) -> Vec<CompoundGroceryFixture> {
    floor
        .cells
        .iter()
        .filter(|cell| belongs(cell.kind) && !reserved.contains(&cell.point))
        .flat_map(|cell| {
            SIDES
                .into_iter()
                .enumerate()
                .filter_map(move |(facing, side)| {
                    let stand = step(cell.point, side, 1);
                    (floor.cell(stand).is_some_and(belongs)
                        && !forbidden_stands.contains(&stand)
                        && floor.props.iter().all(|prop| prop.point != stand)
                        && open_edge(floor, cell.point, stand))
                    .then_some(CompoundGroceryFixture {
                        point: cell.point,
                        stand,
                        facing: facing as u8,
                    })
                })
        })
        .collect()
}

fn backed(floor: &FloorPlan, fixture: &CompoundGroceryFixture) -> bool {
    floor.cell(step(fixture.point, SIDES[usize::from(fixture.facing)], -1)) == Some(Cell::Wall)
}

fn opaque_shelf_backing(
    floor: &FloorPlan,
    compound: &TractCompound,
    facade: Option<&HighStreetFacade>,
    shelf: &CompoundGroceryFixture,
) -> bool {
    let inward = SIDES[usize::from(shelf.facing)];
    let outward = inward.map(|axis| -axis);
    let wall = step(shelf.point, outward, 1);
    if floor.cell(wall) != Some(Cell::Wall)
        || floor
            .edge_between(shelf.point, wall)
            .is_some_and(|edge| edge.kind != FloorEdgeKind::Wall)
    {
        return false;
    }
    if let Some(facade) = facade {
        return facade
            .bay(
                StoreyPosition {
                    point: wall,
                    level: floor.level,
                },
                outward,
            )
            .is_none_or(|bay| bay.opening == HighStreetFacadeOpening::Blank);
    }

    let door = compound.produce.entrance;
    let [dx, dy] = compound.forward;
    let depth = (wall.x - door.x) * dx + (wall.y - door.y) * dy;
    // The ordinary storefront renderer can glaze any public bay of an
    // unsigned frontage. A side or inside wall can still support the shelf.
    let legacy_frontage =
        depth == 0 && outward == [-dx, -dy] && floor.cell(step(wall, outward, 1)).is_none();
    !legacy_frontage
        && !compound
            .shop_windows
            .iter()
            .any(|window| window.shop == door && window.wall == wall && window.inward == inward)
}
