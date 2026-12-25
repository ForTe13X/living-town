//! Furniture uses only connected public circulation that can spare two clear aisle lanes.
use super::ClinicalAlcove;
use crate::{
    Point, PropRole, PropSlot, RoomKind,
    furnishing::seating::{SeatForm, SeatingGroup, SeatingRug},
    sample,
    storeys::{BuildingStoreys, FloorCellKind, FloorPlan, StairFlight},
};
use std::collections::BTreeSet;

const DELTA: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
fn step(p: Point, d: u8, n: i32) -> Point {
    let (dx, dy) = DELTA[usize::from(d % 4)];
    Point::new(p.x + dx * n, p.y + dy * n)
}
fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}
const PUBLIC: FloorCellKind = FloorCellKind::Room(RoomKind::Circulation);

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ClinicalWaiting {
    pub sofa: [PropSlot; 2],
    pub picture_wall: [Point; 2],
    pub facing_seats: Option<[PropSlot; 2]>,
    pub low_table: Option<PropSlot>,
    pub bookcase: Option<PropSlot>,
    pub rug: Vec<Point>,
}
impl ClinicalWaiting {
    pub(super) fn groups(&self) -> Vec<SeatingGroup> {
        let group = |seats: [PropSlot; 2], form, table, rug| SeatingGroup {
            seats: seats.map(|s| s.point).to_vec(),
            facing: seats[0].facing,
            form,
            side_table: None,
            rug,
            television: None,
            coffee_table: table,
            variant: 3,
        };
        let rug = (!self.rug.is_empty()).then(|| SeatingRug {
            cells: self.rug.clone(),
            facing: self.sofa[0].facing,
        });
        let mut groups = vec![group(self.sofa, SeatForm::Sofa, self.low_table, rug)];
        if let Some(seats) = self.facing_seats {
            groups.push(group(seats, SeatForm::PairedChairs, None, None));
        }
        groups
    }
    fn slots(&self) -> impl Iterator<Item = PropSlot> {
        self.sofa
            .into_iter()
            .chain(self.facing_seats.into_iter().flatten())
            .chain(self.low_table)
            .chain(self.bookcase)
    }
}

#[derive(Clone, Copy)]
struct Row {
    first: Point,
    facing: u8,
}
impl Row {
    fn at(self, x: i32, y: i32) -> Point {
        step(step(self.first, self.facing + 1, x), self.facing, y)
    }
    fn slot(self, x: i32, y: i32, role: PropRole, reverse: bool) -> PropSlot {
        PropSlot {
            point: self.at(x, y),
            role,
            facing: (self.facing + 2 * u8::from(reverse)) % 4,
        }
    }

