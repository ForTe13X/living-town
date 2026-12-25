//! Visitor-side floor zones follow the usable front of the teller counter.

use std::collections::{BTreeMap, BTreeSet, VecDeque, btree_map::Entry};

use crate::{
    Point, PropSlot, RoomKind,
    storeys::{FloorCellKind, FloorPlan},
};

use super::{BankBranch, RegionalWorld};

const CARDINAL: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum BankHallZone {
    Entry,
    Queue,
    Teller,
    Waiting,
    SelfService,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BankHall {
    pub building: Point,
    pub inward: [i32; 2],
    pub forms: PropSlot,
    /// The threshold through to the standing side of the blank-forms case.
    pub route_to_forms: Vec<Point>,
    /// The forms standing side through to the active teller's customer side.
    pub route_to_teller: Vec<Point>,
    public_floor: BTreeSet<Point>,
    zones: BTreeMap<Point, BankHallZone>,
}

impl BankHall {
    /// The finished visitor floor, including the footprints of its fittings.
    /// It stops at the counter line before the separate employee working aisle.
    pub fn contains_public(&self, point: Point) -> bool {
        self.public_floor.contains(&point)
    }

    pub fn zone(&self, point: Point) -> Option<BankHallZone> {
        self.zones.get(&point).copied()
    }

    pub fn zones(&self) -> impl Iterator<Item = (Point, BankHallZone)> + '_ {
        self.zones.iter().map(|(&point, &zone)| (point, zone))
    }
}

impl RegionalWorld {
    pub(in crate::regional) fn fit_bank_halls(&mut self) {
        self.bank_halls = self
            .public_venues()
            .filter_map(|building| {
                let branch = self.bank_branch(building.id)?;
                let floor = building.resolved_storeys.as_ref()?.floor(branch.level)?;
                fit(branch, floor).map(|hall| (building.id, hall))
            })
            .collect();
    }

    pub fn bank_hall(&self, building: Point) -> Option<&BankHall> {
        self.bank_halls.get(&building)
    }
}

