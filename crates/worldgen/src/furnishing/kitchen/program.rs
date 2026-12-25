//! Domestic kitchen work areas and checked extensions to their signed wall runs.
mod annex;

use std::collections::{BTreeMap, BTreeSet, VecDeque, btree_map::Entry};

use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, RoomKind, sample,
    storeys::{BuildingStoreys, FloorCellKind as Cell, FloorEdgeKind as Edge, FloorPlan},
};

use super::{
    KitchenModule, KitchenRun, KitchenRunKind,
    room::{Reservations, aperture, backed_by_wall},
};

const DIRECTIONS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
const KITCHEN: Cell = Cell::Room(RoomKind::Kitchen);

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum KitchenLayout {
    Single,
    Straight,
    Return,
    Galley,
    Peninsula,
}

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum KitchenRoomSize {
    Compact,
    Standard,
    Generous,
}

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum KitchenFinishTier {
    Serviceable,
    Refined,
    Premium,
}

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum KitchenZoneKind {
    Entry,
    Circulation,
    Preparation,
    Storage,
    Utility,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct KitchenZone {
    pub kind: KitchenZoneKind,
    pub cells: Vec<Point>,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct KitchenContact {
    pub module: KitchenModule,
    /// The inside threshold through to the signed working position, inclusive.
    pub route: Vec<Point>,
}

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum KitchenAccentKind {
    UtensilRail,
    Ceramics,
    HerbLedge,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct KitchenAccent {
    pub kind: KitchenAccentKind,
    pub inside: Point,
    pub wall: Point,
    /// Direction from the wall toward the room.
    pub facing: u8,
    pub height_mm: u16,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct KitchenProgram {
    pub layout: KitchenLayout,
    pub size: KitchenRoomSize,
    pub tier: KitchenFinishTier,
    pub threshold: Point,
    pub threshold_from: Point,
    pub area: usize,
    pub clear_area: usize,
    pub zones: Vec<KitchenZone>,
    pub contacts: Vec<KitchenContact>,
    /// Additional solid slots, also present as the suffix of the run's modules.
    pub extra: Vec<KitchenModule>,
    /// The retained wall module connected to the first peninsula module.
    pub join: Option<Point>,
    pub accents: Vec<KitchenAccent>,
}

pub(super) fn furnish(seed: u64, building: &mut BuildingPlan) {
    let Some(storeys) = building.resolved_storeys.as_deref() else {
        return;
    };
    let mut fitted = Vec::new();
    for floor in &storeys.floors {
        let runs = storeys.kitchen_runs(floor.level);
        if runs.is_empty() {
            continue;
        }
        let mut reserved = Reservations::new(building, storeys, floor);
        for (index, run) in runs.iter().enumerate() {
            let Some(room) = Fit::new(seed, building, storeys, floor, run, &reserved) else {
                continue;
            };
            let Some(program) = room.program() else {
                continue;
            };
            for module in &program.extra {
                reserved.occupied.insert(module.point);
                reserved.approaches.insert(module.approach);
            }
            fitted.push((floor.level, index, program));
        }
    }
    let Some(storeys) = building.resolved_storeys.as_deref_mut() else {
        return;
    };
    for (level, index, program) in fitted {
        let Some(floor) = storeys.floors.iter_mut().find(|f| f.level == level) else {
            continue;
        };
        let Some(run) = storeys
            .kitchen_runs
            .get_mut(&level)
            .and_then(|runs| runs.get_mut(index))
        else {
            continue;
        };
        for module in &program.extra {
            let prop = module.slot();
            floor.props.push(prop);
            if level == 0 {
                building.props.push(prop);
            }
        }
        run.modules.extend_from_slice(&program.extra);
        run.program = Some(program);
    }
}

struct Fit<'a> {
    seed: u64,
    building: &'a BuildingPlan,
    floor: &'a FloorPlan,
    run: &'a KitchenRun,
    reserved: &'a Reservations,
    room: BTreeSet<Point>,
    threshold: Point,
    threshold_from: Point,
    baseline: Paths,
    signed: Vec<KitchenModule>,
}

impl<'a> Fit<'a> {
    fn new(
        seed: u64,
        building: &'a BuildingPlan,
        storeys: &BuildingStoreys,
        floor: &'a FloorPlan,
        run: &'a KitchenRun,
        reserved: &'a Reservations,
    ) -> Option<Self> {
        let room = floor.room_region(run.room, |_| true);
        if room.is_empty() {
            return None;
        }
        let private = building.dwellings.iter().find(|unit| {
            unit.entrance.level == floor.level
                && room
                    .iter()
                    .all(|p| *p == unit.entrance.point || unit.cells.binary_search(p).is_ok())
        });
        let stairs = building.kind == BuildingKind::House && building.dwellings.len() == 1;
        let starts: Vec<_> = if let Some(unit) = private {
            vec![unit.entrance.point]
        } else if stairs {
            storeys
                .stairs
                .iter()
                .filter_map(|flight| {
                    (flight.upper.level == floor.level).then_some(flight.upper.point)
                })
                .collect()
        } else {
            return None;
        };
        let within_home = |p| {
            private.is_none_or(|unit| {
                p == unit.entrance.point
                    || unit.cells.binary_search(&p).is_ok()
                    || floor.cell(p) == Some(Cell::Door)
                        && neighbors(p)
                            .filter(|q| unit.cells.binary_search(q).is_ok())
                            .take(2)
                            .count()
                            == 2
            })
        };
        let landing = Paths::new(floor, starts, |p| {
            within_home(p) && walkable(floor, reserved, p)
        });
        let (_, threshold, threshold_from) = room
            .iter()
            .filter_map(|&p| {
                let &(count, from) = landing.0.get(&p)?;
                (!room.contains(&from) || from == p).then_some((count, p, from))
            })
            .min()?;
        let baseline = Paths::new(floor, [threshold], |p| {
            room.contains(&p) && walkable(floor, reserved, p)
        });
        let existing: BTreeMap<_, _> = run
            .modules
            .iter()
            .map(|module| (module.point, *module))
            .collect();
        let signed = floor
            .props
            .iter()
            .filter_map(|slot| {
                if floor.cell(slot.point) != Some(KITCHEN)
                    || !room.contains(&slot.point)
                    || !matches!(
                        slot.role,
                        PropRole::Counter | PropRole::Shelf | PropRole::Table
                    )
                {
                    return None;
                }
                let approach = step(slot.point, slot.facing);
                (baseline.0.contains_key(&approach)
                    && floor.edge_between(slot.point, approach).is_none())
                .then(|| {
                    existing.get(&slot.point).copied().unwrap_or(KitchenModule {
                        point: slot.point,
                        approach,
                        facing: slot.facing,
                        role: slot.role,
                        reused: true,
                    })
                })
            })
            .collect::<Vec<_>>();
        if signed.is_empty() || run.modules.iter().any(|m| !signed.contains(m)) {
            return None;
        }
        Some(Self {
            seed,
            building,
            floor,
            run,
            reserved,
            room,
            threshold,
            threshold_from,
            baseline,
            signed,
        })
    }

    fn program(&self) -> Option<KitchenProgram> {
        let old_layout = match self.run.kind {
            KitchenRunKind::Single => KitchenLayout::Single,
            KitchenRunKind::Straight => KitchenLayout::Straight,
            KitchenRunKind::Return => KitchenLayout::Return,
        };
        let extension = annex::fit(self);
        let layout = extension.as_ref().map_or(old_layout, |e| e.layout);
        let join = extension.as_ref().and_then(|e| e.join);
        let extra = extension.map_or_else(Vec::new, |e| e.modules);
        let occupied: BTreeSet<_> = extra.iter().map(|m| m.point).collect();
        let paths = self.paths(&occupied);
        let contacts = self
            .signed
            .iter()
            .chain(&extra)
            .copied()
            .filter_map(|module| {
                Some(KitchenContact {
                    module,
                    route: paths.route(module.approach)?,
                })
            })
            .collect::<Vec<_>>();
        let area = self.room.len();
        let clear_area = paths.0.len();
        let width = self.room.last()?.x.abs_diff(self.run.room.x) + 1;
        let front = self.room.iter().map(|p| p.y).min()?;
        let back = self.room.iter().map(|p| p.y).max()?;
        let size = if clear_area < 8 || width.min(front.abs_diff(back) + 1) < 3 {
            KitchenRoomSize::Compact
        } else if clear_area < 17 {
            KitchenRoomSize::Standard
        } else {
            KitchenRoomSize::Generous
        };
        let tier = match self.rank(self.run.room, 0x6b82_ec3e) % 10 {
            0..=3 => KitchenFinishTier::Serviceable,
            4..=7 => KitchenFinishTier::Refined,
            _ => KitchenFinishTier::Premium,
        };
        Some(KitchenProgram {
            layout,
            size,
            tier,
            threshold: self.threshold,
            threshold_from: self.threshold_from,
            area,
            clear_area,
            zones: self.zones(&paths, &contacts, layout, &extra),
            accents: self.accents(tier, &occupied),
            contacts,
            extra,
            join,
        })
    }

    fn paths(&self, occupied: &BTreeSet<Point>) -> Paths {
        Paths::new(self.floor, [self.threshold], |p| {
            self.room.contains(&p)
                && walkable(self.floor, self.reserved, p)
                && !occupied.contains(&p)
        })
    }

    fn zones(
        &self,
        paths: &Paths,
        contacts: &[KitchenContact],
        layout: KitchenLayout,
        extra: &[KitchenModule],
    ) -> Vec<KitchenZone> {
        let aisle: BTreeSet<_> = contacts
            .iter()
            .flat_map(|c| {
                c.route
                    .iter()
                    .take(c.route.len().saturating_sub(1))
                    .copied()
            })
            .chain(
                self.room
                    .iter()
                    .filter_map(|&p| {
                        neighbors(p)
                            .any(|q| {
                                !self.room.contains(&q)
                                    && walkable(self.floor, self.reserved, q)
                                    && open(self.floor, p, q)
                            })
                            .then(|| paths.route(p))
                            .flatten()
                    })
                    .flatten(),
            )
            .collect();
        let work: Vec<_> = contacts
            .iter()
            .map(|contact| {
                let module = contact.module;
                let zone = if layout == KitchenLayout::Galley && extra.contains(&module) {
                    KitchenZoneKind::Utility
                } else if module.role == PropRole::Shelf {
                    KitchenZoneKind::Storage
                } else {
                    KitchenZoneKind::Preparation
                };
                (module.point, module.approach, zone)
            })
            .collect();
        let mut zones: BTreeMap<_, Vec<Point>> = BTreeMap::new();
        for &p in &self.room {
            let zone = if p == self.threshold {
                KitchenZoneKind::Entry
            } else if aisle.contains(&p) {
                KitchenZoneKind::Circulation
            } else {
                work.iter()
                    .map(|&(root, stand, kind)| {
                        (distance(p, root).min(distance(p, stand)), p != root, kind)
                    })
                    .min()
                    .map_or(KitchenZoneKind::Circulation, |(_, _, kind)| kind)
            };
            zones.entry(zone).or_default().push(p);
        }
        zones
            .into_iter()
            .map(|(kind, cells)| KitchenZone { kind, cells })
            .collect()
    }

    fn accents(&self, tier: KitchenFinishTier, occupied: &BTreeSet<Point>) -> Vec<KitchenAccent> {
        let draw = self.rank(self.run.room, 0x810b_49a2) % 3;
        let kind = match (tier, draw) {
            (KitchenFinishTier::Premium, 0 | 1) => KitchenAccentKind::HerbLedge,
            (KitchenFinishTier::Refined | KitchenFinishTier::Premium, 2) => {
                KitchenAccentKind::Ceramics
            }
            _ => KitchenAccentKind::UtensilRail,
        };
        self.room
            .iter()
            .copied()
            .filter(|p| {
                distance(*p, self.threshold) >= 2
                    && !occupied.contains(p)
                    && !self.reserved.protects_opening(*p)
                    && !self.reserved.occupied.contains(p)
            })
            .flat_map(|p| (0..4).map(move |side| (p, side)))
            .filter(|&(p, side)| {
                let outward = DIRECTIONS[usize::from(side)];
                backed_by_wall(self.floor, p, outward)
                    && !aperture(self.floor, self.seed, self.building, p, outward)
            })
            .min_by_key(|&(p, side)| (self.rank(p, 0xbe13_4a6f + u64::from(side)), p, side))
            .map(|(inside, outward)| KitchenAccent {
                kind,
                inside,
                wall: step(inside, outward),
                facing: (outward + 2) % 4,
                height_mm: if kind == KitchenAccentKind::HerbLedge {
                    1450
                } else {
                    1520
                },
            })
            .into_iter()
            .collect()
    }

    fn rank(&self, p: Point, salt: u64) -> u64 {
        let owner = sample(self.seed, salt, self.building.id.x, self.building.id.y);
        sample(owner, salt ^ u64::from(self.floor.level as u8), p.x, p.y)
    }
}

struct Paths(BTreeMap<Point, (usize, Point)>);

impl Paths {
    fn new(
        floor: &FloorPlan,
        starts: impl IntoIterator<Item = Point>,
        clear: impl Fn(Point) -> bool,
    ) -> Self {
        let mut tree = BTreeMap::new();
        let mut queue = VecDeque::new();
        for start in starts.into_iter().filter(|&p| clear(p)) {
            tree.insert(start, (0, start));
            queue.push_back((start, 0));
        }
        while let Some((p, length)) = queue.pop_front() {
            for q in neighbors(p).filter(|&q| clear(q) && open(floor, p, q)) {
                if let Entry::Vacant(entry) = tree.entry(q) {
                    entry.insert((length + 1, p));
                    queue.push_back((q, length + 1));
                }
            }
        }
        Self(tree)
    }

    fn route(&self, point: Point) -> Option<Vec<Point>> {
        let mut path = vec![point];
        let mut current = point;
        loop {
            let &(_, previous) = self.0.get(&current)?;
            if previous == current {
                break;
            }
            path.push(previous);
            current = previous;
        }
        path.reverse();
        Some(path)
    }
}

fn walkable(floor: &FloorPlan, reserved: &Reservations, point: Point) -> bool {
    floor.cell(point).is_some_and(Cell::walkable) && !reserved.occupied.contains(&point)
}

fn open(floor: &FloorPlan, a: Point, b: Point) -> bool {
    floor
        .edge_between(a, b)
        .is_none_or(|edge| matches!(edge.kind, Edge::Door { .. }))
}

fn step(p: Point, facing: u8) -> Point {
    let (dx, dy) = DIRECTIONS[usize::from(facing % 4)];
    Point::new(p.x + dx, p.y + dy)
}

fn neighbors(p: Point) -> impl Iterator<Item = Point> {
    (0..4).map(move |bearing| step(p, bearing))
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}
