//! One dispatch commitment for a generated warehouse keeper.

use super::{
    Activity, Person,
    paths::Paths,
    plan::{Duties, Plan, Station, offset},
};
use crate::{
    Sandbox, WorldSource,
    stock::{ItemKind, StockContainer},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use worldgen::{
    Point, PropRole, RoomKind,
    regional::{WAREHOUSE_KEEPER_REGION_GENERATOR_VERSION, WorksTenantKind},
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan, StoreyPosition},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WarehouseAction {
    Collect,
    Stock,
    Return,
    Eat,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WarehouseContact {
    pub action: WarehouseAction,
    pub fixture: StoreyPosition,
    pub stand: StoreyPosition,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WarehouseEvent {
    pub tick: u64,
    pub contact: WarehouseContact,
    pub item: ItemKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct WarehouseWork {
    pub on_shift: bool,
    pub source: Option<StoreyPosition>,
    pub target: Option<WarehouseContact>,
    pub last_event: Option<WarehouseEvent>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Order {
    Collect(Point),
    Stock(Point),
    Return(Point),
}

impl Order {
    fn source(self) -> Point {
        match self {
            Self::Collect(p) | Self::Stock(p) | Self::Return(p) => p,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct State {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    order: Option<Order>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    target: Option<WarehouseContact>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_event: Option<WarehouseEvent>,
}

pub(super) fn observe(p: &Person, id: u64, tick: u64) -> Option<WarehouseWork> {
    let state = p.warehouse?;
    Some(WarehouseWork {
        on_shift: on_shift(id, tick),
        source: state.order.map(|order| grade(order.source())),
        target: state.target,
        last_event: state.last_event,
    })
}

fn grade(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

// Stagger the start of each keeper's shift by their stable identity.
fn on_shift(id: u64, tick: u64) -> bool {
    (tick % 160 + (id >> 32) % 23) % 160 < 130
}

#[derive(Debug)]
pub(super) struct Post {
    receiving: Vec<Station>,
    storage: Station,
    staff_food: Vec<Station>,
    staff_doors: BTreeSet<Point>,
    stock_points: BTreeSet<Point>,
}

pub(super) fn worker(plan: &Plan, duty: Duties) -> Option<&Post> {
    (duty.works == Some(WorksTenantKind::Warehouse) && duty.support)
        .then_some(plan.warehouse.as_ref())
        .flatten()
}

pub(super) fn fit(world: &Sandbox, plan: &Plan, floor: &FloorPlan) -> Option<Post> {
    if world.generation_version() < WAREHOUSE_KEEPER_REGION_GENERATOR_VERSION
        || plan.key.level != 0
        || plan.key.home.is_some()
        || !plan
            .posts
            .iter()
            .any(|p| p.works == Some(WorksTenantKind::Warehouse) && p.support)
    {
        return None;
    }
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    let address = region.works_tenant_at(plan.key.building)?;
    let staff_doors: BTreeSet<_> = floor
        .cells
        .iter()
        .filter_map(|c| {
            if c.kind != FloorCellKind::Door {
                return None;
            }
            let neighbors = [0, 1, 2, 3].map(|side| floor.cell(offset(c.point, side)));
            (neighbors.contains(&Some(FloorCellKind::Room(RoomKind::Storage)))
                && neighbors.contains(&Some(FloorCellKind::Room(RoomKind::Staff))))
            .then_some(c.point)
        })
        .collect();

    // The generated route is independent of which doors the visitor opens first.
    let walk = |start| {
        Paths::traverse(
            &plan.cells,
            plan.path_grid.as_ref(),
            start,
            |from, to| {
                let door_ok =
                    |p| floor.cell(p) != Some(FloorCellKind::Door) || staff_doors.contains(&p);
                door_ok(from) && door_ok(to) && floor.edge_between(from, to).is_none_or(|edge| {
                matches!(edge.kind, FloorEdgeKind::Door { anchor } if staff_doors.contains(&anchor))
            })
            },
            false,
        )
    };
    let receiving: Vec<_> = address
        .receiving_routes()
        .filter_map(|lane| {
            plan.stations.iter().copied().find(|s| {
                s.role == PropRole::Shelf
                    && s.room == RoomKind::Storage
                    && s.fixture == lane.receiver
                    && lane.bay.is_none_or(|bay| bay.contact == s.stand)
            })
        })
        .collect();
    let first = receiving.first()?;
    let from_receiving = walk(first.stand);
    if receiving
        .iter()
        .any(|s| from_receiving.get(s.stand).is_none())
    {
        return None;
    }
    let dispatch = plan
        .stations
        .iter()
        .find(|s| s.room == RoomKind::Service && s.role == PropRole::Counter)?;
    let from_dispatch = walk(dispatch.stand);
    let storage = plan
        .stations
        .iter()
        .filter(|s| {
            s.role == PropRole::Shelf
                && s.room == RoomKind::Storage
                && receiving.iter().all(|r| r.fixture != s.fixture)
        })
        .filter_map(|s| {
            let (distance, _) = from_dispatch.get(s.stand)?;
            let (steps, _) = from_receiving.get(s.stand)?;
            (steps >= 4).then_some(((distance, steps, s.fixture, s.stand), *s))
        })
        .min_by_key(|(key, _)| *key)?
        .1;
    let staff_food: Vec<_> = plan
        .stations
        .iter()
        .copied()
        .filter(|s| {
            s.room == RoomKind::Staff
                && s.role == PropRole::Counter
                && from_receiving.get(s.stand).is_some()
        })
        .collect();
    if staff_food.is_empty() {
        return None;
    }
    let stock_points = receiving
        .iter()
        .chain(&staff_food)
        .chain([&storage])
        .map(|s| s.fixture)
        .collect();
    Some(Post {
        receiving,
        storage,
        staff_food,
        staff_doors,
        stock_points,
    })
}

impl Post {
    fn station(&self, rack: Point) -> Option<Station> {
        self.receiving.iter().copied().find(|s| s.fixture == rack)
    }

    fn closed_staff_door(
        &self,
        world: &Sandbox,
        plan: &Plan,
        from: Point,
        to: Point,
    ) -> Option<StoreyPosition> {
        let at = grade(plan.operating_door(from, to)?);
        (self.staff_doors.contains(&at.point)
            && !world.door_open_at(at)
            && !world.door_locked_at(at)
            && !world.stretcher_blocks_ground(to))
        .then_some(at)
    }

    pub(super) fn advance(
        &self,
        world: &mut Sandbox,
        plan: &Plan,
        id: u64,
        tick: u64,
        p: &mut Person,
        occupied: &super::OccupiedGrid,
    ) {
        let paths = Paths::traverse(
            &plan.cells,
            plan.path_grid.as_ref(),
            p.point,
            |from, to| {
                !plan.key.visitor_here(world, to)
                    && !occupied.contains(&grade(to))
                    && (plan.can_cross(world, from, to)
                        || self.closed_staff_door(world, plan, from, to).is_some())
            },
            plan.key.visitor_here(world, p.point),
        );
        let bins = world.stock_at_points(0, &self.stock_points);
        let mut state = p.warehouse.unwrap_or_default();
        let meal = if p.hunger >= if p.parcel.is_some() { 62 } else { 36 } {
            self.staff_food
                .iter()
                .filter_map(|s| {
                    let (distance, _) = paths.get(s.stand)?;
                    bins.get(&s.fixture)?
                        .stacks
                        .iter()
                        .any(|stack| stack.item.is_food())
                        .then_some(((distance, s.fixture, s.stand), *s))
                })
                .min_by_key(|(key, _)| *key)
                .map(|(_, station)| (WarehouseAction::Eat, station))
        } else {
            None
        };
        let working = on_shift(id, tick);
        let target = meal.or_else(|| self.work(&paths, &bins, &mut state, working));
        state.target = target.map(|(action, station)| contact(action, station));
        if let Some((action, station)) = target
            && let Some((distance, first)) = paths.get(station.stand)
        {
            if distance == 0 {
                apply(
                    world,
                    plan.key.building,
                    p,
                    &mut state,
                    (action, station),
                    tick,
                );
            } else {
                let next = offset(p.point, first);
                p.facing = first;
                if let Some(door) = self.closed_staff_door(world, plan, p.point, next) {
                    world.toggle_door_at(door, true);
                    p.activity = Activity::Working;
                } else {
                    p.point = next;
                    p.activity = Activity::Walking;
                }
            }
        } else {
            p.activity = if working || p.parcel.is_some() {
                Activity::Waiting
            } else {
                Activity::Resting
            };
        }
        p.warehouse = Some(state);
    }

    fn work(
        &self,
        paths: &Paths,
        bins: &BTreeMap<Point, StockContainer>,
        state: &mut State,
        on_shift: bool,
    ) -> Option<(WarehouseAction, Station)> {
        use WarehouseAction::{Collect, Return, Stock};
        let space = |s: Station| bins.get(&s.fixture).is_some_and(StockContainer::has_space);
        let reachable = |s: Station| paths.get(s.stand).is_some();
        let has_board = |s: Station| {
            bins.get(&s.fixture).is_some_and(|bin| {
                bin.stacks
                    .iter()
                    .any(|stack| stack.item == ItemKind::Board && stack.quantity > 0)
            })
        };
        let storage_space = space(self.storage);
        match state.order {
            Some(Order::Stock(source)) => {
                if storage_space {
                    return reachable(self.storage).then_some((Stock, self.storage));
                }
                let origin = self.station(source)?;
                if space(origin) && reachable(origin) {
                    state.order = Some(Order::Return(source));
                    return Some((Return, origin));
                }
                return None;
            }
            Some(Order::Return(source)) => {
                let origin = self.station(source)?;
                if space(origin) {
                    return reachable(origin).then_some((Return, origin));
                }
                if storage_space && reachable(self.storage) {
                    state.order = Some(Order::Stock(source));
                    return Some((Stock, self.storage));
                }
                return None;
            }
            Some(Order::Collect(source)) if on_shift && storage_space => {
                let origin = self.station(source)?;
                if has_board(origin) {
                    return reachable(origin).then_some((Collect, origin));
                }
            }
            _ => {}
        }
        state.order = None;
        if !on_shift || !storage_space || !reachable(self.storage) {
            return None;
        }
        let origin = self
            .receiving
            .iter()
            .copied()
            .find(|s| reachable(*s) && has_board(*s))?;
        state.order = Some(Order::Collect(origin.fixture));
        Some((Collect, origin))
    }

    fn admits(&self, c: WarehouseContact) -> bool {
        let matches = |s: Station| contact(c.action, s) == c;
        match c.action {
            WarehouseAction::Collect | WarehouseAction::Return => {
                self.receiving.iter().copied().any(matches)
            }
            WarehouseAction::Stock => matches(self.storage),
            WarehouseAction::Eat => self.staff_food.iter().copied().any(matches),
        }
    }
}

fn apply(
    world: &mut Sandbox,
    building: Point,
    p: &mut Person,
    state: &mut State,
    (action, station): (WarehouseAction, Station),
    tick: u64,
) {
    let target = contact(action, station);
    let facing = station.facing;
    let at = target.fixture;
    let stand = target.stand;
    let board = ItemKind::Board;
    p.facing = facing;
    use WarehouseAction::{Collect, Eat, Return, Stock};
    let item = match target.action {
        Eat => {
            let Some(food) = world.consume_stock_food(building, at, stand) else {
                return;
            };
            p.meal();
            food
        }
        Collect if p.parcel.is_none() && world.withdraw_stock(building, at, stand, board) => {
            state.order = Some(Order::Stock(at.point));
            p.parcel = Some(board);
            board
        }
        Stock | Return
            if p.parcel == Some(board) && world.deposit_stock(building, at, stand, board) =>
        {
            state.order = None;
            p.parcel = None;
            if target.action == Stock {
                p.deliveries = p.deliveries.saturating_add(1);
            }
            p.jobs = p.jobs.saturating_add(1);
            board
        }
        _ => {
            p.activity = Activity::Waiting;
            return;
        }
    };
    if target.action != Eat {
        p.activity = Activity::Working;
        p.hold = 1;
    }
    state.last_event = Some(WarehouseEvent {
        tick,
        contact: target,
        item,
    });
}

fn contact(action: WarehouseAction, station: Station) -> WarehouseContact {
    WarehouseContact {
        action,
        fixture: grade(station.fixture),
        stand: grade(station.stand),
    }
}

pub(super) fn valid(post: Option<&Post>, p: &Person, last_tick: u64) -> bool {
    let Some(state) = p.warehouse else {
        return post.is_none() || p.parcel.is_none();
    };
    let Some(post) = post else { return false };
    match state.order {
        Some(Order::Collect(source)) if post.station(source).is_some() && p.parcel.is_none() => {}
        Some(Order::Stock(source) | Order::Return(source))
            if post.station(source).is_some() && p.parcel == Some(ItemKind::Board) => {}
        None if p.parcel.is_none() => {}
        _ => return false,
    }
    state.target.is_none_or(|target| post.admits(target))
        && state.last_event.is_none_or(|event| {
            event.tick > 0
                && event.tick <= last_tick
                && post.admits(event.contact)
                && match event.contact.action {
                    WarehouseAction::Eat => event.item.is_food() && p.meals > 0,
                    WarehouseAction::Stock => {
                        event.item == ItemKind::Board && p.deliveries > 0 && p.parcel.is_none()
                    }
                    WarehouseAction::Return => {
                        event.item == ItemKind::Board && p.jobs > 0 && p.parcel.is_none()
                    }
                    WarehouseAction::Collect => {
                        event.item == ItemKind::Board
                            && state
                                .order
                                .is_some_and(|order| order.source() == event.contact.fixture.point)
                            && p.parcel == Some(ItemKind::Board)
                    }
                }
        })
}

#[cfg(test)]
#[path = "warehouse_tests.rs"]
mod tests;
