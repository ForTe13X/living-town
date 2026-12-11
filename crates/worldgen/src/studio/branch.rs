//! Branch the shared route before dividing the four bands of apartments.
//! Coordinates here are local to the street address. The compiler owns both
//! the zoning and the physical boundaries used by play and save files.
use super::*;
use std::collections::BTreeSet;

const BAND: u64 = 0x8ed4_a387_35b2_d109;
const ROOMS: u64 = 0xaa83_c67b_51d0_7e96;
const AREA: usize = (FRONT * DEPTH) as usize;
const OUTSIDE: u8 = u8::MAX;

struct Fit {
    first: i32,
    second: i32,
    middle: i32,
    spines: [i32; 3],
    cuts: [[i32; 2]; 4],
    jogs: [[i32; 2]; 4],
    pockets: [Pocket; 4],
    stair: i32,
    reversed: bool,
}

#[derive(Clone, Copy)]
struct Rect {
    origin: Point,
    width: i32,
    height: i32,
}
impl Rect {
    fn contains(self, p: Point) -> bool {
        (self.origin.x..self.origin.x + self.width).contains(&p.x)
            && (self.origin.y..self.origin.y + self.height).contains(&p.y)
    }
    fn points(self) -> impl Iterator<Item = Point> {
        (self.origin.x..self.origin.x + self.width).flat_map(move |x| {
            (self.origin.y..self.origin.y + self.height).map(move |y| Point::new(x, y))
        })
    }
    fn touches(self, other: Self) -> bool {
        self.origin.x <= other.origin.x + other.width
            && other.origin.x <= self.origin.x + self.width
            && self.origin.y <= other.origin.y + other.height
            && other.origin.y <= self.origin.y + self.height
    }
}

#[derive(Clone, Copy)]
struct Pocket {
    bounds: Rect,
    owner: u8,
}

fn index(p: Point) -> usize {
    (p.y * FRONT + p.x) as usize
}
fn rectangle() -> impl Iterator<Item = Point> {
    (0..DEPTH).flat_map(|y| (0..FRONT).map(move |x| Point::new(x, y)))
}

impl StudioSite {
    /// A two-wide stair spine connects transverse galleries. All private and
    /// common space is fitted within the same address envelope as v27.
    pub fn branched_plan(&self, seed: u64) -> BuildingPlan {
        self.validate_site();
        let draw = sample(seed, BAND, self.entrance.x, self.entrance.y);
        let mut candidates = Vec::with_capacity(24);
        for variant in 0..24 {
            let fit = Fit::new(sample(draw, BAND, variant, 0));
            let zones = fit.zones(false);
            candidates.push((score(&zones), variant, fit, zones));
        }
        candidates.sort_unstable_by_key(|(score, variant, _, _)| (*score, *variant));
        for (_, _, fit, zones) in candidates {
            if let Some(plan) = self.fit_branches(&fit, &zones, draw) {
                return plan;
            }
        }
        // A fixed, checked two-gallery layout also serves unusually constrained
        // seeds. Its geometry and furniture draw do not depend on the rejected
        // candidates. Both capacities use exactly the same acceptance criteria.
        let fit = Fit::new(0);
        self.fit_branches(&fit, &fit.zones(false), 0)
            .expect("verified branching gallery fallback")
    }

    fn fit_branches(&self, fit: &Fit, zones: &[u8; AREA], draw: u64) -> Option<BuildingPlan> {
        let ground = fit.deck(&fit.zones(true), true, draw)?;
        let upper = fit.deck(zones, false, draw)?;
        let stair_lane = fit.spines[1];
        let mut roof = Deck::default();
        for x in stair_lane..stair_lane + 2 {
            for y in fit.stair..fit.stair + 5 {
                roof.zone(Point::new(x, y), 0, RoomKind::Circulation);
            }
        }
        fit.opening(&mut roof);
        roof.seal();
        self.assemble(
            draw,
            [ground, upper, roof],
            stair_lane,
            fit.stair,
            fit.reversed,
            true,
        )
    }
}

