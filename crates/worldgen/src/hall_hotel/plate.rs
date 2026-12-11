use super::{HallHotelProgram as Program, HallHotelSite, HallHotelSpace as Space, add, p};
use crate::hotel::{HotelGuest, HotelKitchenStation};
use crate::storeys::{FloorCell, FloorCellKind, FloorEdge, FloorEdgeKind, FloorPlan};
use crate::{Point, PropRole, PropSlot, sample};
use std::collections::BTreeMap;

const CARDINAL: [Point; 4] = [p(0, -1), p(1, 0), p(0, 1), p(-1, 0)];
const BAY: u64 = 0x564a_ef22_31cc_758b;
const DRESS: u64 = 0x799b_e332_561c_f5cd;

fn within(q: Point, x: std::ops::Range<i32>, y: std::ops::Range<i32>) -> bool {
    x.contains(&q.x) && y.contains(&q.y)
}

/// A bay is expressed from its corridor wall. Depth always increases into the
/// guest room, so the same bathroom and door assembly fits a transverse wing.
#[derive(Clone, Copy)]
pub(super) struct Bay {
    index: u8,
    origin: Point,
    along: Point,
    away: Point,
    width: i32,
    depth: i32,
    bath_start: i32,
    offset_bath: bool,
    entry_u: i32,
}
impl Bay {
    fn at(&self, u: i32, d: i32) -> Point {
        add(add(self.origin, self.along, u), self.away, d)
    }
    fn role(&self, q: Point) -> Option<Space> {
        let x = q.x - self.origin.x;
        let y = q.y - self.origin.y;
        let u = x * self.along.x + y * self.along.y;
        let d = x * self.away.x + y * self.away.y;
        if !(0..self.width).contains(&u) || !(0..self.depth).contains(&d) {
            return None;
        }
        let enclosure = self.bath_start - i32::from(self.offset_bath);
        Some(if u < 2 && (enclosure..enclosure + 3).contains(&d) {
            Space::Bath { index: self.index }
        } else {
            Space::Guest { index: self.index }
        })
    }
    pub(super) fn entry(&self) -> Point {
        self.at(self.entry_u, 0)
    }
    pub(super) fn bath_door(&self) -> Point {
        self.at(1, self.bath_start + 1)
    }
    pub(super) fn guest(&self, site: &HallHotelSite, seed: u64, level: i8) -> HotelGuest {
        let entrance = site.world(self.entry());
        HotelGuest {
            level,
            index: self.index,
            entrance,
            outside: site.world(self.at(self.entry_u, -1)),
            bath_door: site.world(self.bath_door()),
            bath_approach: site.world(self.at(2, self.bath_start + 1)),
            furnishing: (sample(seed, DRESS ^ level as u64, entrance.x, entrance.y) % 8) as u8,
            terrace_door: None,
        }
    }
    fn furnish(
        &self,
        site: &HallHotelSite,
        seed: u64,
        level: i8,
        place: &mut impl FnMut(Point, Point, PropRole),
    ) {
        use PropRole::*;
        let style = self.guest(site, seed, level).furnishing;
        let end = self.width - 1;
        let bed_depth = if style & 1 == 0 {
            self.depth - 1
        } else {
            self.depth - 3
        };
        let table_depth = if style & 1 == 0 {
            self.depth - 3
        } else {
            self.depth - 1
        };
        let mut slot =
            |u, d, direction, role| place(self.at(u, d), self.at(u + direction, d), role);
        slot(0, self.bath_start + 1, 1, Counter);
        slot(end, bed_depth, -1, Cot);
        if site.program == Program::Compact32 && self.depth > 6 {
            slot(3, self.depth - 2, -1, Cot);
        }
        slot(end, table_depth, -1, Table);
        slot(end, 0, -1, Chair);
        slot(0, 0, 1, if style & 2 == 0 { Shelf } else { Lamp });
        if style & 4 != 0 {
            slot(0, self.bath_start, 1, Counter);
        }
    }
}

