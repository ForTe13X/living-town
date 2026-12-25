//! A single screen and an upstairs projection room on an existing urban-loop address.

use super::{CivicVenue, twin::Auditorium};
use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind, Terrain,
    regional::{
        RegionalWorld, TractParcel, TractParcelKind, TractTile, UrbanDistrict, tract::site::within,
    },
    sample,
    storeys::{
        BuildingStoreys, FloorCell, FloorCellKind, FloorEdge, FloorEdgeKind, FloorPlan,
        StairFlight, StoreyPosition,
    },
};
use std::collections::{BTreeMap, VecDeque};

const DIRECTIONS: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];
const HALF_WIDTH: i32 = 7;
const BACK: i32 = 10;
const HALL_WALL: i32 = 3;
const SCREEN: i32 = BACK - 1;
const SEAT_BANK: [i32; 7] = [-5, -2, -1, 0, 1, 2, 5];
const STAIR_SIDE: u64 = 0x40da_c51e_9881_7493;

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct UrbanCinemaAccess {
    pub entrance: Point,
    pub inward: [i32; 2],
    pub district: Point,
    pub regional_road: [u32; 2],
    pub road_mouth: Point,
    /// Consecutive road squares from the admitted regional link to the cinema curb.
    pub regional_curb_to_street: Vec<Point>,
    /// The existing road edge, sidewalk, approach and main door, in order.
    pub street_to_door: Vec<Point>,
}

impl RegionalWorld {
    pub fn urban_cinema_access(&self, entrance: Point) -> Option<&UrbanCinemaAccess> {
        self.urban_cinema_access.get(&entrance)
    }

    pub fn urban_cinema_accesses(&self) -> impl Iterator<Item = &UrbanCinemaAccess> {
        self.urban_cinema_access.values()
    }

