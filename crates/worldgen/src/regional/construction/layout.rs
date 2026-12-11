use std::collections::BTreeMap;

use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    storeys::{BuildingStoreys, FloorCell, FloorCellKind, FloorPlan},
};

use super::{ConstructionKind, ConstructionTile, GrainStation, YardCells, site::Profile};
use crate::regional::feed_mills::site::{Frame, append_line, project};

pub(super) struct Layout {
    pub intake: GrainStation,
    pub machine: GrainStation,
    pub output: GrainStation,
    pub auxiliary: GrainStation,
    pub curing: Option<GrainStation>,
    pub operating: Vec<Point>,
    pub service: Vec<Point>,
    pub service_door: Option<Point>,
    pub dock_row: i32,
    pub cells: YardCells,
    pub building: Option<BuildingPlan>,
}

#[derive(Clone, Copy)]
struct PlanRows {
    front: i32,
    back: i32,
    receiving_wall: i32,
    curing_wall: i32,
    intake_row: i32,
    output_row: i32,
}

impl Layout {
    pub(super) fn fit(
        kind: ConstructionKind,
        frame: Frame,
        front: i32,
        profile: Profile,
    ) -> Option<Self> {
        let covered = kind == ConstructionKind::Precast;
        let half = profile.half;
        let back = front + profile.depth;
        let rows = PlanRows {
            front,
            back,
            receiving_wall: front + profile.receiving_depth,
            curing_wall: back - profile.curing_depth,
            intake_row: front + 4,
            output_row: back - 4,
        };
        let left = -half + 2;
        let right = half - 2;
        let machine_row = (rows.receiving_wall + rows.curing_wall) / 2;
        let intake = station(
            frame,
            Point::new(left, rows.intake_row),
            1,
            if covered {
                profile.aggregate
            } else {
                profile.raw
            },
        );
        let output = station(
            frame,
            Point::new(right, rows.output_row),
            -1,
            if covered {
                profile.finished
            } else {
                profile.aggregate
            },
        );
        let (auxiliary, curing) = if covered {
            (
                station(frame, Point::new(right, front + 3), -1, profile.binder),
                Some(station(
                    frame,
                    Point::new(left, rows.output_row),
                    1,
                    profile.finished,
                )),
            )
        } else {
            (
                station(frame, Point::new(left, rows.output_row), 1, profile.fines),
                None,
            )
        };
        let machine = station(frame, Point::new(-2, machine_row), 2, 4);
        let mut props: Vec<_> = [intake, auxiliary, output]
            .into_iter()
            .chain(curing)
            .map(|s| equipment(s.point, s.facing))
            .collect();
        for y in -1..=0 {
            for x in -1..=1 {
                props.push(equipment(frame.at(-2 + x, machine_row + y), machine.facing));
            }
        }

        let id = frame.at(0, front);
        let hall_service = frame.at(-half, rows.intake_row);
        let building = covered.then(|| hall(frame, half, rows, id, intake.point, &props));
        let mut tiles = BTreeMap::new();
        if let Some(plan) = &building {
            let floor = plan.resolved_storeys.as_deref()?.floor(0)?;
            for cell in &floor.cells {
                let tile = match cell.kind {
                    FloorCellKind::Wall => ConstructionTile::Wall,
                    FloorCellKind::Door => ConstructionTile::Door,
                    FloorCellKind::Room(room) if props.iter().any(|p| p.point == cell.point) => {
                        ConstructionTile::Fixture(room)
                    }
                    FloorCellKind::Room(room) => ConstructionTile::Room(room),
                    FloorCellKind::Opening => return None,
                };
                tiles.insert(cell.point, tile);
            }
            if props
                .iter()
                .any(|slot| !matches!(tiles.get(&slot.point), Some(ConstructionTile::Fixture(_))))
            {
                return None;
            }
        } else {
            for prop in &props {
                tiles.insert(prop.point, ConstructionTile::OutdoorFixture);
            }
        }

        let mut stops = vec![Point::new(0, front + 1)];
        for work in [intake, auxiliary, machine]
            .into_iter()
            .chain(curing)
            .chain([output])
        {
            let y = stops.last()?.y;
            let stand = frame.local(work.stand);
            append_line(&mut stops, Point::new(0, y));
            append_line(&mut stops, Point::new(0, stand.y));
            append_line(&mut stops, stand);
        }
        let operating = project(frame, stops);
        let (side, contact) = if covered { (-1, intake) } else { (1, output) };
        let dock_row = frame.local(contact.stand).y;
        let interior_x = side * (half - 1);
        let stand = frame.local(contact.stand);
        let mut service = vec![Point::new(side * (profile.lane - 4), dock_row)];
        append_line(&mut service, Point::new(interior_x, dock_row));
        append_line(&mut service, Point::new(interior_x, dock_row + 1));
        append_line(&mut service, Point::new(stand.x, dock_row + 1));
        append_line(&mut service, stand);
        let mut service = project(frame, service);
        if !covered {
            service.reverse();
        }
        if operating
            .iter()
            .chain(&service)
            .any(|p| tiles.get(p).is_some_and(|tile| tile.blocks()))
        {
            return None;
        }

        Some(Self {
            intake,
            machine,
            output,
            auxiliary,
            curing,
            dock_row,
            operating,
            service,
            service_door: covered.then_some(hall_service),
            cells: tiles,
            building,
        })
    }
}

