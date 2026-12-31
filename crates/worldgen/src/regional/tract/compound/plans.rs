use super::{ParcelFrame, REAR_WALL, Rect, TractShop, TractShopKind};
use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    furnishing::{room_fit, seating, upper_home},
    storeys::{
        BuildingStoreys, DwellingPlan, FloorCell, FloorCellKind as Cell, FloorPlan, StairFlight,
        StoreyPosition,
    },
};

fn floor(
    frame: ParcelFrame,
    rect: &Rect,
    level: i8,
    kind: impl Fn(i32, i32) -> Cell,
    props: Vec<PropSlot>,
) -> FloorPlan {
    let mut cells: Vec<_> = rect
        .cells()
        .map(|(x, y)| FloorCell {
            point: frame.at(x, y),
            kind: kind(x, y),
        })
        .collect();
    cells.sort_unstable_by_key(|c| c.point);
    FloorPlan {
        level,
        cells,
        props,
        edges: Vec::new(),
    }
}

fn slot(point: Point, role: PropRole, side: Point) -> PropSlot {
    let facing = match (side.x - point.x, side.y - point.y) {
        (0, -1) => 0,
        (1, 0) => 1,
        (0, 1) => 2,
        (-1, 0) => 3,
        _ => unreachable!("tract fixture side must be cardinal"),
    };
    PropSlot {
        point,
        role,
        facing,
    }
}

fn building(
    kind: BuildingKind,
    door: Point,
    supply: Point,
    floors: Vec<FloorPlan>,
    stairs: Vec<StairFlight>,
    dwellings: Vec<DwellingPlan>,
) -> BuildingPlan {
    let grade = &floors[0];
    let tiles = grade.cells.iter().map(|c| c.point).collect();
    let room_tiles = grade
        .cells
        .iter()
        .filter_map(|c| match c.kind {
            Cell::Room(kind) => Some((c.point, kind)),
            Cell::Door => Some((c.point, RoomKind::Circulation)),
            _ => None,
        })
        .collect();
    let props = grade.props.clone();
    let storeys = floors.len() as u8;
    BuildingPlan {
        id: door,
        door,
        kind,
        storeys,
        supply,
        tiles,
        room_tiles,
        props,
        resolved_storeys: Some(Box::new(BuildingStoreys {
            id: door,
            floors,
            stairs,
            seating: Default::default(),
            lodging: Default::default(),
            kitchen_runs: Default::default(),
            domestic_rooms: Default::default(),
            upper_home: Default::default(),
        })),
        dwellings,
        detached_family: None,
        storefront: None,
    }
}

pub(super) fn shop(
    version: u32,
    frame: ParcelFrame,
    rect: &Rect,
    door_x: i32,
    kind: TractShopKind,
) -> (TractShop, BuildingPlan) {
    let x = rect.x.start + 1;
    let right = rect.x.end - 2;
    let front = rect.y.start;
    let divider = REAR_WALL
        - match kind {
            TractShopKind::Produce => 4,
            TractShopKind::Stationery | TractShopKind::Hardware => 3,
        };
    let counter_y = front + 2;
    let entrance = frame.at(door_x, front);
    let receiving = frame.at(door_x, REAR_WALL);
    let counter = frame.at(x, counter_y);
    let counter_side = frame.at(x + 1, counter_y);
    let stock = frame.at(x, REAR_WALL - 2);
    let stock_side = frame.at(x + 1, REAR_WALL - 2);
    let mut props = vec![
        slot(counter, PropRole::Counter, counter_side),
        slot(stock, PropRole::Shelf, stock_side),
        slot(
            frame.at(right, REAR_WALL - 1),
            PropRole::Counter,
            frame.at(right - 1, REAR_WALL - 1),
        ),
        slot(
            frame.at(right, REAR_WALL - 2),
            PropRole::Chair,
            frame.at(right - 1, REAR_WALL - 2),
        ),
    ];
    let washroom = crate::regional::fitted_public_washrooms(version)
        && kind == TractShopKind::Produce
        && right - 1 > door_x;
    if washroom {
        props.push(slot(
            frame.at(right, REAR_WALL - 3),
            PropRole::Shelf,
            frame.at(right - 1, REAR_WALL - 3),
        ));
        props.push(slot(
            frame.at(right - 1, REAR_WALL - 3),
            PropRole::Counter,
            frame.at(right - 1, REAR_WALL - 2),
        ));
    }
    for y in front + 1..divider {
        let display = match kind {
            TractShopKind::Produce => PropRole::Table,
            TractShopKind::Stationery | TractShopKind::Hardware => PropRole::Shelf,
        };
        props.push(slot(frame.at(right, y), display, frame.at(right - 1, y)));
    }
    // Display supports occupy their wall. The middle aisle remains continuous
    // from the public doorway to the independently closable goods room.
    let grade = floor(
        frame,
        rect,
        0,
        |u, v| {
            if u == door_x && [front, divider, REAR_WALL].contains(&v) {
                Cell::Door
            } else if rect.boundary(u, v) || v == divider {
                Cell::Wall
            } else if v < divider {
                Cell::Room(RoomKind::Retail)
            } else if washroom && v == REAR_WALL - 3 && u >= right - 1 && u > door_x {
                Cell::Room(RoomKind::Bath)
            } else if u >= right - 1 && v >= REAR_WALL - 2 {
                // Two staff work sides face the receiving aisle. The aisle
                // and the independent merchant stock shelf stay in Storage.
                Cell::Room(RoomKind::Staff)
            } else {
                Cell::Room(RoomKind::Storage)
            }
        },
        props,
    );
    (
        TractShop {
            entrance,
            receiving,
            counter,
            counter_side,
            stock,
            stock_side,
        },
        building(
            BuildingKind::Shop,
            entrance,
            stock,
            vec![grade],
            vec![],
            vec![],
        ),
    )
}