    pub(in crate::regional) fn fit_urban_cinemas(&mut self) {
        let mut selected: BTreeMap<_, _> = self
            .urban_districts()
            .iter()
            .flat_map(|district| {
                district
                    .parcels
                    .iter()
                    .map(move |parcel| (district, parcel))
            })
            .filter_map(|(district, parcel)| {
                if parcel.kind != TractParcelKind::Service
                    || parcel.plan_ref()?.civic_venue() != Some(CivicVenue::Cinema)
                {
                    return None;
                }
                let frame = Frame {
                    entrance: parcel.id,
                    inward: parcel.forward,
                };
                if !fits(self, district, parcel, frame) {
                    return None;
                }
                let access = public_access(self, district, frame)?;
                Some((parcel.id, (build(self.seed(), frame), access)))
            })
            .collect();
        for parcel in self.urban.service_parcels_mut() {
            if let Some((plan, access)) = selected.remove(&parcel.id) {
                parcel.plan = Some(plan);
                self.urban_cinema_access.insert(parcel.id, access);
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Frame {
    entrance: Point,
    inward: [i32; 2],
}

impl Frame {
    fn at(self, x: i32, y: i32) -> Point {
        let [dx, dy] = self.inward;
        Point::new(
            self.entrance.x + x * dy + y * dx,
            self.entrance.y - x * dx + y * dy,
        )
    }

    fn position(self, x: i32, y: i32, level: i8) -> StoreyPosition {
        StoreyPosition {
            point: self.at(x, y),
            level,
        }
    }

    fn fixture(self, x: i32, y: i32, role: PropRole, [across, forward]: [i32; 2]) -> PropSlot {
        let point = self.at(x, y);
        let toward = self.at(x + across, y + forward);
        let facing = DIRECTIONS
            .iter()
            .position(|&axis| axis == [toward.x - point.x, toward.y - point.y])
            .unwrap_or(0) as u8;
        PropSlot {
            point,
            role,
            facing,
        }
    }
}

fn fits(
    world: &RegionalWorld,
    district: &UrbanDistrict,
    parcel: &TractParcel,
    frame: Frame,
) -> bool {
    let mut lowest = u16::MAX;
    let mut highest = 0;
    for y in 0..=BACK {
        for x in -HALF_WIDTH..=HALF_WIDTH {
            let point = frame.at(x, y);
            if !within(point, parcel.min, parcel.max)
                || district
                    .parcels
                    .iter()
                    .any(|other| other.id != parcel.id && within(point, other.min, other.max))
                || !(parcel.floor_cell(point).is_some()
                    || district.tile(point) == Some(TractTile::Lawn))
                || !world.atlas().is_dry_ground(point)
            {
                return false;
            }
            let Some(land) = world.atlas().sample(point) else {
                return false;
            };
            lowest = lowest.min(land.elevation_m);
            highest = highest.max(land.elevation_m);
            if highest - lowest > 1 {
                return false;
            }
        }
    }
    true
}

fn public_access(
    world: &RegionalWorld,
    district: &UrbanDistrict,
    frame: Frame,
) -> Option<UrbanCinemaAccess> {
    let mut street_to_door = vec![frame.entrance];
    for depth in 1..=8 {
        let point = frame.at(0, -depth);
        let tile = world.tile(point);
        if tile.feature.is_some()
            || tile
                .elevation
                .abs_diff(world.tile(*street_to_door.last()?).elevation)
                > 1
        {
            return None;
        }
        street_to_door.push(point);
        match (district.tile(point), tile.terrain) {
            (Some(TractTile::Street), Terrain::Road) => break,
            (Some(TractTile::Path | TractTile::Sidewalk), Terrain::Pavement) => {}
            _ => return None,
        }
    }
    street_to_door.reverse();
    let curb = *street_to_door.first()?;
    if district.tile(curb) != Some(TractTile::Street) {
        return None;
    }
    let regional_curb_to_street = road_path(world, district, curb)?;
    Some(UrbanCinemaAccess {
        entrance: frame.entrance,
        inward: frame.inward,
        district: district.id,
        regional_road: district.road,
        road_mouth: *regional_curb_to_street.first()?,
        regional_curb_to_street,
        street_to_door,
    })
}

fn road_path(world: &RegionalWorld, district: &UrbanDistrict, curb: Point) -> Option<Vec<Point>> {
    let [road_a, road_b] = district.road;
    let mut mouths = district.accesses;
    mouths.sort_unstable();
    let mut queue = VecDeque::new();
    let mut previous = BTreeMap::new();
    for mouth in mouths {
        let tile = world.tile(mouth);
        if world.road_link_covers(road_a, road_b, mouth)
            && tile.terrain == Terrain::Road
            && tile.feature.is_none()
        {
            previous.insert(mouth, None);
            queue.push_back((mouth, tile.elevation));
        }
    }
    while let Some((point, elevation)) = queue.pop_front() {
        if point == curb {
            let mut route = vec![point];
            let mut tip = point;
            while let Some(prior) = previous[&tip] {
                route.push(prior);
                tip = prior;
            }
            route.reverse();
            return Some(route);
        }
        for [dx, dy] in DIRECTIONS {
            let next = Point::new(point.x + dx, point.y + dy);
            if district.tile(next) != Some(TractTile::Street) || previous.contains_key(&next) {
                continue;
            }
            let tile = world.tile(next);
            if tile.terrain == Terrain::Road
                && tile.feature.is_none()
                && elevation.abs_diff(tile.elevation) <= 1
            {
                previous.insert(next, Some(point));
                queue.push_back((next, tile.elevation));
            }
        }
    }
    None
}

fn floor(
    frame: Frame,
    level: i8,
    classify: impl Fn(i32, i32) -> FloorCellKind,
    mut props: Vec<PropSlot>,
    mut edges: Vec<FloorEdge>,
) -> FloorPlan {
    let mut cells = Vec::new();
    for y in 0..=BACK {
        for x in -HALF_WIDTH..=HALF_WIDTH {
            cells.push(FloorCell {
                point: frame.at(x, y),
                kind: classify(x, y),
            });
        }
    }
    cells.sort_unstable_by_key(|cell| cell.point);
    props.sort_unstable_by_key(|slot| slot.point);
    edges.sort_unstable();
    FloorPlan {
        level,
        cells,
        props,
        edges,
    }
}

fn shell(x: i32, y: i32) -> bool {
    x.abs() == HALF_WIDTH || y == 0 || y == BACK
}

fn grade(frame: Frame, foyer_side: i32) -> FloorPlan {
    use FloorCellKind::{Door, Room, Wall};
    let mut props = vec![
        frame.fixture(0, SCREEN, PropRole::CinemaScreen, [0, -1]),
        frame.fixture(foyer_side * 2, 1, PropRole::Counter, [-foyer_side, 0]),
        frame.fixture(-foyer_side * 2, 1, PropRole::Table, [-foyer_side, 0]),
        frame.fixture(-foyer_side * 6, 1, PropRole::Shelf, [foyer_side, 0]),
    ];
    for row in HALL_WALL + 2..SCREEN {
        props.extend(SEAT_BANK.map(|seat| frame.fixture(seat, row, PropRole::Chair, [0, 1])));
    }
    let classify = |x, y| {
        let foyer_x = x * foyer_side;
        if (x, y) == (0, 0) || (foyer_x, y) == (3, HALL_WALL) || (foyer_x, y) == (4, 2) {
            Door
        } else if shell(x, y) || y == HALL_WALL || y < HALL_WALL && foyer_x == 4 {
            Wall
        } else if y > HALL_WALL {
            Room(RoomKind::Meeting)
        } else if foyer_x > 4 {
            Room(RoomKind::Bath)
        } else {
            Room(RoomKind::Reading)
        }
    };
    floor(frame, 0, classify, props, Vec::new())
}

fn upper(frame: Frame, foyer_side: i32) -> FloorPlan {
    use FloorCellKind::{Door, Opening, Room, Wall};
    let props = vec![
        frame.fixture(0, HALL_WALL, PropRole::FilmProjector, [0, 1]),
        frame.fixture(foyer_side * 5, 1, PropRole::Shelf, [0, 1]),
    ];
    let edges = (-HALF_WIDTH + 1..HALF_WIDTH)
        .map(|x| {
            let kind = if x == 0 {
                FloorEdgeKind::Window
            } else {
                FloorEdgeKind::Wall
            };
            FloorEdge::new(frame.at(x, HALL_WALL), frame.at(x, HALL_WALL + 1), kind)
        })
        .collect();
    let classify = |x, y| {
        let foyer_x = x * foyer_side;
        if shell(x, y) {
            Wall
        } else if y > HALL_WALL || y == 2 && (-4..=-2).contains(&foyer_x) {
            Opening
        } else if foyer_x == 3 {
            if y == 2 { Door } else { Wall }
        } else if foyer_x > 3 {
            Room(RoomKind::Storage)
        } else if foyer_x < -2 {
            Room(RoomKind::Circulation)
        } else {
            Room(RoomKind::Staff)
        }
    };
    floor(frame, 1, classify, props, edges)
}

fn build(seed: u64, frame: Frame) -> BuildingPlan {
    let foyer_side =
        if sample(seed, STAIR_SIDE, frame.entrance.x, frame.entrance.y).is_multiple_of(2) {
            -1
        } else {
            1
        };
    let grade = grade(frame, foyer_side);
    let upstairs = upper(frame, foyer_side);
    let stair = StairFlight {
        lower: frame.position(-5 * foyer_side, 2, 0),
        upper: frame.position(-foyer_side, 2, 1),
        treads: [-4, -3, -2].map(|across| frame.at(across * foyer_side, 2)),
    };
    let mut tiles: Vec<_> = grade.cells.iter().map(|cell| cell.point).collect();
    tiles.sort_unstable_by_key(|p| (p.y, p.x));
    let mut rooms: Vec<_> = grade
        .cells
        .iter()
        .filter_map(|cell| {
            let kind = match cell.kind {
                FloorCellKind::Room(kind) => kind,
                FloorCellKind::Door => RoomKind::Circulation,
                _ => return None,
            };
            Some((cell.point, kind))
        })
        .collect();
    rooms.sort_unstable_by_key(|(point, _)| (point.y, point.x));
    BuildingPlan {
        id: frame.entrance,
        door: frame.entrance,
        supply: frame.at(0, 1),
        kind: BuildingKind::Civic,
        storeys: 2,
        tiles,
        room_tiles: rooms,
        props: grade.props.clone(),
        dwellings: Vec::new(),
        detached_family: None,
        storefront: None,
        resolved_storeys: Some(Box::new(BuildingStoreys {
            id: frame.entrance,
            floors: vec![grade, upstairs],
            stairs: vec![stair],
            upper_home: Default::default(),
            lodging: Default::default(),
            kitchen_runs: Default::default(),
            domestic_rooms: Default::default(),
            seating: Default::default(),
        })),
    }
}

/// The one-screen, two-storey cinema has a physical projector above its foyer.
pub fn is_neighborhood(plan: &BuildingPlan) -> bool {
    plan.kind == BuildingKind::Civic
        && plan.storeys == 2
        && plan
            .props
            .iter()
            .filter(|s| s.role == PropRole::CinemaScreen)
            .take(2)
            .count()
            == 1
        && plan
            .resolved_storeys
            .as_ref()
            .and_then(|storeys| storeys.floor(1))
            .is_some_and(|upper| {
                upper
                    .props
                    .iter()
                    .filter(|s| s.role == PropRole::FilmProjector)
                    .take(2)
                    .count()
                    == 1
            })
}

/// Resolve the screen, seating and booth from the same signed floorplan used for navigation.
pub fn auditorium(plan: &BuildingPlan) -> Option<Auditorium> {
    if !is_neighborhood(plan) {
        return None;
    }
    let storeys = plan.resolved_storeys.as_ref()?;
    let grade = storeys.floor(0)?;
    let upper = storeys.floor(1)?;
    let screen = grade
        .props
        .iter()
        .find(|slot| slot.role == PropRole::CinemaScreen)?;
    let machine = upper
        .props
        .iter()
        .find(|slot| slot.role == PropRole::FilmProjector)?;
    let [dx, dy] = *DIRECTIONS.get(usize::from(machine.facing))?;
    let offset = [
        screen.point.x - machine.point.x,
        screen.point.y - machine.point.y,
    ];
    if DIRECTIONS.get(usize::from(screen.facing)) != Some(&[-dx, -dy])
        || offset[0] * dy != offset[1] * dx
        || offset[0] * dx + offset[1] * dy <= 0
    {
        return None;
    }
    let projection_work = Point::new(machine.point.x - dx, machine.point.y - dy);
    let porthole = *upper.edge_between(
        machine.point,
        Point::new(machine.point.x + dx, machine.point.y + dy),
    )?;
    if porthole.kind != FloorEdgeKind::Window
        || upper.cell(machine.point) != Some(FloorCellKind::Room(RoomKind::Staff))
        || upper.cell(projection_work) != Some(FloorCellKind::Room(RoomKind::Staff))
    {
        return None;
    }
    let room = grade.room_region(screen.point, |_| true);
    let door = grade
        .cells
        .iter()
        .find(|cell| {
            cell.kind == FloorCellKind::Door
                && DIRECTIONS.iter().any(|[dx, dy]| {
                    room.contains(&Point::new(cell.point.x + dx, cell.point.y + dy))
                })
        })?
        .point;
    let seats = grade
        .props
        .iter()
        .filter(|slot| slot.role == PropRole::Chair && room.contains(&slot.point))
        .map(|slot| slot.point)
        .collect();
    Some(Auditorium {
        number: 1,
        door,
        screen: StoreyPosition {
            point: screen.point,
            level: 0,
        },
        projector: StoreyPosition {
            point: machine.point,
            level: 1,
        },
        projection_work: StoreyPosition {
            point: projection_work,
            level: 1,
        },
        porthole,
        facing: [dx, dy],
        seats,
    })
}
