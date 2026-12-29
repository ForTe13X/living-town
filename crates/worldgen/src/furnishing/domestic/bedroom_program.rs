//! Fit private bedroom storage around the old cot, working faces and thresholds.
mod storage;
pub(super) mod subdivision;

use std::collections::{BTreeMap, BTreeSet, VecDeque, btree_map::Entry};

use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind, sample,
    storeys::{BuildingStoreys, FloorCellKind as Cell, FloorEdgeKind as Edge, FloorPlan},
};

use super::{DomesticRole, DomesticRoom, step};
use crate::furnishing::{
    dressing::{DressingMount, room_dressings},
    kitchen::room::{Reservations, aperture, backed_by_wall},
    wall_groups,
};

const DIRECTIONS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
const REST: Cell = Cell::Room(RoomKind::Rest);

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum BedroomLayout {
    Bedside,
    Wardrobe,
    Dressing,
}

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum BedroomSize {
    Compact,
    Standard,
    Generous,
}

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum BedroomFinishTier {
    Serviceable,
    Refined,
    Premium,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BedroomThreshold {
    pub inside: Point,
    pub outside: Point,
}

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum BedroomZoneKind {
    Entry,
    Circulation,
    Sleeping,
    Storage,
    Dressing,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BedroomZone {
    pub kind: BedroomZoneKind,
    pub cells: Vec<Point>,
}

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum BedroomContactKind {
    Bed,
    Nightstand,
    Storage,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BedroomContact {
    pub kind: BedroomContactKind,
    pub fixture: Point,
    pub stand: Point,
    /// From the primary room threshold to the operating square, inclusive.
    pub route: Vec<Point>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BedroomStorage {
    pub slot: PropSlot,
    pub stand: Point,
    pub reused: bool,
}

impl BedroomStorage {
    /// The crown holds the room's original decor even when the decks
    /// move up to make space for another installation in the same bay.
    pub const CROWN_MM: u16 = 2020;
}

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum BedroomDecorKind {
    BotanicalPrint,
    TextilePrint,
    ReadingSet,
    CeramicSet,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum BedroomDecorMount {
    Wall {
        inside: Point,
        wall: Point,
        /// From the supporting wall into the room.
        facing: u8,
        height_mm: u16,
    },
    Surface {
        support: PropSlot,
        /// Lateral and rearward offsets from the generated wardrobe's center.
        offset_mm: [i16; 2],
        height_mm: u16,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BedroomDecor {
    pub kind: BedroomDecorKind,
    pub mount: BedroomDecorMount,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DomesticBedroomPlan {
    pub layout: BedroomLayout,
    pub size: BedroomSize,
    pub tier: BedroomFinishTier,
    pub area: usize,
    pub clear_area: usize,
    pub threshold: BedroomThreshold,
    pub zones: Vec<BedroomZone>,
    pub contacts: Vec<BedroomContact>,
    /// Primary bay first, followed by its joined bay when a dressing area fits.
    pub storage: Vec<BedroomStorage>,
    pub decorations: Vec<BedroomDecor>,
    pub subdivision: Option<subdivision::ResidentialSubdivision>,
}

pub(super) fn furnish(seed: u64, version: u32, building: &mut BuildingPlan) {
    let Some(storeys) = building.resolved_storeys.as_deref() else {
        return;
    };
    let mut plans = Vec::new();
    for floor in &storeys.floors {
        let rooms = storeys.domestic_rooms(floor.level);
        if !rooms.iter().any(|r| floor.cell(r.anchor) == Some(REST)) {
            continue;
        }
        let mut reserved = Reservations::new(building, storeys, floor);
        let marks = room_dressings(seed, version, building, floor);
        let dressed_surfaces: BTreeSet<_> = marks
            .iter()
            .filter_map(|m| matches!(m.mount, DressingMount::Furniture { .. }).then_some(m.anchor))
            .collect();
        let mut walls: BTreeSet<_> = marks
            .iter()
            .filter_map(|m| {
                (m.mount == DressingMount::Wall).then_some((m.anchor, (m.facing + 2) % 4))
            })
            .collect();
        walls.extend(
            wall_groups::fit(version, seed, building, floor, None)
                .into_iter()
                .flat_map(|group| {
                    group
                        .bays
                        .into_iter()
                        .map(move |bay| (bay.point, group.facing))
                }),
        );
        for fixture in rooms.iter().flat_map(|r| &r.fixtures) {
            reserved.occupied.extend(fixture.footprint.iter().copied());
            reserved.approaches.extend(fixture.working.iter().copied());
            if fixture.mount_height_dm.is_some() {
                walls.insert((fixture.point, fixture.facing));
            }
        }
        let shelving: BTreeSet<_> = storeys
            .upper_home
            .get(&floor.level)
            .into_iter()
            .flatten()
            .flat_map(|room| room.shelves.iter().map(|shelf| shelf.anchor))
            .collect();
        for (index, room) in rooms.iter().enumerate() {
            let Some(fit) = RoomFit::new(seed, building, storeys, floor, room, &reserved) else {
                continue;
            };
            let Some(mut plan) = fit.program(&walls, &dressed_surfaces, &shelving) else {
                continue;
            };
            if version >= crate::regional::RESIDENTIAL_SUITE_SUBDIVISION_REGION_GENERATOR_VERSION {
                subdivision::furnish(&fit, &mut plan);
            }
            for storage in &plan.storage {
                reserved.occupied.insert(storage.slot.point);
                reserved.approaches.insert(storage.stand);
            }
            plans.push((floor.level, index, plan));
        }
    }
    let Some(storeys) = building.resolved_storeys.as_deref_mut() else {
        return;
    };
    for (level, index, plan) in plans {
        let Some(floor) = storeys.floors.iter_mut().find(|f| f.level == level) else {
            continue;
        };
        for slot in plan
            .storage
            .iter()
            .filter(|bay| !bay.reused)
            .map(|bay| bay.slot)
        {
            floor.props.push(slot);
            if level == 0 {
                building.props.push(slot);
            }
        }
        if let Some(subdivision) = &plan.subdivision {
            floor.edges.extend(&subdivision.partitions);
            floor.edges.sort_unstable();
        }
        if let Some(room) = storeys
            .domestic_rooms
            .get_mut(&level)
            .and_then(|rooms| rooms.get_mut(index))
        {
            room.bedroom = Some(plan);
        }
    }
}

struct RoomFit<'a> {
    seed: u64,
    building: &'a BuildingPlan,
    floor: &'a FloorPlan,
    room: &'a DomesticRoom,
    reserved: &'a Reservations,
    cells: BTreeSet<Point>,
    free: BTreeSet<Point>,
    entries: BTreeSet<Point>,
    threshold: BedroomThreshold,
    preserved: BTreeSet<Point>,
    access: BTreeSet<(BedroomContactKind, Point, Point)>,
    baseline: BTreeMap<Point, Paths>,
}

impl<'a> RoomFit<'a> {
    fn new(
        seed: u64,
        building: &'a BuildingPlan,
        stack: &BuildingStoreys,
        floor: &'a FloorPlan,
        room: &'a DomesticRoom,
        reserved: &'a Reservations,
    ) -> Option<Self> {
        if floor.cell(room.anchor) != Some(REST) {
            return None;
        }
        let cells = floor.room_region(room.anchor, |_| true);
        let owner = building.dwellings.iter().find(|unit| {
            unit.entrance.level == floor.level
                && cells
                    .iter()
                    .all(|p| *p == unit.entrance.point || unit.cells.binary_search(p).is_ok())
        });
        let starts = if let Some(owner) = owner {
            vec![owner.entrance.point]
        } else if building.kind == BuildingKind::House && building.dwellings.len() == 1 {
            stack
                .stairs
                .iter()
                .filter(|s| s.upper.level == floor.level)
                .map(|s| s.upper.point)
                .collect()
        } else {
            return None;
        };
        let walkable =
            |p| floor.cell(p).is_some_and(Cell::walkable) && !reserved.occupied.contains(&p);
        let house = Paths::new(floor, starts, |p| {
            walkable(p)
                && owner.is_none_or(|unit| {
                    p == unit.entrance.point
                        || unit.cells.binary_search(&p).is_ok()
                        || floor.cell(p) == Some(Cell::Door)
                            && neighbors(p)
                                .filter(|q| unit.cells.binary_search(q).is_ok())
                                .take(2)
                                .count()
                                == 2
                })
        });
        let free: BTreeSet<_> = cells.iter().copied().filter(|&p| walkable(p)).collect();
        let ports: Vec<_> = free
            .iter()
            .copied()
            .flat_map(|p| {
                neighbors(p)
                    .filter(|&q| !cells.contains(&q) && walkable(q) && open(floor, p, q))
                    .map(move |q| (p, q))
                    .collect::<Vec<_>>()
            })
            .collect();
        let direct = free
            .iter()
            .filter_map(|&p| house.0.get(&p).filter(|v| v.0 == 0).map(|_| (0, p, p)));
        let (_, inside, outside) = ports
            .iter()
            .filter_map(|&(p, q)| house.0.get(&q).map(|v| (v.0 + 1, p, q)))
            .chain(direct)
            .min()?;
        let threshold = BedroomThreshold { inside, outside };
        let entries: BTreeSet<_> = ports.iter().map(|&(p, _)| p).chain([inside]).collect();
        let baseline: BTreeMap<_, _> = entries
            .iter()
            .map(|&p| (p, Paths::new(floor, [p], |q| free.contains(&q))))
            .collect();
        let reached = &baseline[&inside].0;
        let mut preserved = entries.clone();
        let mut access = BTreeSet::new();
        for fixture in &room.fixtures {
            let kind = match fixture.role {
                DomesticRole::Bed => BedroomContactKind::Bed,
                DomesticRole::Nightstand => BedroomContactKind::Nightstand,
                _ => continue,
            };
            for &stand in &fixture.working {
                preserved.insert(stand);
                if reached.contains_key(&stand) {
                    access.insert((kind, fixture.point, stand));
                }
            }
        }
        for slot in &floor.props {
            let stand = step(slot.point, slot.facing);
            if cells.contains(&slot.point)
                && free.contains(&stand)
                && floor.edge_between(slot.point, stand).is_none()
            {
                preserved.insert(stand);
                if slot.role == PropRole::Shelf && reached.contains_key(&stand) {
                    access.insert((BedroomContactKind::Storage, slot.point, stand));
                }
            }
        }
        if !access
            .iter()
            .any(|(kind, _, _)| *kind == BedroomContactKind::Bed)
        {
            return None;
        }
        Some(Self {
            seed,
            building,
            floor,
            room,
            reserved,
            cells,
            free,
            entries,
            threshold,
            preserved,
            access,
            baseline,
        })
    }

    fn program(
        &self,
        walls: &BTreeSet<(Point, u8)>,
        dressed: &BTreeSet<Point>,
        shelving: &BTreeSet<Point>,
    ) -> Option<DomesticBedroomPlan> {
        let proposed = storage::fit(self, walls, dressed, shelving);
        let (layout, storage, pad) =
            proposed.unwrap_or((BedroomLayout::Bedside, Vec::new(), Vec::new()));
        let solid: BTreeSet<_> = storage
            .iter()
            .filter(|bay| !bay.reused)
            .map(|bay| bay.slot.point)
            .collect();
        let paths = self.paths(self.threshold.inside, &solid);
        let mut access = self.access.clone();
        access.extend(
            storage
                .iter()
                .map(|bay| (BedroomContactKind::Storage, bay.slot.point, bay.stand)),
        );
        let contacts = access
            .into_iter()
            .map(|(kind, fixture, stand)| {
                Some(BedroomContact {
                    kind,
                    fixture,
                    stand,
                    route: paths.route(stand)?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let area = self.cells.len();
        let clear_area = paths.0.len();
        let old_clear = self.baseline[&self.threshold.inside].0.len();
        let width = self.cells.last()?.x.abs_diff(self.room.anchor.x) + 1;
        let north = self.cells.iter().map(|p| p.y).min()?;
        let south = self.cells.iter().map(|p| p.y).max()?;
        let size = if old_clear < 11 || width.min(north.abs_diff(south) + 1) < 4 {
            BedroomSize::Compact
        } else if old_clear < 17 {
            BedroomSize::Standard
        } else {
            BedroomSize::Generous
        };
        let tier = match self.rank(self.room.anchor, 0x2a36_7b13) % 10 {
            0..=3 => BedroomFinishTier::Serviceable,
            4..=7 => BedroomFinishTier::Refined,
            _ => BedroomFinishTier::Premium,
        };
        let zones = self.zones(&contacts, &pad, &paths);
        let decorations = self.decorate(tier, &storage, &solid, walls);
        Some(DomesticBedroomPlan {
            layout,
            size,
            tier,
            area,
            clear_area,
            threshold: self.threshold,
            zones,
            contacts,
            storage,
            decorations,
            subdivision: None,
        })
    }

    fn zones(&self, contacts: &[BedroomContact], pad: &[Point], paths: &Paths) -> Vec<BedroomZone> {
        let circulation: BTreeSet<_> = contacts
            .iter()
            .flat_map(|c| {
                c.route
                    .iter()
                    .take(c.route.len().saturating_sub(1))
                    .copied()
            })
            .chain(
                self.entries
                    .iter()
                    .filter_map(|&entry| paths.route(entry))
                    .flatten(),
            )
            .collect();
        let mut by_zone = BTreeMap::<_, Vec<Point>>::new();
        for &point in &self.cells {
            let zone = if pad.contains(&point) {
                BedroomZoneKind::Dressing
            } else if self.entries.contains(&point) {
                BedroomZoneKind::Entry
            } else if circulation.contains(&point) {
                BedroomZoneKind::Circulation
            } else {
                contacts
                    .iter()
                    .map(|c| {
                        let distance = distance(point, c.fixture).min(distance(point, c.stand));
                        let zone = if c.kind == BedroomContactKind::Storage {
                            BedroomZoneKind::Storage
                        } else {
                            BedroomZoneKind::Sleeping
                        };
                        (distance, point != c.fixture, zone)
                    })
                    .min()
                    .map_or(BedroomZoneKind::Sleeping, |(_, _, zone)| zone)
            };
            by_zone.entry(zone).or_default().push(point);
        }
        by_zone
            .into_iter()
            .map(|(kind, cells)| BedroomZone { kind, cells })
            .collect()
    }

    fn decorate(
        &self,
        tier: BedroomFinishTier,
        storage: &[BedroomStorage],
        solid: &BTreeSet<Point>,
        walls: &BTreeSet<(Point, u8)>,
    ) -> Vec<BedroomDecor> {
        let draw = self.rank(self.room.anchor, 0x74d3_2b41);
        let print = self
            .free
            .iter()
            .copied()
            .filter(|&p| {
                !solid.contains(&p)
                    && !self.reserved.protects_opening(p)
                    && !self.entries.contains(&p)
            })
            .flat_map(|p| (0..4).map(move |face| (p, face)))
            .filter(|&(p, face)| !walls.contains(&(p, face)) && self.opaque(p, face))
            .min_by_key(|&(p, face)| (self.rank(p, 0x5321_88d7 + u64::from(face)), p, face))
            .map(|(inside, facing)| {
                let kind = if draw.is_multiple_of(2) {
                    BedroomDecorKind::BotanicalPrint
                } else {
                    BedroomDecorKind::TextilePrint
                };
                BedroomDecor {
                    kind,
                    mount: BedroomDecorMount::Wall {
                        inside,
                        wall: step(inside, facing + 2),
                        facing,
                        height_mm: if kind == BedroomDecorKind::BotanicalPrint {
                            1470
                        } else {
                            1550
                        },
                    },
                }
            });
        let set = storage
            .first()
            .filter(|_| tier != BedroomFinishTier::Serviceable || (draw >> 8).is_multiple_of(3))
            .map(|bay| BedroomDecor {
                kind: if (draw >> 11).is_multiple_of(2) {
                    BedroomDecorKind::ReadingSet
                } else {
                    BedroomDecorKind::CeramicSet
                },
                mount: BedroomDecorMount::Surface {
                    support: bay.slot,
                    offset_mm: [-190, 95],
                    height_mm: BedroomStorage::CROWN_MM,
                },
            });
        print.into_iter().chain(set).collect()
    }

    fn opaque(&self, point: Point, facing: u8) -> bool {
        let outward = DIRECTIONS[usize::from((facing + 2) % 4)];
        backed_by_wall(self.floor, point, outward)
            && !aperture(self.floor, self.seed, self.building, point, outward)
    }

    fn paths(&self, from: Point, occupied: &BTreeSet<Point>) -> Paths {
        Paths::new(self.floor, [from], |point| {
            self.free.contains(&point) && !occupied.contains(&point)
        })
    }

    fn rank(&self, point: Point, salt: u64) -> u64 {
        let keyed = sample(self.seed, salt, self.building.id.x, self.building.id.y);
        sample(
            keyed,
            salt ^ u64::from(self.floor.level as u8),
            point.x,
            point.y,
        )
    }
}

struct Paths(BTreeMap<Point, (usize, Point)>);

impl Paths {
    fn new(
        floor: &FloorPlan,
        starts: impl IntoIterator<Item = Point>,
        free: impl Fn(Point) -> bool,
    ) -> Self {
        Self::with_passage(starts, free, |a, b| open(floor, a, b))
    }

    fn with_passage(
        starts: impl IntoIterator<Item = Point>,
        free: impl Fn(Point) -> bool,
        passable: impl Fn(Point, Point) -> bool,
    ) -> Self {
        let mut found = BTreeMap::new();
        let mut queue = VecDeque::new();
        for p in starts.into_iter().filter(|&p| free(p)) {
            found.insert(p, (0, p));
            queue.push_back((p, 0));
        }
        while let Some((point, length)) = queue.pop_front() {
            for q in neighbors(point).filter(|&q| free(q) && passable(point, q)) {
                if let Entry::Vacant(entry) = found.entry(q) {
                    entry.insert((length + 1, point));
                    queue.push_back((q, length + 1));
                }
            }
        }
        Self(found)
    }

    fn route(&self, point: Point) -> Option<Vec<Point>> {
        let mut path = vec![point];
        let mut point = point;
        loop {
            let &(_, previous) = self.0.get(&point)?;
            if previous == point {
                break;
            }
            path.push(previous);
            point = previous;
        }
        path.reverse();
        Some(path)
    }
}

fn open(floor: &FloorPlan, a: Point, b: Point) -> bool {
    floor
        .edge_between(a, b)
        .is_none_or(|edge| matches!(edge.kind, Edge::Door { .. }))
}

fn neighbors(point: Point) -> impl Iterator<Item = Point> {
    (0..4).map(move |side| step(point, side))
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}
