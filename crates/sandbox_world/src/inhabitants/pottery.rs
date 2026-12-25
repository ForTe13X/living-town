use super::{Activity, Person, paths::Paths, plan::Plan};
use crate::{
    Sandbox,
    pottery::{PotteryOperator, PotteryStage, signed},
    stock::ItemKind,
};
use std::collections::BTreeSet;
use worldgen::{
    Point, PropSlot, RoomKind,
    regional::PotteryShop,
    storeys::{FloorCellKind, FloorPlan},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Role {
    Potter,
    Customer,
}

pub(super) fn valid(role: Option<Role>, p: &Person, fitted_sales: bool) -> bool {
    use ItemKind::*;
    if p.pottery_water && (role != Some(Role::Potter) || p.parcel != Some(Clay))
        || p.pottery_racked && (role != Some(Role::Potter) || p.parcel != Some(UnfiredMug))
    {
        return false;
    }
    match role {
        None => true,
        Some(Role::Potter) => matches!(p.parcel, None | Some(Clay | UnfiredMug | StonewareMug)),
        Some(Role::Customer) if p.parcel == Some(ReferenceBook) => fitted_sales,
        Some(Role::Customer) => matches!(
            p.parcel,
            None | Some(GlazedBowl | EarthenwareJug | CeramicPlate | StonewareMug)
        ),
    }
}

pub(super) fn idle_stands(
    shop: &PotteryShop,
    floor: &FloorPlan,
    cells: &BTreeSet<Point>,
) -> [Option<Point>; 2] {
    let reserved: BTreeSet<_> = floor
        .props
        .iter()
        .map(|p| PotteryShop::working_side(*p))
        .collect();
    let suitable = |p: Point| {
        if reserved.contains(&p) {
            return false;
        }
        // A waiting person can occupy a recess or any square with a local bypass.
        let neighbors: Vec<_> = (0..4)
            .map(|d| super::plan::offset(p, d))
            .filter(|&q| cells.contains(&q) && floor.edge_between(p, q).is_none())
            .collect();
        let Some(&first) = neighbors.first() else {
            return false;
        };
        let mut seen = BTreeSet::from([first]);
        let mut todo = vec![first];
        while let Some(q) = todo.pop() {
            for n in (0..4).map(|d| super::plan::offset(q, d)) {
                if n != p
                    && n.x.abs_diff(p.x) <= 1
                    && n.y.abs_diff(p.y) <= 1
                    && cells.contains(&n)
                    && floor.edge_between(q, n).is_none()
                    && seen.insert(n)
                {
                    todo.push(n);
                }
            }
        }
        neighbors.iter().all(|n| seen.contains(n))
    };
    [
        (RoomKind::Workshop, shop.bench[0].point),
        (RoomKind::Retail, shop.checkout.point),
    ]
    .map(|(room, anchor)| {
        cells
            .iter()
            .copied()
            .filter(|&p| floor.cell(p) == Some(FloorCellKind::Room(room)) && suitable(p))
            .min_by_key(|p| (p.x.abs_diff(anchor.x) + p.y.abs_diff(anchor.y), *p))
    })
}

pub(super) fn walk_to(
    world: &mut Sandbox,
    plan: &Plan,
    p: &mut Person,
    occupied: &super::OccupiedGrid,
    side: Point,
) -> bool {
    if p.point == side {
        return true;
    }
    let key = plan.key;
    let paths = Paths::traverse(
        &plan.cells,
        plan.path_grid.as_ref(),
        p.point,
        |a, b| {
            !key.visitor_here(world, b)
                && !occupied.contains(&key.at(b))
                && (plan.can_cross(world, a, b)
                    || plan
                        .operating_door(a, b)
                        .is_some_and(|d| !world.door_locked_at(key.at(d))))
        },
        false,
    );
    if let Some((_, dir)) = paths.get(side) {
        let next = super::plan::offset(p.point, dir);
        p.facing = dir;
        if let Some(d) = plan.operating_door(p.point, next)
            && !world.door_open_at(key.at(d))
        {
            if key.level == 0 {
                world.opened_doors.insert(d);
            } else {
                world.opened_storey_doors.insert(key.at(d));
            }
            world.bump_scenery_revision();
            world.update_hall_sight(true);
            p.activity = Activity::Working;
        } else {
            p.point = next;
            p.activity = Activity::Walking;
        }
    }
    false
}

fn units(world: &Sandbox, level: i8, s: PropSlot, item: ItemKind) -> u16 {
    world
        .stock_at_points(level, &BTreeSet::from([s.point]))
        .get(&s.point)
        .and_then(|b| b.stacks.iter().find(|a| a.item == item))
        .map_or(0, |a| a.quantity)
}

#[derive(Clone, Copy)]
enum Task {
    Idle,
    Take(PropSlot, ItemKind),
    Put(PropSlot, ItemKind),
    Machine(PropSlot, bool),
    Water,
    Checkout,
}

fn choose_display(
    world: &Sandbox,
    plan: &Plan,
    shop: &PotteryShop,
    occupied: &super::OccupiedGrid,
) -> Option<(PropSlot, ItemKind)> {
    use ItemKind::*;
    let cases: Vec<_> = shop
        .entrance_tables
        .iter()
        .flatten()
        .chain(&shop.wares)
        .copied()
        .collect();
    let points = cases.iter().map(|s| s.point).collect();
    let bins = world.stock_at_points(0, &points);
    let draw = crate::stock::draw(
        world.seed() ^ 0x6275_7965_7273,
        &[shop.building.x, shop.building.y],
    );
    let start = (draw % cases.len() as u64) as usize;
    cases
        .iter()
        .cycle()
        .skip(start)
        .take(cases.len())
        .find_map(|&s| {
            let stand = plan.key.at(PotteryShop::working_side(s));
            if plan.key.visitor_here(world, stand.point) || occupied.contains(&stand) {
                return None;
            }
            let stacks = &bins.get(&s.point)?.stacks;
            let available: Vec<_> = stacks
                .iter()
                .filter(|a| {
                    matches!(
                        a.item,
                        ReferenceBook | GlazedBowl | EarthenwareJug | CeramicPlate | StonewareMug
                    )
                })
                .collect();
            if available.is_empty() {
                return None;
            }
            Some((
                s,
                available[((draw >> 16) % available.len() as u64) as usize].item,
            ))
        })
}

pub(super) fn advance(
    world: &mut Sandbox,
    plan: &Plan,
    role: Role,
    shop: &PotteryShop,
    p: &mut Person,
    occupied: &super::OccupiedGrid,
) {
    use ItemKind::*;
    let owner = PotteryOperator::Resident(super::potter_id(world.seed(), shop));
    let k = plan.key;
    p.activity = Activity::Waiting;
    let task = if role == Role::Customer {
        if p.deliveries > 0 {
            Task::Idle
        } else if p.parcel.is_some() {
            Task::Checkout
        } else if units(world, 0, shop.display, StonewareMug) > 1 {
            Task::Take(shop.display, StonewareMug)
        } else {
            let Some((s, item)) = (if shop.fitted_sales_displays {
                choose_display(world, plan, shop, occupied)
            } else {
                shop.wares.iter().find_map(|&s| {
                    [GlazedBowl, EarthenwareJug, CeramicPlate]
                        .into_iter()
                        .find(|&i| units(world, 0, s, i) > 0)
                        .map(|i| (s, i))
                })
            }) else {
                return;
            };
            Task::Take(s, item)
        }
    } else {
        let wheel = shop
            .wheels
            .iter()
            .find(|w| {
                world
                    .pottery_machine(signed(w[0], shop.level))
                    .is_some_and(|m| m.operator == Some(owner))
            })
            .or_else(|| {
                shop.wheels.iter().find(|w| {
                    world
                        .pottery_machine(signed(w[0], shop.level))
                        .is_some_and(|m| m.stage == PotteryStage::Idle)
                })
            });
        let kiln = shop.kiln.map(|p| p[0]);
        let kiln_state = kiln.and_then(|s| world.pottery_machine(signed(s, shop.level)));
        let fuel = kiln.is_some_and(|s| {
            units(world, k.level, s, Igniter) > 0 && units(world, k.level, s, Timber) > 0
        });
        match p.parcel {
            Some(Clay) if !p.pottery_water => Task::Water,
            Some(Clay) => {
                let Some(w) = wheel else { return };
                Task::Machine(w[0], false)
            }
            Some(UnfiredMug)
                if p.pottery_racked
                    && fuel
                    && kiln_state.is_some_and(|m| m.stage == PotteryStage::Idle) =>
            {
                Task::Machine(kiln.unwrap(), true)
            }
            Some(UnfiredMug) => Task::Put(shop.rack, UnfiredMug),
            Some(StonewareMug) if k.level == 0 => Task::Put(shop.display, StonewareMug),
            Some(_) => return,
            None if kiln_state.is_some_and(|m| m.operator == Some(owner)) => {
                Task::Machine(kiln.unwrap(), true)
            }
            None if let Some(w) = wheel
                && world
                    .pottery_machine(signed(w[0], shop.level))
                    .is_some_and(|m| m.operator == Some(owner)) =>
            {
                Task::Machine(w[0], false)
            }
            None if fuel
                && kiln_state.is_some_and(|m| m.stage == PotteryStage::Idle)
                && units(world, k.level, shop.rack, UnfiredMug) > 0 =>
            {
                Task::Take(shop.rack, UnfiredMug)
            }
            None if wheel.is_some()
                && units(world, k.level, shop.sink, WaterMeasure) > 0
                && units(world, k.level, shop.clay, Clay) > 0 =>
            {
                Task::Take(shop.clay, Clay)
            }
            None => Task::Idle,
        }
    };
    let slot = match task {
        Task::Idle => {
            if let Some(target) = plan.pottery_idle[usize::from(role == Role::Customer)] {
                walk_to(world, plan, p, occupied, target);
            }
            return;
        }
        Task::Take(s, _) | Task::Put(s, _) | Task::Machine(s, _) => s,
        Task::Water => shop.sink,
        Task::Checkout => shop.checkout,
    };
    if !walk_to(world, plan, p, occupied, PotteryShop::working_side(slot)) {
        return;
    }
    p.facing = (slot.facing + 2) % 4;
    p.activity = Activity::Working;
    let at = k.at(slot.point);
    let stand = k.at(p.point);
    match task {
        Task::Idle => unreachable!(),
        Task::Water => {
            p.pottery_water = world.withdraw_stock(k.building, at, stand, WaterMeasure);
        }
        Task::Take(_, item) => {
            if world.withdraw_stock(k.building, at, stand, item) {
                p.parcel = Some(item);
                p.pottery_racked = item == UnfiredMug;
            }
        }
        Task::Put(_, item) => {
            if world.deposit_stock(k.building, at, stand, item) {
                p.parcel = None;
                p.pottery_racked = false;
                if item == StonewareMug || shop.kiln.is_none() {
                    p.jobs = p.jobs.saturating_add(1);
                    p.deliveries = p.deliveries.saturating_add(1);
                }
            }
        }
        Task::Checkout => {
            p.jobs = p.jobs.saturating_add(1);
            p.deliveries = p.deliveries.saturating_add(1);
        }
        Task::Machine(_, kiln) => {
            let state = world.pottery_machine(at).unwrap();
            match state.stage {
                PotteryStage::Idle
                    if (kiln && p.parcel == Some(UnfiredMug)
                        || !kiln && p.parcel == Some(Clay) && p.pottery_water)
                        && world.start_pottery(k.building, at, kiln, owner) =>
                {
                    p.parcel = None;
                    p.pottery_racked = false;
                    p.pottery_water = false;
                }
                PotteryStage::Forming if state.operator == Some(owner) => {
                    world.work_wheel(k.building, at, owner)
                }
                PotteryStage::KilnReady if state.operator == Some(owner) && p.hold == 0 => {
                    // Removing the fired piece takes one attended work tick.
                    p.hold = 1;
                }
                PotteryStage::KilnReady | PotteryStage::WheelReady if p.parcel.is_none() => {
                    p.parcel = world.collect_pottery(k.building, at, owner);
                    p.hold = 0;
                }
                _ => {}
            }
        }
    }
}
