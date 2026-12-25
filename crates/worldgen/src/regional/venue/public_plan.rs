//! Grade foyer routes and standing row access projected from the signed cinema.

use std::collections::{BTreeMap, BTreeSet, VecDeque, btree_map::Entry};

use crate::{
    BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    storeys::{FloorCellKind, FloorPlan},
};

use super::{CivicVenue, RegionalWorld, auditoriums};

const CARDINAL: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum CinemaPublicZone {
    Entry,
    Foyer,
    Concession,
    Landing,
    Aisle,
    RowAccess,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CinemaConcession {
    pub fixture: PropSlot,
    pub stand: Point,
    /// From the public entrance to the standing side of the concession table.
    pub route: Vec<Point>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CinemaProgramWall {
    pub wall: Point,
    /// Normal pointing into the foyer from the opaque grade partition.
    pub facing: [i32; 2],
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CinemaRowAccess {
    /// Rows are numbered from the screen toward the back.
    pub number: u8,
    /// Clear standing points alongside the seats, in visitor-left-to-right order.
    pub landings: Vec<Point>,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CinemaScreenApproach {
    pub number: u8,
    pub door: Point,
    pub foyer_stand: Point,
    pub screen: Point,
    pub program_wall: Option<CinemaProgramWall>,
    /// The public entrance through the foyer to the square before this door.
    pub foyer_route: Vec<Point>,
    /// The auditorium door to the standing aisle along the row nearest the screen.
    pub aisle_route: Vec<Point>,
    pub rows: Vec<CinemaRowAccess>,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CinemaPublicPlan {
    pub building: Point,
    pub inward: [i32; 2],
    pub screens: Vec<CinemaScreenApproach>,
    pub concession: Option<CinemaConcession>,
    foyer: BTreeSet<Point>,
    zones: BTreeMap<Point, CinemaPublicZone>,
}

impl CinemaPublicPlan {
    /// The public reading-room component, including the area under its fittings.
    pub fn contains_foyer(&self, point: Point) -> bool {
        self.foyer.contains(&point)
    }

    pub fn zone(&self, point: Point) -> Option<CinemaPublicZone> {
        self.zones.get(&point).copied()
    }
}

impl RegionalWorld {
    pub fn cinema_public(&self, building: Point) -> Option<&CinemaPublicPlan> {
        self.cinema_public_plans.get(&building)
    }

    pub(in crate::regional) fn fit_cinema_public_plans(&mut self) {
        self.cinema_public_plans = self
            .public_venues()
            .filter(|building| building.civic_venue() == Some(CivicVenue::Cinema))
            .filter_map(|building| fit(building).map(|plan| (building.id, plan)))
            .collect();
    }
}

fn fit(building: &BuildingPlan) -> Option<CinemaPublicPlan> {
    let storeys = building.resolved_storeys.as_ref()?;
    let floor = storeys.floor(0)?;
    let projected = auditoriums(building);
    let screens: Vec<_> = floor
        .props
        .iter()
        .filter(|slot| slot.role == PropRole::CinemaScreen)
        .collect();
    let [out_x, out_y] = *CARDINAL.get(usize::from(screens.first()?.facing))?;
    let inward @ [dx, dy] = [-out_x, -out_y];
    let foyer = floor.room_region(offset(building.door, inward), |_| true);
    let entry_step = offset(building.door, inward);
    if floor.cell(building.door) != Some(FloorCellKind::Door)
        || floor.cell(entry_step) != Some(FloorCellKind::Room(RoomKind::Reading))
        || screens.iter().any(|slot| slot.facing != screens[0].facing)
        || match &projected {
            Some(halls) => halls.len() != screens.len(),
            None => building.storeys != 1 || screens.len() != 1,
        }
    {
        return None;
    }
    let stair: BTreeSet<_> = storeys
        .stairs
        .iter()
        .filter(|flight| flight.lower.level == 0)
        .flat_map(|flight| flight.treads.into_iter().chain([flight.lower.point]))
        .collect();
    let reserved: BTreeSet<_> = floor
        .cells
        .iter()
        .filter(|cell| {
            cell.kind == FloorCellKind::Door
                && cell.point != building.door
                && CARDINAL.into_iter().any(|step| {
                    matches!(
                        floor.cell(offset(cell.point, step)),
                        Some(FloorCellKind::Room(
                            RoomKind::Bath | RoomKind::Staff | RoomKind::Kitchen
                        ))
                    )
                })
        })
        .map(|cell| cell.point)
        .flat_map(|point| CARDINAL.map(|side| offset(point, side)))
        .filter(|point| foyer.contains(point))
        .collect();
    let occupied: BTreeSet<_> = floor.props.iter().map(|slot| slot.point).collect();
    let walking = |point| !occupied.contains(&point) && !stair.contains(&point);
    if !walking(building.door) {
        return None;
    }
    // A neighborhood cinema's auditorium door and washroom can share a
    // foyer landing. Keep that square clear and end the foyer route there.
    let hall_contact = |point| {
        let door = offset(point, inward);
        floor.cell(door) == Some(FloorCellKind::Door)
            && floor.cell(offset(door, inward)) == Some(FloorCellKind::Room(RoomKind::Meeting))
    };
    let foyer_walk = |point| {
        point == building.door
            || (foyer.contains(&point)
                && walking(point)
                && (!reserved.contains(&point) || hall_contact(point)))
    };
    let steps = [inward, [dy, -dx], [-dy, dx], [-dx, -dy]];
    let lobby = Paths::from(floor, building.door, steps, foyer_walk, |point| {
        !reserved.contains(&point)
    });
    let room = |screen| floor.room_region(screen, |_| true);
    let approaches = match projected {
        Some(halls) => halls
            .into_iter()
            .map(|hall| {
                let point = hall.screen.point;
                let area = room(point);
                let landings = hall.seats.iter().filter_map(|&seat| {
                    let transit = hall.row_access(seat)?;
                    transit
                        .windows(2)
                        .all(|step| floor.edge_between(step[0], step[1]).is_none())
                        .then(|| (seat, transit[0]))
                });
                fit_screen(
                    floor,
                    &lobby,
                    steps,
                    (hall.number, point, hall.door),
                    &area,
                    walking,
                    landings,
                )
            })
            .collect::<Option<Vec<_>>>()?,
        None => {
            let screen = screens[0].point;
            let area = room(screen);
            let door = floor.cells.iter().find(|cell| {
                cell.kind == FloorCellKind::Door
                    && area.contains(&offset(cell.point, inward))
                    && foyer.contains(&offset(cell.point, steps[3]))
            })?;
            let landings = floor
                .props
                .iter()
                .filter(|slot| {
                    slot.role == PropRole::Chair
                        && area.contains(&slot.point)
                        && CARDINAL.get(usize::from(slot.facing)) == Some(&inward)
                })
                .flat_map(|slot| {
                    [steps[1], steps[2]].map(|step| (slot.point, offset(slot.point, step)))
                })
                .filter(|(seat, point)| floor.edge_between(*seat, *point).is_none());
            vec![fit_screen(
                floor,
                &lobby,
                steps,
                (1, screen, door.point),
                &area,
                walking,
                landings,
            )?]
        }
    };
    let concession = floor.props.iter().find_map(|slot| {
        if slot.role != PropRole::Table || !foyer.contains(&slot.point) {
            return None;
        }
        let face = *CARDINAL.get(usize::from(slot.facing))?;
        let route = std::iter::once(face).chain(steps).find_map(|step| {
            let stand = offset(slot.point, step);
            (!reserved.contains(&stand) && floor.edge_between(slot.point, stand).is_none())
                .then(|| lobby.route(stand))
                .flatten()
        })?;
        Some(CinemaConcession {
            fixture: *slot,
            stand: *route.last()?,
            route,
        })
    });
    let mut zones = BTreeMap::new();
    for approach in &approaches {
        zones.extend(
            approach
                .foyer_route
                .iter()
                .filter(|p| !reserved.contains(p))
                .map(|&p| (p, CinemaPublicZone::Foyer)),
        );
        zones.extend(
            approach
                .aisle_route
                .iter()
                .map(|&p| (p, CinemaPublicZone::Aisle)),
        );
        zones.extend(approach.rows.iter().flat_map(|row| {
            row.landings
                .iter()
                .map(|&p| (p, CinemaPublicZone::RowAccess))
        }));
        for point in [
            approach.foyer_stand,
            approach.door,
            offset(approach.door, inward),
        ] {
            if !reserved.contains(&point) {
                zones.insert(point, CinemaPublicZone::Landing);
            }
        }
    }
    if let Some(counter) = &concession {
        for &p in &counter.route {
            zones.entry(p).or_insert(CinemaPublicZone::Foyer);
        }
        zones.insert(counter.stand, CinemaPublicZone::Concession);
    }
    for point in [building.door, entry_step] {
        zones.entry(point).and_modify(|zone| {
            if *zone == CinemaPublicZone::Foyer {
                *zone = CinemaPublicZone::Entry;
            }
        });
    }
    Some(CinemaPublicPlan {
        building: building.id,
        inward,
        screens: approaches,
        concession,
        foyer: foyer.difference(&stair).copied().collect(),
        zones,
    })
}

fn fit_screen(
    floor: &FloorPlan,
    lobby: &Paths,
    steps: [[i32; 2]; 4],
    (number, screen, door): (u8, Point, Point),
    room: &BTreeSet<Point>,
    walking: impl Fn(Point) -> bool,
    landings: impl Iterator<Item = (Point, Point)>,
) -> Option<CinemaScreenApproach> {
    let [inward @ [dx, dy], left, right, outward] = steps;
    let foyer_stand = offset(door, outward);
    let hall_stand = offset(door, inward);
    if floor.cell(door) != Some(FloorCellKind::Door)
        || !room.contains(&hall_stand)
        || !walking(hall_stand)
        || !walking(door)
        || floor.edge_between(foyer_stand, door).is_some()
        || floor.edge_between(door, hall_stand).is_some()
    {
        return None;
    }
    let foyer_route = lobby.route(foyer_stand)?;
    let aisle = Paths::from(
        floor,
        door,
        steps,
        |p| p == door || room.contains(&p) && walking(p),
        |_| true,
    );
    let program_wall = [left, right].into_iter().find_map(|side| {
        let wall = offset(door, side);
        let front = offset(wall, outward);
        (floor.cell(wall) == Some(FloorCellKind::Wall)
            && lobby.reached(front)
            && room.contains(&offset(wall, inward))
            && floor.edge_between(wall, front).is_none())
        .then_some(CinemaProgramWall {
            wall,
            facing: outward,
        })
    });

    let mut by_row = BTreeMap::<i32, BTreeSet<Point>>::new();
    for (seat, stand) in landings {
        let depth = (screen.x - seat.x) * dx + (screen.y - seat.y) * dy;
        if depth > 0 && room.contains(&stand) && aisle.reached(stand) {
            by_row.entry(depth).or_default().insert(stand);
        }
    }
    let rows: Vec<_> = by_row
        .into_values()
        .enumerate()
        .map(|(index, points)| {
            let mut landings: Vec<_> = points.into_iter().collect();
            landings.sort_unstable_by_key(|p| (p.x - screen.x) * dy - (p.y - screen.y) * dx);
            CinemaRowAccess {
                number: index as u8 + 1,
                landings,
            }
        })
        .collect();
    let aisle_route = rows
        .first()?
        .landings
        .iter()
        .filter_map(|&stand| aisle.route(stand))
        .min_by_key(Vec::len)?;
    Some(CinemaScreenApproach {
        number,
        door,
        foyer_stand,
        screen,
        program_wall,
        foyer_route,
        aisle_route,
        rows,
    })
}

fn offset(p: Point, [dx, dy]: [i32; 2]) -> Point {
    Point::new(p.x + dx, p.y + dy)
}

struct Paths {
    start: Point,
    previous: BTreeMap<Point, Point>,
}

impl Paths {
    fn from(
        floor: &FloorPlan,
        start: Point,
        directions: [[i32; 2]; 4],
        passable: impl Fn(Point) -> bool,
        through: impl Fn(Point) -> bool,
    ) -> Self {
        let mut queue = VecDeque::from([start]);
        let mut previous = BTreeMap::from([(start, start)]);
        while let Some(point) = queue.pop_front() {
            for next in directions.map(|step| offset(point, step)) {
                if floor.edge_between(point, next).is_none()
                    && passable(next)
                    && let Entry::Vacant(entry) = previous.entry(next)
                {
                    entry.insert(point);
                    if through(next) {
                        queue.push_back(next);
                    }
                }
            }
        }
        Self { start, previous }
    }

    fn reached(&self, point: Point) -> bool {
        self.previous.contains_key(&point)
    }

    fn route(&self, mut point: Point) -> Option<Vec<Point>> {
        if !self.reached(point) {
            return None;
        }
        let mut route = vec![point];
        while point != self.start {
            point = self.previous[&point];
            route.push(point);
        }
        route.reverse();
        Some(route)
    }
}
