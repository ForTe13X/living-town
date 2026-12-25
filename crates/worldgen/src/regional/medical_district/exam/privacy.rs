//! A partial-height screen divides sightlines while both sides remain part of the exam room.
use super::{MedicalExamWorkgroup, adjacent, at, step};
use crate::{
    Point, PropRole, PropSlot,
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan, StoreyPosition},
};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet, VecDeque, btree_map::Entry},
};

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MedicalExamPrivacy {
    /// One or two contiguous metre-long panels on signed walk crossings.
    pub edges: Vec<[StoreyPosition; 2]>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MedicalExamConsultation {
    /// Existing patient seat when it can share the records area. Otherwise use the standing contact.
    pub chair: Option<StoreyPosition>,
}

type Edge = [Point; 2];

fn edge(a: Point, b: Point) -> Edge {
    [a.min(b), a.max(b)]
}

pub(super) fn fit(
    floor: &FloorPlan,
    props: &BTreeMap<Point, PropSlot>,
    cells: &BTreeSet<Point>,
    protected: &BTreeSet<Point>,
    group: &MedicalExamWorkgroup,
) -> (Option<MedicalExamPrivacy>, MedicalExamConsultation) {
    let mut reserve = protected.clone();
    for slot in props.values().filter(|slot| cells.contains(&slot.point)) {
        if slot.role != PropRole::Lamp {
            reserve.insert(step(slot.point, slot.facing, 1));
        }
        if slot.role == PropRole::Cot
            && let Some(foot) = floor.clinical_bed_foot(slot.point)
        {
            reserve.insert(step(foot, slot.facing, 1));
        }
    }
    reserve.extend(group.wall_fixtures().map(|mount| mount.inside.point));
    let thresholds: Vec<_> = cells
        .iter()
        .flat_map(|&inside| {
            adjacent(inside).into_iter().filter_map(move |door| {
                if floor.cell(door) != Some(FloorCellKind::Door) {
                    return None;
                }
                let dx = inside.x - door.x;
                let dy = inside.y - door.y;
                let approach = Point::new(inside.x + dx, inside.y + dy);
                let hall = Point::new(door.x - dx, door.y - dy);
                Some((inside, approach, door, hall))
            })
        })
        .collect();
    for &(inside, approach, ..) in &thresholds {
        reserve.extend([inside, approach]);
    }

    let open: BTreeSet<_> = cells
        .iter()
        .copied()
        .filter(|p| !props.contains_key(p))
        .collect();
    let records = group.records.working.point;
    let from_records = distances(floor, &open, records, &[]);
    let chair = props
        .values()
        .filter(|slot| slot.role == PropRole::Chair && cells.contains(&slot.point))
        .filter_map(|slot| {
            let front = step(slot.point, slot.facing, 1);
            let distance = from_records.get(&front).copied()?;
            (distance <= 4 && floor.edge_between(slot.point, front).is_none())
                .then_some((distance, slot.point))
        })
        .min()
        .map(|(_, point)| at(point, floor.level));
    let chair_front = chair.map(|seat| step(seat.point, props[&seat.point].facing, 1));
    let consultation = MedicalExamConsultation { chair };

    let targets: Vec<_> = group.cot.map_or_else(
        || vec![records],
        |cot| {
            std::iter::once(cot.point)
                .chain(floor.clinical_bed_foot(cot.point))
                .collect()
        },
    );
    let rays: Vec<_> = thresholds
        .iter()
        .flat_map(|&(inside, _, door, hall)| {
            let lateral = [door.y - inside.y, inside.x - door.x].map(i64::from);
            targets.iter().flat_map(move |&target| {
                [-240, 0, 240].into_iter().filter_map(move |offset| {
                    let ray = Sightline::new(hall, lateral.map(|v| v * offset), target);
                    clear(floor, cells, door, hall, target, ray).then_some(ray)
                })
            })
        })
        .collect();
    if rays.is_empty() {
        return (None, consultation);
    }
    let carries = |p: &Point| open.contains(p) && !reserve.contains(p);
    let edges: BTreeSet<_> = open
        .iter()
        .copied()
        .filter(carries)
        .flat_map(|a| {
            adjacent(a)
                .into_iter()
                .filter(move |&b| a < b)
                .map(move |b| [a, b])
        })
        .filter(|&[a, b]| carries(&b) && floor.edge_between(a, b).is_none())
        .collect();
    let mut proposals = Vec::new();
    for first @ [a, b] in edges.iter().copied() {
        let side = if a.x == b.x { 1 } else { 2 };
        let next = [step(a, side, 1), step(b, side, 1)];
        let mut rank = |run: Vec<Edge>| {
            let hits = rays
                .iter()
                .filter(|ray| run.iter().any(|&e| ray.hits(e)))
                .count();
            if hits > 0 {
                proposals.push((Reverse(hits), run.len(), run));
            }
        };
        rank(vec![first]);
        if edges.contains(&next) {
            rank(vec![first, next]);
        }
    }
    proposals.sort_unstable();
    let walk: Vec<_> = thresholds
        .iter()
        .map(|&(start, ..)| (start, distances(floor, &open, start, &[])))
        .collect();
    let best = proposals.into_iter().find_map(|(_, _, run)| {
        (walk
            .iter()
            .all(|(start, before)| distances(floor, &open, *start, &run) == *before)
            && chair_front.is_none_or(|front| {
                distances(floor, &open, records, &run).get(&front) == from_records.get(&front)
            }))
        .then_some(run)
    });
    let screen = best.map(|edges| MedicalExamPrivacy {
        edges: edges
            .into_iter()
            .map(|points| points.map(|p| at(p, floor.level)))
            .collect(),
    });
    (screen, consultation)
}

fn distances(
    floor: &FloorPlan,
    free: &BTreeSet<Point>,
    start: Point,
    screened: &[Edge],
) -> BTreeMap<Point, u32> {
    if !free.contains(&start) {
        return BTreeMap::new();
    }
    let mut walked = BTreeMap::from([(start, 0)]);
    let mut frontier = VecDeque::from([start]);
    while let Some(p) = frontier.pop_front() {
        let distance = walked[&p] + 1;
        for q in adjacent(p) {
            if free.contains(&q)
                && floor.edge_between(p, q).is_none()
                && !screened.contains(&edge(p, q))
                && let Entry::Vacant(v) = walked.entry(q)
            {
                v.insert(distance);
                frontier.push_back(q);
            }
        }
    }
    walked
}

const TILE_MM: i64 = 1000;
const PANEL_HALF_MM: i64 = 483;

fn mm(point: Point) -> [i64; 2] {
    [point.x, point.y].map(|v| i64::from(v) * TILE_MM)
}

#[derive(Clone, Copy)]
struct Sightline {
    origin: [i64; 2],
    delta: [i64; 2],
}

impl Sightline {
    fn new(from: Point, offset: [i64; 2], to: Point) -> Self {
        let [x, y] = mm(from);
        let origin = [x + offset[0], y + offset[1]];
        let to = mm(to);
        Self {
            origin,
            delta: [to[0] - origin[0], to[1] - origin[1]],
        }
    }

    fn hits(self, [a, b]: Edge) -> bool {
        let normal = usize::from(a.x == b.x);
        let tangent = 1 - normal;
        let a = mm(a);
        let b = mm(b);
        let signed = self.delta[normal];
        let denom = signed.abs();
        let fraction = ((a[normal] + b[normal]) / 2 - self.origin[normal]) * signed.signum();
        let offset = (self.origin[tangent] - a[tangent]) * denom + self.delta[tangent] * fraction;
        (0 < fraction && fraction < denom) && offset.abs() < PANEL_HALF_MM * denom
    }
}

fn clear(
    floor: &FloorPlan,
    cells: &BTreeSet<Point>,
    door: Point,
    hall: Point,
    target: Point,
    ray: Sightline,
) -> bool {
    if !floor.cell(hall).is_some_and(FloorCellKind::walkable) {
        return false;
    }
    let pass = |a, b| {
        (b == door || cells.contains(&b))
            && floor
                .edge_between(a, b)
                .is_none_or(|edge| matches!(edge.kind, FloorEdgeKind::Door { .. }))
    };
    let [dx, dy] = ray.delta.map(i64::signum);
    let mut p = hall;
    while p != target {
        let trial_x = Point::new(p.x + dx as i32, p.y);
        let trial_y = Point::new(p.x, p.y + dy as i32);
        let [x, y] = mm(p);
        let hit_x = (x + dx * TILE_MM / 2 - ray.origin[0]).abs() * ray.delta[1].abs();
        let hit_y = (y + dy * TILE_MM / 2 - ray.origin[1]).abs() * ray.delta[0].abs();
        let next = if p.x == target.x || (p.y != target.y && hit_y < hit_x) {
            if !pass(p, trial_y) {
                return false;
            }
            trial_y
        } else if p.y == target.y || hit_x < hit_y {
            if !pass(p, trial_x) {
                return false;
            }
            trial_x
        } else {
            let diagonal = Point::new(trial_x.x, trial_y.y);
            if !(pass(p, trial_x) && pass(trial_x, diagonal)
                || pass(p, trial_y) && pass(trial_y, diagonal))
            {
                return false;
            }
            diagonal
        };
        p = next;
    }
    true
}