impl Fit {
    fn new(key: u64) -> Self {
        let pick = |id, range| (sample(key, BAND, id, 0) % range) as i32;
        let first = 6 + pick(0, 3);
        let second = 21 + pick(1, 3);
        let middle = (first + 2 + second) / 2 + pick(2, 3) - 1;
        let side = 8 + pick(3, 3);
        let core = if key & 1 == 0 { side } else { FRONT - side - 2 };
        let spines = [13 + pick(4, 2), core, 12 + pick(5, 4)];
        let mut cuts = [[0; 2]; 4];
        let mut jogs = [[0; 2]; 4];
        for row in 0..4 {
            let spine = spines[if row == 0 {
                0
            } else if row == 3 {
                2
            } else {
                1
            }];
            cuts[row] = [
                spine / 2 + pick(10 + row as i32, 3) - 1,
                (spine + 2 + FRONT) / 2 + pick(20 + row as i32, 3) - 1,
            ];
            for (edge, jog) in jogs[row].iter_mut().enumerate() {
                *jog = match pick(34 + row as i32 * 2 + edge as i32, 5) {
                    0 => -1,
                    1 => 1,
                    _ => 0,
                };
            }
        }
        // Eight common squares form a bypass beside the stair room. Both
        // galleries stay connected while its single threshold is closed.
        // Keep the three staffed/service nooks clear of this route.
        let stair = first + 4 + pick(60, (second - first - 9) as u64);
        let bypass = Rect {
            origin: Point::new(if key & 4 == 0 { core - 1 } else { core + 2 }, stair - 2),
            width: 1,
            height: 8,
        };
        let mut corners: Vec<_> = (0..8).collect();
        corners.sort_unstable_by_key(|i| sample(key, BAND, *i, 6));
        let mut pockets = [Pocket {
            bounds: bypass,
            owner: 0,
        }; 4];
        for (index, (width, height, owner)) in
            [(2, 3, 1), (2, 3, 2), (2, 2, 3)].into_iter().enumerate()
        {
            let (slot, bounds) = corners
                .iter()
                .enumerate()
                .find_map(|(i, &corner)| {
                    let row = corner / 2;
                    let spine = spines[match row {
                        0 => 0,
                        3 => 2,
                        _ => 1,
                    }];
                    let y = match row {
                        0 => first - height,
                        1 => first + 2,
                        2 => second - height,
                        _ => second + 2,
                    };
                    let room = Rect {
                        origin: Point::new(
                            if corner % 2 == 0 {
                                spine - width
                            } else {
                                spine + 2
                            },
                            y,
                        ),
                        width,
                        height,
                    };
                    (!room.points().any(|p| bypass.contains(p))).then_some((i, room))
                })
                .expect("four outer corners always clear the middle stair");
            corners.remove(slot);
            pockets[index] = Pocket { bounds, owner };
        }
        Self {
            first,
            second,
            middle,
            spines,
            cuts,
            jogs,
            pockets,
            stair,
            reversed: key & 2 != 0,
        }
    }

    fn zones(&self, grade: bool) -> [u8; AREA] {
        let mut zones = [OUTSIDE; AREA];
        for p in rectangle() {
            let side = p.x.min(FRONT - 1 - p.x);
            let recess = [self.first, self.second]
                .into_iter()
                .find(|&y| (y - 1..=y + 2).contains(&p.y));
            if side < 3
                && let Some(y) = recess
                && !(grade && side == 2 && p.y == y - 1)
            {
                continue;
            }
            let row = if p.y < self.first {
                0
            } else if p.y < self.middle {
                1
            } else if p.y < self.second + 2 {
                2
            } else {
                3
            };
            let spine = self.spines[if row == 0 {
                0
            } else if row == 3 {
                2
            } else {
                1
            }];
            let arm = (self.first..self.first + 2).contains(&p.y)
                || (self.second..self.second + 2).contains(&p.y);
            let owner = if arm || p.y < DEPTH - 3 && (spine..spine + 2).contains(&p.x) {
                0
            } else if let Some(nook) = self.pockets.iter().find(|r| r.bounds.contains(p)) {
                nook.owner
            } else {
                let ends = [
                    (0, self.first),
                    (self.first + 2, self.middle),
                    (self.middle, self.second),
                    (self.second + 2, DEPTH),
                ];
                let (lo, hi) = ends[row];
                let jog = p.y >= (lo + hi) / 2;
                let [a, b] = std::array::from_fn(|i| {
                    self.cuts[row][i] + if jog { self.jogs[row][i] } else { 0 }
                });
                let left = p.x <= spine;
                let slot = match row {
                    0 | 3 => {
                        if left {
                            usize::from(p.x >= a)
                        } else {
                            2 + usize::from(p.x >= b)
                        }
                    }
                    _ if spine < FRONT / 2 => {
                        if left {
                            0
                        } else {
                            1 + usize::from(p.x >= b)
                        }
                    }
                    _ => {
                        if left {
                            usize::from(p.x >= a)
                        } else {
                            2
                        }
                    }
                };
                FIRST_SUITE + ([0, 4, 7, 10][row] + slot) as u8
            };
            zones[index(p)] = owner;
        }
        zones
    }

