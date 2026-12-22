//! Upper motel bays opening onto one exterior gallery over the registered property.
use super::*;
use crate::furnishing::lodging::GuestWall;
use crate::regional::MotelDistrictFit;
use crate::storeys::{StairFlight, StoreyPosition};
use std::collections::BTreeSet;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GalleryDeckFinish {
    Boards,
    Tile,
    Concrete,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GalleryBoardSpecies {
    Oak,
    Pine,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GalleryReception {
    CounterRegister,
    DeskComputer,
}

impl GalleryReception {
    pub(crate) fn select(seed: u64, entry: Point) -> Self {
        let draw = sample(seed, 0x58e1_c470, entry.x, entry.y);
        if (draw >> 40).is_multiple_of(3) {
            Self::DeskComputer
        } else {
            Self::CounterRegister
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Space {
    Guest(usize),
    Bath(usize),
    Linen,
    Deck,
}
impl Space {
    fn kind(self) -> RoomKind {
        match self {
            Self::Guest(_) => RoomKind::Rest,
            Self::Bath(_) => RoomKind::Bath,
            Self::Linen => RoomKind::Storage,
            Self::Deck => RoomKind::Circulation,
        }
    }
}

#[derive(Clone, Debug)]
pub struct MotelGallery {
    pub district_fit: Option<MotelDistrictFit>,
    /// Sorted supported open-air floor squares, including the upper landings.
    pub deck: Vec<Point>,
    /// Solid upper perimeter edges, omitting the two arrivals from the joined stair.
    pub rails: Vec<FloorEdge>,
    /// Posts under the outer edge of the overhanging front deck.
    pub posts: Vec<Point>,
    pub stairs: Vec<StairFlight>,
    pub guests: Vec<MotelGuest>,
    pub reception: GalleryReception,
    /// Connected check-in cases, including the case that carries the register.
    pub counter_run: Vec<PropSlot>,
    pub reception_counter: PropSlot,
    /// Clear floor behind the register reached from the office.
    pub clerk: Point,
    pub finish: GalleryDeckFinish,
    pub board_species: Option<GalleryBoardSpecies>,
    /// Deck-side wall sockets, facing away from the supporting facade.
    pub wall_lights: Vec<GuestWall>,
    /// Chairs along the outer margin. The continuous inside aisle stays available.
    pub deck_chairs: Vec<PropSlot>,
    /// Independently placed planters or litter bin on the outside margin of the public walk.
    pub deck_fixtures: Vec<PropSlot>,
    spaces: BTreeMap<Point, Space>,
    upper: FloorPlan,
}

impl MotelGallery {
    pub fn suite_entrance_at(&self, p: Point) -> Option<Point> {
        match self.spaces.get(&p)? {
            Space::Guest(i) | Space::Bath(i) => Some(self.guests[*i].entrance),
            _ => None,
        }
    }

    pub fn room_at(&self, p: Point) -> Option<RoomKind> {
        self.spaces.get(&p).map(|s| s.kind())
    }

    pub(crate) fn select(site: &MotelSite, seed: u64, version: u32) -> Option<Self> {
        Self::select_for_district(site, seed, version, None)
    }

    pub(crate) fn select_for_district(
        site: &MotelSite,
        seed: u64,
        version: u32,
        district_fit: Option<MotelDistrictFit>,
    ) -> Option<Self> {
        if version < crate::regional::GALLERY_MOTEL_REGION_GENERATOR_VERSION || site.front_bays < 3
        {
            return None;
        }
        let style = sample(seed, 0x58e1_c470, site.entrance.x, site.entrance.y);
        let district_fit = district_fit
            .filter(|_| version >= crate::regional::COURT_DISTRICT_REGION_GENERATOR_VERSION);
        let writing = district_fit == Some(MotelDistrictFit::SparseCollector);
        if district_fit.is_none() && style % 100 >= 55 {
            return None;
        }
        let (front_start, width, front, side) = match district_fit {
            Some(MotelDistrictFit::TownCollector) => (10, 4, 4, 4),
            Some(MotelDistrictFit::SparseCollector) => (14, 5, 4, 4),
            None => archived_wings(site, style)?,
        };
        let deck_left = if writing { 8 } else { 7 };
        let side_pitch = if writing { 5 } else { 4 };
        let reception = GalleryReception::select(seed, site.entrance);
        let mut spaces = BTreeMap::new();
        let mut guests = Vec::new();
        let mut doors = Vec::new();
        let mut windows = BTreeSet::new();
        let xy = |x, y| site.world(Point::new(x, y));
        for (row, count) in [(0, front), (1, side)] {
            for i in 0..count {
                let span = if row == 0 { width } else { side_pitch };
                let at = |u, d| {
                    let u = if writing && style & 0x1000 != 0 {
                        span - 1 - u
                    } else {
                        u
                    };
                    if row == 0 {
                        xy(front_start + span * i + u, d)
                    } else {
                        xy(deck_left - 1 - d, span * i + u)
                    }
                };
                let depth = if writing {
                    8
                } else if span == 5 {
                    9
                } else {
                    7
                };
                let index = guests.len();
                for d in 0..depth {
                    for u in 0..span {
                        let tile = at(u, d);
                        if district_fit.is_some() && !site.indoor(site.local(tile)) {
                            return None;
                        }
                        let bath = if writing {
                            d < 3 && u >= 3
                        } else {
                            d >= depth - 2
                        };
                        spaces.insert(
                            tile,
                            if bath {
                                Space::Bath(index)
                            } else {
                                Space::Guest(index)
                            },
                        );
                    }
                }
                let short_leg = row == 1 && district_fit == Some(MotelDistrictFit::TownCollector);
                let entry = if style & 0x400 != 0 && !short_leg {
                    2
                } else {
                    1
                };
                let entrance = at(entry, 0);
                let outside = at(entry, -1);
                let roll = sample(seed, 0xa768, entrance.x, entrance.y);
                let (bath_door, bath_approach) = if writing {
                    (at(3, 2), at(2, 2))
                } else {
                    (at(2, depth - 2), at(2, depth - 3))
                };
                doors.extend([(entrance, outside), (bath_door, bath_approach)]);
                let win = if entry == 1 { 2 } else { 1 };
                let window = FloorEdge::new(at(win, 0), at(win, -1), FloorEdgeKind::Window);
                windows.insert((window.a, window.b));
                guests.push(MotelGuest {
                    row,
                    index: i as u8,
                    entrance,
                    outside,
                    bath_door,
                    bath_approach,
                    occupied_dressing: roll.is_multiple_of(4),
                    furnishing: (roll % 5) as u8,
                });
            }
        }
        let mut deck = BTreeSet::new();
        for x in deck_left..front_start + width * front {
            for y in -2..=-1 {
                deck.insert(xy(x, y));
            }
        }
        let leg_length = side * side_pitch
            - if district_fit == Some(MotelDistrictFit::TownCollector) {
                2
            } else {
                1
            };
        for y in 0..leg_length {
            for x in deck_left..=deck_left + 1 {
                deck.insert(xy(x, y));
            }
        }
        // The larger property keeps a sheltered return between the two wings.
        // Its width follows the gap between the side aisle and the front rooms.
        if writing {
            for x in deck_left + 2..front_start {
                for y in 0..7 {
                    deck.insert(xy(x, y));
                }
            }
        }
        for &p in &deck {
            spaces.insert(p, Space::Deck);
        }
        // A linen cupboard caps the public walk without wasting frontage at the elbow.
        let (linen_x, linen_y) = if writing {
            (deck_left + 2, 7)
        } else {
            (deck_left, leg_length.max(0))
        };
        for x in linen_x..=linen_x + 1 {
            for y in linen_y..linen_y + 3 {
                spaces.insert(xy(x, y), Space::Linen);
            }
        }
        doors.push((xy(linen_x, linen_y), xy(linen_x, linen_y - 1)));
        let stairs: Vec<_> = (-2..=-1)
            .map(|y| StairFlight {
                lower: StoreyPosition {
                    point: xy(deck_left - 4, y),
                    level: 0,
                },
                upper: StoreyPosition {
                    point: xy(deck_left, y),
                    level: 1,
                },
                treads: [
                    xy(deck_left - 3, y),
                    xy(deck_left - 2, y),
                    xy(deck_left - 1, y),
                ],
            })
            .collect();
        let mut edges = BTreeMap::new();
        let mut rails = Vec::new();
        for (&p, space) in &spaces {
            for d in CARDINAL {
                let q = Point::new(p.x + d.x, p.y + d.y);
                let neighbor = spaces.get(&q);
                if neighbor == Some(space) || neighbor.is_some() && q < p {
                    continue;
                }
                if *space == Space::Deck
                    && stairs
                        .iter()
                        .any(|s| s.upper.point == p && s.treads[2] == q)
                {
                    continue;
                }
                let mut edge = FloorEdge::new(p, q, FloorEdgeKind::Wall);
                if let Some((anchor, _)) = doors
                    .iter()
                    .find(|&&(a, b)| a.min(b) == edge.a && a.max(b) == edge.b)
                {
                    edge.kind = FloorEdgeKind::Door { anchor: *anchor };
                } else if windows.contains(&(edge.a, edge.b)) {
                    edge.kind = FloorEdgeKind::Window;
                }
                if *space == Space::Deck && neighbor.is_none() {
                    rails.push(edge);
                }
                edges.insert((edge.a, edge.b), edge);
            }
        }
        let mut cells: Vec<_> = spaces
            .iter()
            .map(|(&point, s)| FloorCell {
                point,
                kind: FloorCellKind::Room(s.kind()),
            })
            .collect();
        for stair in &stairs {
            cells.extend(stair.treads.map(|point| FloorCell {
                point,
                kind: FloorCellKind::Opening,
            }));
        }
        cells.sort_by_key(|c| c.point);
        rails.sort();
        let end = front_start + width * front - 1;
        let mut posts: Vec<_> = (deck_left..end)
            .step_by(4)
            .chain(std::iter::once(end))
            .map(|x| xy(x, -2))
            .collect();
        posts.sort();
        let (finish, board_species) = match district_fit {
            Some(MotelDistrictFit::TownCollector) => {
                (GalleryDeckFinish::Boards, Some(GalleryBoardSpecies::Oak))
            }
            Some(MotelDistrictFit::SparseCollector) => {
                (GalleryDeckFinish::Boards, Some(GalleryBoardSpecies::Pine))
            }
            None => match (style >> 48) % 8 {
                6 => (GalleryDeckFinish::Tile, None),
                7 => (GalleryDeckFinish::Concrete, None),
                _ => (
                    GalleryDeckFinish::Boards,
                    Some(if style & (1 << 59) == 0 {
                        GalleryBoardSpecies::Oak
                    } else {
                        GalleryBoardSpecies::Pine
                    }),
                ),
            },
        };
        let wall_lights = facade_lights(&spaces, &deck, &edges, &doors, style);
        let mut outer: Vec<_> = deck
            .iter()
            .copied()
            .filter_map(|p| {
                let local = site.local(p);
                let side = if local.y == -2 && local.x > deck_left + 1 {
                    Point::new(local.x, -1)
                } else if local.x == deck_left + 1 && local.y > 0 {
                    Point::new(deck_left, local.y)
                } else {
                    return None;
                };
                let front = site.world(side);
                if guests.iter().any(|g| g.outside == p) || !deck.contains(&front) {
                    return None;
                }
                Some((
                    sample(style, 0x58a7, p.x, p.y),
                    site.prop(local, side, PropRole::Chair),
                ))
            })
            .collect();
        outer.sort_unstable_by_key(|(rank, s)| (*rank, s.point));
        let mut deck_chairs: Vec<PropSlot> = Vec::new();
        for &(_, chair) in outer.iter().filter(|_| !writing) {
            if deck_chairs
                .iter()
                .all(|s| s.point.x.abs_diff(chair.point.x) + s.point.y.abs_diff(chair.point.y) >= 3)
            {
                deck_chairs.push(chair);
                if deck_chairs.len() == if guests.len() >= 5 { 2 } else { 1 } {
                    break;
                }
            }
        }
        deck_chairs.sort_by_key(|s| s.point);
        let mut deck_fixtures = Vec::new();
        if let Some(program) = district_fit {
            let town = program == MotelDistrictFit::TownCollector;
            // Use one outer square on each wing for the two planters; keep the bin on the
            // wider property’s front walk. Each object faces a continuous clear inner aisle.
            for side_wing in [false, true].into_iter().take(if town { 2 } else { 1 }) {
                let selected = outer
                    .iter()
                    .filter(|(_, slot)| {
                        let local = site.local(slot.point);
                        (local.y > 0) == side_wing
                            && !deck_chairs.iter().any(|c| c.point == slot.point)
                            && !doors.iter().any(|(_, outside)| *outside == slot.point)
                    })
                    .min_by_key(|(rank, slot)| {
                        // Ornament is distributed along the walk, with enough clearance at the stair.
                        let local = site.local(slot.point);
                        let distance = if side_wing {
                            local.y.abs_diff(leg_length / 2)
                        } else {
                            local.x.abs_diff(front_start + width)
                        };
                        (distance, *rank)
                    });
                if let Some(&(_, mut slot)) = selected {
                    slot.role = if town {
                        PropRole::PottedFicus
                    } else {
                        PropRole::LitterBin
                    };
                    deck_fixtures.push(slot);
                }
            }
        }
        let mut deck_props = deck_chairs.clone();
        deck_props.extend_from_slice(&deck_fixtures);
        deck_props.sort_by_key(|s| s.point);
        let reception_counter = site.prop(Point::new(1, 1), Point::new(1, 0), PropRole::Counter);
        let counter_run = vec![
            site.prop(Point::new(0, 2), Point::new(1, 2), PropRole::Counter),
            site.prop(Point::new(0, 1), Point::new(0, 0), PropRole::Counter),
            reception_counter,
        ];
        Some(Self {
            district_fit,
            deck: deck.into_iter().collect(),
            rails,
            stairs,
            posts,
            guests,
            reception,
            counter_run,
            reception_counter,
            clerk: xy(1, 2),
            finish,
            board_species,
            wall_lights,
            deck_chairs,
            deck_fixtures,
            spaces,
            upper: FloorPlan {
                level: 1,
                cells,
                edges: edges.into_values().collect(),
                props: deck_props,
            },
        })
    }

    pub(crate) fn install(&self, site: &MotelSite, building: &mut BuildingPlan) {
        let Some(model) = building.resolved_storeys.as_mut() else {
            return;
        };
        let Some(grade) = model.floor_mut(0) else {
            return;
        };
        for flight in &self.stairs {
            for p in std::iter::once(flight.lower.point).chain(flight.treads) {
                grade.cells.push(FloorCell {
                    point: p,
                    kind: FloorCellKind::Room(RoomKind::Circulation),
                });
                building.tiles.push(p);
            }
        }
        grade
            .props
            .retain(|s| s.point != site.world(Point::new(0, 1)));
        grade.props.extend_from_slice(&self.counter_run);
        // The front desk, wall shelves and public table share a clear aisle to reception.
        for (x, y, dx, dy, role) in [
            (5, 3, -1, 0, PropRole::Shelf),
            (5, 2, -1, 0, PropRole::Table),
        ] {
            grade
                .props
                .push(site.prop(Point::new(x, y), Point::new(x + dx, y + dy), role));
        }
        grade.props.sort_by_key(|s| s.point);
        grade.cells.sort_by_key(|c| c.point);
        building.tiles.sort();
        building.storeys = 2;
        model.stairs = self.stairs.clone();
        model.floors.push(self.upper.clone());
    }
}

fn archived_wings(site: &MotelSite, style: u64) -> Option<(i32, i32, i32, i32)> {
    let start = 9.max(site.row(0).0);
    let width = if (style >> 12).is_multiple_of(4) {
        5
    } else {
        4
    };
    let available = (site.width() - start) / width;
    if available < 2 {
        return None;
    }
    let front = (2 + ((style >> 16) % 3) as i32).min(available);
    let side = if (style >> 22).is_multiple_of(4) {
        0
    } else {
        let fit = (0..4)
            .take_while(|&i| {
                (0..7).all(|x| (4 * i..4 * i + 4).all(|y| site.indoor(Point::new(x, y))))
            })
            .count() as i32;
        fit.min(2 + ((style >> 28) % 3) as i32)
    };
    Some((start, width, front, side))
}

fn facade_lights(
    spaces: &BTreeMap<Point, Space>,
    deck: &BTreeSet<Point>,
    edges: &BTreeMap<(Point, Point), FloorEdge>,
    doors: &[(Point, Point)],
    seed: u64,
) -> Vec<GuestWall> {
    let mut marks = Vec::new();
    for &(inside, outside) in doors {
        if !deck.contains(&outside) {
            continue;
        }
        let mark = deck
            .iter()
            .flat_map(|&p| {
                CARDINAL
                    .iter()
                    .enumerate()
                    .map(move |(d, n)| (p, d as u8, Point::new(p.x + n.x, p.y + n.y)))
            })
            .filter(|&(p, _, wall)| {
                spaces.get(&wall) == spaces.get(&inside)
                    && edges
                        .get(&(p.min(wall), p.max(wall)))
                        .is_some_and(|e| e.kind == FloorEdgeKind::Wall)
            })
            .min_by_key(|&(p, d, _)| {
                (
                    p.x.abs_diff(outside.x) + p.y.abs_diff(outside.y),
                    sample(seed, u64::from(d), p.x, p.y),
                )
            })
            .map(|(point, d, _)| GuestWall {
                point,
                facing: (d + 2) % 4,
            });
        if let Some(mark) = mark {
            marks.push(mark);
        }
    }
    marks.sort_by_key(|m| (m.point, m.facing));
    marks.dedup();
    marks
}
