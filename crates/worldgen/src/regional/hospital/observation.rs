//! Fit clinical observation around a ward's already signed patient and supply roles.
use std::collections::{BTreeMap, BTreeSet, VecDeque, btree_map::Entry};

use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot,
    regional::RegionalWorld,
    storeys::{
        DwellingPlan, FloorCellKind as Cell, FloorEdgeKind as Edge, FloorPlan, StoreyPosition,
    },
    windows::window_cadence,
};

const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum WardObservationLayout {
    Private,
    Shared,
    Open,
}

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum WardObservationZone {
    Entry,
    Circulation,
    Bedside,
    Supply,
    Observation,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WardHeadwall {
    pub bay: Point,
    pub wall: Point,
    /// From the opaque backing, through the head of the bed.
    pub facing: u8,
    pub height_mm: u16,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WardObservedBed {
    pub head: PropSlot,
    pub foot: Point,
    /// Every existing usable side of the head or foot.
    pub contacts: Vec<Point>,
    pub headwall: Option<WardHeadwall>,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WardSupply {
    pub slot: PropSlot,
    pub stand: Point,
    pub route: Vec<Point>,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WardObservationStation {
    pub slot: PropSlot,
    pub stand: Point,
    pub reused: bool,
    pub route: Vec<Point>,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WardObservation {
    pub doorway: StoreyPosition,
    pub inside: Point,
    pub layout: WardObservationLayout,
    pub beds: Vec<WardObservedBed>,
    pub supplies: Vec<WardSupply>,
    pub station: Option<WardObservationStation>,
    zones: BTreeMap<Point, WardObservationZone>,
}

impl WardObservation {
    pub fn zones(&self) -> impl Iterator<Item = (Point, WardObservationZone)> + '_ {
        self.zones.iter().map(|(&p, &zone)| (p, zone))
    }

    pub fn zone_at(&self, point: Point) -> Option<WardObservationZone> {
        self.zones.get(&point).copied()
    }
}

impl RegionalWorld {
    pub fn ward_observations(&self, id: Point) -> &[WardObservation] {
        self.ward_observations.get(&id).map_or(&[], Vec::as_slice)
    }

    pub(in crate::regional) fn fit_ward_observations(&mut self) {
        let seed = self.seed();
        let plans = self
            .medical_campuses
            .iter_mut()
            .map(|site| site.building_mut())
            .chain(self.tracts.fitted_plans_mut())
            .chain(self.urban.fitted_plans_mut());
        for plan in plans.filter(|p| p.kind == BuildingKind::Hospital) {
            let fitted = fit_plan(seed, plan);
            if !fitted.is_empty() {
                let Some(storeys) = plan.resolved_storeys.as_mut() else {
                    continue;
                };
                let floors = &mut storeys.floors;
                for floor in floors {
                    let previous = floor.props.len();
                    floor.props.extend(
                        fitted
                            .iter()
                            .filter(|room| room.doorway.level == floor.level)
                            .filter_map(|room| room.station.as_ref().filter(|s| !s.reused))
                            .map(|s| s.slot),
                    );
                    if floor.props.len() != previous {
                        floor.props.sort_unstable_by_key(|slot| slot.point);
                    }
                }
                self.ward_observations.insert(plan.id, fitted);
            }
        }
    }
}

fn fit_plan(seed: u64, plan: &BuildingPlan) -> Vec<WardObservation> {
    let Some(storeys) = plan.resolved_storeys.as_deref() else {
        return Vec::new();
    };
    plan.patient_rooms()
        .iter()
        .filter(|room| room.entrance.level > 0)
        .filter_map(|room| {
            fit_room(
                plan.door,
                window_cadence(seed, plan.id),
                storeys.floor(room.entrance.level)?,
                room,
            )
        })
        .collect()
}

type Paths = BTreeMap<Point, (u16, Point)>;

struct Room<'a> {
    floor: &'a FloorPlan,
    door: Point,
    free: BTreeSet<Point>,
    props: Vec<PropSlot>,
}

impl Room<'_> {
    fn contacts(&self, point: Point) -> impl Iterator<Item = Point> + '_ {
        neighbors(point)
            .into_iter()
            .filter(move |&p| self.free.contains(&p) && self.floor.edge_between(point, p).is_none())
    }

    fn walk(&self, root: Point, blocked: Option<Point>) -> Paths {
        let mut d = BTreeMap::from([(root, (0, root))]);
        let mut queue = VecDeque::from([root]);
        while let Some(p) = queue.pop_front() {
            let length = d[&p].0 + 1;
            for q in neighbors(p) {
                if Some(q) != blocked
                    && (self.free.contains(&q) || q == self.door)
                    && self.floor.edge_between(p, q).is_none()
                    && let Entry::Vacant(entry) = d.entry(q)
                {
                    entry.insert((length, p));
                    queue.push_back(q);
                }
            }
        }
        d
    }
}

fn fit_room(
    entrance: Point,
    cadence: i32,
    floor: &FloorPlan,
    ward: &DwellingPlan,
) -> Option<WardObservation> {
    let door = ward.entrance.point;
    if floor.cell(door) != Some(Cell::Door) {
        return None;
    }
    let cells: BTreeSet<_> = ward.cells.iter().copied().collect();
    let props = floor
        .props
        .iter()
        .copied()
        .filter(|slot| cells.contains(&slot.point))
        .collect::<Vec<_>>();
    let solid: BTreeSet<_> = props.iter().map(|p| p.point).collect();
    let room = Room {
        floor,
        door,
        free: cells.difference(&solid).copied().collect(),
        props,
    };
    let inside = room.contacts(door).next()?;
    let before = room.walk(door, None);

    let beds = floor
        .ward_beds(*ward.cells.first()?)
        .into_iter()
        .map(|head| {
            let foot = floor
                .clinical_bed_foot(head.point)
                .filter(|p| cells.contains(p))?;
            let contacts: BTreeSet<_> = room
                .contacts(head.point)
                .chain(room.contacts(foot))
                .filter(|p| before.contains_key(p))
                .collect();
            if contacts.is_empty() {
                return None;
            }
            Some(WardObservedBed {
                head,
                foot,
                contacts: contacts.into_iter().collect(),
                headwall: headwall(floor, head.point, foot, entrance, cadence),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let layout = match beds.len() {
        0 => return None,
        1 => WardObservationLayout::Private,
        2 => WardObservationLayout::Shared,
        _ => WardObservationLayout::Open,
    };
    let supplies: Vec<_> = room
        .props
        .iter()
        .copied()
        .filter(|s| s.role == PropRole::Shelf)
        .filter_map(|slot| {
            let stand = step(slot.point, SIDES[usize::from(slot.facing)]);
            room.contacts(slot.point)
                .any(|p| p == stand)
                .then_some(())?;
            Some(WardSupply {
                slot,
                stand,
                route: trace(&before, door, stand)?,
            })
        })
        .collect();
    let station = station(&room, &before, &beds, &supplies);
    let mut zones = BTreeMap::new();
    for bed in &beds {
        for p in [bed.head.point, bed.foot]
            .into_iter()
            .chain(bed.contacts.iter().copied())
        {
            zones.insert(p, WardObservationZone::Bedside);
        }
    }
    for supply in &supplies {
        zones.insert(supply.slot.point, WardObservationZone::Supply);
        zones
            .entry(supply.stand)
            .or_insert(WardObservationZone::Supply);
    }
    if let Some(station) = &station {
        zones.insert(station.slot.point, WardObservationZone::Observation);
        zones
            .entry(station.stand)
            .or_insert(WardObservationZone::Observation);
    }
    for p in cells {
        if room.free.contains(&p) && distance(door, p) == 1 {
            zones.insert(p, WardObservationZone::Entry);
        } else {
            zones.entry(p).or_insert(WardObservationZone::Circulation);
        }
    }
    Some(WardObservation {
        doorway: ward.entrance,
        inside,
        layout,
        beds,
        supplies,
        station,
        zones,
    })
}

fn headwall(
    floor: &FloorPlan,
    head: Point,
    foot: Point,
    entrance: Point,
    cadence: i32,
) -> Option<WardHeadwall> {
    let axis = (foot.x - head.x, foot.y - head.y);
    let facing = SIDES.iter().position(|&d| d == axis)? as u8;
    let outward = (-axis.0, -axis.1);
    let wall = step(head, outward);
    let opaque = match floor.edge_between(head, wall).map(|e| e.kind) {
        Some(Edge::Wall) => true,
        Some(_) => false,
        None if floor.cell(wall) == Some(Cell::Wall) => {
            // The clinical shell uses the shared regional cadence on open
            // exterior walls. Interior backing on this floor has no such bay.
            let along = if outward.0 == 0 {
                wall.x - entrance.x
            } else {
                wall.y - entrance.y
            };
            floor.cell(step(wall, outward)).is_some() || along.rem_euclid(cadence) != 0
        }
        None => false,
    };
    opaque.then_some(WardHeadwall {
        bay: head,
        wall,
        facing,
        height_mm: 1280,
    })
}

fn station(
    room: &Room<'_>,
    before: &Paths,
    beds: &[WardObservedBed],
    supplies: &[WardSupply],
) -> Option<WardObservationStation> {
    let old_contacts: BTreeSet<_> = room
        .props
        .iter()
        .flat_map(|slot| room.contacts(slot.point))
        .filter(|p| before.contains_key(p))
        .collect();
    let operation_roots: BTreeSet<_> = beds
        .iter()
        .filter_map(|bed| {
            let preferred = step(bed.head.point, SIDES[usize::from(bed.head.facing)]);
            bed.contacts
                .iter()
                .copied()
                .min_by_key(|&p| (p != preferred, p))
        })
        .chain(supplies.iter().map(|s| s.stand))
        .collect();
    let archive: Vec<_> = operation_roots
        .iter()
        .map(|&p| (p, room.walk(p, None)))
        .collect();

    // A solid stand is optional. It must fit outside the original station
    // faces, door landing, and through routes with occupied beds in place.
    let surplus =
        |p| before.contains_key(&p) && !old_contacts.contains(&p) && distance(p, room.door) > 2;
    let mut candidates: Vec<_> = room
        .free
        .iter()
        .copied()
        .filter(|&p| surplus(p))
        .filter(|&p| {
            neighbors(p).into_iter().any(|q| {
                room.floor.cell(q) == Some(Cell::Wall)
                    || room
                        .floor
                        .edge_between(p, q)
                        .is_some_and(|e| e.kind == Edge::Wall)
            })
        })
        .flat_map(|p| {
            SIDES
                .into_iter()
                .enumerate()
                .filter_map(move |(facing, dir)| {
                    let stand = step(p, dir);
                    (room.free.contains(&stand)
                        && surplus(stand)
                        && room.floor.edge_between(p, stand).is_none())
                    .then_some((p, stand, facing as u8))
                })
        })
        .collect();
    candidates.sort_unstable_by_key(|&(p, stand, facing)| {
        (
            beds.iter()
                .flat_map(|bed| &bed.contacts)
                .map(|&q| distance(q, stand))
                .min(),
            before[&stand].0,
            p,
            facing,
        )
    });
    for (point, stand, facing) in candidates {
        let current = room.walk(room.door, Some(point));
        if !before
            .iter()
            .all(|(p, (len, _))| *p == point || current.get(p).is_some_and(|v| v.0 == *len))
        {
            continue;
        }
        if !archive.iter().all(|(root, old)| {
            let now = room.walk(*root, Some(point));
            old_contacts
                .iter()
                .all(|p| old.get(p).map(|v| v.0) == now.get(p).map(|v| v.0))
        }) {
            continue;
        }
        return Some(WardObservationStation {
            slot: PropSlot {
                point,
                role: PropRole::MachineFrame,
                facing,
            },
            stand,
            reused: false,
            route: trace(&current, room.door, stand)?,
        });
    }
    room.props
        .iter()
        .copied()
        .filter(|slot| slot.role == PropRole::Table)
        .filter_map(|slot| {
            let stand = step(slot.point, SIDES[usize::from(slot.facing)]);
            room.contacts(slot.point)
                .any(|p| p == stand)
                .then_some(())?;
            Some(WardObservationStation {
                slot,
                stand,
                reused: true,
                route: trace(before, room.door, stand)?,
            })
        })
        .min_by_key(|s| (s.route.len(), s.slot.point))
}

fn neighbors(p: Point) -> [Point; 4] {
    SIDES.map(|side| step(p, side))
}

fn step(p: Point, (dx, dy): (i32, i32)) -> Point {
    Point::new(p.x + dx, p.y + dy)
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

fn trace(paths: &Paths, root: Point, mut p: Point) -> Option<Vec<Point>> {
    let mut steps = vec![p];
    while p != root {
        p = paths.get(&p)?.1;
        steps.push(p);
    }
    steps.reverse();
    Some(steps)
}