    fn opening(&self, deck: &mut Deck) {
        for y in self.stair + 1..=self.stair + 3 {
            deck.spaces
                .get_mut(&Point::new(self.spines[1], y))
                .unwrap()
                .kind = FloorCellKind::Opening;
        }
    }

    fn deck(&self, zones: &[u8; AREA], grade: bool, draw: u64) -> Option<Deck> {
        let mut groups: BTreeMap<u8, BTreeSet<Point>> = BTreeMap::new();
        for p in rectangle() {
            let owner = zones[index(p)];
            if owner != OUTSIDE {
                groups.entry(owner).or_default().insert(p);
            }
        }
        let amenities = if grade {
            grade_rooms(&groups)
        } else {
            Vec::new()
        };
        let mut deck = Deck::default();
        let hall = &groups[&0];
        let stairwell = Rect {
            origin: Point::new(self.spines[1], self.stair),
            width: 2,
            height: 5,
        };
        for (&owner, points) in &groups {
            if owner == 0 {
                for &p in points {
                    deck.zone(p, 0, RoomKind::Circulation);
                }
                continue;
            }
            let converted = amenities.iter().position(|&n| n == owner);
            let assigned = converted.map_or(owner, |n| 4 + n as u8);
            let shape_key = sample(draw, ROOMS, i32::from(owner), 0);
            // A supported public approach is compulsory on both the ground and
            // ordinary floors, including alongside the open stair run.
            let mut contacts: Vec<_> = points
                .iter()
                .flat_map(|&p| DIRECTIONS.into_iter().map(move |dir| (p, adjacent(p, dir))))
                .filter(|&(_, q)| hall.contains(&q) && !stairwell.contains(q))
                .collect();
            contacts.sort_unstable_by_key(|&(p, q)| {
                (
                    sample(shape_key, ROOMS, p.x * 31 + q.x, p.y * 31 + q.y),
                    p,
                    q,
                )
            });
            if assigned >= FIRST_SUITE {
                apartment(&mut deck, assigned, points, &contacts, shape_key)?;
            } else {
                let role = [
                    RoomKind::Circulation,
                    RoomKind::Staff,
                    RoomKind::Storage,
                    RoomKind::Reading,
                    RoomKind::Meeting,
                    RoomKind::Reading,
                    RoomKind::Staff,
                    RoomKind::Service,
                ][assigned as usize];
                for &p in points {
                    deck.zone(p, assigned, role);
                }
                let &(private, public) = contacts.first()?;
                if matches!(assigned, 1 | 3..=5) {
                    deck.passages.insert(pair(private, public), None);
                } else {
                    deck.door(private, public);
                }
            }
        }
        // Both flight endpoints and the supported return lane lie behind one
        // common door. Private entrances always face the public gallery.
        for inside in stairwell.points() {
            for outside in DIRECTIONS.map(|dir| adjacent(inside, dir)) {
                if !stairwell.contains(outside) {
                    deck.passages
                        .insert(pair(inside, outside), Some(FloorEdgeKind::Wall));
                }
            }
        }
        let end = if self.reversed {
            self.stair
        } else {
            self.stair + 4
        };
        let outward = if self.reversed { -1 } else { 1 };
        deck.door(
            Point::new(self.spines[1] + 1, end),
            Point::new(self.spines[1] + 1, end + outward),
        );
        if grade {
            deck.door(Point::new(FRONT / 2, 0), Point::new(FRONT / 2, -1));
        } else {
            self.opening(&mut deck);
        }
        deck.seal();
        Some(deck)
    }
}

