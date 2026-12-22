//! Fit public rooms from a continuous hall, after reserving private suites,
//! balcony railings and both stair enclosures. Unfitted area stays off the floor.
use super::{CARDINAL, DEPTH, Plate, WIDTH, p};
use crate::hotel::HotelSpace;
use crate::{Point, PropRole, sample};
use std::cell::RefCell;
use std::collections::{BTreeSet, VecDeque};
use std::rc::Rc;

const PROGRAM: u64 = 0x922c_161f_69df_48ba;
const HALL: u16 = 1;
const CORE: u16 = 2;
const LOGGIA: u16 = 3;
const CONVERTED_LOUNGE: u16 = 4;

#[derive(Clone, Copy)]
struct Zone {
    role: HotelSpace,
    id: u16,
}
pub(super) struct Upper {
    zones: Vec<Option<Zone>>,
    pub doors: Vec<(Point, Point)>,
    pub props: Vec<(Point, Point, PropRole)>,
}
// Room lookups are also used by individual streamed tiles. Keep the five
// resolved guest floors of one address per calling thread, sharing them with
// the full-plan compiler without retaining hotel data across the whole atlas.
#[derive(Default)]
struct Cache {
    key: Option<(u64, u32)>,
    floors: [Option<Rc<Upper>>; 5],
}
thread_local! {static CACHE:RefCell<Cache>=RefCell::default();}
impl Plate {
    pub(super) fn fitted_upper(&self) -> Option<Rc<Upper>> {
        if !self.revised() || !(2..=6).contains(&self.level) {
            return None;
        }
        Some(CACHE.with_borrow_mut(|cache| {
            let key = (self.draw, self.version);
            if cache.key != Some(key) {
                *cache = Cache {
                    key: Some(key),
                    ..Cache::default()
                }
            }
            cache.floors[(self.level - 2) as usize]
                .get_or_insert_with(|| Rc::new(Upper::build(self)))
                .clone()
        }))
    }
}
fn index(a: Point) -> usize {
    (a.y * WIDTH + a.x) as usize
}
fn inside(a: Point) -> bool {
    (0..WIDTH).contains(&a.x) && (0..DEPTH).contains(&a.y)
}
fn neighbors(a: Point) -> impl Iterator<Item = Point> {
    CARDINAL
        .into_iter()
        .map(move |v| p(a.x + v.x, a.y + v.y))
        .filter(|b| inside(*b))
}
impl Upper {
    fn zone(&self, a: Point) -> Option<Zone> {
        if inside(a) {
            self.zones[index(a)]
        } else {
            None
        }
    }
    pub fn role(&self, a: Point) -> Option<HotelSpace> {
        self.zone(a).map(|z| z.role)
    }
    pub fn connected(&self, a: Point, b: Point) -> bool {
        self.zone(a)
            .zip(self.zone(b))
            .is_some_and(|(a, b)| a.id == b.id)
    }
    fn assign(&mut self, a: Point, id: u16, role: HotelSpace) {
        self.zones[index(a)] = Some(Zone { role, id })
    }
    fn build(plate: &Plate) -> Self {
        use HotelSpace::*;
        let mut floor = Self {
            zones: vec![None; (WIDTH * DEPTH) as usize],
            doors: Vec::new(),
            props: Vec::new(),
        };
        let rim = match plate.family {
            2 => 0,
            3 => 3,
            _ => 4,
        };
        let north = (rim - 2).max(0);
        let south = DEPTH - 1 - north;
        let mut roof = vec![false; floor.zones.len()];
        let mut enclosed = 0usize;
        // On the paired middle plates a closed former balcony remains an
        // outdoor cutout. Neither a balcony nor a stair opening earns indoor area.
        let loggia_y = if plate.draw & 8 == 0 {
            rim + 2
        } else {
            DEPTH - 3 - rim
        };
        for y in north..=south {
            for x in 0..WIDTH {
                let a = p(x, y);
                let bay = plate.bay_at(a);
                let private =
                    if plate.extent(a) && !(plate.level == 2 && (y == 0 || y == DEPTH - 1)) {
                        bay.and_then(|b| b.role(a))
                    } else {
                        None
                    };
                let location = match private {
                    Some(Guest { index }) => Some((16 + u16::from(index) * 3, Guest { index })),
                    Some(Bath { index }) => Some((17 + u16::from(index) * 3, Bath { index })),
                    Some(Balcony { index }) => Some((18 + u16::from(index) * 3, Balcony { index })),
                    Some(Lounge) => Some((CONVERTED_LOUNGE, Lounge)),
                    _ if plate.level == 4
                        && plate.extent(a)
                        && bay.is_some_and(|mut b| {
                            b.terrace = true;
                            matches!(b.role(a), Some(Balcony { .. }))
                        }) =>
                    {
                        roof[index(a)] = true;
                        None
                    }
                    _ if plate.core(a) => Some((CORE, Stairwell)),
                    _ if x == 0
                        || x == WIDTH - 1
                        || x == 31
                        || x == 39
                        || y == rim
                        || y == DEPTH - 1 - rim
                        || (18..22).contains(&y) =>
                    {
                        Some((HALL, Hall))
                    }
                    _ if plate.family != 2
                        && (32..39).contains(&x)
                        && (loggia_y..loggia_y + 2).contains(&y) =>
                    {
                        Some((LOGGIA, Terrace))
                    }
                    _ => None,
                };
                if let Some((id, role)) = location {
                    floor.assign(a, id, role);
                    if !matches!(role, Balcony { .. } | Terrace) && !plate.opening(a) {
                        enclosed += 1
                    }
                }
            }
        }
        if plate.family != 2 {
            floor.doors.push((p(32, loggia_y), p(31, loggia_y)));
        }
        for b in plate.bays().filter(|b| !b.active) {
            floor
                .doors
                .push((b.at(b.width - 2, 0), b.at(b.width - 2, -1)));
        }
        let target: usize = match plate.family {
            2 => 3032,
            3 => 2352,
            _ => 2220,
        };
        let mut remaining = target.saturating_sub(enclosed);
        // Divide the unused frontage into staff rooms, linen stores and public
        // lounges. Each connected room gets its own actual hall-side threshold.
        let band_width = 8 + ((plate.draw >> 15) % 5) as i32;
        let offset = ((plate.draw >> 30) % 5) as i32;
        let group = |a: Point| {
            (a.x + offset) / band_width
                + 16 * i32::from(a.y >= 20)
                + 32 * i32::from(a.y < rim || a.y > DEPTH - 1 - rim)
        };
        let available =
            |a: Point| (north..=south).contains(&a.y) && !roof[index(a)] && floor.zone(a).is_none();
        let mut used = vec![false; floor.zones.len()];
        let mut rooms = Vec::new();
        for y in north..=south {
            for x in 0..WIDTH {
                let first = p(x, y);
                if used[index(first)] || !available(first) {
                    continue;
                }
                used[index(first)] = true;
                let mut component = Vec::new();
                let mut queue = VecDeque::from([first]);
                let mut openings = Vec::new();
                while let Some(a) = queue.pop_front() {
                    component.push(a);
                    for b in neighbors(a) {
                        if floor.zone(b).is_some_and(|z| z.id == HALL) {
                            openings.push((a, b));
                        } else if !used[index(b)] && available(b) && group(b) == group(first) {
                            used[index(b)] = true;
                            queue.push_back(b);
                        }
                    }
                }
                if !openings.is_empty() {
                    openings.sort_unstable_by_key(|(a, b)| {
                        (
                            sample(plate.draw, PROGRAM, a.x + WIDTH * b.x, a.y + DEPTH * b.y),
                            *a,
                            *b,
                        )
                    });
                    let near_suites = y >= rim && y <= DEPTH - 1 - rim;
                    rooms.push((!near_suites, first, component, openings[0]));
                }
            }
        }
        rooms.sort_by_key(|(outer, first, _, _)| {
            (
                *outer,
                sample(plate.draw, PROGRAM, first.x, first.y),
                *first,
            )
        });
        for (i, (_, first, candidates, door)) in rooms.into_iter().enumerate() {
            if remaining == 0 {
                break;
            }
            // Clip the last room outwards from its proposed door. This leaves a
            // connected indoor footprint and a genuine uncovered roof recess.
            let cap = remaining.min(candidates.len());
            let cells = if cap == candidates.len() {
                candidates.into_iter().collect()
            } else {
                let allowed: BTreeSet<_> = candidates.into_iter().collect();
                let mut queue = VecDeque::from([door.0]);
                let mut seen = BTreeSet::from([door.0]);
                while let Some(a) = queue.pop_front() {
                    for b in neighbors(a) {
                        if seen.len() < cap && allowed.contains(&b) && seen.insert(b) {
                            queue.push_back(b)
                        }
                    }
                }
                seen
            };
            remaining -= cells.len();
            let choice = sample(plate.draw, PROGRAM ^ 1, first.x, first.y);
            let role = match cells.len() {
                1..=4 => Hall,
                5..=14 => Storage,
                _ if choice.is_multiple_of(4) => Staff,
                _ => Lounge,
            };
            let zone = if role == Hall { HALL } else { 128 + i as u16 };
            for &a in &cells {
                floor.assign(a, zone, role)
            }
            if role != Hall {
                floor.doors.push(door);
                floor.furnish(cells, door.0, role, choice);
            }
        }
        floor
    }
    fn furnish(&mut self, mut free: BTreeSet<Point>, entry: Point, role: HotelSpace, draw: u64) {
        use PropRole::*;
        let layout: &[PropRole] = match role {
            HotelSpace::Storage => &[Shelf, Shelf, Shelf],
            HotelSpace::Staff => &[Table, Chair, Shelf],
            _ => &[Table, Chair, Chair, Lamp],
        };
        let mut candidates: Vec<_> = free
            .iter()
            .copied()
            .filter(|&a| a != entry && neighbors(a).any(|b| !free.contains(&b)))
            .collect();
        candidates.sort_by_key(|a| (sample(draw, PROGRAM, a.x, a.y), *a));
        let mut occupied = Vec::new();
        for &kind in layout {
            if free.len() < 5 {
                break;
            }
            let fit = candidates.iter().copied().find(|a| {
                if !free.remove(a) {
                    return false;
                }
                let mut reachable = BTreeSet::from([entry]);
                let mut queue = VecDeque::from([entry]);
                while let Some(at) = queue.pop_front() {
                    for b in neighbors(at) {
                        if free.contains(&b) && reachable.insert(b) {
                            queue.push_back(b)
                        }
                    }
                }
                let fits = reachable.len() == free.len()
                    && neighbors(*a).any(|b| free.contains(&b))
                    && occupied
                        .iter()
                        .all(|at| neighbors(*at).any(|b| free.contains(&b)));
                if !fits {
                    free.insert(*a);
                }
                fits
            });
            let Some(at) = fit else { break };
            let Some(face) = neighbors(at).find(|b| free.contains(b)) else {
                break;
            };
            occupied.push(at);
            self.props.push((at, face, kind));
        }
    }
}
