//! Fit live merchandise supports while preserving the shop's public aisle.
use super::{TractShop, TractShopKind};
use crate::{
    Point, PropRole, PropSlot, RoomKind, sample,
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan},
};
use std::collections::{BTreeSet, VecDeque};

const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ShopDisplayKind {
    ProduceIsland,
    RepairPier,
    RepairDisplay,
    MarketStall,
    WritingCabinet,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ShopDisplay {
    pub shop: Point,
    pub point: Point,
    pub approach: Point,
    pub facing: u8,
    pub kind: ShopDisplayKind,
}

/// A pane cut into a real frontage wall, facing into the sales room.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ShopWindow {
    pub shop: Point,
    pub wall: Point,
    pub inward: [i32; 2],
}

#[derive(Clone, Copy)]
struct ShopFrame {
    door: Point,
    forward: (i32, i32),
}

impl ShopFrame {
    fn new(shop: &TractShop) -> Self {
        Self {
            door: shop.entrance,
            forward: (
                (shop.receiving.x - shop.entrance.x).signum(),
                (shop.receiving.y - shop.entrance.y).signum(),
            ),
        }
    }

    fn local(self, point: Point) -> (i32, i32) {
        let x = point.x - self.door.x;
        let y = point.y - self.door.y;
        let (dx, dy) = self.forward;
        (x * dy - y * dx, x * dx + y * dy)
    }

    fn at(self, x: i32, y: i32) -> Point {
        let (dx, dy) = self.forward;
        Point::new(self.door.x + x * dy + y * dx, self.door.y - x * dx + y * dy)
    }
}

fn step(point: Point, side: (i32, i32)) -> Point {
    Point::new(point.x + side.0, point.y + side.1)
}

fn clear_edge(floor: &FloorPlan, a: Point, b: Point) -> bool {
    !matches!(
        floor.edge_between(a, b).map(|edge| edge.kind),
        Some(FloorEdgeKind::Wall | FloorEdgeKind::Window)
    )
}

fn reach(floor: &FloorPlan, entry: Point, occupied: &BTreeSet<Point>) -> BTreeSet<Point> {
    let mut reached = BTreeSet::from([entry]);
    let mut queue = VecDeque::from([entry]);
    while let Some(at) = queue.pop_front() {
        for offset in SIDES {
            let next = step(at, offset);
            if !occupied.contains(&next)
                && floor.cell(next).is_some_and(FloorCellKind::walkable)
                && clear_edge(floor, at, next)
                && reached.insert(next)
            {
                queue.push_back(next);
            }
        }
    }
    reached
}

fn retail(floor: &FloorPlan, point: Point) -> bool {
    floor.cell(point) == Some(FloorCellKind::Room(RoomKind::Retail))
}

fn retail_depth(floor: &FloorPlan, frame: ShopFrame) -> i32 {
    floor
        .cells
        .iter()
        .filter(|cell| cell.kind == FloorCellKind::Room(RoomKind::Retail))
        .map(|cell| frame.local(cell.point).1)
        .max()
        .unwrap_or(0)
}

fn second_lane(
    floor: &FloorPlan,
    frame: ShopFrame,
    last: i32,
    sales: &impl Fn(Point) -> bool,
) -> Option<i32> {
    [-1, 1].into_iter().find(|&side| {
        (1..=last).all(|y| {
            let primary = frame.at(0, y);
            let secondary = frame.at(side, y);
            sales(primary)
                && sales(secondary)
                && clear_edge(floor, primary, secondary)
                && (y == 1
                    || clear_edge(floor, frame.at(0, y - 1), primary)
                        && clear_edge(floor, frame.at(side, y - 1), secondary))
        })
    })
}

fn protected_approaches(floor: &FloorPlan, shop: &TractShop) -> BTreeSet<Point> {
    floor
        .props
        .iter()
        .map(|slot| step(slot.point, SIDES[usize::from(slot.facing)]))
        .chain([shop.counter_side, shop.stock_side])
        .chain(
            floor
                .cells
                .iter()
                .filter(|cell| cell.kind == FloorCellKind::Door)
                .flat_map(|cell| SIDES.map(|side| step(cell.point, side))),
        )
        .collect()
}