fn score(zones: &[u8; AREA]) -> i32 {
    let mut sizes = [0; 14];
    let mut bounds = [(FRONT, DEPTH, 0, 0); 14];
    let mut party = 0;
    let mut public = 0;
    for p in rectangle() {
        let owner = zones[index(p)];
        if owner >= FIRST_SUITE && owner != OUTSIDE {
            let i = (owner - FIRST_SUITE) as usize;
            sizes[i] += 1;
            let b = &mut bounds[i];
            *b = (
                b.0.min(p.x),
                b.1.min(p.y),
                b.2.max(p.x + 1),
                b.3.max(p.y + 1),
            );
        }
        for q in [adjacent(p, RIGHT), adjacent(p, BACK)] {
            if q.x >= FRONT || q.y >= DEPTH {
                continue;
            }
            let other = zones[index(q)];
            if owner == OUTSIDE || other == OUTSIDE || owner == other {
                continue;
            }
            match (owner >= FIRST_SUITE, other >= FIRST_SUITE) {
                (true, true) => party += 1,
                (true, false) | (false, true) => public += 1,
                _ => {}
            }
        }
    }
    sizes.sort_unstable();
    let mut aspects = bounds.map(|(x, y, r, b)| {
        let (w, h) = (r - x, b - y);
        100 * w.max(h) / w.min(h)
    });
    aspects.sort_unstable();
    let median_ratio = (aspects[6] + aspects[7]) / 2;
    (median_ratio - 133).abs()
        + 2_i32 * (party - 70_i32).abs()
        + (public - 14 - 110_i32).abs()
        + 2 * (sizes[6] - 48_i32).abs()
        + (sizes[1] - 36_i32).abs()
        + (sizes[12] - 56_i32).abs()
}

fn grade_rooms(groups: &BTreeMap<u8, BTreeSet<Point>>) -> Vec<u8> {
    let areas: Vec<_> = (FIRST_SUITE..FIRST_SUITE + 14)
        .map(|n| groups[&n].len() as i32)
        .collect();
    let total: i32 = areas.iter().sum();
    let mut best = None;
    for a in 0..11 {
        for b in a + 1..12 {
            for c in b + 1..13 {
                for d in c + 1..14 {
                    let four = [a, b, c, d];
                    // Spread grade amenities away from a single end of the building.
                    if a >= 7 || d < 7 {
                        continue;
                    }
                    let mut private: Vec<_> = areas
                        .iter()
                        .enumerate()
                        .filter_map(|(i, &n)| (!four.contains(&i)).then_some(n))
                        .collect();
                    private.sort_unstable();
                    let error = (
                        (total - areas[a] - areas[b] - areas[c] - areas[d] - 480).abs(),
                        (private[4] - 48).abs() + (private[0] - 36).abs() + (private[8] - 54).abs(),
                        a + d,
                    );
                    if best.as_ref().is_none_or(|(e, _)| error < *e) {
                        best = Some((error, four));
                    }
                }
            }
        }
    }
    best.unwrap()
        .1
        .into_iter()
        .map(|n| FIRST_SUITE + n as u8)
        .collect()
}

