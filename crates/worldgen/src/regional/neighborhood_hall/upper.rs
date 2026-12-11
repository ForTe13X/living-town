//! Supported public upper floor on a District hall plate.

use crate::storeys::{FloorEdge, FloorEdgeKind, StairFlight};

use super::{BuildingStoreys, CARDINAL, FloorCell, FloorCellKind as Cell, FloorPlan, Frame};
use super::{NeighborhoodHall, Point, PropRole, RoomKind, StoreyPosition, grade};

const FRONT: i32 = 0;
const BACK: i32 = 7;
const LEFT: i32 = -7;
const RIGHT: i32 = 4;

pub(super) fn fit(
    frame: Frame,
    hall: &NeighborhoodHall,
    grade_plan: &BuildingStoreys,
    supply: Point,
) -> Option<BuildingStoreys> {
    let mut structure = grade_plan.clone();
    let grade_floor = structure.floors.first_mut()?;
    let lower = frame.at(-2, 1);
    let upper = frame.at(-6, 1);
    let treads = [-3, -4, -5].map(|x| frame.at(x, 1));
    let meeting = Cell::Room(RoomKind::Meeting);
    for point in [lower, upper].into_iter().chain(treads) {
        if grade_floor.cell(point) != Some(meeting)
            || grade_floor.props.iter().any(|prop| prop.point == point)
            || point == supply
        {
            return None;
        }
    }

    let chair = frame.at(-6, 3);
    // The deep form needs the aisle between its two tables to reach the
    // outer end of the stair. Seat the displaced chair on the inner side.
    let chair_slot = if frame.back == 11 {
        frame.fixture(-3, 5, PropRole::Chair, [0, 1])
    } else {
        frame.fixture(-5, 4, PropRole::Chair, [0, 1])
    };
    if grade_floor.cell(chair_slot.point) != Some(meeting)
        || chair_slot.point == supply
        || grade_floor
            .props
            .iter()
            .any(|prop| prop.point == chair_slot.point)
    {
        return None;
    }
    *grade_floor
        .props
        .iter_mut()
        .find(|prop| prop.point == chair && prop.role == PropRole::Chair)? = chair_slot;
    grade_floor.props.sort_unstable_by_key(|prop| prop.point);
    for cell in &mut grade_floor.cells {
        if treads.contains(&cell.point) {
            cell.kind = Cell::Opening;
        }
    }

    let flight = StairFlight {
        lower: grade(lower),
        upper: at_upper(upper),
        treads,
    };
    let upper_floor = upper_floor(frame, grade_floor, flight)?;
    structure.floors.push(upper_floor);
    structure.stairs.push(flight);

    let entrance = grade(hall.entrance);
    let all = structure.reachable_cells(entrance, |_| true);
    let public = structure.reachable_cells(entrance, |at| {
        at.level != 0 || (at.point != hall.staff_door && at.point != hall.bath_door)
    });
    let lobby = structure.reachable_cells(entrance, |at| at == entrance);
    if structure.floors.iter().any(|floor| {
        floor.cells.iter().any(|cell| {
            let at = StoreyPosition {
                point: cell.point,
                level: floor.level,
            };
            let reachable = if floor.level == 0 { &all } else { &public };
            cell.kind.walkable()
                && floor.props.iter().all(|prop| prop.point != cell.point)
                && !reachable.contains(&at)
        })
    }) || !public.contains(&flight.lower)
        || !public.contains(&flight.upper)
        || lobby.contains(&flight.lower)
        || !lobby.contains(&grade(hall.reception_approach))
        || public.contains(&grade(hall.records_approach))
        || public.contains(&grade(hall.records_shelf_approach))
        || !all.contains(&grade(supply))
    {
        return None;
    }

    let ground = structure.floor(0)?;
    for prop in ground.props.iter().filter(|prop| {
        prop.point == chair_slot.point
            || prop.role == PropRole::Table && ground.cell(prop.point) == Some(meeting)
    }) {
        if !public.contains(&grade(contact(*prop))) {
            return None;
        }
    }
    let upper = structure.floor(1)?;
    for prop in &upper.props {
        let stand = contact(*prop);
        if upper.cell(stand) != upper.cell(prop.point) || !public.contains(&at_upper(stand)) {
            return None;
        }
    }
    Some(structure)
}

fn upper_floor(frame: Frame, below: &FloorPlan, flight: StairFlight) -> Option<FloorPlan> {
    use RoomKind::{Circulation, Meeting, Reading};

    let mut cells = Vec::new();
    for y in FRONT..=BACK {
        for x in LEFT..=RIGHT {
            let point = frame.at(x, y);
            let support = below.cell(point)?;
            // The upper front and outer flank bear on the existing facade and
            // side wall. The ground entrance spans its original wall opening.
            if (y == FRONT || x == LEFT) && !matches!(support, Cell::Wall | Cell::Door) {
                return None;
            }
            let kind = if x == LEFT || x == RIGHT || y == FRONT || y == BACK {
                Cell::Wall
            } else if flight.treads.contains(&point) {
                Cell::Opening
            } else if y <= FRONT + 2 {
                Cell::Room(Circulation)
            } else if x == -1 {
                Cell::Wall
            } else {
                Cell::Room(if x < -1 { Meeting } else { Reading })
            };
            cells.push(FloorCell { point, kind });
        }
    }

    let mut edges: Vec<_> = (LEFT + 1..RIGHT)
        .filter(|&x| x != -1)
        .map(|x| {
            let inside = frame.at(x, 3);
            let kind = if matches!(x, -4 | 1) {
                FloorEdgeKind::Door { anchor: inside }
            } else {
                FloorEdgeKind::Wall
            };
            FloorEdge::new(frame.at(x, 2), inside, kind)
        })
        .collect();
    let mut props = vec![
        frame.fixture(-5, 5, PropRole::Table, [0, 1]),
        frame.fixture(-6, 5, PropRole::Chair, [0, -1]),
        frame.fixture(-4, 5, PropRole::Chair, [0, -1]),
        frame.fixture(0, 5, PropRole::Table, [0, 1]),
        frame.fixture(1, 5, PropRole::Chair, [0, 1]),
        frame.fixture(3, 5, PropRole::Shelf, [-1, 0]),
    ];
    cells.sort_unstable_by_key(|cell| cell.point);
    edges.sort_unstable();
    props.sort_unstable_by_key(|prop| prop.point);
    Some(FloorPlan {
        level: 1,
        cells,
        edges,
        props,
    })
}

fn contact(slot: crate::PropSlot) -> Point {
    let [dx, dy] = CARDINAL[usize::from(slot.facing)];
    Point::new(slot.point.x + dx, slot.point.y + dy)
}

fn at_upper(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 1 }
}