pub(super) fn fit(
    floor: &mut FloorPlan,
    shop: &TractShop,
    shop_kind: TractShopKind,
    seed: u64,
) -> Vec<ShopDisplay> {
    let frame = ShopFrame::new(shop);
    let forward = frame.forward;
    let occupied: BTreeSet<_> = floor.props.iter().map(|slot| slot.point).collect();
    let sales = |at| retail(floor, at) && !occupied.contains(&at);
    let last = retail_depth(floor, frame);
    if last < 4 {
        return Vec::new();
    }

    // Keep an uninterrupted two-cell aisle through the sales area. The real
    // thresholds remain single doors, with their adjacent squares protected.
    let Some(second_lane) = second_lane(floor, frame, last, &sales) else {
        return Vec::new();
    };
    let aisle = |at| {
        let (across, _) = frame.local(at);
        across == 0 || across == second_lane
    };
    let open_width = floor
        .cells
        .iter()
        .filter(|cell| sales(cell.point))
        .map(|cell| frame.local(cell.point).0)
        .collect::<BTreeSet<_>>()
        .len();
    let prefer_low = open_width >= 5
        && sample(seed, 0x6d08_32ec, shop.entrance.x, shop.entrance.y).is_multiple_of(3);
    let protected = protected_approaches(floor, shop);
    let before = reach(floor, shop.entrance, &occupied);
    let mut candidates = Vec::new();

    for cell in &floor.cells {
        let at = cell.point;
        let (_, depth) = frame.local(at);
        if !sales(at)
            || aisle(at)
            || protected.contains(&at)
            || !before.contains(&at)
            || depth < 2
            || depth >= last
            || at.x.abs_diff(shop.counter.x) + at.y.abs_diff(shop.counter.y) < 2
        {
            continue;
        }
        let open_sides = SIDES
            .into_iter()
            .filter(|&side| sales(step(at, side)) && clear_edge(floor, at, step(at, side)))
            .count();
        for (facing, (dx, dy)) in SIDES.into_iter().enumerate() {
            let stand = step(at, (dx, dy));
            if !sales(stand) || !clear_edge(floor, at, stand) || !before.contains(&stand) {
                continue;
            }
            let back = step(at, (-dx, -dy));
            let lateral_wall = dx * forward.0 + dy * forward.1 == 0
                && floor.cell(back) == Some(FloorCellKind::Wall);
            let kind = match shop_kind {
                TractShopKind::Produce if open_sides >= 3 => ShopDisplayKind::ProduceIsland,
                TractShopKind::Produce => continue,
                TractShopKind::Stationery | TractShopKind::Hardware if lateral_wall => {
                    ShopDisplayKind::RepairPier
                }
                TractShopKind::Stationery | TractShopKind::Hardware if open_sides >= 3 => {
                    ShopDisplayKind::RepairDisplay
                }
                TractShopKind::Stationery | TractShopKind::Hardware => continue,
            };
            let draw = sample(seed, 0x5d04_38aa, at.x, at.y);
            let form = match kind {
                ShopDisplayKind::ProduceIsland => u8::from(!sales(back)),
                ShopDisplayKind::RepairPier => u8::from(prefer_low),
                ShopDisplayKind::RepairDisplay => u8::from(!prefer_low),
                ShopDisplayKind::MarketStall | ShopDisplayKind::WritingCabinet => {
                    unreachable!("window fixtures are fitted after the original display")
                }
            };
            candidates.push((
                (
                    form,
                    aisle(stand),
                    (2 * depth - last - 1).abs(),
                    draw,
                    at,
                    facing,
                ),
                ShopDisplay {
                    shop: shop.entrance,
                    point: at,
                    approach: stand,
                    facing: facing as u8,
                    kind,
                },
            ));
        }
    }
    candidates.sort_unstable_by_key(|&(score, _)| score);
    let mut occupied = occupied;
    for (_, display) in candidates {
        occupied.insert(display.point);
        let after = reach(floor, shop.entrance, &occupied);
        if before.len() == after.len() + 1 && after.contains(&display.approach) {
            floor.props.push(PropSlot {
                point: display.point,
                role: match display.kind {
                    ShopDisplayKind::ProduceIsland => PropRole::Table,
                    _ => PropRole::Shelf,
                },
                facing: display.facing,
            });
            return vec![display];
        }
        occupied.remove(&display.point);
    }
    Vec::new()
}