fn room_options(points: &BTreeSet<Point>, draw: u64) -> Vec<Rect> {
    let mut options = Vec::new();
    for &origin in points {
        for (w, h) in [(2, 3), (3, 2)] {
            let room = Rect {
                origin,
                width: w,
                height: h,
            };
            if !room.points().all(|p| points.contains(&p)) {
                continue;
            }
            let contact = room
                .points()
                .flat_map(|p| DIRECTIONS.map(|dir| adjacent(p, dir)))
                .filter(|p| !points.contains(p))
                .count();
            if contact < 2 {
                continue;
            }
            options.push((
                contact,
                sample(draw, ROOMS, origin.x * 3 + w, origin.y),
                room,
            ));
        }
    }
    options.sort_unstable_by_key(|&(count, key, _)| (std::cmp::Reverse(count), key));
    options.into_iter().map(|(_, _, r)| r).collect()
}

fn apartment(
    deck: &mut Deck,
    id: u8,
    points: &BTreeSet<Point>,
    contacts: &[(Point, Point)],
    draw: u64,
) -> Option<()> {
    let options = room_options(points, draw);
    let mut kitchen_candidates = room_options(points, draw.rotate_left(31));
    // Prefer a kitchen by a gallery entry whenever its corner fits.
    kitchen_candidates.sort_by_key(|r| !contacts.iter().any(|&(p, _)| r.contains(p)));
    for bath in options {
        for &kitchen in &kitchen_candidates {
            if bath.touches(kitchen) {
                continue;
            }
            let Some(&(inside, outside)) = contacts
                .iter()
                .find(|&&(p, _)| !bath.contains(p) && kitchen.contains(p))
                .or_else(|| contacts.iter().find(|&&(p, _)| !bath.contains(p)))
            else {
                continue;
            };
            let living: BTreeSet<_> = points
                .iter()
                .copied()
                .filter(|&p| !bath.contains(p) && !kitchen.contains(p))
                .collect();
            if !connected(&living) {
                continue;
            }
            let borders = |r: Rect| {
                r.points()
                    .flat_map(|a| DIRECTIONS.into_iter().map(move |dir| (a, adjacent(a, dir))))
                    .filter(|(_, b)| living.contains(b))
                    .collect::<Vec<_>>()
            };
            let wash = borders(bath);
            let food = borders(kitchen);
            if wash.len() < 2 || food.len() < 2 {
                continue;
            }
            let &(anchor, landing) = wash
                .iter()
                .min_by_key(|&&(a, b)| sample(draw, ROOMS, a.x * 31 + b.x, a.y * 31 + b.y))
                .unwrap();
            deck.door(anchor, landing);
            // Leave the longest kitchen face open toward the living room. Short
            // returns and the closed bathroom still give each space a distinct use.
            let mut by_face: BTreeMap<Point, Vec<(Point, Point)>> = BTreeMap::new();
            for (a, b) in food {
                by_face
                    .entry(Point::new(b.x - a.x, b.y - a.y))
                    .or_default()
                    .push((a, b));
            }
            let best = by_face.values().max_by_key(|side| side.len()).unwrap();
            for &(a, b) in best {
                deck.passages.insert(pair(a, b), None);
            }
            deck.entries.insert(id, inside);
            deck.door(inside, outside);
            for &p in points {
                deck.zone(
                    p,
                    id,
                    if bath.contains(p) {
                        RoomKind::Bath
                    } else if kitchen.contains(p) {
                        RoomKind::Kitchen
                    } else {
                        RoomKind::Living
                    },
                );
            }
            return Some(());
        }
    }
    None
}

fn connected(cells: &BTreeSet<Point>) -> bool {
    let Some(&first) = cells.first() else {
        return false;
    };
    let mut pending = vec![first];
    let mut seen = BTreeSet::from([first]);
    while let Some(p) = pending.pop() {
        for dir in DIRECTIONS {
            let q = adjacent(p, dir);
            if cells.contains(&q) && seen.insert(q) {
                pending.push(q);
            }
        }
    }
    seen.len() == cells.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_fits_both_heights_without_the_seeded_search() {
        let fit = Fit::new(0);
        for inward in DIRECTIONS {
            for units in [52, 66] {
                let site = StudioSite {
                    entrance: Point::new(-1024, 3072),
                    inward,
                    units,
                };
                let plan = site.fit_branches(&fit, &fit.zones(false), 0).unwrap();
                assert_eq!(plan.dwellings.len(), usize::from(units));
            }
        }
    }
}
