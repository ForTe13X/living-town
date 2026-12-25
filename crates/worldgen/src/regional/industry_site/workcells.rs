//! Admit a solid transfer stand only where it preserves the factory's working route graph.
use super::{FactoryMachine, IndustrialSite};
use crate::{
    IndustryKind, Point, PropRole, RoomKind,
    storeys::{FloorCellKind, FloorPlan},
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

const DIR: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];
const UNREACHED: u16 = u16::MAX;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum FactorySupportKind {
    Intake,
    Discharge,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct FactorySupport {
    pub point: Point,
    pub contact: Point,
    pub facing: u8,
    pub kind: FactorySupportKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FactoryWorkcell {
    pub machine: FactoryMachine,
    /// A tight bay can use the signed machine markings with its floor clear.
    pub supports: [Option<FactorySupport>; 2],
}

/// Fittings use the hall's small local coordinates. Remain cheap to copy with the site.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct SupportCell {
    x: i8,
    row: i8,
    pub(super) facing: u8,
}

fn role(i: usize) -> FactorySupportKind {
    [FactorySupportKind::Intake, FactorySupportKind::Discharge][i]
}

fn across(point: Point, d: u8) -> Point {
    let [dx, dy] = DIR[usize::from(d)];
    Point::new(point.x + dx, point.y + dy)
}

fn both_axes(machine: FactoryMachine, x: i32, y: i32) -> Point {
    let [dx, dy] = machine.forward;
    Point::new(
        machine.anchor.x + x * dy + y * dx,
        machine.anchor.y - x * dx + y * dy,
    )
}

impl IndustrialSite {
    pub(in crate::regional) fn machine_shop_shelf_contacts(self) -> Option<[Point; 2]> {
        let floor = self.floor(0);
        let shelves = match self.kind {
            IndustryKind::Warehouse => [self.frontage(-10, 4), self.frontage(7, 6)],
            IndustryKind::Fabrication => [self.frontage(-11, 3), self.machine_shop_dispatch()],
        };
        let grid = FactoryWalk::new(&floor);
        let drive = grid.walk(*grid.free.get(&self.loading_door)?, &[]);
        let staff = grid.walk(*grid.free.get(&self.id)?, &[]);
        let connected = |point| {
            grid.free
                .get(&point)
                .is_some_and(|&i| drive[i] != UNREACHED && staff[i] != UNREACHED)
        };
        for point in shelves {
            let shelf = floor
                .props
                .iter()
                .find(|slot| slot.point == point && slot.role == PropRole::Shelf)?;
            if !connected(across(point, shelf.facing)) {
                return None;
            }
        }
        self.machines()
            .all(|machine| connected(machine.operator))
            .then_some(shelves)
    }

    fn support(self, cell: SupportCell, kind: FactorySupportKind) -> FactorySupport {
        let point = self.world(i32::from(cell.x), self.front + i32::from(cell.row));
        FactorySupport {
            point,
            contact: across(point, cell.facing),
            facing: cell.facing,
            kind,
        }
    }

    pub fn workcells(self) -> impl Iterator<Item = FactoryWorkcell> {
        self.workcell_supports
            .into_iter()
            .flat_map(move |supports| {
                self.machines()
                    .zip(supports)
                    .map(move |(machine, pair)| FactoryWorkcell {
                        machine,
                        supports: std::array::from_fn(|i| {
                            pair[i].map(|cell| self.support(cell, role(i)))
                        }),
                    })
            })
    }

    pub fn workcell_support_at(self, point: Point) -> Option<FactorySupport> {
        let (x, y) = self.local(point);
        let (kind, cell) = self.local_support(x, y)?;
        Some(self.support(cell, kind))
    }

    pub(super) fn local_support(self, x: i32, y: i32) -> Option<(FactorySupportKind, SupportCell)> {
        self.workcell_supports?.into_iter().find_map(|pair| {
            pair.into_iter().enumerate().find_map(|(i, cell)| {
                cell.filter(|cell| i32::from(cell.x) == x && i32::from(cell.row) + self.front == y)
                    .map(|cell| (role(i), cell))
            })
        })
    }

    pub(in crate::regional) fn fit_workcells(&mut self) {
        let Some(sector) = self.factory else { return };
        let machines = self.machine_specs(sector);
        let grade = self.floor(0);
        let grid = FactoryWalk::new(&grade);
        let roots = [
            self.id,
            self.loading_door,
            self.stockroom_door,
            machines[0].operator,
            machines[1].operator,
            machines[2].operator,
        ];
        let mut protected = BTreeSet::from(roots);
        let stair = self
            .mill_gallery()
            .map_or_else(|| self.stair(), |gallery| gallery.stairs()[0]);
        protected.insert(stair.lower.point);
        protected.extend(stair.treads);
        for machine in machines {
            protected.insert(both_axes(machine, 0, -2));
        }
        for slot in &grade.props {
            protected.insert(across(slot.point, slot.facing));
            if slot.role == PropRole::Shelf {
                protected.extend(
                    (0..4)
                        .map(|d| across(slot.point, d))
                        .filter(|&p| grade.cell(p) == grade.cell(slot.point)),
                );
            }
        }
        let roots: Vec<_> = roots
            .iter()
            .filter_map(|p| grid.free.get(p).copied())
            .collect();
        let archive: Vec<_> = roots.iter().map(|&index| grid.walk(index, &[])).collect();
        let required: Vec<_> = protected
            .iter()
            .filter_map(|p| grid.free.get(p).copied())
            .collect();
        let mut blocked = Vec::new();
        let mut stands = BTreeSet::new();
        let mut fit = [[None; 2]; 3];
        let available = |p| {
            grid.free
                .get(&p)
                .copied()
                .filter(|&index| archive.iter().any(|dist| dist[index] != UNREACHED))
        };

        for (index, machine) in machines.into_iter().enumerate() {
            let intake = candidates(machine, role(0), &grade, &protected, available);
            let discharge = candidates(machine, role(1), &grade, &protected, available);
            let legal = |candidate: &Candidate| {
                !blocked.contains(&candidate.index)
                    && !stands.contains(&candidate.support.point)
                    && !stands.contains(&candidate.support.contact)
                    && !blocked.contains(&grid.free[&candidate.support.contact])
            };
            let mut alternatives: Vec<_> = intake
                .iter()
                .filter(|a| legal(a))
                .flat_map(|a| {
                    discharge
                        .iter()
                        .filter(|b| legal(b))
                        .filter(move |b| {
                            let (a, b) = (a.support, b.support);
                            a.point != b.point
                                && a.point != b.contact
                                && a.contact != b.point
                                && a.contact != b.contact
                        })
                        .map(move |b| (a.rank + b.rank, a, b))
                })
                .collect();
            alternatives.sort_unstable_by_key(|(rank, a, b)| (*rank, a.support, b.support));
            // A different stance on the same blocked squares cannot repair a failed route.
            let mut rejected = BTreeSet::new();
            for (_, a, b) in alternatives {
                let pair = [a.index.min(b.index), a.index.max(b.index)];
                if rejected.contains(&pair) {
                    continue;
                }
                blocked.extend(pair);
                if grid.preserves(&blocked, &roots, &archive, &required) {
                    fit[index] = [Some(a.support), Some(b.support)];
                    stands.extend([a.support.contact, b.support.contact]);
                    break;
                }
                blocked.truncate(blocked.len() - 2);
                rejected.insert(pair);
            }
        }
        self.workcell_supports = Some(fit.map(|pair| {
            pair.map(|support| {
                support.and_then(|s| {
                    let (x, y) = self.local(s.point);
                    Some(SupportCell {
                        x: i8::try_from(x).ok()?,
                        row: i8::try_from(y - self.front).ok()?,
                        facing: s.facing,
                    })
                })
            })
        }));
    }
}

struct Candidate {
    support: FactorySupport,
    rank: i32,
    index: usize,
}

fn candidates(
    machine: FactoryMachine,
    kind: FactorySupportKind,
    grade: &FloorPlan,
    protected: &BTreeSet<Point>,
    available: impl Fn(Point) -> Option<usize>,
) -> Vec<Candidate> {
    let mut result = Vec::new();
    let lateral = machine.width / 2 + 1;
    for y in 0..machine.depth {
        for side in [-1, 1] {
            let x = side * lateral;
            let point = both_axes(machine, x, y);
            if protected.contains(&point)
                || !matches!(
                    grade.cell(point),
                    Some(FloorCellKind::Room(RoomKind::Workshop | RoomKind::Kitchen))
                )
            {
                continue;
            }
            let Some(index) = available(point) else {
                continue;
            };
            for facing in 0..4 {
                let contact = across(point, facing);
                if available(contact).is_none()
                    || protected.contains(&contact)
                    || grade.edge_between(point, contact).is_some()
                {
                    continue;
                }
                let depth_penalty = match kind {
                    FactorySupportKind::Intake => y,
                    FactorySupportKind::Discharge => machine.depth - 1 - y,
                };
                let exterior_penalty = i32::from(contact == both_axes(machine, x + side, y));
                result.push(Candidate {
                    support: FactorySupport {
                        point,
                        contact,
                        facing,
                        kind,
                    },
                    rank: depth_penalty * 4 + exterior_penalty,
                    index,
                });
            }
        }
    }
    result
}

pub(super) struct FactoryWalk {
    free: BTreeMap<Point, usize>,
    neighbors: Vec<[Option<usize>; 4]>,
}

impl FactoryWalk {
    pub(super) fn new(floor: &FloorPlan) -> Self {
        let occupied: BTreeSet<_> = floor.props.iter().map(|slot| slot.point).collect();
        let free: BTreeMap<_, _> = floor
            .cells
            .iter()
            .filter(|c| c.kind.walkable() && !occupied.contains(&c.point))
            .map(|cell| cell.point)
            .enumerate()
            .map(|(i, p)| (p, i))
            .collect();
        let mut neighbors = vec![[None; 4]; free.len()];
        for (&p, &i) in &free {
            neighbors[i] = std::array::from_fn(|d| {
                let next = across(p, d as u8);
                if floor.edge_between(p, next).is_some() {
                    return None;
                }
                free.get(&next).copied()
            });
        }
        Self { free, neighbors }
    }

    pub(super) fn distances_from(&self, origin: Point) -> Option<Vec<u16>> {
        Some(self.walk(*self.free.get(&origin)?, &[]))
    }

    pub(super) fn distance_to(&self, paths: &[u16], to: Point) -> Option<u16> {
        let depth = paths[*self.free.get(&to)?];
        (depth != UNREACHED).then_some(depth)
    }

    pub(super) fn keeps_access(
        &self,
        blocked: &[Point],
        roots: &[Point],
        targets: &[Point],
    ) -> bool {
        let indices = |points: &[Point]| {
            points
                .iter()
                .map(|p| self.free.get(p).copied())
                .collect::<Option<Vec<_>>>()
        };
        let (Some(blocked), Some(roots), Some(required)) =
            (indices(blocked), indices(roots), indices(targets))
        else {
            return false;
        };
        let archived: Vec<_> = roots.iter().map(|&root| self.walk(root, &[])).collect();
        self.preserves(&blocked, &roots, &archived, &required)
    }

    fn walk(&self, root: usize, blocked: &[usize]) -> Vec<u16> {
        let mut dist = vec![UNREACHED; self.neighbors.len()];
        dist[root] = 0;
        let mut pending = VecDeque::from([root]);
        while let Some(at) = pending.pop_front() {
            let depth = dist[at] + 1;
            for &next in self.neighbors[at].iter().flatten() {
                if dist[next] == UNREACHED && !blocked.contains(&next) {
                    dist[next] = depth;
                    pending.push_back(next);
                }
            }
        }
        dist
    }

    fn preserves(
        &self,
        blocked: &[usize],
        roots: &[usize],
        archive: &[Vec<u16>],
        required: &[usize],
    ) -> bool {
        roots.iter().zip(archive).all(|(&root, before)| {
            let after = self.walk(root, blocked);
            required.iter().all(|&p| before[p] == after[p])
                && before
                    .iter()
                    .zip(&after)
                    .enumerate()
                    .all(|(i, (&old, &new))| {
                        old == UNREACHED || new != UNREACHED || blocked.contains(&i)
                    })
        })
    }
}