    fn fit(self, f: &FloorPlan, free: &BTreeSet<Point>, full: bool) -> Option<ClinicalWaiting> {
        let at = |x, y| self.at(x, y);
        // Only opaque interior partitions take the two-panel painting.
        if !(0..2).all(|x| {
            f.cell(at(x, -1)) == Some(FloorCellKind::Wall)
                && matches!(f.cell(at(x, -2)), Some(FloorCellKind::Room(_)))
        }) {
            return None;
        }
        let depth = if full { 5 } else { 2 };
        // Each seat front stays free. Through traffic has two full adjacent
        // lanes past the installed group, including beside the facing seats.
        let area = |x0: i32, x1: i32, y0: i32, y1: i32| {
            (x0..=x1).all(|x| (y0..=y1).all(|y| free.contains(&at(x, y))))
        };
        if !area(0, 1, 0, depth - 1) {
            return None;
        }
        let passage = if full {
            area(2, 3, 0, 4) || area(-3, -2, 0, 4) || area(0, 1, 5, 6)
        } else {
            area(0, 1, 1, 2)
        };
        if !passage {
            return None;
        }
        let shelf = area(-1, -1, 0, 1)
            && f.cell(at(-1, -1)) == Some(FloorCellKind::Wall)
            && matches!(f.cell(at(-1, -2)), Some(FloorCellKind::Room(_)));
        let sofa = [
            self.slot(0, 0, PropRole::Chair, false),
            self.slot(1, 0, PropRole::Chair, false),
        ];
        let facing_seats = full.then(|| {
            [
                self.slot(1, 4, PropRole::Chair, true),
                self.slot(0, 4, PropRole::Chair, true),
            ]
        });
        let low_table = full.then(|| self.slot(0, 2, PropRole::Table, false));
        let rug = if full {
            (1..=3).flat_map(|y| [at(0, y), at(1, y)]).collect()
        } else {
            vec![]
        };
        Some(ClinicalWaiting {
            sofa,
            picture_wall: [at(0, -1), at(1, -1)],
            facing_seats,
            low_table,
            bookcase: (full && shelf).then(|| self.slot(-1, 0, PropRole::Shelf, false)),
            rug,
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
enum HallUse {
    Passage,
    Sofa,
    Lounge,
}

pub(super) fn fit_property(
    seed: u64,
    id: Point,
    storeys: &mut BuildingStoreys,
    alcoves: &mut [ClinicalAlcove],
) {
    // The richer waiting suite belongs to a selected property's largest
    // connected public hall. Other floors can still have a pair of seats.
    let principal = alcoves
        .iter()
        .filter_map(|a| {
            let f = storeys.floor(a.level)?;
            let entry = (0..4)
                .map(|d| step(a.public_door, d, 1))
                .find(|&p| f.cell(p) == Some(PUBLIC))?;
            Some((f.room_region(entry, |_| true).len(), a.level))
        })
        .max()
        .map(|(_, level)| level);
    let profile = sample(seed, 0x6175_626c, id.x, id.y);
    for a in alcoves {
        let main = Some(a.level) == principal;
        let use_ = if main && profile.is_multiple_of(2) {
            HallUse::Lounge
        } else if main
            || sample(seed, 0x6173_6561, a.public_door.x, a.public_door.y).is_multiple_of(3)
        {
            HallUse::Sofa
        } else {
            HallUse::Passage
        };
        let plant = main && (profile >> 8) % 3 < 2;
        let Some(f) = storeys.floors.iter_mut().find(|f| f.level == a.level) else {
            continue;
        };
        furnish(seed, f, &storeys.stairs, a, use_, plant);
        if let Some(w) = &a.waiting {
            storeys
                .seating
                .entry(a.level)
                .or_default()
                .extend(w.groups());
        }
    }
}

fn furnish(
    seed: u64,
    f: &mut FloorPlan,
    stairs: &[StairFlight],
    a: &mut ClinicalAlcove,
    use_: HallUse,
    plant: bool,
) {
    let mut blocked = BTreeSet::new();
    for s in &f.props {
        blocked.extend([s.point, step(s.point, s.facing, 1)]);
    }
    let doors: Vec<_> = f
        .cells
        .iter()
        .filter(|c| c.kind == FloorCellKind::Door)
        .map(|c| c.point)
        .collect();
    for p in doors.iter().copied().chain(
        stairs
            .iter()
            .flat_map(|s| [s.lower, s.upper])
            .filter(|p| p.level == f.level)
            .map(|p| p.point),
    ) {
        blocked.insert(p);
        blocked.extend((0..4).map(|d| step(p, d, 1)));
    }
    // Keep this waiting area on the same public hall as the new counter. A
    // nearby room on the other side of a closed door is ineligible.
    let Some(start) = (0..4)
        .map(|d| step(a.public_door, d, 1))
        .find(|&p| f.cell(p) == Some(PUBLIC))
    else {
        return;
    };
    let solids: BTreeSet<_> = f.props.iter().map(|p| p.point).collect();
    let public = f.room_region(start, |p| !solids.contains(&p));
    let connected = |new: &BTreeSet<Point>| {
        f.room_region(start, |p| public.contains(&p) && !new.contains(&p))
            .len()
            == public.len() - new.len()
    };
    let free: BTreeSet<_> = public
        .iter()
        .copied()
        .filter(|p| distance(*p, a.public_door) <= 24 && !blocked.contains(p))
        .collect();
    // A one-row entrance vestibule stays a circulation-only approach.
    let outer = Point::new(2 * start.x - a.public_door.x, 2 * start.y - a.public_door.y);
    if use_ != HallUse::Passage && public.contains(&outer) {
        let mut candidates = Vec::new();
        for &first in &free {
            if distance(first, a.public_door) > 18 {
                continue;
            }
            for facing in 0..4 {
                let row = Row { first, facing };
                for full in [true, false] {
                    if full && use_ != HallUse::Lounge {
                        continue;
                    }
                    if let Some(w) = row.fit(f, &free, full) {
                        let rank = (
                            !full,
                            w.bookcase.is_none(),
                            distance(first, a.public_door) / 4,
                            sample(seed, 0x612a_cdb3 + u64::from(facing), first.x, first.y),
                            first,
                        );
                        candidates.push((rank, w));
                        break;
                    }
                }
            }
        }
        candidates.sort_unstable_by_key(|(rank, _)| *rank);
        a.waiting = candidates
            .into_iter()
            .map(|(_, w)| w)
            .find(|w| connected(&w.slots().map(|s| s.point).collect()));
    }
    // Planting belongs near a separate public door, outside the reading area
    // and its seat approaches. The pot occupies one real collision tile.
    let mut best = None;
    for &p in free.iter().filter(|_| plant) {
        if distance(p, a.public_door) < 5
            || distance(p, a.public_door) > 16
            || a.waiting
                .as_ref()
                .is_some_and(|w| w.slots().any(|s| distance(s.point, p) < 6))
        {
            continue;
        }
        if !doors.iter().any(|q| distance(p, *q) == 2) {
            continue;
        }
        for facing in 0..4 {
            if f.cell(step(p, facing + 2, 1)) != Some(FloorCellKind::Wall)
                || !(1..=2).all(|n| free.contains(&step(p, facing, n)))
            {
                continue;
            }
            let rank = (
                distance(p, a.public_door),
                sample(seed, 0x617a_ca11, p.x, p.y),
                p,
            );
            if best.as_ref().is_none_or(|(r, _)| rank < *r) {
                best = Some((
                    rank,
                    PropSlot {
                        point: p,
                        role: PropRole::PottedFicus,
                        facing,
                    },
                ));
            }
        }
    }
    a.hall_plant = best.map(|(_, p)| p);
    if let Some(p) = a.hall_plant {
        let occupied = a
            .waiting
            .iter()
            .flat_map(ClinicalWaiting::slots)
            .map(|s| s.point)
            .chain([p.point])
            .collect();
        if !connected(&occupied) {
            a.hall_plant = None;
        }
    }
    f.props
        .extend(a.waiting.iter().flat_map(ClinicalWaiting::slots));
    f.props.extend(a.hall_plant);
    f.props.sort_unstable_by_key(|p| p.point);
}
