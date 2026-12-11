mod commercial;

pub(super) const REAR_SERVICE_THRESHOLD: (Point, Point) = (Point::new(64, 39), Point::new(64, 40));
pub(super) const KITCHEN_SERVICE_THRESHOLD: (Point, Point) =
    (Point::new(64, 24), Point::new(64, 25));
mod upper;
use super::{HotelGuest, HotelProgram, HotelSite, HotelSpace};
use crate::storeys::{FloorCell, FloorCellKind, FloorEdge, FloorEdgeKind, FloorPlan};
use crate::{Point, PropRole, PropSlot, sample};
use std::collections::BTreeMap;

pub(super) const WIDTH: i32 = 76;
pub(super) const DEPTH: i32 = 40;
const CARDINAL: [Point; 4] = [
    Point::new(0, -1),
    Point::new(1, 0),
    Point::new(0, 1),
    Point::new(-1, 0),
];
const DRESS: u64 = 0x78a1_144a_191f_7938;
const BAYS: u64 = 0x3ed6_b329_234e_a607;
const fn p(x: i32, y: i32) -> Point {
    Point::new(x, y)
}

#[derive(Clone, Copy)]
pub(super) struct Bay {
    index: u8,
    left: i32,
    width: i32,
    private_area: i32,
    balcony_depth: i32,
    rear: bool,
    facade_y: i32,
    mirrored: bool,
    bath_length: i32,
    pub(super) active: bool,
    pub(super) terrace: bool,
}
impl Bay {
    fn at(&self, u: i32, d: i32) -> Point {
        p(
            self.left + if self.mirrored { self.width - 1 - u } else { u },
            self.facade_y + if self.rear { d } else { -d },
        )
    }
    fn depth_at(&self, u: i32) -> i32 {
        self.private_area / self.width + i32::from(u < self.private_area % self.width)
    }
    fn role(&self, point: Point) -> Option<HotelSpace> {
        let depth = if self.rear {
            point.y - self.facade_y
        } else {
            self.facade_y - point.y
        };
        let u = if self.mirrored {
            self.left + self.width - 1 - point.x
        } else {
            point.x - self.left
        };
        let private_depth = self.depth_at(u);
        if self.terrace && (private_depth..private_depth + self.balcony_depth).contains(&depth) {
            return Some(HotelSpace::Balcony { index: self.index });
        }
        if !(0..private_depth).contains(&depth) {
            return None;
        }
        if !self.active {
            return Some(HotelSpace::Lounge);
        }
        if u < 2 && (1..1 + self.bath_length).contains(&depth) {
            Some(HotelSpace::Bath { index: self.index })
        } else {
            Some(HotelSpace::Guest { index: self.index })
        }
    }
    fn furnishing(&self, seed: u64, site: &HotelSite, level: i8) -> u8 {
        let at = site.world(self.at(self.width - 2, 0));
        (sample(seed, DRESS ^ (level as u64), at.x, at.y) % 8) as u8
    }
    pub(super) fn guest(&self, site: &HotelSite, seed: u64, level: i8) -> HotelGuest {
        let at = |u, d| site.world(self.at(u, d));
        HotelGuest {
            level,
            index: self.index,
            entrance: at(self.width - 2, 0),
            outside: at(self.width - 2, -1),
            bath_door: at(1, 2),
            bath_approach: at(2, 2),
            furnishing: self.furnishing(seed, site, level),
            terrace_door: self
                .terrace
                .then(|| (at(2, self.depth_at(2) - 1), at(2, self.depth_at(2)))),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Plate {
    draw: u64,
    pub level: i8,
    family: i32,
    version: u32,
}
impl Plate {
    pub(super) fn new(draw: u64, level: i8, version: u32) -> Self {
        let family = match level {
            3 | 4 => 3,
            5 | 6 => 5,
            _ => i32::from(level),
        };
        Self {
            draw,
            level,
            family,
            version,
        }
    }
    fn revised(&self) -> bool {
        self.version >= crate::regional::HOTEL_INTERIOR_REGION_GENERATOR_VERSION
    }
    fn extent(&self, q: Point) -> bool {
        let (x, y) = (q.x, q.y);
        if !(0..WIDTH).contains(&x) || !(0..DEPTH).contains(&y) {
            return false;
        }
        let side = x.min(WIDTH - 1 - x);
        let end = y.min(DEPTH - 1 - y);
        match self.level {
            0 => side + end >= 2,
            1 => {
                (4..72).contains(&x) && (16..25).contains(&y)
                    || (24..52).contains(&x) && (3..37).contains(&y)
                    || (21..55).contains(&x) && (6..9).contains(&y)
            }
            2 => side + end >= 1,
            3 | 4 => (1..75).contains(&x) && (4..36).contains(&y) && !(side == 1 && end == 4),
            5 | 6 => (1..75).contains(&x) && (5..35).contains(&y) || (17..23).contains(&y),
            7 => (33..37).contains(&(x - self.shift())) && (12..17).contains(&y),
            _ => false,
        }
    }
    fn wing(&self, x: i32, rear: bool) -> Option<usize> {
        let right = match x {
            1..31 => false,
            40..75 => true,
            _ => return None,
        };
        Some(usize::from(right) + 2 * usize::from(rear))
    }
    fn counts(&self) -> [u8; 4] {
        let mut counts = match self.family {
            2 => [6, 7, 6, 7],
            3 => [6; 4],
            5 => {
                let mut counts = [6; 4];
                counts[((self.draw >> 4) % 4) as usize] = 5;
                counts
            }
            _ => return [0; 4],
        };
        match HotelProgram::from_draw(self.draw) {
            HotelProgram::Grand => {}
            HotelProgram::BroadSuites => counts.iter_mut().for_each(|n| *n -= 1),
            HotelProgram::CornerWings => {
                let first = ((self.draw >> 8) & 1) as usize;
                counts[first] -= 1;
                counts[3 - first] -= 1;
            }
        }
        counts
    }
    fn bay(&self, wing: usize, column: u8) -> Bay {
        let counts = self.counts();
        let count = i32::from(counts[wing]);
        let index = counts[..wing].iter().sum::<u8>() + column;
        let (left, span) = if wing.is_multiple_of(2) {
            (1, 30)
        } else {
            (40, 35)
        };
        let rear = wing >= 2;
        // Give a corner suite the first share of spare frontage, then distribute
        // the remaining squares along the wing. All bay widths remain usable.
        let minimum = if self.family == 2 { 4 } else { 5 };
        let spare = span - count * minimum;
        let corner = sample(self.draw, BAYS, self.family, 40 + wing as i32) % (count as u64);
        let bonus = spare.min(3);
        let split = |i: i32| {
            left + minimum * i + i * (spare - bonus) / count + i32::from(i > corner as i32) * bonus
        };
        let start = split(i32::from(column));
        let width = split(i32::from(column) + 1) - start;
        let draw = sample(self.draw, BAYS, self.family, i32::from(index) + 97);

        let rank = (u32::from(index)
            + ((self.draw >> 17) % u64::from(counts.iter().sum::<u8>())) as u32)
            % u32::from(counts.iter().sum::<u8>());
        // Where a wing carries a balcony bank, two squares of the broad hall
        // move into that bank's room depth. The opposite gallery stays open.
        let long_bank = rear == (wing.is_multiple_of(2) ^ (self.draw & 1 != 0));
        let balcony_rooms = if HotelProgram::from_draw(self.draw) == HotelProgram::BroadSuites {
            4
        } else {
            5
        };
        let reaches_balcony =
            self.family == 3 && long_bank || self.family == 5 && rank < balcony_rooms;
        let extension = 2 * i32::from(reaches_balcony);
        let facade_y = if rear { 22 - extension } else { 17 + extension };
        let span = match self.family {
            2 => 18,
            3 => 14,
            _ => 13,
        };
        // Select an area rather than a fixed depth. A partial final row leaves
        // a window recess; a broad corner bay can accommodate a larger room.
        let band = (draw >> 13) % 20;
        let target = if self.family == 2 {
            match band {
                0..3 => 56,
                3..13 => 64,
                13..17 => 88,
                17 => 80,
                18 => 104,
                _ => 120,
            }
        } else {
            match band {
                0 => 40,
                1..4 => 56,
                4..14 => 64,
                14 => 76,
                15..17 => 84,
                17 => 96,
                18 => 104,
                _ => 128,
            }
        };
        let span = span + extension;
        let balcony_depth = if reaches_balcony {
            let minimum = (15 + width - 1) / width;
            let requested = (18 + (draw % 18) as i32 + width - 1) / width;
            requested
                .min(span - (target + width - 1) / width)
                .max(minimum)
        } else {
            0
        };
        let private_area = target.clamp(7 * width, (span - balcony_depth) * width);
        Bay {
            index,
            left: start,
            width,
            private_area,
            balcony_depth,
            rear,
            facade_y,
            mirrored: draw & 1 != 0,
            bath_length: if draw & 6 == 0 { 4 } else { 3 },
            terrace: reaches_balcony && self.level != 4,
            active: self.level != 6 || rank != balcony_rooms,
        }
    }
    pub(super) fn bays(&self) -> impl Iterator<Item = Bay> + '_ {
        self.counts()
            .into_iter()
            .enumerate()
            .flat_map(move |(wing, n)| (0..n).map(move |i| self.bay(wing, i)))
    }
    pub(super) fn bay_at(&self, point: Point) -> Option<Bay> {
        if !(2..=6).contains(&self.level) {
            return None;
        }
        let wing = self.wing(point.x, point.y >= 20)?;
        (0..self.counts()[wing])
            .map(|i| self.bay(wing, i))
            .find(|b| (b.left..b.left + b.width).contains(&point.x))
    }
    fn core(&self, point: Point) -> bool {
        (32..39).contains(&point.x) && ((10..18).contains(&point.y) || (22..30).contains(&point.y))
    }
    pub(super) fn space(&self, point: Point) -> Option<HotelSpace> {
        use HotelSpace::*;
        if let Some(fit) = self.fitted_upper() {
            return fit.role(point);
        }
        if !self.extent(point) {
            return None;
        }
        let (x, y) = (point.x, point.y);
        if self.level == 0 {
            if self.revised() {
                return Some(self.commercial_space(point));
            }
            return Some(match (x, y) {
                (0..22, 0..20) => Bar,
                (0..22, _) => Storage,
                (52..76, 0..22) => Dining,
                (52..76, _) => Kitchen,
                (_, 28..40) => Staff,
                _ => Lobby,
            });
        }
        if self.core(point) || self.level == 7 {
            return Some(Stairwell);
        }
        if self.level == 1 {
            return Some(if !(23..53).contains(&x) {
                Lounge
            } else {
                Transfer
            });
        }
        if let Some(b) = self.bay_at(point)
            && let Some(s) = b.role(point)
        {
            return Some(s);
        }
        if (18..22).contains(&y) {
            return Some(Hall);
        }
        Some(if !(31..40).contains(&x) {
            Terrace
        } else {
            Lounge
        })
    }
    fn shift(&self) -> i32 {
        ((self.draw >> 12) % 2) as i32
    }
    pub(super) fn gates(&self) -> Vec<(Point, Point)> {
        if !(1..=6).contains(&self.level) {
            return Vec::new();
        }
        let x = 36 + self.shift();
        vec![(p(x, 17), p(x, 18)), (p(x, 22), p(x, 21))]
    }
    fn flights(&self) -> impl Iterator<Item = (Point, i32)> {
        let shift = self.shift();
        let (flights, count) = match self.level {
            0 => ([(p(32, 4), 1), (p(37, 4), 1), (p(47, 32), -1)], 3),
            1..=5 => (
                [
                    (p(33 + shift, 12), 1),
                    (p(33 + shift, 27), -1),
                    (p(0, 0), 0),
                ],
                2,
            ),
            6 => ([(p(33 + shift, 12), 1), (p(0, 0), 0), (p(0, 0), 0)], 1),
            _ => ([(p(0, 0), 0); 3], 0),
        };
        flights
            .into_iter()
            .take(count)
            .flat_map(|(a, step)| [(a, step), (p(a.x + 1, a.y), step)])
    }
    pub(super) fn departures(&self) -> impl Iterator<Item = (Point, i32)> {
        self.flights()
    }
    pub(super) fn opening(&self, point: Point) -> bool {
        if self.level == 0 {
            return false;
        }
        Self::new(self.draw, self.level - 1, self.version)
            .flights()
            .any(|(a, step)| a.x == point.x && (1..4).contains(&((point.y - a.y) * step)))
    }
    pub(super) fn compile(&self, site: &HotelSite, seed: u64) -> FloorPlan {
        use HotelSpace::*;
        let mut cells = Vec::new();
        let mut edges = BTreeMap::new();
        let fitted = self.fitted_upper();
        // Calculate semantics once for all neighbor comparisons on this floor.
        let spaces: Vec<_> = (0..DEPTH)
            .flat_map(|y| {
                (0..WIDTH).map({
                    let fitted = &fitted;
                    move |x| match fitted {
                        Some(fit) => fit.role(p(x, y)),
                        None => self.space(p(x, y)),
                    }
                })
            })
            .collect();
        let get = |a: Point| {
            if (0..WIDTH).contains(&a.x) && (0..DEPTH).contains(&a.y) {
                spaces[(a.y * WIDTH + a.x) as usize]
            } else {
                None
            }
        };
        let common = |s| matches!(s, Transfer | Lounge | Hall | Terrace);
        for y in 0..DEPTH {
            for x in 0..WIDTH {
                let a = p(x, y);
                let Some(space) = get(a) else { continue };
                let at = site.world(a);
                let kind = if self.opening(a) {
                    FloorCellKind::Opening
                } else {
                    FloorCellKind::Room(space.room_kind())
                };
                cells.push(FloorCell { point: at, kind });
                for d in CARDINAL {
                    let b = p(x + d.x, y + d.y);
                    let next = get(b);
                    let same_room = if let Some(fit) = &fitted {
                        fit.connected(a, b)
                    } else if self.revised() && self.level == 0 {
                        self.commercial_connection(a, b, space, next)
                    } else {
                        next == Some(space) || common(space) && next.is_some_and(common)
                    };
                    if same_room || next.is_some() && b < a {
                        continue;
                    }
                    let window =
                        matches!(space, Lobby | Dining | Bar | Guest { .. } | Hall | Lounge)
                            && (next.is_none() || matches!(next, Some(Terrace)))
                            && (x + y).rem_euclid(5) < 2;
                    let edge = FloorEdge::new(
                        at,
                        site.world(b),
                        if window {
                            FloorEdgeKind::Window
                        } else {
                            FloorEdgeKind::Wall
                        },
                    );
                    edges.insert((edge.a, edge.b), edge);
                }
            }
        }
        let mut door = |a, b| {
            let e = FloorEdge::new(a, b, FloorEdgeKind::Door { anchor: a });
            edges.insert((e.a, e.b), e);
        };
        if self.level == 0 && self.revised() {
            for (a, b) in self.commercial_doors() {
                door(site.world(a), site.world(b))
            }
        } else if self.level == 0 {
            for x in [8, 26, 27, 37, 38, 46, 47, 65] {
                door(site.world(p(x, 0)), site.world(p(x, -1)))
            }
            for (a, b) in [
                (p(21, 11), p(22, 11)),
                (p(52, 10), p(51, 10)),
                (p(10, 20), p(10, 19)),
                (p(42, 28), p(42, 27)),
                (p(61, 22), p(61, 21)),
                (p(52, 31), p(51, 31)),
                (p(0, 30), p(-1, 30)),
                (p(64, 39), p(64, 40)),
            ] {
                door(site.world(a), site.world(b));
            }
        }
        if let Some(fit) = &fitted {
            for &(a, b) in &fit.doors {
                door(site.world(a), site.world(b))
            }
        }
        for (a, b) in self.gates() {
            door(site.world(a), site.world(b))
        }
        for bay in self.bays().filter(|b| b.active) {
            let g = bay.guest(site, seed, self.level);
            door(g.entrance, g.outside);
            door(g.bath_door, g.bath_approach);
            if let Some((a, b)) = g.terrace_door {
                door(a, b)
            }
        }
        cells.sort_unstable_by_key(|c| c.point);
        FloorPlan {
            level: self.level,
            cells,
            edges: edges.into_values().collect(),
            props: self.furnish(site, seed),
        }
    }
    fn furnish(&self, site: &HotelSite, seed: u64) -> Vec<PropSlot> {
        use PropRole::*;
        let mut props = Vec::new();
        let mut place = |a: Point, b: Point, role| {
            let point = site.world(a);
            let dest = site.world(b);
            let delta = p(dest.x - point.x, dest.y - point.y);
            let facing = CARDINAL.iter().position(|dir| *dir == delta).unwrap() as u8;
            props.push(PropSlot {
                point,
                role,
                facing,
            })
        };
        if self.level == 0 && self.revised() {
            self.furnish_commercial(&mut place);
        } else if self.level == 0 {
            // Commercial tenants share the lobby frontage, each with dedicated
            // work aisles. Keep public door approaches and stair runs clear.
            for x in 24..30 {
                place(p(x, 11), p(x, 10), Counter)
            }
            for y in 12..15 {
                place(p(24, y), p(25, y), Counter)
            }
            for y in 4..13 {
                place(p(5, y), p(6, y), Counter)
            }
            for y in (4..13).step_by(2) {
                place(p(7, y), p(6, y), Chair)
            }
            for (x, y) in [
                (13, 5),
                (16, 11),
                (11, 15),
                (30, 19),
                (45, 19),
                (28, 24),
                (45, 24),
            ] {
                place(p(x, y), p(x + 1, y), Table);
                place(p(x - 1, y), p(x, y), Chair);
                place(p(x + 1, y), p(x, y), Chair);
            }
            for x in [57, 63, 70] {
                for y in [4, 10, 16] {
                    let center = p(x, y);
                    place(center, p(x + 1, y), Table);
                    place(p(x - 1, y), center, Chair);
                    place(p(x + 1, y), center, Chair);
                    if sample(self.draw, DRESS, x, y) & 1 != 0 {
                        place(p(x, y - 1), center, Chair);
                        place(p(x, y + 1), center, Chair);
                    }
                }
            }
            for x in [55, 64, 71] {
                for y in 25..30 {
                    place(p(x, y), p(x + 1, y), Counter)
                }
            }
            for x in [4, 10, 16] {
                for y in 24..28 {
                    place(p(x, y), p(x + 1, y), Shelf)
                }
            }
            for (x, y) in [(28, 32), (37, 34), (43, 32)] {
                place(p(x, y), p(x, y + 1), Table);
                place(p(x, y + 1), p(x, y), Chair)
            }
        } else if self.level == 1 {
            for (x, y, role) in [
                (9, 18, Chair),
                (9, 19, Table),
                (10, 19, Chair),
                (65, 19, Table),
                (66, 19, Chair),
                (27, 11, Shelf),
                (43, 17, Chair),
                (43, 18, Table),
            ] {
                place(p(x, y), p(x + 1, y), role)
            }
        }
        if let Some(fit) = self.fitted_upper() {
            for &(at, toward, role) in &fit.props {
                place(at, toward, role)
            }
        }
        for b in self.bays() {
            if !b.active {
                place(b.at(1, 5), b.at(2, 5), Table);
                place(b.at(1, 6), b.at(2, 6), Chair);
                continue;
            }
            let style = b.furnishing(seed, site, self.level);
            let side = if style & 1 == 0 { 0 } else { b.width - 1 };
            let other = b.width - 1 - side;
            let mut slot =
                |u, v, role| place(b.at(u, v), b.at(if u == 0 { 1 } else { u - 1 }, v), role);
            slot(0, 2, Counter);
            slot(side, 5, Cot);
            slot(other, 0, Chair);
            slot(other, 5, if style & 2 != 0 { Table } else { Shelf });
            if style & 4 != 0 {
                slot(b.width - 1, 2, Lamp)
            }
        }
        props.sort_unstable_by_key(|pr| pr.point);
        props
    }
}
