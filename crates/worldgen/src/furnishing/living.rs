//! Private living-room plans grounded in the finished dwelling and its working fixtures.
mod composition;
mod decor;

use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub use composition::{LivingComposition, LivingCompositionKind};

use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    design::DesignSchool,
    regional::{
        DOMESTIC_LIVING_PROGRAM_REGION_GENERATOR_VERSION as SINCE,
        LIVING_COMPOSITION_REGION_GENERATOR_VERSION as COMPOSITIONS_SINCE, RegionalWorld,
    },
    sample,
    storeys::{FloorCellKind as Cell, FloorEdgeKind as Edge, FloorPlan, StoreyPosition},
};

use super::{
    activity::{ActivityGroup, ActivityKind, ActivityRole, activity_groups},
    dressing::room_dressings,
    houseplants::{PlantMount, houseplants},
    kitchen::room::Reservations,
    seating::{SeatingGroup, seating_groups},
};

const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum LivingSize {
    Compact,
    Standard,
    Generous,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum LivingLayout {
    Reading,
    Conversation,
    Media,
    Dining,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum LivingFinishTier {
    Serviceable,
    Refined,
    Premium,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum LivingZoneKind {
    Entry,
    Circulation,
    Reading,
    Conversation,
    Media,
    Dining,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LivingZone {
    pub kind: LivingZoneKind,
    pub cells: Vec<Point>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LivingContact {
    pub fixture: PropSlot,
    pub stand: Point,
    /// The inside threshold through to the usable contact, inclusive.
    pub route: Vec<Point>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum LivingDecorKind {
    Landscape,
    Botanical,
    Ledge,
    Ceramics,
    ReadingSet,
    Bonsai,
    Composition(LivingComposition),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LivingDecorMount {
    Wall {
        inside: Point,
        wall: Point,
        /// Direction from the wall into the room.
        facing: u8,
        height_mm: u16,
    },
    Surface {
        support: PropSlot,
        /// Signed lateral and forward offsets in the cabinet's frame.
        offset_mm: [i16; 2],
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LivingDecor {
    pub kind: LivingDecorKind,
    pub mount: LivingDecorMount,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LivingRoomPlan {
    /// The dwelling's own entrance, even when this room is upstairs.
    pub entrance: StoreyPosition,
    /// First usable tile in the living room and its signed predecessor.
    pub threshold: Point,
    pub threshold_from: Point,
    pub anchor: Point,
    pub size: LivingSize,
    pub layout: LivingLayout,
    pub tier: LivingFinishTier,
    pub area: usize,
    pub clear_area: usize,
    pub zones: Vec<LivingZone>,
    pub contacts: Vec<LivingContact>,
    pub decorations: Vec<LivingDecor>,
}

impl RegionalWorld {
    pub fn domestic_living(
        &self,
        building: &BuildingPlan,
        floor: &FloorPlan,
    ) -> Vec<LivingRoomPlan> {
        fit_in_school(self.seed(), self.version(), building, floor, || {
            self.design_school_at(building.id)
        })
    }
}

/// Fit a standalone floor using the address's default design tradition.
/// Regional callers can use [`RegionalWorld::domestic_living`] for district design.
pub fn fit(
    seed: u64,
    version: u32,
    building: &BuildingPlan,
    floor: &FloorPlan,
) -> Vec<LivingRoomPlan> {
    fit_in_school(seed, version, building, floor, || {
        DesignSchool::at(seed, building.id)
    })
}

fn fit_in_school(
    seed: u64,
    version: u32,
    building: &BuildingPlan,
    floor: &FloorPlan,
    school: impl FnOnce() -> DesignSchool,
) -> Vec<LivingRoomPlan> {
    let mut plans = Vec::new();
    if version < SINCE || !super::houseplants::domestic(building, floor) {
        return plans;
    }
    let Some(storeys) = building.resolved_storeys.as_deref() else {
        return plans;
    };
    let seats = seating_groups(seed, version, building, floor);
    if seats.is_empty() {
        return plans;
    }
    let mut reserved = Reservations::new(building, storeys, floor);
    reserved.occupied.extend(
        building
            .domestic_rooms(floor.level)
            .iter()
            .flat_map(|room| &room.fixtures)
            .flat_map(|fixture| fixture.footprint.iter().copied()),
    );
    let plants = houseplants(seed, version, building, floor);
    reserved.occupied.extend(
        plants
            .iter()
            .filter(|p| p.mount == PlantMount::Floor)
            .map(|p| p.anchor),
    );
    let marks = room_dressings(seed, version, building, floor);
    let activities: Vec<_> = activity_groups(building, floor.level).collect();
    let view = RoomFit {
        seed,
        building,
        floor,
        reserved: &reserved,
        composition_school: (version >= COMPOSITIONS_SINCE).then(school),
    };

    for unit in &building.dwellings {
        let upper_house = building.kind == BuildingKind::House
            && building.dwellings.len() == 1
            && floor.level > unit.entrance.level;
        let mut private: BTreeSet<_> = if upper_house {
            floor
                .cells
                .iter()
                .filter(|cell| matches!(cell.kind, Cell::Room(_)))
                .map(|cell| cell.point)
                .collect()
        } else if unit.entrance.level == floor.level {
            unit.cells.iter().copied().collect()
        } else {
            continue;
        };
        let starts: Vec<_> = if upper_house {
            let reachable = storeys.reachable_cells(unit.entrance, |_| true);
            storeys
                .stairs
                .iter()
                .filter(|flight| {
                    flight.upper.level == floor.level && reachable.contains(&flight.upper)
                })
                .map(|flight| flight.upper.point)
                .collect()
        } else {
            vec![unit.entrance.point]
        };
        for start in &starts {
            if floor.cell(*start).is_some_and(Cell::walkable) {
                private.insert(*start);
            }
        }
        for door in floor.cells.iter().filter(|cell| cell.kind == Cell::Door) {
            if neighbors(door.point)
                .filter(|&p| private.contains(&p) && matches!(floor.cell(p), Some(Cell::Room(_))))
                .take(2)
                .count()
                == 2
            {
                private.insert(door.point);
            }
        }
        let entry = Paths::new(floor, starts, |p| {
            private.contains(&p)
                && floor.cell(p).is_some_and(Cell::walkable)
                && !reserved.occupied.contains(&p)
        });
        let mut seen = BTreeSet::new();
        for &seed_seat in seats.iter().flat_map(|group| &group.seats) {
            if !private.contains(&seed_seat)
                || seen.contains(&seed_seat)
                || floor.cell(seed_seat) != Some(Cell::Room(RoomKind::Living))
            {
                continue;
            }
            let cells = floor.room_region(seed_seat, |_| true);
            seen.extend(cells.iter().copied());
            if !cells.is_subset(&private) {
                continue;
            }
            let Some(mut plan) = view.room(unit.entrance, &cells, &entry, &seats, &activities)
            else {
                continue;
            };
            plan.decorations = decor::fit(&view, &plan, &cells, &seats, &plants, &marks);
            plans.push(plan);
        }
    }
    plans.sort_unstable_by_key(|room| (room.entrance, room.anchor));
    plans
}

struct RoomFit<'a> {
    seed: u64,
    building: &'a BuildingPlan,
    floor: &'a FloorPlan,
    reserved: &'a Reservations,
    composition_school: Option<DesignSchool>,
}

impl RoomFit<'_> {
    fn room(
        &self,
        entrance: StoreyPosition,
        cells: &BTreeSet<Point>,
        entry: &Paths,
        seats: &[SeatingGroup],
        activities: &[&ActivityGroup],
    ) -> Option<LivingRoomPlan> {
        let anchor = *cells.first()?;
        let (_, threshold, threshold_from) = cells
            .iter()
            .filter_map(|&p| {
                let &(distance, from) = entry.0.get(&p)?;
                if let Some(from) = from {
                    (!cells.contains(&from)).then_some((distance, p, from))
                } else {
                    // A private edge entrance or stair can land directly in the room.
                    Some((distance, p, p))
                }
            })
            .min()?;
        let paths = Paths::new(self.floor, [threshold], |point| {
            cells.contains(&point) && !self.reserved.occupied.contains(&point)
        });
        let contacts = self.contacts(cells, &paths, activities);
        let mut uses = BTreeMap::<LivingLayout, BTreeSet<Point>>::new();
        let cabinet = |at| {
            contacts
                .iter()
                .any(|c| c.fixture.point == at && c.fixture.role == PropRole::Table)
        };
        let usable = |point| {
            contacts
                .iter()
                .any(|c| c.fixture.point == point && c.fixture.role == PropRole::Chair)
        };
        let paired = seats
            .iter()
            .flat_map(|group| group.seats.iter().copied())
            .filter(|&p| usable(p))
            .take(2)
            .count()
            == 2;

        for seat in seats {
            let live: Vec<_> = seat.seats.iter().copied().filter(|&p| usable(p)).collect();
            if live.is_empty() {
                continue;
            }
            let backing = seat.side_table.filter(|&p| cabinet(p)).or_else(|| {
                contacts
                    .iter()
                    .filter(|c| matches!(c.fixture.role, PropRole::Shelf | PropRole::Table))
                    .map(|c| c.fixture.point)
                    .filter(|&p| distance(p, live[0]) <= 3)
                    .min_by_key(|&p| (distance(p, live[0]), p))
            });
            if let Some(tv) = seat.television.filter(|tv| cells.contains(&tv.point)) {
                uses.entry(LivingLayout::Media).or_default().extend(
                    live.into_iter()
                        .chain([tv.point])
                        .chain(seat.viewing_lane())
                        .chain(seat.coffee_table.map(|s| s.point)),
                );
            } else if paired {
                uses.entry(LivingLayout::Conversation)
                    .or_default()
                    .extend(live);
            } else if let Some(support) = backing {
                uses.entry(LivingLayout::Reading).or_default().extend(live);
                uses.entry(LivingLayout::Reading)
                    .or_default()
                    .insert(support);
            }
        }
        for group in activities.iter().filter(|g| {
            g.entrance == entrance && g.kind == ActivityKind::Dining && cells.contains(&g.anchor)
        }) {
            if group.fixtures.iter().any(|f| {
                f.role == ActivityRole::DiningChair
                    && contacts
                        .iter()
                        .any(|c| c.fixture.point == f.point && c.stand == f.approach)
            }) {
                uses.entry(LivingLayout::Dining).or_default().extend(
                    group
                        .fixtures
                        .iter()
                        .filter(|f| cells.contains(&f.point))
                        .map(|f| f.point),
                );
            }
        }
        let layout = *uses.last_key_value()?.0;
        let zones = self.zones(&uses, cells, &paths, &contacts, threshold);
        let area = cells.len();
        let clear_area = paths.0.len();
        let width = cells.last()?.x.abs_diff(anchor.x) + 1;
        let top = cells.iter().map(|p| p.y).min()?;
        let bottom = cells.iter().map(|p| p.y).max()?;
        let size = if clear_area < 15 || width.min(top.abs_diff(bottom) + 1) < 4 {
            LivingSize::Compact
        } else if clear_area < 28 {
            LivingSize::Standard
        } else {
            LivingSize::Generous
        };
        let tier = match self.rank(anchor, 0x18a6_7ac2) % 10 {
            0..=3 => LivingFinishTier::Serviceable,
            4..=7 => LivingFinishTier::Refined,
            _ => LivingFinishTier::Premium,
        };
        Some(LivingRoomPlan {
            entrance,
            threshold,
            threshold_from,
            anchor,
            size,
            layout,
            tier,
            area,
            clear_area,
            zones,
            contacts,
            decorations: Vec::new(),
        })
    }

    fn contacts(
        &self,
        cells: &BTreeSet<Point>,
        paths: &Paths,
        activities: &[&ActivityGroup],
    ) -> Vec<LivingContact> {
        let signed: BTreeMap<_, _> = activities
            .iter()
            .flat_map(|g| &g.fixtures)
            .filter(|f| matches!(f.role, ActivityRole::DiningChair | ActivityRole::DeskChair))
            .map(|f| (f.point, f.approach))
            .collect();
        self.floor
            .props
            .iter()
            .copied()
            .filter_map(|fixture| {
                if !cells.contains(&fixture.point)
                    || !matches!(
                        fixture.role,
                        PropRole::Chair | PropRole::Table | PropRole::Shelf
                    )
                {
                    return None;
                }
                let from = step(fixture.point, fixture.facing);
                let stand = signed.get(&fixture.point).copied().unwrap_or(from);
                if self.floor.edge_between(fixture.point, stand).is_some() {
                    return None;
                }
                let route = paths.route(stand)?;
                Some(LivingContact {
                    fixture,
                    stand,
                    route,
                })
            })
            .collect()
    }

    fn zones(
        &self,
        uses: &BTreeMap<LivingLayout, BTreeSet<Point>>,
        cells: &BTreeSet<Point>,
        paths: &Paths,
        contacts: &[LivingContact],
        threshold: Point,
    ) -> Vec<LivingZone> {
        let circulation: BTreeSet<_> = contacts
            .iter()
            .flat_map(|c| {
                c.route
                    .iter()
                    .take(c.route.len().saturating_sub(1))
                    .copied()
            })
            .chain(
                cells
                    .iter()
                    .filter_map(|&p| {
                        neighbors(p)
                            .any(|q| {
                                !cells.contains(&q)
                                    && self.floor.cell(q).is_some_and(Cell::walkable)
                                    && open_edge(self.floor, p, q)
                                    && !self.reserved.occupied.contains(&q)
                            })
                            .then(|| paths.route(p))
                            .flatten()
                    })
                    .flatten(),
            )
            .collect();
        let mut zones: BTreeMap<LivingZoneKind, Vec<Point>> = BTreeMap::new();
        for &p in cells {
            let kind = if p == threshold {
                LivingZoneKind::Entry
            } else if circulation.contains(&p) {
                LivingZoneKind::Circulation
            } else {
                uses.iter()
                    .filter_map(|(kind, roots)| {
                        roots
                            .iter()
                            .map(|&q| distance(p, q))
                            .min()
                            .map(|d| (d, *kind))
                    })
                    .min()
                    .map(|(_, kind)| match kind {
                        LivingLayout::Reading => LivingZoneKind::Reading,
                        LivingLayout::Conversation => LivingZoneKind::Conversation,
                        LivingLayout::Media => LivingZoneKind::Media,
                        LivingLayout::Dining => LivingZoneKind::Dining,
                    })
                    .unwrap_or(LivingZoneKind::Circulation)
            };
            zones.entry(kind).or_default().push(p);
        }
        zones
            .into_iter()
            .map(|(kind, cells)| LivingZone { kind, cells })
            .collect()
    }

    fn rank(&self, anchor: Point, salt: u64) -> u64 {
        let building = sample(self.seed, salt, self.building.id.x, self.building.id.y);
        sample(
            building,
            salt ^ u64::from(self.floor.level as u8),
            anchor.x,
            anchor.y,
        )
    }
}

struct Paths(BTreeMap<Point, (usize, Option<Point>)>);

impl Paths {
    fn new(
        floor: &FloorPlan,
        starts: impl IntoIterator<Item = Point>,
        available: impl Fn(Point) -> bool,
    ) -> Self {
        let mut found = BTreeMap::new();
        let mut pending = VecDeque::new();
        for point in starts.into_iter().filter(|&p| available(p)) {
            found.insert(point, (0, None));
            pending.push_back((point, 0));
        }
        while let Some((p, distance)) = pending.pop_front() {
            for q in neighbors(p).filter(|&q| available(q) && open_edge(floor, p, q)) {
                if let std::collections::btree_map::Entry::Vacant(entry) = found.entry(q) {
                    entry.insert((distance + 1, Some(p)));
                    pending.push_back((q, distance + 1));
                }
            }
        }
        Self(found)
    }

    fn route(&self, point: Point) -> Option<Vec<Point>> {
        let mut path = vec![point];
        let mut cursor = point;
        while let Some(previous) = self.0.get(&cursor)?.1 {
            path.push(previous);
            cursor = previous;
        }
        path.reverse();
        Some(path)
    }
}

fn open_edge(floor: &FloorPlan, a: Point, b: Point) -> bool {
    floor
        .edge_between(a, b)
        .is_none_or(|edge| matches!(edge.kind, Edge::Door { .. }))
}

fn step(p: Point, facing: u8) -> Point {
    let (dx, dy) = SIDES[usize::from(facing % 4)];
    Point::new(p.x + dx, p.y + dy)
}

fn neighbors(p: Point) -> impl Iterator<Item = Point> {
    (0..4).map(move |side| step(p, side))
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}
