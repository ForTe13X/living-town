//! Fit a linen workroom inside an existing signed hotel service room.
use super::{HallHotelProgram, HallHotelSite, HallHotelSpace, add, p};
use crate::{
    BuildingPlan, Point, PropRole, PropSlot, RoomKind, sample,
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan, StoreyPosition},
};
use std::collections::{BTreeSet, VecDeque};

const SIDES: [Point; 4] = [p(0, -1), p(1, 0), p(0, 1), p(-1, 0)];
const FIT: u64 = 0xf7ea_5a40_8f13_003a;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LaundryFixtureKind {
    SoiledCart,
    Washer,
    Dryer,
    FoldTable,
}

impl LaundryFixtureKind {
    const fn role(self) -> PropRole {
        match self {
            Self::SoiledCart => PropRole::Shelf,
            Self::Washer | Self::Dryer => PropRole::Counter,
            Self::FoldTable => PropRole::Table,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LaundryFixture {
    pub kind: LaundryFixtureKind,
    pub at: StoreyPosition,
    pub approach: StoreyPosition,
    /// Clockwise quarter-turns from north for the fixture's working side.
    pub facing: u8,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LaundryPlan {
    pub site: Point,
    pub entry: StoreyPosition,
    pub hall: StoreyPosition,
    pub fixtures: Vec<LaundryFixture>,
    room: BTreeSet<Point>,
}

impl LaundryPlan {
    pub fn fixture(&self, kind: LaundryFixtureKind) -> Option<&LaundryFixture> {
        self.fixtures.iter().find(|fixture| fixture.kind == kind)
    }

    pub fn fixture_at(&self, at: StoreyPosition) -> Option<&LaundryFixture> {
        self.fixtures.iter().find(|fixture| fixture.at == at)
    }

    pub fn contains(&self, at: StoreyPosition) -> bool {
        at.level == self.entry.level && self.room.contains(&at.point)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Bay {
    at: Point,
    approach: Point,
    facing: u8,
}

pub(super) fn fit(
    site: &HallHotelSite,
    seed: u64,
    building: &mut BuildingPlan,
) -> Option<LaundryPlan> {
    let level = match site.program {
        HallHotelProgram::Compact32 => 0,
        HallHotelProgram::Dining34 => 1,
    };
    let storeys = building.resolved_storeys.as_mut()?;
    let floor = storeys
        .floors
        .iter_mut()
        .find(|floor| floor.level == level)?;
    let plate = site.plate(seed, level);
    let room: BTreeSet<_> = floor
        .cells
        .iter()
        .filter(|cell| {
            cell.kind == FloorCellKind::Room(RoomKind::Service)
                && plate.role(site.local(cell.point)) == Some(HallHotelSpace::Laundry)
        })
        .map(|cell| cell.point)
        .collect();
    let doors: Vec<_> = floor
        .edges
        .iter()
        .filter_map(|edge| {
            let FloorEdgeKind::Door { anchor } = edge.kind else {
                return None;
            };
            let other = if anchor == edge.a { edge.b } else { edge.a };
            (room.contains(&anchor)
                && floor.cell(other) == Some(FloorCellKind::Room(RoomKind::Circulation)))
            .then_some((anchor, other))
        })
        .collect();
    let &(entry, hall) = doors.first()?;
    let initial: Vec<_> = floor
        .props
        .iter()
        .filter(|slot| slot.role == PropRole::Counter && room.contains(&slot.point))
        .copied()
        .collect();
    if initial.is_empty() {
        return None;
    }
    let blocked: BTreeSet<_> = floor
        .props
        .iter()
        .filter(|slot| room.contains(&slot.point) && !initial.contains(slot))
        .map(|slot| slot.point)
        .collect();
    let protected: BTreeSet<_> = doors
        .iter()
        .map(|&(door, _)| door)
        .chain(storeys.stairs.iter().flat_map(|flight| {
            [flight.lower, flight.upper]
                .into_iter()
                .filter(move |position| position.level == level)
                .map(|position| position.point)
        }))
        .collect();
    let bays = bays(floor, &room, &blocked, &protected);
    let available: BTreeSet<_> = room.difference(&blocked).copied().collect();
    let fixtures = layout(floor, &available, &bays, &initial, entry, seed)?;
    let position = |point| StoreyPosition { point, level };
    let plan = LaundryPlan {
        site: site.entrance,
        entry: position(entry),
        hall: position(hall),
        fixtures: fixtures
            .into_iter()
            .map(|(kind, bay)| LaundryFixture {
                kind,
                at: position(bay.at),
                approach: position(bay.approach),
                facing: bay.facing,
            })
            .collect(),
        room,
    };
    floor.props.retain(|slot| !initial.contains(slot));
    floor
        .props
        .extend(plan.fixtures.iter().map(|fixture| PropSlot {
            point: fixture.at.point,
            role: fixture.kind.role(),
            facing: fixture.facing,
        }));
    floor.props.sort_unstable_by_key(|slot| slot.point);
    if level == 0 {
        building.props.clone_from(&floor.props);
    }
    Some(plan)
}

fn bays(
    floor: &FloorPlan,
    room: &BTreeSet<Point>,
    blocked: &BTreeSet<Point>,
    protected: &BTreeSet<Point>,
) -> Vec<Bay> {
    room.iter()
        .copied()
        .filter(|at| !blocked.contains(at) && !protected.contains(at))
        .flat_map(|at| {
            SIDES.iter().enumerate().filter_map(move |(facing, &side)| {
                let approach = add(at, side, 1);
                let behind = add(at, side, -1);
                (room.contains(&approach)
                    && !blocked.contains(&approach)
                    && !protected.contains(&approach)
                    && floor.edge_between(at, approach).is_none()
                    && floor
                        .edge_between(at, behind)
                        .is_some_and(|edge| edge.kind == FloorEdgeKind::Wall))
                .then_some(Bay {
                    at,
                    approach,
                    facing: facing as u8,
                })
            })
        })
        .collect()
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

fn layout(
    floor: &FloorPlan,
    available: &BTreeSet<Point>,
    bays: &[Bay],
    original: &[PropSlot],
    entry: Point,
    seed: u64,
) -> Option<[(LaundryFixtureKind, Bay); 4]> {
    use LaundryFixtureKind::*;
    let mut washer_bays = bays.to_vec();
    washer_bays.sort_unstable_by_key(|bay| {
        let nearest = original
            .iter()
            .map(|slot| (slot.facing != bay.facing, distance(slot.point, bay.at)))
            .min()
            .expect("existing laundry fixtures establish a utility wall");
        (
            nearest,
            sample(seed, FIT, bay.at.x, bay.at.y),
            bay.at,
            bay.facing,
        )
    });
    for washer in washer_bays {
        let across = SIDES[(usize::from(washer.facing) + 1) % 4];
        let dryer_at = add(washer.at, across, 1);
        let Some(&dryer) = bays.iter().find(|bay| {
            bay.at == dryer_at
                && bay.facing == washer.facing
                && floor.edge_between(washer.at, bay.at).is_none()
        }) else {
            continue;
        };
        let machines = [washer, dryer];
        let fitting = |settled: &[Bay], near: Point| {
            bays.iter()
                .copied()
                .filter(|candidate| settled.iter().all(|bay| separate(*candidate, *bay)))
                .filter(|candidate| {
                    stays_connected(
                        floor,
                        available,
                        entry,
                        settled.iter().copied().chain([*candidate]),
                    )
                })
                .min_by_key(|candidate| {
                    (
                        distance(near, candidate.approach),
                        sample(seed, FIT ^ 1, candidate.at.x, candidate.at.y),
                        candidate.at,
                        candidate.facing,
                    )
                })
        };
        let Some(cart) = fitting(&machines, entry) else {
            continue;
        };
        if let Some(table) = fitting(&[washer, dryer, cart], dryer.approach) {
            return Some([
                (SoiledCart, cart),
                (Washer, washer),
                (Dryer, dryer),
                (FoldTable, table),
            ]);
        }
    }
    None
}

fn separate(a: Bay, b: Bay) -> bool {
    a.at != b.at && a.at != b.approach && a.approach != b.at && a.approach != b.approach
}

fn stays_connected(
    floor: &FloorPlan,
    available: &BTreeSet<Point>,
    entry: Point,
    placed: impl Iterator<Item = Bay>,
) -> bool {
    let occupied: BTreeSet<_> = placed.map(|bay| bay.at).collect();
    let mut seen = BTreeSet::from([entry]);
    let mut queue = VecDeque::from([entry]);
    while let Some(at) = queue.pop_front() {
        for side in SIDES {
            let to = add(at, side, 1);
            if available.contains(&to)
                && !occupied.contains(&to)
                && floor.edge_between(at, to).is_none()
                && seen.insert(to)
            {
                queue.push_back(to);
            }
        }
    }
    seen.len() + occupied.len() == available.len()
}

#[cfg(all(test, feature = "legacy-worldgen"))]
mod tests {
    use super::*;
    use crate::regional::{
        HOTEL_LAUNDRY_REGION_GENERATOR_VERSION, POSTAL_DRESSING_REGION_GENERATOR_VERSION,
        RegionalWorld,
    };

    #[test]
    fn ordinary_hotels_fit_washer_and_dryer_without_reassigning_existing_geometry() {
        for seed in [42, 731] {
            let region =
                RegionalWorld::with_version(seed, HOTEL_LAUNDRY_REGION_GENERATOR_VERSION).unwrap();
            for (program, level) in [
                (HallHotelProgram::Compact32, 0),
                (HallHotelProgram::Dining34, 1),
            ] {
                let hotel = region.first_hall_hotel(program).unwrap();
                let laundry = hotel.laundry().unwrap();
                let current = hotel.plan();
                let archived = hotel
                    .site
                    .plan_with_version(seed, POSTAL_DRESSING_REGION_GENERATOR_VERSION);
                assert_eq!(laundry.site, current.id);
                assert_eq!(laundry.entry.level, level);
                assert_eq!(laundry.hall.level, level);
                assert_eq!(current.dwellings, archived.dwellings);
                let archive_floors = archived.resolved_storeys.as_ref().unwrap();
                let current_floors = current.resolved_storeys.as_ref().unwrap();
                assert_eq!(current_floors.stairs, archive_floors.stairs);
                for (old, new) in archive_floors.floors.iter().zip(&current_floors.floors) {
                    assert_eq!(old.cells, new.cells);
                    assert_eq!(old.edges, new.edges);
                    if old.level == level {
                        assert!(old.props.iter().any(|slot| {
                            laundry.room.contains(&slot.point) && slot.role == PropRole::Counter
                        }));
                        let outside = |floor: &FloorPlan| {
                            floor
                                .props
                                .iter()
                                .filter(|slot| !laundry.room.contains(&slot.point))
                                .copied()
                                .collect::<Vec<_>>()
                        };
                        assert_eq!(outside(old), outside(new));
                    } else {
                        assert_eq!(old.props, new.props);
                    }
                }
                let updated_floor = current_floors.floor(level).unwrap();
                assert_eq!(current.props, current_floors.floor(0).unwrap().props);
                assert_eq!(
                    updated_floor
                        .edge_between(laundry.entry.point, laundry.hall.point)
                        .map(|edge| edge.kind),
                    Some(FloorEdgeKind::Door {
                        anchor: laundry.entry.point
                    })
                );
                let mut sites = BTreeSet::new();
                let mut contacts = BTreeSet::new();
                for fixture in &laundry.fixtures {
                    assert!(sites.insert(fixture.at.point));
                    assert!(contacts.insert(fixture.approach.point));
                    assert!(laundry.contains(fixture.at));
                    assert!(laundry.contains(fixture.approach));
                    assert_eq!(laundry.fixture_at(fixture.at), Some(fixture));
                    assert_eq!(
                        add(fixture.at.point, SIDES[usize::from(fixture.facing)], 1),
                        fixture.approach.point
                    );
                    assert!(updated_floor.props.contains(&PropSlot {
                        point: fixture.at.point,
                        role: fixture.kind.role(),
                        facing: fixture.facing,
                    }));
                }
                assert_eq!(sites.len(), 4);
                assert!(sites.is_disjoint(&contacts));
                let washer = laundry.fixture(LaundryFixtureKind::Washer).unwrap();
                let dryer = laundry.fixture(LaundryFixtureKind::Dryer).unwrap();
                assert_eq!(washer.facing, dryer.facing);
                assert_eq!(distance(washer.at.point, dryer.at.point), 1);
                assert!(stays_connected(
                    updated_floor,
                    &laundry.room,
                    laundry.entry.point,
                    laundry.fixtures.iter().map(|fixture| Bay {
                        at: fixture.at.point,
                        approach: fixture.approach.point,
                        facing: fixture.facing,
                    }),
                ));
            }
        }
    }
}
