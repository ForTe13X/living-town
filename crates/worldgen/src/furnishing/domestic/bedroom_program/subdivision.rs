//! Partition oversized private suites without moving their existing fixtures.

use super::{DIRECTIONS, Paths, RoomFit, aperture, distance, open, step};
use crate::{
    Point, PropRole, PropSlot,
    storeys::{FloorEdge, FloorEdgeKind},
};
use std::collections::BTreeSet;

use super::{BedroomContactKind, BedroomZoneKind, DomesticBedroomPlan};

const MIN_SUITE_AREA: usize = 40;
const MIN_POCKET_AREA: usize = 9;
const MIN_FLEX_SUITE_AREA: usize = 80;

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum ResidentialSubroomKind {
    Sleeping,
    Dressing,
    Flex,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ResidentialSubroom {
    pub kind: ResidentialSubroomKind,
    /// The same-role structural floor component, excluding doorway edges.
    pub cells: Vec<Point>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ResidentialSuiteDoor {
    pub from: Point,
    pub to: Point,
    /// Unique edge-door state key, on the roomward side of the casing.
    pub anchor: Point,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ResidentialSubdivision {
    pub rooms: Vec<ResidentialSubroom>,
    /// Canonical edge geometry installed in the floor, including the doors.
    pub partitions: Vec<FloorEdge>,
    pub doors: Vec<ResidentialSuiteDoor>,
}

type Boundary = [Point; 2];

#[derive(Default)]
struct Division {
    rooms: Vec<(ResidentialSubroomKind, BTreeSet<Point>)>,
    walls: BTreeSet<Boundary>,
    doors: Vec<ResidentialSuiteDoor>,
}

struct Suite<'a> {
    fit: &'a RoomFit<'a>,
    free: BTreeSet<Point>,
    sleeping: BTreeSet<Point>,
    dressing: BTreeSet<Point>,
    fixtures: Vec<(PropSlot, Point)>,
    protected: BTreeSet<Boundary>,
    sweep_clear: BTreeSet<Point>,
    structure_clear: BTreeSet<Point>,
    paths: Paths,
    must_reach: BTreeSet<Point>,
    other_working: BTreeSet<Point>,
    light: BTreeSet<Point>,
}

pub(super) fn furnish(fit: &RoomFit<'_>, plan: &mut DomesticBedroomPlan) {
    if plan.area < MIN_SUITE_AREA || plan.storage.is_empty() {
        return;
    }
    let Some(suite) = Suite::new(fit, plan) else {
        return;
    };
    let mut division = Division::default();
    let Some(primary) = suite
        .seams(&fit.cells, &suite.sleeping, &division)
        .filter(|seam| suite.dressing.is_subset(&seam.other))
        .filter(|seam| suite.light.is_empty() || !suite.light.is_disjoint(&seam.kept))
        .find_map(|seam| suite.install(seam, &division))
    else {
        return;
    };
    division.add(
        primary,
        ResidentialSubroomKind::Sleeping,
        ResidentialSubroomKind::Dressing,
    );

    if plan.area >= MIN_FLEX_SUITE_AREA {
        suite.fit_flex(&mut division);
    }

    let paths = suite.walk(&division.walls, None);
    let mut updated_routes = Vec::with_capacity(plan.contacts.len());
    for contact in &plan.contacts {
        let Some(route) = paths.route(contact.stand) else {
            return;
        };
        updated_routes.push(route);
    }
    for (contact, route) in plan.contacts.iter_mut().zip(updated_routes) {
        contact.route = route;
    }
    let pad: Vec<_> = plan
        .zones
        .iter()
        .filter(|zone| zone.kind == BedroomZoneKind::Dressing)
        .flat_map(|zone| zone.cells.iter().copied())
        .collect();
    plan.zones = fit.zones(&plan.contacts, &pad, &paths);
    plan.subdivision = Some(division.finish());
}

impl<'a> Suite<'a> {
    fn new(fit: &'a RoomFit<'a>, plan: &DomesticBedroomPlan) -> Option<Self> {
        let free: BTreeSet<_> = fit
            .free
            .iter()
            .copied()
            .filter(|p| plan.storage.iter().all(|s| s.slot.point != *p))
            .collect();
        let sleeping: BTreeSet<_> = plan
            .contacts
            .iter()
            .filter(|c| {
                matches!(
                    c.kind,
                    BedroomContactKind::Bed | BedroomContactKind::Nightstand
                )
            })
            .flat_map(|c| [c.fixture, c.stand])
            .chain(
                fit.room
                    .fixtures
                    .iter()
                    .flat_map(|f| f.footprint.iter().copied()),
            )
            .collect();
        let dressing: BTreeSet<_> = plan
            .storage
            .iter()
            .flat_map(|s| [s.slot.point, s.stand])
            .chain(
                plan.zones
                    .iter()
                    .filter(|z| z.kind == BedroomZoneKind::Dressing)
                    .flat_map(|z| z.cells.iter().copied()),
            )
            .collect();
        if sleeping.is_empty() || !sleeping.is_disjoint(&dressing) {
            return None;
        }
        let fixtures: Vec<_> = fit
            .floor
            .props
            .iter()
            .copied()
            .filter(|slot| fit.cells.contains(&slot.point))
            .map(|slot| (slot, step(slot.point, slot.facing)))
            .collect();
        let live_work = |slot: PropSlot, stand: Point| {
            free.contains(&stand) && fit.floor.edge_between(slot.point, stand).is_none()
        };
        let must_reach = plan
            .contacts
            .iter()
            .map(|c| c.stand)
            .chain(fit.entries.iter().copied())
            .collect();
        let other_working = fixtures
            .iter()
            .filter(|&&(slot, stand)| live_work(slot, stand))
            .map(|&(_, stand)| stand)
            .collect();
        let protected = plan
            .contacts
            .iter()
            .map(|c| boundary(c.fixture, c.stand))
            .chain(
                fixtures
                    .iter()
                    .filter(|&&(slot, stand)| live_work(slot, stand))
                    .map(|&(slot, stand)| boundary(slot.point, stand)),
            )
            .collect();
        let structure_clear = fit
            .cells
            .iter()
            .copied()
            .filter(|&p| !fit.reserved.protects_opening(p) && !fit.entries.contains(&p))
            .collect::<BTreeSet<_>>();
        let sweep_clear = free
            .iter()
            .copied()
            .filter(|&p| {
                structure_clear.contains(&p)
                    && !fit.reserved.protects_body(p)
                    && !fit.preserved.contains(&p)
                    && !dressing.contains(&p)
            })
            .collect();
        let light = fit
            .cells
            .iter()
            .copied()
            .filter(|&p| {
                DIRECTIONS
                    .into_iter()
                    .any(|side| aperture(fit.floor, fit.seed, fit.building, p, side))
            })
            .collect();
        let paths = Paths::with_passage(
            [fit.threshold.inside],
            |p| free.contains(&p),
            |a, b| open(fit.floor, a, b),
        );
        Some(Self {
            fit,
            free,
            sleeping,
            dressing,
            fixtures,
            protected,
            sweep_clear,
            structure_clear,
            paths,
            must_reach,
            other_working,
            light,
        })
    }

    fn seams(
        &self,
        cells: &BTreeSet<Point>,
        retained: &BTreeSet<Point>,
        division: &Division,
    ) -> impl Iterator<Item = Seam> {
        let fits = (0..2).flat_map(|axis| {
            let map = |p: Point| coordinate(p, axis);
            let (min, max) = (
                cells.iter().copied().map(map).min(),
                cells.iter().copied().map(map).max(),
            );
            (min.unwrap_or_default()..max.unwrap_or_default())
                .filter_map(move |line| self.seam(cells, retained, division, axis, line))
        });
        let mut seams: Vec<_> = fits.collect();
        seams.sort_by_key(|seam| {
            (
                seam.kept.len().abs_diff(24),
                seam.other.len().abs_diff(24),
                seam.crossing.len(),
                seam.crossing[0],
            )
        });
        seams.into_iter()
    }

    fn seam(
        &self,
        cells: &BTreeSet<Point>,
        retained: &BTreeSet<Point>,
        division: &Division,
        axis: usize,
        line: i32,
    ) -> Option<Seam> {
        let low = coordinate(*retained.first()?, axis) <= line;
        if !retained
            .iter()
            .all(|&p| (coordinate(p, axis) <= line) == low)
        {
            return None;
        }
        let (kept, other): (BTreeSet<_>, BTreeSet<_>) = cells
            .iter()
            .copied()
            .partition(|&p| (coordinate(p, axis) <= line) == low);
        for pocket in [&kept, &other] {
            if pocket.len() < MIN_POCKET_AREA
                || pocket.intersection(&self.free).take(6).count() < 6
                || self
                    .fit
                    .floor
                    .room_region(*pocket.first()?, |p| pocket.contains(&p))
                    != *pocket
            {
                return None;
            }
        }
        let normal = axis as u8 + 1;
        let crossing: Vec<_> = cells
            .iter()
            .copied()
            .filter(|&p| coordinate(p, axis) == line)
            .filter_map(|p| {
                let q = step(p, normal);
                (cells.contains(&q) && self.fit.floor.edge_between(p, q).is_none())
                    .then_some(boundary(p, q))
            })
            .collect();
        if crossing.len() < 4
            || !crossing.windows(2).all(|w| distance(w[0][0], w[1][0]) == 1)
            || crossing.iter().any(|pair| {
                self.protected.contains(pair)
                    || pair.iter().any(|p| {
                        !self.structure_clear.contains(p)
                            || division.doors.iter().any(|d| [d.from, d.to].contains(p))
                            || !self.tolerates_wall(*p, normal)
                    })
            })
        {
            return None;
        }
        Some(Seam {
            kept,
            other,
            crossing,
        })
    }

    fn tolerates_wall(&self, point: Point, normal: u8) -> bool {
        if self.free.contains(&point) {
            return true;
        }
        if self.sleeping.contains(&point) || self.dressing.contains(&point) {
            return false;
        }
        self.fixtures
            .iter()
            .find(|(slot, _)| slot.point == point)
            .is_some_and(|(slot, _)| {
                // The generic chairs and lamps are inside both tile side planes.
                // A table or shelf has a wider face, so only its depth is eligible.
                matches!(slot.role, PropRole::Chair | PropRole::Lamp)
                    || matches!(slot.role, PropRole::Table | PropRole::Shelf)
                        && slot.facing % 2 == normal % 2
            })
    }

    fn install(&self, seam: Seam, division: &Division) -> Option<Installed> {
        let walls = division
            .walls
            .iter()
            .copied()
            .chain(seam.crossing.iter().copied())
            .collect::<BTreeSet<_>>();
        let middle = seam.crossing.len() / 2;
        let mut doors = seam
            .crossing
            .iter()
            .copied()
            .enumerate()
            .skip(1)
            .take(seam.crossing.len() - 2)
            .filter_map(|(i, [a, b])| {
                let ahead = Point::new(2 * b.x - a.x, 2 * b.y - a.y);
                let behind = Point::new(2 * a.x - b.x, 2 * a.y - b.y);
                ([a, b, ahead, behind]
                    .iter()
                    .all(|p| self.sweep_clear.contains(p))
                    && self.fit.floor.edge_between(a, behind).is_none()
                    && self.fit.floor.edge_between(b, ahead).is_none()
                    && !division.walls.contains(&boundary(a, behind))
                    && !division.walls.contains(&boundary(b, ahead)))
                .then_some((i.abs_diff(middle), [a, b]))
            })
            .collect::<Vec<_>>();
        doors.sort_unstable();
        for (_, pair @ [a, b]) in doors {
            let paths = self.walk(&walls, Some(pair));
            if !self.accepts(&paths) {
                continue;
            }
            // A private leaf cannot become a new gate on an existing through-route.
            let closed = self.walk(&walls, None);
            if self
                .fit
                .entries
                .iter()
                .any(|point| self.paths.0.contains_key(point) && !closed.0.contains_key(point))
            {
                continue;
            }
            let (from, to) = if paths.0.get(&a)?.0 < paths.0.get(&b)?.0 {
                (a, b)
            } else {
                (b, a)
            };
            let mut walls = walls;
            walls.remove(&pair);
            return Some(Installed {
                seam,
                walls,
                door: ResidentialSuiteDoor {
                    from,
                    to,
                    anchor: to,
                },
            });
        }
        None
    }

    fn accepts(&self, paths: &Paths) -> bool {
        paths.0.len() == self.paths.0.len()
            && self
                .must_reach
                .iter()
                .all(|p| paths.0.get(p).map(|v| v.0) == self.paths.0.get(p).map(|v| v.0))
            && self.other_working.iter().all(|p| {
                let before = self.paths.0.get(p).map(|v| v.0);
                let after = paths.0.get(p).map(|v| v.0);
                before.zip(after).is_some_and(|(a, b)| b <= a + 4) || before == after
            })
    }

    fn walk(&self, walls: &BTreeSet<Boundary>, door: Option<Boundary>) -> Paths {
        Paths::with_passage(
            [self.fit.threshold.inside],
            |p| self.free.contains(&p),
            |a, b| {
                let pair = boundary(a, b);
                open(self.fit.floor, a, b) && (!walls.contains(&pair) || door == Some(pair))
            },
        )
    }

    fn fit_flex(&self, division: &mut Division) {
        for index in 0..division.rooms.len() {
            let (kind, cells) = &division.rooms[index];
            let retained = if *kind == ResidentialSubroomKind::Sleeping {
                &self.sleeping
            } else {
                &self.dressing
            };
            let cut = self
                .seams(cells, retained, division)
                .filter(|seam| self.flex_furniture(&seam.other))
                .filter(|seam| {
                    *kind != ResidentialSubroomKind::Sleeping
                        || self.light.is_empty()
                        || !self.light.is_disjoint(&seam.kept)
                })
                .find_map(|seam| self.install(seam, division));
            if let Some(cut) = cut {
                let kind = *kind;
                division.rooms.remove(index);
                division.add(cut, kind, ResidentialSubroomKind::Flex);
                return;
            }
        }
    }

    fn flex_furniture(&self, cells: &BTreeSet<Point>) -> bool {
        !cells.is_disjoint(&self.light)
            && !cells.contains(&self.fit.threshold.inside)
            && self
                .fixtures
                .iter()
                .filter(|(slot, stand)| {
                    slot.role == PropRole::Table
                        && cells.contains(&slot.point)
                        && cells.contains(stand)
                        && self.other_working.contains(stand)
                })
                .any(|(table, _)| {
                    self.fixtures.iter().any(|(seat, stand)| {
                        seat.role == PropRole::Chair
                            && cells.contains(&seat.point)
                            && cells.contains(stand)
                            && self.other_working.contains(stand)
                            && distance(table.point, seat.point) <= 3
                    })
                })
    }
}

struct Seam {
    kept: BTreeSet<Point>,
    other: BTreeSet<Point>,
    crossing: Vec<Boundary>,
}

struct Installed {
    seam: Seam,
    walls: BTreeSet<Boundary>,
    door: ResidentialSuiteDoor,
}

impl Division {
    fn add(&mut self, cut: Installed, kept: ResidentialSubroomKind, other: ResidentialSubroomKind) {
        self.rooms
            .extend([(kept, cut.seam.kept), (other, cut.seam.other)]);
        self.walls = cut.walls;
        self.doors.push(cut.door);
    }

    fn finish(self) -> ResidentialSubdivision {
        let mut partitions: Vec<_> = self
            .walls
            .into_iter()
            .map(|[a, b]| FloorEdge::new(a, b, FloorEdgeKind::Wall))
            .chain(self.doors.iter().map(|door| {
                FloorEdge::new(
                    door.from,
                    door.to,
                    FloorEdgeKind::Door {
                        anchor: door.anchor,
                    },
                )
            }))
            .collect();
        partitions.sort_unstable();
        let mut rooms: Vec<_> = self
            .rooms
            .into_iter()
            .map(|(kind, cells)| ResidentialSubroom {
                kind,
                cells: cells.into_iter().collect(),
            })
            .collect();
        rooms.sort_by_key(|room| room.kind);
        ResidentialSubdivision {
            rooms,
            partitions,
            doors: self.doors,
        }
    }
}

fn boundary(a: Point, b: Point) -> Boundary {
    [a.min(b), a.max(b)]
}

fn coordinate(p: Point, axis: usize) -> i32 {
    [p.x, p.y][axis]
}
