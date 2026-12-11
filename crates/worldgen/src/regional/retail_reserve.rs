//! Fitted presentation of existing retail stockroom circulation and reserve fixtures.
use super::{RETAIL_RESERVE_REGION_GENERATOR_VERSION, RegionalWorld, ShopGoods, TractShopKind};
use crate::{
    BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    storeys::{FloorCellKind as Cell, FloorEdgeKind as Edge, FloorPlan},
};
use std::collections::{BTreeMap, BTreeSet, VecDeque, btree_map::Entry};

const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
const STORAGE: Cell = Cell::Room(RoomKind::Storage);
const MAX_RACK_RUN: usize = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RetailReserveKind {
    Dry,
    Produce,
    Hardware,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RetailReserveLayout {
    Compact,
    WallRun,
    CrossAisle,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum RetailReserveZone {
    Landing,
    Handling,
    Stock,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RetailReserveAccess {
    pub door: Point,
    pub inside: Point,
    /// Existing reserve shelf served by this route.
    pub rack: Point,
    /// Starts at the original door anchor and ends on the signed working side.
    pub route: Vec<Point>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RetailReserveRack {
    pub slot: PropSlot,
    pub stand: Point,
    /// Connections along the rack's left and right, seen facing out to its working side.
    pub joins: [bool; 2],
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RetailReservePlan {
    pub kind: RetailReserveKind,
    pub layout: RetailReserveLayout,
    pub sales: RetailReserveAccess,
    pub receiving: Option<RetailReserveAccess>,
    pub racks: Vec<RetailReserveRack>,
    zones: BTreeMap<Point, RetailReserveZone>,
}

impl RetailReservePlan {
    pub fn zone_at(&self, point: Point) -> Option<RetailReserveZone> {
        self.zones.get(&point).copied()
    }

    pub fn zones(&self) -> impl Iterator<Item = (Point, RetailReserveZone)> + '_ {
        self.zones.iter().map(|(&p, &zone)| (p, zone))
    }
}

struct Shop {
    public: Point,
    sales: Option<Point>,
    receiving: Option<Point>,
    reserve: Point,
    reserve_stand: Option<Point>,
    kind: RetailReserveKind,
}

impl RegionalWorld {
    pub fn retail_reserve(
        &self,
        plan: &BuildingPlan,
        floor: &FloorPlan,
    ) -> Option<RetailReservePlan> {
        if self.version() < RETAIL_RESERVE_REGION_GENERATOR_VERSION || floor.level != 0 {
            return None;
        }
        let shop = shop(self, plan)?;
        fit(self, floor, shop)
    }
}

fn shop(world: &RegionalWorld, plan: &BuildingPlan) -> Option<Shop> {
    if let Some(compound) = world.compound_for_building(plan.id)
        && let Some(kind) = compound.shop_kind(plan.id)
    {
        let (address, kind) = match kind {
            TractShopKind::Produce => (compound.produce, RetailReserveKind::Produce),
            TractShopKind::Stationery => (compound.stationery, RetailReserveKind::Dry),
            TractShopKind::Hardware => (compound.stationery, RetailReserveKind::Hardware),
        };
        return Some(Shop {
            public: address.entrance,
            sales: None,
            receiving: Some(address.receiving),
            reserve: address.stock,
            reserve_stand: Some(address.stock_side),
            kind,
        });
    }
    if plan.is_pottery_shop() {
        return None;
    }
    let (public, door) = world
        .shop_access_at(plan.id)
        .map(|access| (access.shop_entrance, access.stockroom_door))
        .or_else(|| {
            plan.storefront
                .map(|front| (front.entrance, front.stockroom_door))
        })?;
    let kind = match ShopGoods::at_version(world.seed(), plan.id, world.version()) {
        ShopGoods::Groceries => RetailReserveKind::Produce,
        ShopGoods::Hardware => RetailReserveKind::Hardware,
        _ => RetailReserveKind::Dry,
    };
    Some(Shop {
        public,
        sales: Some(door),
        receiving: None,
        reserve: plan.supply,
        reserve_stand: None,
        kind,
    })
}

fn fit(world: &RegionalWorld, floor: &FloorPlan, shop: Shop) -> Option<RetailReservePlan> {
    let occupied: BTreeSet<_> = floor.props.iter().map(|s| s.point).collect();
    let public = walk(floor, shop.public, |p| {
        !occupied.contains(&p)
            && matches!(
                floor.cell(p),
                Some(
                    Cell::Door
                        | Cell::Room(RoomKind::Retail | RoomKind::Service | RoomKind::Circulation,)
                )
            )
    });
    if public.is_empty() {
        return None;
    }
    let mut checked = BTreeSet::new();
    let preferred = floor.props.iter().find(|slot| slot.point == shop.reserve);
    for origin in preferred.into_iter().chain(floor.props.iter()) {
        if origin.role != PropRole::Shelf
            || floor.cell(origin.point) != Some(STORAGE)
            || checked.contains(&origin.point)
        {
            continue;
        }
        let storage = floor.room_region(origin.point, |_| true);
        checked.extend(storage.iter().copied());
        if let Some(plan) = fit_room(world, floor, &shop, &public, &storage, &occupied) {
            return Some(plan);
        }
    }
    None
}

fn fit_room(
    world: &RegionalWorld,
    floor: &FloorPlan,
    shop: &Shop,
    public: &BTreeMap<Point, Point>,
    storage: &BTreeSet<Point>,
    occupied: &BTreeSet<Point>,
) -> Option<RetailReservePlan> {
    let clear = |p| storage.contains(&p) && !occupied.contains(&p);
    let thresholds: Vec<_> = storage
        .iter()
        .copied()
        .filter(|&inside| clear(inside))
        .flat_map(|inside| {
            neighbors(inside).into_iter().filter_map(move |other| {
                if storage.contains(&other) {
                    return None;
                }
                let key = match floor.edge_between(other, inside).map(|edge| edge.kind) {
                    Some(Edge::Door { anchor }) if [other, inside].contains(&anchor) => anchor,
                    None if floor.cell(other) == Some(Cell::Door) => other,
                    _ => return None,
                };
                Some(Threshold { key, inside, other })
            })
        })
        .collect();
    let sales = thresholds.iter().copied().find(|t| {
        t.key != shop.public
            && Some(t.key) != shop.receiving
            && shop.sales.is_none_or(|door| t.key == door)
            && public.contains_key(&t.other)
    })?;
    let receiving = match shop.receiving {
        Some(door) => {
            let threshold = thresholds
                .iter()
                .copied()
                .find(|t| t.key == door && rear_is_open(world, floor, *t))?;
            Some(threshold)
        }
        None => None,
    };
    let sales_paths = walk(floor, sales.inside, clear);
    let receiving_paths = receiving.map(|t| walk(floor, t.inside, clear));
    let mut racks: Vec<_> = floor
        .props
        .iter()
        .copied()
        .filter(|s| s.role == PropRole::Shelf && storage.contains(&s.point))
        .filter_map(|slot| {
            let stand = step(slot.point, SIDES[usize::from(slot.facing)]);
            (sales_paths.contains_key(&stand)
                && receiving_paths
                    .as_ref()
                    .is_none_or(|paths| paths.contains_key(&stand))
                && floor.edge_between(slot.point, stand).is_none())
            .then_some(RetailReserveRack {
                slot,
                stand,
                joins: [false; 2],
            })
        })
        .collect();
    racks.sort_unstable_by_key(|r| r.slot.point);
    let reserve = racks.iter().find(|r| r.slot.point == shop.reserve);
    let reserve = match shop.reserve_stand {
        Some(stand) => reserve.filter(|rack| rack.stand == stand)?,
        None => reserve.or_else(|| racks.first())?,
    };

    let sales_access = access(sales, reserve, &sales_paths);
    let receiving_access = receiving
        .zip(receiving_paths.as_ref())
        .map(|(threshold, paths)| access(threshold, reserve, paths));
    let mut handling = BTreeSet::new();
    for paths in std::iter::once(&sales_paths).chain(receiving_paths.as_ref()) {
        for rack in &racks {
            handling.extend(trace(paths, rack.stand));
        }
    }
    if let Some(receiving) = receiving {
        if !sales_paths.contains_key(&receiving.inside) {
            return None;
        }
        handling.extend(trace(&sales_paths, receiving.inside));
    }
    let landing = std::iter::once(&sales_access)
        .chain(receiving_access.as_ref())
        .flat_map(|a| {
            a.route
                .iter()
                .skip_while(|&&cell| cell != a.inside)
                .take(2)
                .take_while(|&&cell| !racks.iter().any(|rack| rack.stand == cell))
        })
        .copied()
        .collect::<BTreeSet<_>>();
    let zones = storage
        .iter()
        .copied()
        .map(|p| {
            let zone = if landing.contains(&p) {
                RetailReserveZone::Landing
            } else if handling.contains(&p) {
                RetailReserveZone::Handling
            } else {
                RetailReserveZone::Stock
            };
            (p, zone)
        })
        .collect();
    let layout = layout(floor, sales, &handling, sales_paths.len(), &racks);
    join_racks(floor, &mut racks);
    Some(RetailReservePlan {
        kind: shop.kind,
        layout,
        sales: sales_access,
        receiving: receiving_access,
        racks,
        zones,
    })
}

#[derive(Clone, Copy)]
struct Threshold {
    key: Point,
    inside: Point,
    other: Point,
}

fn rear_is_open(world: &RegionalWorld, floor: &FloorPlan, threshold: Threshold) -> bool {
    let inside = threshold.inside;
    let other = threshold.other;
    let outside = if floor.cell(other) == Some(Cell::Door) {
        step(other, (other.x - inside.x, other.y - inside.y))
    } else {
        other
    };
    floor.cell(outside).is_none()
        && world.tile(outside).walkable()
        && !world.ground_detail_blocks_at(outside)
}

fn access(
    threshold: Threshold,
    rack: &RetailReserveRack,
    paths: &BTreeMap<Point, Point>,
) -> RetailReserveAccess {
    let mut route = trace(paths, rack.stand);
    if threshold.key != threshold.inside {
        route.insert(0, threshold.key);
    }
    RetailReserveAccess {
        door: threshold.key,
        inside: threshold.inside,
        rack: rack.slot.point,
        route,
    }
}

fn layout(
    floor: &FloorPlan,
    sales: Threshold,
    handling: &BTreeSet<Point>,
    free: usize,
    racks: &[RetailReserveRack],
) -> RetailReserveLayout {
    let tangent = (
        sales.inside.y - sales.other.y,
        sales.other.x - sales.inside.x,
    );
    if racks.len() >= 5
        && handling.iter().any(|&start| {
            let mut from = start;
            (0..5).all(|_| {
                let to = step(from, tangent);
                let clear = handling.contains(&to) && floor.edge_between(from, to).is_none();
                from = to;
                clear
            })
        })
    {
        RetailReserveLayout::CrossAisle
    } else if (free >= 10 || racks.len() >= 2)
        && racks.iter().any(|rack| {
            let p = rack.slot.point;
            let (dx, dy) = SIDES[usize::from(rack.slot.facing)];
            let wall = step(p, (-dx, -dy));
            floor
                .edge_between(p, wall)
                .map_or(floor.cell(wall) == Some(Cell::Wall), |edge| {
                    edge.kind == Edge::Wall
                })
        })
    {
        RetailReserveLayout::WallRun
    } else {
        RetailReserveLayout::Compact
    }
}

fn join_racks(floor: &FloorPlan, racks: &mut [RetailReserveRack]) {
    let faces: BTreeMap<_, _> = racks
        .iter()
        .map(|r| (r.slot.point, r.slot.facing))
        .collect();
    for rack in racks {
        let p = rack.slot.point;
        let (dx, dy) = SIDES[usize::from(rack.slot.facing)];
        let [left, right] = [(dy, -dx), (-dy, dx)];
        let next = |from, direction| {
            let to = step(from, direction);
            (faces.get(&to) == Some(&rack.slot.facing) && floor.edge_between(from, to).is_none())
                .then_some(to)
        };
        let mut index = 0usize;
        let mut from = p;
        while let Some(neighbor) = next(from, left) {
            index += 1;
            from = neighbor;
        }
        rack.joins = [
            !index.is_multiple_of(MAX_RACK_RUN),
            index % MAX_RACK_RUN + 1 < MAX_RACK_RUN && next(p, right).is_some(),
        ];
    }
}

fn step(p: Point, (dx, dy): (i32, i32)) -> Point {
    Point::new(p.x + dx, p.y + dy)
}

fn neighbors(p: Point) -> [Point; 4] {
    SIDES.map(|side| step(p, side))
}

fn walk(floor: &FloorPlan, start: Point, clear: impl Fn(Point) -> bool) -> BTreeMap<Point, Point> {
    if !clear(start) {
        return BTreeMap::new();
    }
    let mut parents = BTreeMap::from([(start, start)]);
    let mut queue = VecDeque::from([start]);
    while let Some(from) = queue.pop_front() {
        for to in neighbors(from) {
            if clear(to)
                && floor
                    .edge_between(from, to)
                    .is_none_or(|edge| matches!(edge.kind, Edge::Door { .. }))
                && let Entry::Vacant(entry) = parents.entry(to)
            {
                entry.insert(from);
                queue.push_back(to);
            }
        }
    }
    parents
}

fn trace(parents: &BTreeMap<Point, Point>, mut end: Point) -> Vec<Point> {
    let mut route = vec![end];
    while parents[&end] != end {
        end = parents[&end];
        route.push(end);
    }
    route.reverse();
    route
}
