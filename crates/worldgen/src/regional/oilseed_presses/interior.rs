use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    storeys::{BuildingStoreys, FloorCell, FloorCellKind, FloorPlan},
};

use super::{
    GrainStation,
    site::{Profile, RouteFrame},
};
use crate::regional::feed_mills::site::{Frame, append_line, project};

pub(super) struct Interior {
    pub plan: BuildingPlan,
    pub raw: GrainStation,
    pub press: GrainStation,
    pub meal: GrainStation,
    pub oil: GrainStation,
    pub operating_route: Vec<Point>,
    pub receiving_route: Vec<Point>,
    pub dispatch_route: Vec<Point>,
    pub receiving_door: Point,
    pub dispatch_door: Point,
}

impl Interior {
    pub(super) fn fit(
        route_frame: RouteFrame,
        profile: Profile,
        raw_capacity: u16,
    ) -> Option<Self> {
        let RouteFrame { frame, front, .. } = route_frame;
        let half = profile.half;
        let back = front + profile.depth;
        let receiving_wall = front + profile.receiving_depth;
        let dispatch_wall = back - profile.dispatch_depth;
        let raw_local = Point::new(-half + 2, front + 4);
        let press_local = Point::new(-2, (receiving_wall + dispatch_wall) / 2);
        let oil_local = Point::new(-half + 1, back - 4);
        let meal_local = Point::new(half - 2, back - 4);
        let raw = station(frame, raw_local, 1, raw_capacity);
        let press = station(frame, press_local, 2, 4);
        let meal = station(frame, meal_local, -1, profile.meal_capacity);
        let oil = station(frame, oil_local, 1, profile.oil_capacity);
        let receiving_local = Point::new(-half, raw_local.y);
        let dispatch_local = Point::new(half, meal_local.y);
        let id = frame.at(0, front);
        let receiving_door = frame.at(receiving_local.x, receiving_local.y);
        let dispatch_door = frame.at(dispatch_local.x, dispatch_local.y);

        let mut cells = Vec::new();
        let mut rooms = Vec::new();
        for y in front..=back {
            for x in -half..=half {
                let point = frame.at(x, y);
                let kind = if [id, receiving_door, dispatch_door].contains(&point) {
                    FloorCellKind::Door
                } else if y == front || y == back || x.abs() == half {
                    FloorCellKind::Wall
                } else if y == receiving_wall || y == dispatch_wall {
                    if x.abs() <= 1 {
                        FloorCellKind::Room(RoomKind::Circulation)
                    } else {
                        FloorCellKind::Wall
                    }
                } else if y < receiving_wall {
                    FloorCellKind::Room(RoomKind::Service)
                } else if y < dispatch_wall {
                    FloorCellKind::Room(RoomKind::Workshop)
                } else {
                    match x {
                        ..=-2 => FloorCellKind::Room(RoomKind::Service),
                        -1 if y != oil_local.y => FloorCellKind::Wall,
                        -1..=0 => FloorCellKind::Room(RoomKind::Circulation),
                        _ => FloorCellKind::Room(RoomKind::Storage),
                    }
                };
                if let FloorCellKind::Room(room) = kind {
                    rooms.push((point, room));
                }
                cells.push(FloorCell { point, kind });
            }
        }
        cells.sort_unstable_by_key(|cell| cell.point);

        let mut props: Vec<_> = [raw, meal, oil]
            .into_iter()
            .map(|s| machine(s.point, s.facing))
            .collect();
        for y in -1..=0 {
            for x in -1..=1 {
                props.push(machine(
                    frame.at(press_local.x + x, press_local.y + y),
                    press.facing,
                ));
            }
        }
        let floor = FloorPlan {
            level: 0,
            cells,
            props,
            edges: Vec::new(),
        };
        if floor
            .props
            .iter()
            .any(|prop| !matches!(floor.cell(prop.point), Some(FloorCellKind::Room(_))))
        {
            return None;
        }

        let mut operating = vec![Point::new(0, front + 1)];
        for station in [raw, press, meal, oil] {
            let y = operating.last()?.y;
            let stand = frame.local(station.stand);
            append_line(&mut operating, Point::new(0, y));
            append_line(&mut operating, Point::new(0, stand.y));
            append_line(&mut operating, stand);
        }
        let operating_route = project(frame, operating);
        let receiving_route = cargo_walk(route_frame, receiving_local, raw.stand, -1);
        let mut dispatch_route = cargo_walk(route_frame, dispatch_local, meal.stand, 1);
        dispatch_route.reverse();

        let clear = |p: Point| {
            matches!(
                floor.cell(p),
                Some(FloorCellKind::Room(_) | FloorCellKind::Door)
            ) && floor.props.iter().all(|prop| prop.point != p)
        };
        if !operating_route.iter().copied().all(clear)
            || !receiving_route
                .iter()
                .copied()
                .skip_while(|&p| p != receiving_door)
                .all(clear)
            || !dispatch_route
                .iter()
                .copied()
                .rev()
                .skip_while(|&p| p != dispatch_door)
                .all(clear)
        {
            return None;
        }
        let plan = BuildingPlan {
            id,
            kind: BuildingKind::Workshop,
            door: id,
            supply: raw.point,
            storeys: 1,
            tiles: floor.cells.iter().map(|cell| cell.point).collect(),
            room_tiles: rooms,
            props: floor.props.clone(),
            resolved_storeys: Some(Box::new(BuildingStoreys {
                id,
                floors: vec![floor],
                stairs: Vec::new(),
                upper_home: Default::default(),
                kitchen_runs: Default::default(),
                domestic_rooms: Default::default(),
                seating: Default::default(),
                lodging: Default::default(),
            })),
            dwellings: Vec::new(),
            detached_family: None,
            storefront: None,
        };
        Some(Self {
            plan,
            raw,
            press,
            meal,
            oil,
            operating_route,
            receiving_route,
            dispatch_route,
            receiving_door,
            dispatch_door,
        })
    }
}

fn cargo_walk(route_frame: RouteFrame, door: Point, stand: Point, side: i32) -> Vec<Point> {
    let RouteFrame { frame, lane, .. } = route_frame;
    let stand = frame.local(stand);
    let mut route = vec![Point::new(side * (lane - 3), door.y)];
    let inner = door.x - side;
    append_line(&mut route, Point::new(inner, door.y));
    append_line(&mut route, Point::new(inner, door.y + 1));
    append_line(&mut route, Point::new(stand.x, door.y + 1));
    append_line(&mut route, stand);
    project(frame, route)
}

fn station(frame: Frame, anchor: Point, lateral: i32, capacity: u16) -> GrainStation {
    let point = frame.at(anchor.x, anchor.y);
    let stand = frame.at(anchor.x + lateral, anchor.y);
    let facing = match ((stand.x - point.x).signum(), (stand.y - point.y).signum()) {
        (0, -1) => 0,
        (1, 0) => 1,
        (0, 1) => 2,
        (-1, 0) => 3,
        _ => unreachable!("oilseed station stand must have a side"),
    };
    GrainStation {
        point,
        stand,
        facing,
        capacity,
    }
}

fn machine(point: Point, facing: u8) -> PropSlot {
    PropSlot {
        point,
        role: PropRole::MachineFrame,
        facing,
    }
}