pub(super) fn flats(
    seed: u64,
    version: u32,
    frame: ParcelFrame,
    rect: &Rect,
    door_x: i32,
    upper_front: i32,
) -> (BuildingPlan, Point, Point) {
    let split_x = rect.x.start;
    let hall = frame.at(door_x, rect.y.start);
    // Keep the staffed mailbox beyond the stairs so its working square
    // does not occupy the first indoor step or the way to the lower landing.
    let mail_depth = 9;
    let mail = frame.at(door_x + 1, mail_depth);
    let light = frame.at(rect.x.end - 1, mail_depth);
    let grade = floor(
        frame,
        rect,
        0,
        |x, y| {
            if (x, y) == (door_x, rect.y.start) {
                Cell::Door
            } else if rect.boundary(x, y) {
                Cell::Wall
            } else {
                Cell::Room(RoomKind::Circulation)
            }
        },
        vec![slot(mail, PropRole::Shelf, frame.at(door_x, mail_depth))],
    );
    let flights: Vec<_> = [(door_x, 3, 0), (door_x + 1, 8, 1)]
        .into_iter()
        .map(|(x, y, level)| StairFlight {
            lower: StoreyPosition {
                level,
                point: frame.at(x, y),
            },
            upper: StoreyPosition {
                level: level + 1,
                point: frame.at(x, y + 4),
            },
            treads: [frame.at(x, y + 1), frame.at(x, y + 2), frame.at(x, y + 3)],
        })
        .collect();
    let upper = Rect::new(0..rect.x.end, upper_front..REAR_WALL + 1);
    let mut floors = vec![grade];
    let mut dwellings = Vec::new();
    for (i, flight) in flights.iter().enumerate() {
        let level = flight.upper.level;
        let front_living = i == 0;
        let (room_partition, flat_door, private_end) = if front_living {
            (9, 8, 1)
        } else {
            // Leave a usable row beyond the bath door when the shopfront is recessed.
            (8.max(upper_front + 4), 12, -1)
        };
        let cabinet_y = room_partition + private_end;
        let bed_y = room_partition + 3 * private_end;
        let private_door = frame.at(split_x, flat_door);
        let view = floor(
            frame,
            &upper,
            level,
            |x, y| {
                if frame.at(x, y) == private_door {
                    Cell::Door
                } else if upper.boundary(x, y) || x == split_x {
                    Cell::Wall
                } else if flight.treads.contains(&frame.at(x, y)) {
                    Cell::Opening
                } else if x > split_x {
                    Cell::Room(RoomKind::Circulation)
                } else if y == room_partition {
                    if x == 2 || x == split_x - 2 {
                        Cell::Door
                    } else {
                        Cell::Wall
                    }
                } else if (y < room_partition) == front_living {
                    Cell::Room(RoomKind::Living)
                } else if x == 4 {
                    Cell::Wall
                } else if x > 4 {
                    Cell::Room(RoomKind::Rest)
                } else {
                    let depth = (y - room_partition) * private_end;
                    match (depth, x) {
                        (1, _) => Cell::Room(RoomKind::Kitchen),
                        (2, 2) => Cell::Door,
                        (2, _) | (_, 3) => Cell::Wall,
                        _ => Cell::Room(RoomKind::Bath),
                    }
                }
            },
            vec![
                slot(
                    frame.at(1, cabinet_y),
                    PropRole::Counter,
                    frame.at(2, cabinet_y),
                ),
                slot(frame.at(1, bed_y), PropRole::Counter, frame.at(2, bed_y)),
                slot(
                    frame.at(split_x - 1, bed_y),
                    PropRole::Cot,
                    frame.at(split_x - 2, bed_y),
                ),
            ],
        );
        let unit: Vec<_> = upper
            .cells()
            .filter_map(|(x, y)| {
                let p = frame.at(x, y);
                (x < split_x && view.cell(p).is_some_and(Cell::walkable)).then_some(p)
            })
            .collect();
        dwellings.push(DwellingPlan {
            entrance: StoreyPosition {
                level,
                point: private_door,
            },
            cells: super::sorted(unit),
        });
        floors.push(view);
    }
    let mut plan = building(
        BuildingKind::Apartment,
        hall,
        mail,
        floors,
        flights,
        dwellings,
    );
    room_fit::furnish(seed, version, &mut plan, false, true);
    upper_home::fit_private_rooms(&mut plan);
    let [dx, dy] = frame.forward;
    upper_home::frontage::fit(&mut plan, &Default::default(), (-dx, -dy));
    seating::furnish(seed, version, &mut plan);
    crate::furnishing::kitchen::fit(seed, version, &mut plan, true);
    crate::furnishing::domestic::fit(seed, version, &mut plan);
    (plan, mail, light)
}