/// Reserve one more selling fixture only when enough open sales floor remains.
pub(super) fn fit_window(
    floor: &mut FloorPlan,
    shop: &TractShop,
    shop_kind: TractShopKind,
    first: ShopDisplay,
    seed: u64,
) -> Option<(ShopDisplay, ShopWindow)> {
    let frame = ShopFrame::new(shop);
    let inward = [frame.forward.0, frame.forward.1];
    let mut occupied: BTreeSet<_> = floor.props.iter().map(|slot| slot.point).collect();
    let sales = |p| retail(floor, p) && !occupied.contains(&p);
    let last = retail_depth(floor, frame);
    let lane = second_lane(floor, frame, last, &sales)?;
    let before = reach(floor, shop.entrance, &occupied);
    // In the compact four-row shop, adding a display would take away a needed
    // waiting square. A wider floor or a longer sales room can absorb it.
    let available = before.iter().filter(|&&p| sales(p)).count();
    if available < 18 {
        return None;
    }
    let protected = protected_approaches(floor, shop);
    let (kind, role) = match shop_kind {
        TractShopKind::Produce => (ShopDisplayKind::MarketStall, PropRole::Table),
        TractShopKind::Stationery | TractShopKind::Hardware => {
            (ShopDisplayKind::WritingCabinet, PropRole::Shelf)
        }
    };
    // Long rooms may leave a shallow browsing pocket in front of the fixture.
    let window_depth = if last >= 9 { 3 } else { 1 };
    let mut fits = Vec::new();
    for &at in &before {
        let (across, depth) = frame.local(at);
        if across.abs() < 2
            || !(1..=3.min(last - 1)).contains(&depth)
            || !sales(at)
            || protected.contains(&at)
            || at == first.approach
            || at.x.abs_diff(first.point.x) + at.y.abs_diff(first.point.y) < 2
        {
            continue;
        }
        let wall = frame.at(across, 0);
        // Glass belongs on the public face with a clear view to the fixture.
        if floor.cell(wall) != Some(FloorCellKind::Wall)
            || floor.cell(frame.at(across, -1)).is_some()
            || !(1..depth).all(|y| {
                let p = frame.at(across, y);
                sales(p) && clear_edge(floor, p, frame.at(across, y + 1))
            })
        {
            continue;
        }
        let window = ShopWindow {
            shop: shop.entrance,
            wall,
            inward,
        };
        for (facing, side) in SIDES.into_iter().enumerate() {
            let approach = step(at, side);
            let (across_approach, _) = frame.local(approach);
            if !sales(approach)
                || !clear_edge(floor, at, approach)
                || !before.contains(&approach)
                || [shop.counter_side, first.approach].contains(&approach)
            {
                continue;
            }
            // Keep browsing off the through aisle when the frontage permits.
            let aisle_approach = [0, lane].contains(&across_approach);
            let draw = sample(seed, 0x4aea_d8dc, at.x, at.y);
            let score = (
                aisle_approach,
                depth.abs_diff(window_depth),
                draw,
                at,
                facing,
            );
            fits.push((
                score,
                ShopDisplay {
                    shop: shop.entrance,
                    point: at,
                    approach,
                    facing: facing as u8,
                    kind,
                },
                window,
            ));
        }
    }
    fits.sort_unstable_by_key(|(score, _, _)| *score);
    for (_, display, window) in fits {
        occupied.insert(display.point);
        let after = reach(floor, shop.entrance, &occupied);
        if after.len() + 1 == before.len()
            && after.contains(&display.approach)
            && before
                .iter()
                .all(|&p| p == display.point || after.contains(&p))
        {
            floor.props.push(PropSlot {
                point: display.point,
                role,
                facing: display.facing,
            });
            return Some((display, window));
        }
        occupied.remove(&display.point);
    }
    None
}
