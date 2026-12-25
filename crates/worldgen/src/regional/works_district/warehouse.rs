//! Fit a receiving enclosure behind the main store, on the actual warehouse floor.
use super::{WorksAddress, WorksTenant, WorksTenantKind};
use crate::{
    Point, PropRole, RoomKind,
    storeys::{FloorCellKind, FloorEdge, FloorEdgeKind, FloorPlan},
};
use std::collections::{BTreeMap, BTreeSet, VecDeque, btree_map::Entry};

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum WorksWarehouseZone {
    Receiving,
    Aisle,
    BulkStorage,
    Dispatch,
    Staff,
    Washroom,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WorksWarehouseDock {
    pub door: Point,
    pub rack: Point,
    pub contact: Point,
    /// Handling on foot from the shutter through its working square and into the main aisle.
    pub route: Vec<Point>,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WorksWarehouseLayout {
    pub partition: Vec<[Point; 2]>,
    pub openings: Vec<[Point; 2]>,
    pub receiving: Vec<WorksWarehouseDock>,
    zones: BTreeMap<Point, WorksWarehouseZone>,
}

impl WorksWarehouseLayout {
    pub fn zone_at(&self, point: Point) -> Option<WorksWarehouseZone> {
        self.zones.get(&point).copied()
    }
}

pub(super) fn install(address: &mut WorksAddress) {
    if address.tenant.kind != WorksTenantKind::Warehouse {
        return;
    }
    let Some(plan) = fit(address) else { return };
    let Some(floor) = address
        .building
        .resolved_storeys
        .as_mut()
        .and_then(|storeys| storeys.floor_mut(0))
    else {
        return;
    };
    floor.edges.extend(
        plan.partition
            .iter()
            .map(|&[a, b]| FloorEdge::new(a, b, FloorEdgeKind::Wall)),
    );
    floor.edges.sort_unstable();
    address.warehouse_layout = Some(plan);
}

const STORAGE: FloorCellKind = FloorCellKind::Room(RoomKind::Storage);
const DIRECTIONS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
type Crossing = [Point; 2];

fn pair(a: Point, b: Point) -> Crossing {
    [a.min(b), a.max(b)]
}

fn local(t: WorksTenant, p: Point) -> (i32, i32) {
    let (x, y) = (p.x - t.door.x, p.y - t.door.y);
    let [dx, dy] = t.inward;
    (x * dy - y * dx, x * dx + y * dy)
}

fn front(p: Point, facing: u8) -> Point {
    let (dx, dy) = DIRECTIONS[usize::from(facing) & 3];
    Point::new(p.x + dx, p.y + dy)
}

#[derive(Clone)]
struct Opening {
    center: i32,
    edges: Vec<Crossing>,
}

fn fit(address: &WorksAddress) -> Option<WorksWarehouseLayout> {
    let tenant = address.tenant;
    let floor = address.plan().resolved_storeys.as_ref()?.floor(0)?;
    let occupied: BTreeSet<_> = floor.props.iter().map(|slot| slot.point).collect();
    let free =
        |p: Point| floor.cell(p).is_some_and(FloorCellKind::walkable) && !occupied.contains(&p);
    let storage = |p| floor.cell(p) == Some(STORAGE);
    let docks = address
        .receiving_routes()
        .map(|r| {
            let bay = r.bay?;
            let rack = floor
                .props
                .iter()
                .find(|slot| slot.point == r.receiver && slot.role == PropRole::Shelf)?;
            (front(rack.point, rack.facing) == bay.contact && free(bay.contact))
                .then_some((bay, r.receiver))
        })
        .collect::<Option<Vec<_>>>()?;
    let dispatch = floor
        .props
        .iter()
        .find(|slot| {
            slot.role == PropRole::Counter
                && floor.cell(slot.point) == Some(FloorCellKind::Room(RoomKind::Service))
        })
        .map(|slot| front(slot.point, slot.facing))?;
    let operating: BTreeSet<_> = floor
        .props
        .iter()
        .map(|slot| front(slot.point, slot.facing))
        .filter(|&p| free(p))
        .collect();
    let essential: BTreeSet<_> = [dispatch]
        .into_iter()
        .chain(docks.iter().map(|(bay, _)| bay.contact))
        .chain(
            floor
                .props
                .iter()
                .filter(|slot| {
                    slot.role == PropRole::Counter
                        && floor.cell(slot.point) == Some(FloorCellKind::Room(RoomKind::Staff))
                })
                .map(|slot| front(slot.point, slot.facing)),
        )
        .collect();
    let approaches: BTreeSet<_> = floor
        .props
        .iter()
        .map(|slot| pair(slot.point, front(slot.point, slot.facing)))
        .collect();
    let starts = [tenant.door, dispatch]
        .into_iter()
        .chain(docks.iter().map(|(bay, _)| bay.contact));
    let archive: Vec<_> = starts
        .map(|p| (p, walk(floor, p, &BTreeSet::new(), free)))
        .collect();
    let center = tenant.depth * 3 / 5 + 1;
    let exterior = tenant.depth - 1;
    let width = if tenant.width >= 22 { [3, 2] } else { [2, 3] };
    let mut balanced = None;
    let mut open_layout = None;
    for row in [center, center + 1, center - 1, center + 2, center - 2]
        .into_iter()
        .filter(|&r| (5..=exterior - 4).contains(&r))
    {
        let cross = |x| [tenant.point(x, row - 1), tenant.point(x, row)];
        let seal = |edge: Crossing| {
            edge.into_iter().all(|p| storage(p) && free(p))
                && floor.edge_between(edge[0], edge[1]).is_none()
        };
        let crossing: Vec<_> = (1 - tenant.left_of_aisle..tenant.width - 1 - tenant.left_of_aisle)
            .map(cross)
            .filter(|&[a, b]| seal([a, b]) && !approaches.contains(&pair(a, b)))
            .collect();
        for span in width {
            let mut options = vec![Vec::<Opening>::new()];
            for (bay, _) in &docks {
                let (x, _) = local(tenant, bay.contact);
                let gates: Vec<_> = [0, 1, -1, 2, -2, 3, -3]
                    .into_iter()
                    .filter_map(|offset| {
                        let center = x + offset;
                        let start = center - span / 2;
                        let edges: Vec<_> = (start..start + span)
                            .map(cross)
                            .filter(|&edge| seal(edge))
                            .map(|[a, b]| pair(a, b))
                            .collect();
                        (edges.len() as i32 == span && free(tenant.point(center, row - 2)))
                            .then_some(Opening { center, edges })
                    })
                    .collect();
                let mut combinations = Vec::new();
                for group in options {
                    for gate in &gates {
                        if group
                            .iter()
                            .all(|other| group_separated(tenant, other, gate))
                        {
                            let mut next = group.clone();
                            next.push(gate.clone());
                            combinations.push(next);
                        }
                    }
                }
                options = combinations;
            }
            for gates in options {
                let openings: BTreeSet<_> = gates
                    .iter()
                    .flat_map(|gate| gate.edges.iter().copied())
                    .collect();
                let panel: BTreeSet<_> = crossing
                    .iter()
                    .map(|&[a, b]| pair(a, b))
                    .filter(|edge| !openings.contains(edge))
                    .collect();
                // Require a visible run of at least three units, in addition to the gate posts.
                let continuous = crossing.windows(3).any(|run| {
                    local(tenant, run[2][0]).0 - local(tenant, run[0][0]).0 == 2
                        && run.iter().all(|&[a, b]| panel.contains(&pair(a, b)))
                });
                let detour = (panel.len() >= 5 && continuous)
                    .then(|| {
                        archive.iter().try_fold(0, |worst, (start, old)| {
                            let now = walk(floor, *start, &panel, free);
                            if old.len() != now.len()
                                || essential
                                    .iter()
                                    .any(|p| old.get(p).map(|v| v.0) != now.get(p).map(|v| v.0))
                            {
                                return None;
                            }
                            Some(
                                operating
                                    .iter()
                                    .filter_map(|p| Some(now.get(p)?.0 - old.get(p)?.0))
                                    .fold(worst, u16::max),
                            )
                        })
                    })
                    .flatten();
                let panel_fit = detour.filter(|&extra| extra <= 6);
                let can_stay_open = tenant.width < 22 && open_layout.is_none();
                if panel_fit.is_none() && !can_stay_open {
                    continue;
                }
                let receiving = docks
                    .iter()
                    .zip(gates)
                    .map(|((bay, rack), gate)| {
                        let mark = tenant.point(gate.center, row);
                        let after = tenant.point(gate.center, row - 1);
                        let aisle = tenant.point(gate.center, row - 2);
                        let reached = walk(floor, bay.contact, &panel, |p| {
                            free(p) && local(tenant, p).1 >= row
                        });
                        let mut route = trace(&reached, bay.contact, mark)?;
                        route.insert(0, bay.anchor);
                        route.extend([after, aisle]);
                        Some(WorksWarehouseDock {
                            door: bay.anchor,
                            rack: *rack,
                            contact: bay.contact,
                            route,
                        })
                    })
                    .collect::<Option<Vec<_>>>();
                if let Some(receiving) = receiving {
                    let plan = WorksWarehouseLayout {
                        zones: zones(tenant, floor, row, &receiving, &openings, &occupied),
                        partition: if panel_fit.is_some() {
                            panel.into_iter().collect()
                        } else {
                            Vec::new()
                        },
                        openings: openings.into_iter().collect(),
                        receiving,
                    };
                    match panel_fit {
                        Some(0..=4) => return Some(plan),
                        Some(extra) if balanced.as_ref().is_none_or(|(best, _)| extra < *best) => {
                            balanced = Some((extra, plan))
                        }
                        None if can_stay_open => open_layout = Some(plan),
                        _ => {}
                    }
                }
            }
        }
    }
    balanced.map(|(_, plan)| plan).or(open_layout)
}

fn group_separated(tenant: WorksTenant, a: &Opening, b: &Opening) -> bool {
    a.edges.iter().all(|edge| {
        let x = local(tenant, edge[0]).0;
        b.edges
            .iter()
            .all(|edge| x.abs_diff(local(tenant, edge[0]).0) >= 2)
    })
}

fn zones(
    tenant: WorksTenant,
    floor: &FloorPlan,
    row: i32,
    receiving: &[WorksWarehouseDock],
    openings: &BTreeSet<Crossing>,
    occupied: &BTreeSet<Point>,
) -> BTreeMap<Point, WorksWarehouseZone> {
    use WorksWarehouseZone::*;
    let throats: BTreeSet<_> = openings.iter().flatten().copied().collect();
    let handling: BTreeSet<_> = receiving
        .iter()
        .flat_map(|dock| dock.route.iter().copied())
        .collect();
    floor
        .cells
        .iter()
        .filter_map(|cell| {
            let (x, y) = local(tenant, cell.point);
            let cell_type = match cell.kind {
                FloorCellKind::Room(RoomKind::Storage) if throats.contains(&cell.point) => Aisle,
                FloorCellKind::Room(RoomKind::Storage) if y >= row => Receiving,
                FloorCellKind::Room(RoomKind::Storage) if y == row - 1 => BulkStorage,
                FloorCellKind::Room(RoomKind::Storage)
                    if !occupied.contains(&cell.point)
                        && (x.abs() <= 1 || handling.contains(&cell.point)) =>
                {
                    Aisle
                }
                FloorCellKind::Room(RoomKind::Storage) => BulkStorage,
                FloorCellKind::Room(RoomKind::Service) => Dispatch,
                FloorCellKind::Room(RoomKind::Staff) => Staff,
                FloorCellKind::Room(RoomKind::Bath) => Washroom,
                _ => return None,
            };
            Some((cell.point, cell_type))
        })
        .collect()
}

fn walk(
    floor: &FloorPlan,
    start: Point,
    partitions: &BTreeSet<Crossing>,
    eligible: impl Fn(Point) -> bool,
) -> BTreeMap<Point, (u16, Point)> {
    if !eligible(start) {
        return BTreeMap::new();
    }
    let mut reached = BTreeMap::from([(start, (0, start))]);
    let mut queue = VecDeque::from([start]);
    while let Some(p) = queue.pop_front() {
        let steps = reached[&p].0 + 1;
        for d in 0..4 {
            let next = front(p, d);
            if eligible(next)
                && !partitions.contains(&pair(p, next))
                && floor
                    .edge_between(p, next)
                    .is_none_or(|edge| matches!(edge.kind, FloorEdgeKind::Door { .. }))
                && let Entry::Vacant(cell) = reached.entry(next)
            {
                cell.insert((steps, p));
                queue.push_back(next);
            }
        }
    }
    reached
}

fn trace(walk: &BTreeMap<Point, (u16, Point)>, start: Point, end: Point) -> Option<Vec<Point>> {
    let mut at = end;
    let mut steps = vec![end];
    while at != start {
        at = walk.get(&at)?.1;
        steps.push(at);
    }
    steps.reverse();
    Some(steps)
}