fn hall(
    frame: Frame,
    half: i32,
    rows: PlanRows,
    id: Point,
    supply: Point,
    props: &[PropSlot],
) -> BuildingPlan {
    let mut cells = Vec::new();
    let mut room_tiles = Vec::new();
    for y in rows.front..=rows.back {
        for x in -half..=half {
            let p = frame.at(x, y);
            let kind = if p == id
                || (x == -half && y == rows.intake_row)
                || (x == half && y == rows.output_row)
            {
                FloorCellKind::Door
            } else if x.abs() == half || y == rows.front || y == rows.back {
                FloorCellKind::Wall
            } else {
                room_cell(x, y, rows)
            };
            if let FloorCellKind::Room(room) = kind {
                room_tiles.push((p, room));
            }
            cells.push(FloorCell { point: p, kind });
        }
    }
    cells.sort_unstable_by_key(|cell| cell.point);
    let floor = FloorPlan {
        level: 0,
        cells,
        props: props.to_vec(),
        edges: Vec::new(),
    };
    BuildingPlan {
        id,
        kind: BuildingKind::Workshop,
        storeys: 1,
        door: id,
        supply,
        tiles: floor.cells.iter().map(|cell| cell.point).collect(),
        room_tiles,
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
    }
}

fn room_cell(x: i32, y: i32, rows: PlanRows) -> FloorCellKind {
    use FloorCellKind::{Room, Wall};
    if y == rows.receiving_wall || y == rows.curing_wall {
        return if x.abs() <= 1 {
            Room(RoomKind::Circulation)
        } else {
            Wall
        };
    }
    if y < rows.receiving_wall {
        Room(RoomKind::Service)
    } else if y < rows.curing_wall {
        Room(RoomKind::Workshop)
    } else {
        match x {
            ..=-2 => Room(RoomKind::Workshop),
            -1 if y != rows.output_row => Wall,
            -1..=0 => Room(RoomKind::Circulation),
            _ => Room(RoomKind::Storage),
        }
    }
}

fn station(frame: Frame, anchor: Point, lateral: i32, capacity: u16) -> GrainStation {
    let point = frame.at(anchor.x, anchor.y);
    let stand = frame.at(anchor.x + lateral, anchor.y);
    let facing = match ((stand.x - point.x).signum(), (stand.y - point.y).signum()) {
        (0, -1) => 0,
        (1, 0) => 1,
        (0, 1) => 2,
        (-1, 0) => 3,
        _ => unreachable!("construction work stands are lateral"),
    };
    GrainStation {
        point,
        stand,
        facing,
        capacity,
    }
}

fn equipment(point: Point, facing: u8) -> PropSlot {
    PropSlot {
        point,
        role: PropRole::MachineFrame,
        facing,
    }
}