pub(super) struct Plate {
    program: Program,
    draw: u64,
    level: i8,
    pub(super) bays: Vec<Bay>,
}
impl Plate {
    pub(super) fn new(program: Program, draw: u64, level: i8) -> Self {
        let mut plate = Self {
            program,
            draw,
            level,
            bays: Vec::with_capacity(12),
        };
        for index in 0..12 {
            if level == 0
                && match program {
                    Program::Compact32 => matches!(index, 1 | 4 | 9 | 10),
                    Program::Dining34 => matches!(index, 7 | 8),
                }
            {
                continue;
            }
            plate.bays.push(plate.bay(index));
        }
        plate
    }
    fn bay(&self, index: u8) -> Bay {
        let upper = self.level > 0;
        let (mut origin, mut along, away, width, depth) = match self.program {
            Program::Compact32 if index >= 8 => {
                let east = index >= 10;
                let short = 8 + (self.draw % 4) as u8;
                (
                    p(if east { 16 } else { 13 }, 8 + 6 * i32::from(index % 2)),
                    p(0, 1),
                    p(if east { 1 } else { -1 }, 0),
                    6,
                    if !upper {
                        6
                    } else if index == short {
                        8
                    } else {
                        9
                    },
                )
            }
            Program::Compact32 => {
                let left = [0, 6, 18, 24][usize::from(index % 4)];
                let rear = index >= 4;
                (
                    p(left, if rear { 22 } else { 5 }),
                    p(1, 0),
                    p(0, if rear { 1 } else { -1 }),
                    6,
                    6,
                )
            }
            Program::Dining34 => {
                let col = usize::from(index % 6);
                let left = [3, 9, 15, 27, 33, 39][col];
                let rear = index >= 6;
                let broad = upper && index == if self.draw & 1 == 0 { 0 } else { 5 };
                let start = left - if broad && col == 0 { 2 } else { 0 };
                (
                    p(start, if rear { 11 } else { 7 }),
                    p(1, 0),
                    p(0, if rear { 1 } else { -1 }),
                    if broad { 8 } else { 6 },
                    8,
                )
            }
        };
        // The shallow grade rooms in the transverse wings enter from the
        // opposite side of their replacement's bath/door assembly upstairs.
        let reversed_at_grade = self.program == Program::Compact32 && !upper && index >= 8;
        let mirrored = sample(self.draw, BAY, i32::from(index), 0) & 1 != 0;
        if mirrored ^ reversed_at_grade {
            origin = add(origin, along, width - 1);
            along = p(-along.x, -along.y);
        }
        // A building orders repeated bath/entry assemblies together. Individual
        // bays may reverse one; unusual wider and deeper rooms keep their own span.
        let bath_start = if self.draw & 2 == 0 { 1 } else { depth - 3 };
        // The wider restaurant corner room takes spare frontage at the outside
        // end of its wing. Register its threshold on the narrow room below.
        let added_before_entry = if width > 6 && matches!((index, along.x), (0, 1) | (5, -1)) {
            width - 6
        } else {
            0
        };
        let entry_u = 2 + ((self.draw >> 2) & 1) as i32 + added_before_entry;
        // One deep transverse suite places its bath door at the end of the long
        // bath wall. Its corridor threshold and the other deep suites keep the
        // same longitudinal registration on both guest storeys.
        let offset_bath = self.program == Program::Compact32
            && upper
            && index == 8 + ((self.draw % 4 + 1) % 4) as u8;
        Bay {
            index,
            origin,
            along,
            away,
            width,
            depth,
            bath_start,
            offset_bath,
            entry_u,
        }
    }
    pub(super) fn lanes(&self) -> [(Point, Point); 2] {
        match self.program {
            Program::Compact32 => {
                let reverse = self.draw & 8 != 0;
                let y = if reverse { 5 } else { 1 };
                let d = p(0, if reverse { -1 } else { 1 });
                [(p(14, y), d), (p(15, y), d)]
            }
            Program::Dining34 => {
                let y = 9 + (self.draw >> 3 & 1) as i32;
                [(p(1, y), p(1, 0)), (p(46, 19 - y), p(-1, 0))]
            }
        }
    }
    pub(super) fn opening(&self, q: Point) -> bool {
        self.level > 0
            && self
                .lanes()
                .into_iter()
                .any(|(a, d)| (1..4).any(|i| add(a, d, i) == q))
    }
    pub(super) fn role(&self, q: Point) -> Option<Space> {
        self.bays
            .iter()
            .find_map(|bay| bay.role(q))
            .or_else(|| match self.program {
                Program::Compact32 => self.compact_common(q),
                Program::Dining34 => self.dining_common(q),
            })
    }
    fn compact_common(&self, q: Point) -> Option<Space> {
        use Space::*;
        let grade = self.level == 0;
        let gallery = if grade { 0..30 } else { 2..28 };
        if grade {
            if within(q, 6..12, 0..6) {
                return Some(if within(q, 6..8, 0..3) {
                    StaffBath
                } else {
                    Kitchen
                });
            }
            if within(q, 0..6, 22..28) && !(q.x < 3 && q.y == 27) {
                return Some(Office);
            }
            if within(q, 5..14, 14..20) {
                return Some(if q.x < 9 { Laundry } else { Hall });
            }
            if within(q, 16..25, 8..14) {
                return Some(if within(q, 22..25, 8..13) {
                    Storage
                } else {
                    Hall
                });
            }
            // Leave two short notches at the ends of the wider grade galleries.
            if q.y == 20 && q.x < 5 || q.y == 7 && q.x >= 25 {
                return None;
            }
        }
        if gallery.contains(&q.x) && ((6..8).contains(&q.y) || (20..22).contains(&q.y))
            || within(q, 13..17, 0..6)
            || within(q, 14..16, 8..20)
            || within(q, 14..16, 22..if grade { 28 } else { 27 })
        {
            Some(Hall)
        } else {
            None
        }
    }
    fn dining_common(&self, q: Point) -> Option<Space> {
        use Space::*;
        if within(q, 0..48, 8..11) {
            return Some(Hall);
        }
        if self.level == 0 {
            let vestibule = within(q, 21..27, 0..8) && !(q.y < 3 && matches!(q.x, 21 | 26));
            if vestibule || within(q, 21..27, 11..20) {
                return Some(Hall);
            }
            if within(q, 9..21, 11..19) {
                return Some(if within(q, 9..13, 14..19) {
                    Kitchen
                } else {
                    Dining
                });
            }
            if within(q, 0..3, 1..8) && q != p(0, 1) {
                return Some(Office);
            }
            if within(q, 45..48, 6..8) {
                return Some(StaffBath);
            }
        } else {
            if within(q, 22..25, 0..8) {
                return Some(Hall);
            }
            let utility = within(q, 21..27, 11..15) || within(q, 21..23, 15..16);
            if utility {
                return Some(if self.level == 1 { Laundry } else { Kitchen });
            }
            if self.level == 2 {
                if within(q, 21..27, 15..20) || within(q, 20..28, 19..20) {
                    return Some(StaffLiving);
                }
                if within(q, 0..3, 11..20) && q != p(0, 17) {
                    return Some(if q.y >= 18 { StaffBath } else { StaffRest });
                }
            }
        }
        None
    }
    fn service_doors(&self) -> Vec<(Point, Point)> {
        match (self.program, self.level) {
            (Program::Compact32, 0) => vec![
                (p(10, 5), p(10, 6)),
                (p(7, 1), p(8, 1)),
                (p(3, 22), p(3, 21)),
                (p(8, 17), p(9, 17)),
                (p(22, 10), p(21, 10)),
            ],
            (Program::Dining34, 0) => vec![
                (p(15, 11), p(15, 10)),
                (p(12, 15), p(13, 15)),
                (p(1, 7), p(1, 8)),
                (p(46, 7), p(46, 8)),
            ],
            (Program::Dining34, 1) => vec![(p(23, 11), p(23, 10))],
            (Program::Dining34, 2) => vec![
                (p(23, 11), p(23, 10)),
                (p(25, 15), p(25, 14)),
                (p(1, 11), p(1, 10)),
                (p(1, 18), p(1, 17)),
            ],
            _ => Vec::new(),
        }
    }
    pub(super) fn compile(&self, site: &HallHotelSite, seed: u64) -> FloorPlan {
        let (width, depth) = self.program.dimensions();
        let roles: Vec<_> = (0..depth)
            .flat_map(|y| (0..width).map(move |x| self.role(p(x, y))))
            .collect();
        let role = |at: Point| {
            within(at, 0..width, 0..depth)
                .then(|| roles[(at.y * width + at.x) as usize])
                .flatten()
        };
        let mut cells = Vec::new();
        let mut edges = BTreeMap::new();
        for y in 0..depth {
            for x in 0..width {
                let a = p(x, y);
                let Some(space) = role(a) else {
                    continue;
                };
                let point = site.world(a);
                cells.push(FloorCell {
                    point,
                    kind: if self.opening(a) {
                        FloorCellKind::Opening
                    } else {
                        FloorCellKind::Room(space.room_kind())
                    },
                });
                for d in CARDINAL {
                    let b = add(a, d, 1);
                    let next = role(b);
                    if next == Some(space) || next.is_some() && b < a {
                        continue;
                    }
                    let window = next.is_none()
                        && matches!(
                            space,
                            Space::Guest { .. }
                                | Space::Hall
                                | Space::Dining
                                | Space::Office
                                | Space::StaffLiving
                        )
                        && (x + y + (self.draw % 5) as i32).rem_euclid(5) < 2;
                    let e = FloorEdge::new(
                        point,
                        site.world(b),
                        if window {
                            FloorEdgeKind::Window
                        } else {
                            FloorEdgeKind::Wall
                        },
                    );
                    edges.insert((e.a, e.b), e);
                }
            }
        }
        let mut door = |a, b| {
            let e = FloorEdge::new(a, b, FloorEdgeKind::Door { anchor: a });
            edges.insert((e.a, e.b), e);
        };
        for (a, b) in self.service_doors() {
            door(site.world(a), site.world(b));
        }
        if self.level == 0 {
            for (a, b) in site.exterior_doors(seed) {
                door(a, b);
            }
        }
        for bay in &self.bays {
            let g = bay.guest(site, seed, self.level);
            door(g.entrance, g.outside);
            door(g.bath_door, g.bath_approach);
        }
        let mut props = Vec::new();
        let mut place = |a: Point, b: Point, role| {
            let point = site.world(a);
            let dest = site.world(b);
            let d = p(dest.x - point.x, dest.y - point.y);
            let facing = CARDINAL
                .iter()
                .position(|v| *v == d)
                .expect("cardinal fixture face") as u8;
            props.push(PropSlot {
                point,
                role,
                facing,
            });
        };
        for bay in &self.bays {
            bay.furnish(site, seed, self.level, &mut place);
        }
        self.furnish_common(&mut place);
        props.sort_unstable_by_key(|slot| slot.point);
        cells.sort_unstable_by_key(|cell| cell.point);
        FloorPlan {
            level: self.level,
            cells,
            edges: edges.into_values().collect(),
            props,
        }
    }
    fn furnish_common(&self, place: &mut impl FnMut(Point, Point, PropRole)) {
        use PropRole::*;
        let mut slot = |x, y, dx, dy, role| place(p(x, y), p(x + dx, y + dy), role);
        match (self.program, self.level) {
            (Program::Compact32, 0) => {
                for x in 8..12 {
                    slot(x, 0, 0, 1, Counter);
                }
                slot(6, 1, 1, 0, Counter);
                slot(4, 26, 0, -1, Table);
                slot(3, 25, 1, 0, Shelf);
                slot(1, 24, 1, 0, Chair);
                for y in [15, 17, 19] {
                    slot(5, y, 1, 0, Counter);
                }
                for y in [9, 11] {
                    slot(24, y, -1, 0, Shelf);
                }
            }
            (Program::Dining34, 0) => {
                for (q, _, d) in STATIONS {
                    place(q, add(q, d, 1), Counter);
                }
                for (x, y) in [(11, 12), (15, 13), (18, 12), (15, 17), (19, 16)] {
                    place(p(x, y), p(x, y + 1), Table);
                    place(p(x - 1, y), p(x - 1, y + 1), Chair);
                    place(p(x + 1, y), p(x + 1, y + 1), Chair);
                }
                place(p(0, 4), p(1, 4), Table);
                place(p(2, 3), p(1, 3), Chair);
                place(p(47, 6), p(46, 6), Counter);
                for x in [21, 22, 23] {
                    place(p(x, 5), p(x, 4), Counter);
                }
            }
            (Program::Dining34, 1) => {
                for x in [21, 23, 25] {
                    slot(x, 14, 0, -1, Counter);
                }
            }
            (Program::Dining34, 2) => {
                for x in [21, 23, 25] {
                    slot(x, 13, 0, -1, Counter);
                }
                slot(23, 18, 0, -1, Table);
                slot(26, 18, -1, 0, Chair);
                slot(0, 13, 1, 0, Cot);
                slot(2, 16, -1, 0, Shelf);
                slot(0, 19, 1, 0, Counter);
            }
            _ => {}
        }
    }
}

const STATIONS: [(Point, HotelKitchenStation, Point); 4] = [
    (p(9, 16), HotelKitchenStation::Sink, p(1, 0)),
    (p(9, 18), HotelKitchenStation::Range, p(1, 0)),
    (p(12, 18), HotelKitchenStation::Fridge, p(0, -1)),
    (p(11, 14), HotelKitchenStation::Prep, p(0, 1)),
];
pub(super) fn station(q: Point) -> Option<HotelKitchenStation> {
    STATIONS
        .iter()
        .find_map(|&(point, kind, _)| (point == q).then_some(kind))
}