fn fit(branch: &BankBranch, floor: &FloorPlan) -> Option<BankHall> {
    use BankHallZone::{Entry as Arrival, Queue, SelfService, Teller, Waiting};

    let door = branch.entrance;
    // A retained park porch can approach the threshold sideways. The teller's
    // signed visitor face supplies the normal of the actual interior.
    let [out_x, out_y] = *CARDINAL.get(usize::from(branch.teller.facing))?;
    let inward @ [dx, dy] = [-out_x, -out_y];
    let side = [dy, -dx];
    let steps = [inward, side, [-dy, dx], [-dx, -dy]];
    let depth = |point: Point| (point.x - door.x) * dx + (point.y - door.y) * dy;
    if branch.street_to_door.last() != Some(&door) || floor.cell(door) != Some(FloorCellKind::Door)
    {
        return None;
    }
    let line = depth(branch.teller.point);
    let forms = *branch
        .counter_run
        .iter()
        .find(|slot| slot.point != branch.teller.point)?;
    let form_side = contact(forms);
    let public_floor: BTreeSet<_> = floor
        .cells
        .iter()
        .filter_map(|cell| {
            (cell.kind == FloorCellKind::Room(RoomKind::Service)
                && (1..=line).contains(&depth(cell.point)))
            .then_some(cell.point)
        })
        .collect();
    let occupied: BTreeSet<_> = floor.props.iter().map(|slot| slot.point).collect();
    let valid =
        |p| p == door || (public_floor.contains(&p) && depth(p) < line && !occupied.contains(&p));
    let edge = |a, b| floor.edge_between(a, b).is_none() && !branch.queue_blocks(a, b);
    let neighbors = |p| {
        steps
            .map(|step| offset(p, step))
            .into_iter()
            .filter(move |&q| edge(p, q))
    };
    let reachable = walk(door, neighbors, valid);
    let walking = |p| reachable.contains_key(&p);

    let waiting = branch
        .waiting
        .iter()
        .copied()
        .map(|slot| (contact(slot), slot.facing))
        .chain(branch.waiting_sofa.iter().flat_map(|sofa| {
            sofa.seats.iter().map(move |&point| {
                (
                    offset(point, CARDINAL[usize::from(sofa.facing)]),
                    sofa.facing,
                )
            })
        }));
    let self_service = branch
        .public_counter
        .iter()
        .copied()
        .map(|slot| (contact(slot), slot.facing));
    let reserved: BTreeSet<_> = waiting
        .clone()
        .chain(self_service.clone())
        .map(|(p, _)| p)
        .collect();
    let route = |start, target| {
        let preferred = walk(start, neighbors, |p| {
            walking(p) && (p == start || p == target || !reserved.contains(&p))
        });
        path(&preferred, start, target)
            .or_else(|| path(&walk(start, neighbors, walking), start, target))
    };
    let route_to_forms = route(door, form_side)?;
    let route_to_teller = route(form_side, branch.customer)?;

    let mut zones = BTreeMap::new();
    let counter: Vec<_> = branch.counter_run.iter().copied().map(contact).collect();
    let active = counter.iter().position(|&p| p == branch.customer)?;
    let left = counter[..=active].iter().copied().rev();
    let right = counter[active..].iter().copied();
    for contacts in [left.collect::<Vec<_>>(), right.collect()] {
        let mut previous = branch.customer;
        for point in contacts {
            if !walking(point) || !edge(previous, point) {
                break;
            }
            zones.insert(point, Teller);
            previous = point;
        }
    }

    for (span, depth) in [(1, 2), (1, 1), (0, 1)] {
        let tiles: Vec<_> = (1..=depth)
            .flat_map(|along| {
                (-span..=span).map(move |across| {
                    offset(
                        door,
                        [across * side[0] + along * dx, across * side[1] + along * dy],
                    )
                })
            })
            .collect();
        if tiles.iter().all(|p| walking(*p) && !zones.contains_key(p))
            && edge(door, offset(door, inward))
            && tiles.iter().all(|&p| {
                steps.into_iter().all(|step| {
                    let q = offset(p, step);
                    !tiles.contains(&q) || edge(p, q)
                })
            })
        {
            zones.extend(tiles.into_iter().map(|p| (p, Arrival)));
            break;
        }
    }
    for point in route_to_forms
        .iter()
        .chain(&route_to_teller)
        .copied()
        .filter(|&p| p != door)
    {
        zones.entry(point).or_insert(Queue);
    }
    for (contacts, zone) in [
        (waiting.collect::<Vec<_>>(), Waiting),
        (self_service.collect(), SelfService),
    ] {
        for (point, facing) in contacts {
            if !walking(point) || point == door || zones.contains_key(&point) {
                continue;
            }
            zones.insert(point, zone);
            let next = offset(point, CARDINAL[usize::from(facing)]);
            if next != door && walking(next) && edge(point, next) {
                zones.entry(next).or_insert(zone);
            }
        }
    }

    Some(BankHall {
        building: branch.building,
        inward,
        forms,
        route_to_forms,
        route_to_teller,
        public_floor,
        zones,
    })
}

fn walk<I: IntoIterator<Item = Point>>(
    start: Point,
    neighbors: impl Fn(Point) -> I,
    allowed: impl Fn(Point) -> bool,
) -> BTreeMap<Point, Point> {
    if !allowed(start) {
        return BTreeMap::new();
    }
    let mut previous = BTreeMap::from([(start, start)]);
    let mut queue = VecDeque::from([start]);
    while let Some(point) = queue.pop_front() {
        for next in neighbors(point) {
            if allowed(next)
                && let Entry::Vacant(entry) = previous.entry(next)
            {
                entry.insert(point);
                queue.push_back(next);
            }
        }
    }
    previous
}

fn path(previous: &BTreeMap<Point, Point>, start: Point, target: Point) -> Option<Vec<Point>> {
    let mut route = vec![target];
    while *route.last()? != start {
        route.push(*previous.get(route.last()?)?);
    }
    route.reverse();
    Some(route)
}

fn offset(point: Point, [dx, dy]: [i32; 2]) -> Point {
    Point::new(point.x + dx, point.y + dy)
}

fn contact(slot: PropSlot) -> Point {
    offset(slot.point, CARDINAL[usize::from(slot.facing)])
}
