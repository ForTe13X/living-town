//! Compile a street-facing studio building from a shared gallery, two fitted
//! apartment wings and a much smaller stair headhouse.
mod branch;

use crate::storeys::{
    BuildingStoreys, DwellingPlan, FloorCell, FloorCellKind, FloorEdge, FloorEdgeKind, FloorPlan,
    StairFlight, StoreyPosition,
};
use crate::{BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind, sample};
use std::collections::BTreeMap;

const FRONT: i32 = 28;
const DEPTH: i32 = 32;
const SHAPE: u64 = 0x4732_d417_8383_13b2;
const FURNITURE: u64 = 0xd3c9_077e_16f2_464b;
const FIRST_SUITE: u8 = 16;
const RIGHT: Point = Point::new(1, 0);
const BACK: Point = Point::new(0, 1);
const DIRECTIONS: [Point; 4] = [Point::new(0, -1), RIGHT, BACK, Point::new(-1, 0)];

fn adjacent(at: Point, dir: Point) -> Point {
    Point::new(at.x + dir.x, at.y + dir.y)
}
fn pair(a: Point, b: Point) -> (Point, Point) {
    (a.min(b), a.max(b))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct StudioSite {
    pub entrance: Point,
    /// Unit cardinal vector from the street into the lobby.
    pub inward: Point,
    /// Ten grade studios and either three or four ordinary fourteen-suite floors.
    pub units: u8,
}

impl StudioSite {
    fn world(&self, p: Point) -> Point {
        let along = Point::new(self.inward.y.abs(), self.inward.x.abs());
        Point::new(
            self.entrance.x + (p.x - FRONT / 2) * along.x + p.y * self.inward.x,
            self.entrance.y + (p.x - FRONT / 2) * along.y + p.y * self.inward.y,
        )
    }

    /// Rectangular planning envelope, including the open corner recesses.
    /// The second corner is exclusive. Floor cells specify the occupied mask.
    pub fn bounds(&self) -> (Point, Point) {
        let a = self.world(Point::new(0, 0));
        let b = self.world(Point::new(FRONT - 1, DEPTH - 1));
        (
            Point::new(a.x.min(b.x), a.y.min(b.y)),
            Point::new(a.x.max(b.x) + 1, a.y.max(b.y) + 1),
        )
    }
    pub fn contains(&self, p: Point) -> bool {
        let (a, b) = self.bounds();
        (a.x..b.x).contains(&p.x) && (a.y..b.y).contains(&p.y)
    }

    /// Each studio's interior threshold anchor and level identify its dwelling.
    /// Together with the anchor, its private cells are exactly the closed suite.
    pub fn plan(&self, seed: u64) -> BuildingPlan {
        self.validate_site();
        let draw = sample(seed, SHAPE, self.entrance.x, self.entrance.y);
        let fit = Layout::fit(draw);
        let ground = Deck::build(&fit, DeckKind::Grade);
        let upper = Deck::build(&fit, DeckKind::Ordinary);
        let roof = Deck::build(&fit, DeckKind::Roof);
        self.assemble(
            draw,
            [ground, upper, roof],
            fit.stair_lane,
            fit.stair_start,
            fit.reversed,
            false,
        )
        .unwrap_or_else(|| self.fallback_plan())
    }

    fn fallback_plan(&self) -> BuildingPlan {
        BuildingPlan {
            id: self.entrance,
            kind: BuildingKind::Apartment,
            storeys: 1,
            door: self.entrance,
            supply: self.entrance,
            tiles: vec![self.entrance],
            room_tiles: Vec::new(),
            props: Vec::new(),
            resolved_storeys: None,
            dwellings: Vec::new(),
            detached_family: None,
            storefront: None,
        }
    }

    fn validate_site(&self) {
        assert!(matches!(self.units, 52 | 66), "unsupported studio capacity");
        assert!(
            matches!(
                (self.inward.x, self.inward.y),
                (-1, 0) | (1, 0) | (0, -1) | (0, 1)
            ),
            "expected cardinal frontage"
        );
    }

    fn assemble(
        &self,
        draw: u64,
        decks: [Deck; 3],
        stair_lane: i32,
        stair_start: i32,
        reversed: bool,
        check_extended_floor: bool,
    ) -> Option<BuildingPlan> {
        let [ground, upper, roof] = decks;
        let top = 1 + (self.units as i8 - 10) / 14;
        let mut floors = Vec::new();
        let mut dwellings = Vec::new();
        let mut previous_beds = BTreeMap::new();
        for level in 0..=top {
            let deck = if level == 0 {
                &ground
            } else if level == top {
                &roof
            } else {
                &upper
            };
            // Both stack heights must accept the same chosen geometry. Check
            // that the optional fourth ordinary floor can also be furnished.
            if check_extended_floor && self.units == 52 && level == top {
                upper.compile(self, level, draw, &mut previous_beds.clone())?;
            }
            let (floor, units) = deck.compile(self, level, draw, &mut previous_beds)?;
            if level == 0 {
                previous_beds.clear();
            }
            floors.push(floor);
            dwellings.extend(units);
        }
        let stairs = (0..top)
            .map(|level| {
                let step = |n| {
                    self.world(Point::new(
                        stair_lane,
                        stair_start + if reversed { 4 - n } else { n },
                    ))
                };
                StairFlight {
                    lower: StoreyPosition {
                        point: step(0),
                        level,
                    },
                    upper: StoreyPosition {
                        point: step(4),
                        level: level + 1,
                    },
                    treads: [step(1), step(2), step(3)],
                }
            })
            .collect();
        let grade = floors.first()?;
        let supply = grade
            .cells
            .iter()
            .find(|cell| {
                cell.kind == FloorCellKind::Room(RoomKind::Storage)
                    && grade.props.iter().all(|p| p.point != cell.point)
            })?
            .point;
        Some(BuildingPlan {
            id: self.entrance,
            kind: BuildingKind::Apartment,
            storeys: floors.len() as u8,
            door: self.entrance,
            supply,
            tiles: grade.cells.iter().map(|c| c.point).collect(),
            room_tiles: grade
                .cells
                .iter()
                .filter_map(|c| match c.kind {
                    FloorCellKind::Room(r) => Some((c.point, r)),
                    _ => None,
                })
                .collect(),
            props: grade.props.clone(),
            resolved_storeys: Some(Box::new(BuildingStoreys {
                upper_home: Default::default(),
                lodging: Default::default(),
                kitchen_runs: Default::default(),
                domestic_rooms: Default::default(),
                seating: Default::default(),
                id: self.entrance,
                floors,
                stairs,
            })),
            dwellings,
            detached_family: None,
            storefront: None,
        })
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum DeckKind {
    Grade,
    Ordinary,
    Roof,
}

fn on_plate(at: Point, grade: bool) -> bool {
    let side = at.x.min(FRONT - 1 - at.x);
    let end = at.y.min(DEPTH - 1 - at.y);
    side >= 0 && end >= 0 && (side >= 3 || end >= 4 || grade && side == 2 && end == 3)
}

#[derive(Clone, Copy)]
struct Bay {
    wall: i32,
    sign: i32,
    reach: i32,
    start: i32,
    end: i32,
    shoulder: i32,
    front_jog: i32,
    back_jog: i32,
    style: u64,
}

impl Bay {
    fn at(self, u: i32, v: i32) -> Point {
        let depth = if self.style & 1 == 0 {
            self.start + v
        } else {
            self.end - 1 - v
        };
        Point::new(self.wall + u * self.sign, depth)
    }
    fn contains(self, u: i32, depth: i32) -> bool {
        let forward = self.start
            + if u >= self.shoulder {
                self.front_jog
            } else {
                0
            };
        let back = self.end + if u >= self.shoulder { self.back_jog } else { 0 };
        (forward..back).contains(&depth)
    }
    fn area(self, grade: bool) -> i32 {
        // Only the two outer-side rows of a jog can differ from the rectangular bay.
        (0..self.reach)
            .map(|u| {
                (self.start - 1..=self.end)
                    .filter(|&d| {
                        self.contains(u, d)
                            && on_plate(Point::new(self.wall + u * self.sign, d), grade)
                    })
                    .count() as i32
            })
            .sum()
    }
    fn room(self, u: i32, v: i32) -> RoomKind {
        let bath_start = if self.style & 2 == 0 { 0 } else { 4 };
        if (bath_start..bath_start + 3).contains(&u) && (0..2).contains(&v) {
            return RoomKind::Bath;
        }
        let kitchen_start = 4 - bath_start;
        if (kitchen_start..kitchen_start + 3).contains(&u)
            && (self.end - self.start - 2..self.end - self.start).contains(&v)
        {
            RoomKind::Kitchen
        } else {
            RoomKind::Living
        }
    }
    fn entry(self) -> Point {
        // Never put the threshold inside the bathroom.
        let v = if self.style & 2 == 0 {
            2
        } else {
            (self.style >> 6) as i32 % (self.end - self.start)
        };
        self.at(0, v.rem_euclid(self.end - self.start))
    }
}

struct Layout {
    lane: i32,
    stair_lane: i32,
    stair_start: i32,
    reversed: bool,
    bays: Vec<Bay>,
    grade_amenities: [usize; 4],
    cap_at_front: bool,
}

impl Layout {
    fn fit(draw: u64) -> Self {
        let lane = 12 + ((draw >> 9) & 1) as i32;
        let cap_at_front = draw & 1 == 0;
        let mut best = None;
        for candidate in 0..24 {
            let mut bays = Vec::with_capacity(14);
            for side in 0..2 {
                let (wall, sign, reach) = if side == 0 {
                    (lane - 1, -1, lane)
                } else {
                    (lane + 3, 1, FRONT - lane - 3)
                };
                // Reserve the service wing and reading room before subdividing
                // the remaining frontage. Each wing receives seven thresholds.
                let cap = if reach == 12 { 4 } else { 3 };
                let cap_front = cap_at_front == (reach == 12);
                let mut lengths = [4; 7];
                let mut key = sample(draw, SHAPE, side, candidate);
                if reach == 13 {
                    lengths[(key % 7) as usize] += 1;
                }
                for _ in 0..2 {
                    key = key.rotate_right(11);
                    let (a, b) = ((key % 7) as usize, ((key >> 8) % 7) as usize);
                    if a != b && lengths[a] > 3 && lengths[b] < 6 {
                        lengths[a] -= 1;
                        lengths[b] += 1;
                    }
                }
                let shoulder = 8 + (key % 2) as i32;
                let mut depth = if cap_front { cap } else { 0 };
                let mut before = 0;
                for (slot, len) in lengths.into_iter().enumerate() {
                    let style = sample(key, SHAPE, slot as i32, candidate);
                    let after = if slot == 6 || depth + len <= 5 || depth + len >= DEPTH - 5 {
                        0
                    } else {
                        match (style >> 4) % 5 {
                            0 => -1,
                            1 => 1,
                            _ => 0,
                        }
                    };
                    bays.push(Bay {
                        wall,
                        sign,
                        reach,
                        start: depth,
                        end: depth + len,
                        shoulder,
                        front_jog: before,
                        back_jog: after,
                        style,
                    });
                    before = after;
                    depth += len;
                }
            }
            let mut sizes: Vec<_> = bays.iter().map(|b| b.area(false)).collect();
            sizes.sort_unstable();
            let error = (sizes[1] - 36).abs()
                + 2 * (sizes[6] - 48).abs()
                + (sizes[11] - 54).abs()
                + (sizes[12] - 56).abs();
            if best.as_ref().is_none_or(|(old, _)| error < *old) {
                best = Some((error, bays));
            }
            if error == 0 {
                break;
            }
        }
        let (_, bays) = best.unwrap_or_default();
        let sizes: Vec<_> = bays.iter().map(|b| b.area(true)).collect();
        let total: i32 = sizes.iter().sum();
        let mut selection = None;
        for a in 0..6 {
            for b in a + 1..7 {
                for c in 7..13 {
                    for d in c + 1..14 {
                        let slots = [a, b, c, d];
                        let mut private: Vec<_> = sizes
                            .iter()
                            .enumerate()
                            .filter_map(|(i, &area)| (!slots.contains(&i)).then_some(area))
                            .collect();
                        private.sort_unstable();
                        let remaining = total - slots.iter().map(|&i| sizes[i]).sum::<i32>();
                        let rank = (
                            (remaining - 480).abs(),
                            (private[0] - 36).abs()
                                + (private[4] - 48).abs()
                                + (private[8] - 54).abs(),
                            bays[a].start.min(bays[c].start) + bays[b].start.min(bays[d].start),
                        );
                        if selection.as_ref().is_none_or(|(s, _)| rank < *s) {
                            selection = Some((rank, slots));
                        }
                    }
                }
            }
        }
        // The stair lane uses the center of the three-wide gallery. Both sides
        // can approach all private doors without crossing a tread void.
        Self {
            lane,
            stair_lane: lane + 1,
            stair_start: 5 + ((draw >> 18) % 18) as i32,
            reversed: draw & 8 != 0,
            bays,
            grade_amenities: selection.map_or([0, 1, 7, 8], |(_, slots)| slots),
            cap_at_front,
        }
    }
}

#[derive(Clone, Copy)]
struct Space {
    owner: u8,
    kind: FloorCellKind,
}

#[derive(Default)]
struct Deck {
    spaces: BTreeMap<Point, Space>,
    edges: BTreeMap<(Point, Point), FloorEdgeKind>,
    /// Overrides default walls: None is an open passage.
    passages: BTreeMap<(Point, Point), Option<FloorEdgeKind>>,
    entries: BTreeMap<u8, Point>,
}

impl Deck {
    fn zone(&mut self, at: Point, owner: u8, role: RoomKind) {
        assert!(
            self.spaces
                .insert(
                    at,
                    Space {
                        owner,
                        kind: FloorCellKind::Room(role)
                    }
                )
                .is_none()
        );
    }
    fn door(&mut self, inside: Point, outside: Point) {
        self.passages.insert(
            pair(inside, outside),
            Some(FloorEdgeKind::Door { anchor: inside }),
        );
    }
    fn build(layout: &Layout, kind: DeckKind) -> Self {
        let mut deck = Self {
            spaces: BTreeMap::new(),
            edges: BTreeMap::new(),
            passages: BTreeMap::new(),
            entries: BTreeMap::new(),
        };
        if kind == DeckKind::Roof {
            for x in layout.stair_lane..=layout.stair_lane + 1 {
                for y in layout.stair_start..=layout.stair_start + 4 {
                    deck.zone(Point::new(x, y), 0, RoomKind::Circulation);
                }
            }
        } else {
            for d in 0..DEPTH {
                for x in layout.lane..layout.lane + 3 {
                    deck.zone(Point::new(x, d), 0, RoomKind::Circulation);
                }
            }
            for side in 0..2 {
                let bay = layout.bays[side * 7];
                let service = bay.reach == 12;
                let cap = if service { 4 } else { 3 };
                let front = layout.cap_at_front == service;
                let depth = |v| if front { v } else { DEPTH - 1 - v };
                for u in 0..bay.reach {
                    for v in 0..cap {
                        let at = Point::new(bay.wall + u * bay.sign, depth(v));
                        if on_plate(at, kind == DeckKind::Grade) {
                            let (owner, role) = if !service {
                                (3, RoomKind::Reading)
                            } else if u < 5 {
                                (1, RoomKind::Staff)
                            } else {
                                (2, RoomKind::Storage)
                            };
                            deck.zone(at, owner, role);
                        }
                    }
                }
                let at = Point::new(bay.wall, depth(1));
                let hall = Point::new(at.x - bay.sign, at.y);
                if service {
                    deck.door(at, hall);
                    let store = Point::new(bay.wall + 5 * bay.sign, depth(2));
                    deck.door(store, Point::new(store.x - bay.sign, store.y));
                } else {
                    deck.passages.insert(pair(at, hall), None);
                    let next = Point::new(bay.wall, depth(2));
                    deck.passages
                        .insert(pair(next, Point::new(next.x - bay.sign, next.y)), None);
                }
            }
            for (index, &bay) in layout.bays.iter().enumerate() {
                let amenity = (kind == DeckKind::Grade)
                    .then(|| layout.grade_amenities.iter().position(|&n| n == index))
                    .flatten();
                let owner = amenity.map_or(FIRST_SUITE + index as u8, |n| 4 + n as u8);
                let span = bay.end - bay.start;
                for u in 0..bay.reach {
                    for v in -1..=span {
                        let at = bay.at(u, v);
                        if !bay.contains(u, at.y) || !on_plate(at, kind == DeckKind::Grade) {
                            continue;
                        }
                        let room = amenity.map_or_else(
                            || bay.room(u, v),
                            |n| {
                                [
                                    RoomKind::Meeting,
                                    RoomKind::Reading,
                                    RoomKind::Staff,
                                    RoomKind::Service,
                                ][n]
                            },
                        );
                        deck.zone(at, owner, room);
                    }
                }
                let entry = bay.entry();
                let hall = Point::new(entry.x - bay.sign, entry.y);
                if amenity.is_some_and(|n| n < 2) {
                    deck.passages.insert(pair(entry, hall), None);
                } else {
                    deck.door(entry, hall);
                }
                if amenity.is_none() {
                    deck.entries.insert(owner, entry);
                    // Both utility rooms fit in the guaranteed unjogged half.
                    // The bath has a closed threshold; the kitchen opens through
                    // a two-square gap toward the living/sleeping space.
                    let bath = if bay.style & 2 == 0 { 0 } else { 4 };
                    let bath_door = bay.at(bath + 1, 1);
                    deck.door(bath_door, bay.at(bath + 1, 2));
                    let kitchen = 4 - bath;
                    for u in kitchen + 1..=kitchen + 2 {
                        deck.passages
                            .insert(pair(bay.at(u, span - 2), bay.at(u, span - 3)), None);
                    }
                }
            }
            if kind == DeckKind::Grade {
                deck.door(Point::new(FRONT / 2, 0), Point::new(FRONT / 2, -1));
            }
        }
        if kind != DeckKind::Grade {
            for i in 1..=3 {
                if let Some(space) = deck
                    .spaces
                    .get_mut(&Point::new(layout.stair_lane, layout.stair_start + i))
                {
                    space.kind = FloorCellKind::Opening;
                }
            }
        }
        deck.seal();
        deck
    }

    fn seal(&mut self) {
        for (&at, s) in &self.spaces {
            for dir in DIRECTIONS {
                let to = adjacent(at, dir);
                let other = self.spaces.get(&to);
                if other.is_some() && to < at {
                    continue;
                }
                let key = pair(at, to);
                let edge = if let Some(&passage) = self.passages.get(&key) {
                    passage
                } else if let Some(n) = other {
                    (s.owner != n.owner || s.owner >= FIRST_SUITE && s.kind != n.kind)
                        .then_some(FloorEdgeKind::Wall)
                } else {
                    let window = matches!(
                        s.kind,
                        FloorCellKind::Room(
                            RoomKind::Living
                                | RoomKind::Reading
                                | RoomKind::Meeting
                                | RoomKind::Staff
                                | RoomKind::Circulation
                        )
                    ) && (at.x + at.y).rem_euclid(5) < 2;
                    Some(if window {
                        FloorEdgeKind::Window
                    } else {
                        FloorEdgeKind::Wall
                    })
                };
                if let Some(edge) = edge {
                    self.edges.insert(key, edge);
                }
            }
        }
    }

    fn compile(
        &self,
        site: &StudioSite,
        level: i8,
        draw: u64,
        previous_beds: &mut BTreeMap<u8, Point>,
    ) -> Option<(FloorPlan, Vec<DwellingPlan>)> {
        let mut cells: Vec<_> = self
            .spaces
            .iter()
            .map(|(&p, s)| FloorCell {
                point: site.world(p),
                kind: s.kind,
            })
            .collect();
        cells.sort_unstable_by_key(|c| c.point);
        let mut edges: Vec<_> = self
            .edges
            .iter()
            .map(|(&(a, b), &kind)| {
                let kind = match kind {
                    FloorEdgeKind::Door { anchor } => FloorEdgeKind::Door {
                        anchor: site.world(anchor),
                    },
                    _ => kind,
                };
                FloorEdge::new(site.world(a), site.world(b), kind)
            })
            .collect();
        edges.sort_unstable_by_key(|e| (e.a, e.b));
        let mut groups: BTreeMap<u8, Vec<Point>> = BTreeMap::new();
        for (&at, s) in &self.spaces {
            if s.owner != 0 {
                groups.entry(s.owner).or_default().push(at);
            }
        }
        let mut props = Vec::new();
        let mut suites = Vec::with_capacity(self.entries.len());
        // Select addresses anew for each ordinary transition. Unselected suites
        // inherit their bed from the floor immediately below, independent of how
        // many more floors will follow. Other fixtures retain their own draws.
        let mut changing: Vec<_> = self.entries.keys().copied().collect();
        changing.sort_unstable_by_key(|owner| {
            let at = site.world(self.entries[owner]);
            (
                sample(draw, FURNITURE ^ 0x5f0b_3471 ^ level as u64, at.x, at.y),
                *owner,
            )
        });
        changing.truncate(match level {
            2 | 3 => 4,
            4 => 9,
            _ => 0,
        });
        for (owner, points) in groups {
            let decor = sample(draw, FURNITURE, i32::from(owner), i32::from(level));
            let fixtures = if let Some(&entry) = self.entries.get(&owner) {
                let mut cells: Vec<_> = points
                    .iter()
                    .filter(|&&p| p != entry)
                    .map(|&p| site.world(p))
                    .collect();
                cells.sort_unstable();
                suites.push(DwellingPlan {
                    entrance: StoreyPosition {
                        point: site.world(entry),
                        level,
                    },
                    cells,
                });
                vec![
                    (RoomKind::Living, PropRole::Cot),
                    (RoomKind::Bath, PropRole::Counter),
                    (RoomKind::Kitchen, PropRole::Counter),
                    (RoomKind::Living, PropRole::Table),
                ]
            } else {
                let Some(FloorCellKind::Room(role)) = points
                    .first()
                    .and_then(|pt| self.spaces.get(pt))
                    .map(|space| space.kind)
                else {
                    return None;
                };
                let furniture = match role {
                    RoomKind::Reading => [PropRole::Shelf, PropRole::Chair],
                    RoomKind::Meeting => [PropRole::Table, PropRole::Chair],
                    RoomKind::Staff => [PropRole::Counter, PropRole::Table],
                    _ => [PropRole::Shelf, PropRole::Shelf],
                };
                furniture.map(|p| (role, p)).to_vec()
            };
            let prior = previous_beds
                .get(&owner)
                .map(|&at| (at, changing.contains(&owner)));
            if let Some(at) = self.furnish(site, &points, &fixtures, decor, prior, &mut props)? {
                previous_beds.insert(owner, at);
            }
        }
        props.sort_unstable_by_key(|p| p.point);
        Some((
            FloorPlan {
                level,
                cells,
                edges,
                props,
            },
            suites,
        ))
    }

    fn furnish(
        &self,
        site: &StudioSite,
        points: &[Point],
        fixtures: &[(RoomKind, PropRole)],
        decor: u64,
        prior_bed: Option<(Point, bool)>,
        props: &mut Vec<PropSlot>,
    ) -> Option<Option<Point>> {
        // Work within one suite/amenity. All candidates lie on a room boundary,
        // and a furnished path to every unoccupied square must survive the fit.
        let index: BTreeMap<_, _> = points.iter().enumerate().map(|(i, &p)| (p, i)).collect();
        let mut neighbors = vec![Vec::new(); points.len()];
        let mut protected = vec![false; points.len()];
        let mut wall_side = vec![false; points.len()];
        for (i, &p) in points.iter().enumerate() {
            for dir in DIRECTIONS {
                let n = adjacent(p, dir);
                let edge = self.edges.get(&pair(p, n));
                if let Some(&j) = index.get(&n)
                    && !matches!(edge, Some(FloorEdgeKind::Wall | FloorEdgeKind::Window))
                {
                    neighbors[i].push(j);
                }
                if matches!(edge, Some(FloorEdgeKind::Door { .. }))
                    || (edge.is_none() && !index.contains_key(&n))
                {
                    protected[i] = true;
                }
                if edge.is_some() || !index.contains_key(&n) {
                    wall_side[i] = true;
                }
            }
        }
        let mut bed = None;
        let mut taken = vec![false; points.len()];
        for (k, &(room, role)) in fixtures.iter().enumerate() {
            let key = sample(decor, FURNITURE, k as i32, 0);
            let mut slots: Vec<_> = (0..points.len())
                .filter(|&i| {
                    !taken[i]
                        && !protected[i]
                        && wall_side[i]
                        && self.spaces[&points[i]].kind == FloorCellKind::Room(room)
                })
                .collect();
            if role == PropRole::Cot
                && let Some((prior, changed)) = prior_bed
            {
                slots.retain(|&i| (points[i] != prior) == changed);
            }
            slots.sort_unstable_by_key(|&i| sample(key, SHAPE, points[i].x, points[i].y));
            let chosen = slots.into_iter().find(|&i| {
                taken[i] = true;
                let ok = furnished_access(&taken, &neighbors);
                taken[i] = false;
                ok
            });
            if let Some(i) = chosen {
                if role == PropRole::Cot {
                    bed = Some(points[i]);
                }
                taken[i] = true;
                let face = neighbors[i]
                    .iter()
                    .copied()
                    .find(|&j| {
                        !taken[j] && self.spaces[&points[i]].kind == self.spaces[&points[j]].kind
                    })
                    .or_else(|| neighbors[i].iter().copied().find(|&j| !taken[j]))?;
                let at = site.world(points[i]);
                let to = site.world(points[face]);
                let facing = crate::geom::facing_between(at, to).unwrap_or(0);
                props.push(PropSlot {
                    point: at,
                    role,
                    facing,
                });
            } else if role != PropRole::Table {
                return None;
            }
        }
        Some(bed)
    }
}

fn furnished_access(taken: &[bool], neighbors: &[Vec<usize>]) -> bool {
    let mut seen = vec![false; taken.len()];
    let Some(first) = taken.iter().position(|&v| !v) else {
        return false;
    };
    let mut pending = vec![first];
    seen[first] = true;
    while let Some(i) = pending.pop() {
        for &j in &neighbors[i] {
            if !taken[j] && !seen[j] {
                seen[j] = true;
                pending.push(j);
            }
        }
    }
    taken.iter().enumerate().all(|(i, &occupied)| {
        if occupied {
            neighbors[i].iter().any(|&j| seen[j])
        } else {
            seen[i]
        }
    })
}
