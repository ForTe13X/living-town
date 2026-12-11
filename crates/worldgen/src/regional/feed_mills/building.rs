use crate::{
    BuildingKind, BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    storeys::{BuildingStoreys, FloorCell, FloorCellKind, FloorPlan},
};

use super::site::{Frame, Profile, append_line, project};
use super::{FeedEquipment, FeedEquipmentKind, FeedVolume, FeedZone, GrainStation};

pub(super) struct Interior {
    pub(super) plan: BuildingPlan,
    pub(super) volumes: [FeedVolume; 3],
    pub(super) equipment: Vec<FeedEquipment>,
    pub(super) corn: GrainStation,
    pub(super) meal: GrainStation,
    pub(super) process: GrainStation,
    pub(super) finished: GrainStation,
    pub(super) receiving_doors: [Point; 2],
    pub(super) dispatch_door: Point,
    pub(super) operating_route: Vec<Point>,
}

impl Interior {
    pub(super) fn fit(frame: Frame, front: i32, profile: Profile) -> Option<Self> {
        let half = profile.half;
        let back = front + profile.depth;
        let receive_end = front + profile.receiving;
        let core_end = back - profile.dispatch;

        let left = |x: i32, y| Point::new(-x, y);
        let corn_local = left(4, front + 5);
        let meal_local = left(4, front + 10);
        let mix_local = left(2, (receive_end + core_end) / 2 - 2);
        let press_local = Point::new(2, mix_local.y + 4);
        let finished_local = Point::new(4, back - 6);
        let corn = station(frame, corn_local, 1, profile.corn);
        let meal = station(frame, meal_local, 1, profile.meal);
        let grinder = station(frame, Point::new(3, receive_end + 3), -1, profile.process);
        let process = station(frame, mix_local, 1, profile.process);
        let press = station(frame, press_local, -1, profile.process);
        let finished = station(frame, finished_local, -1, profile.finished);
        let id = frame.at(0, front);

        let receiving = [left(half, corn_local.y), left(half, meal_local.y)];
        let dispatch = Point::new(half, finished_local.y);
        let mut equipment = vec![
            equipment(corn, FeedEquipmentKind::CornWeigher),
            equipment(meal, FeedEquipmentKind::SoyWeigher),
            equipment(grinder, FeedEquipmentKind::Hammermill),
            equipment(process, FeedEquipmentKind::Mixer),
            equipment(press, FeedEquipmentKind::PelletPress),
            equipment(finished, FeedEquipmentKind::Packout),
        ];
        for y in [front + 2, front + 7, front + 12] {
            equipment.push(equipment_at(
                frame,
                left(half - 2, y),
                1,
                FeedEquipmentKind::IngredientBin,
            ));
        }
        for y in (core_end + 2..back - 2).step_by(3) {
            equipment.push(equipment_at(
                frame,
                left(half - 2, y),
                1,
                FeedEquipmentKind::FinishedStack,
            ));
        }
        // Reserve a line where material from the rear process wall can reach
        // the overhead bins. Its own footing leaves the main aisle open.
        if profile.half >= 9 {
            for y in [mix_local.y - 2, press_local.y + 2] {
                equipment.push(equipment_at(
                    frame,
                    Point::new(half - 2, y),
                    -1,
                    FeedEquipmentKind::IngredientBin,
                ));
            }
        }
        let mut cells = Vec::new();
        let mut rooms = Vec::new();
        for y in front..=back {
            for x in -half..=half {
                let local = Point::new(x, y);
                let point = frame.at(x, y);
                let kind = if point == id || receiving.contains(&local) || local == dispatch {
                    FloorCellKind::Door
                } else if y == front || y == back || x.abs() == half {
                    FloorCellKind::Wall
                } else if y == receive_end || y == core_end {
                    // A three-metre working passage between the wings.
                    if x.abs() <= 1 {
                        FloorCellKind::Room(RoomKind::Circulation)
                    } else {
                        FloorCellKind::Wall
                    }
                } else if y < receive_end {
                    FloorCellKind::Room(RoomKind::Service)
                } else if y < core_end {
                    FloorCellKind::Room(RoomKind::Workshop)
                } else {
                    FloorCellKind::Room(RoomKind::Storage)
                };
                if let FloorCellKind::Room(room) = kind {
                    rooms.push((point, room));
                }
                cells.push(FloorCell { point, kind });
            }
        }
        cells.sort_unstable_by_key(|cell| cell.point);
        let props: Vec<_> = equipment
            .iter()
            .map(|equipment| PropSlot {
                point: equipment.point,
                role: PropRole::MachineFrame,
                facing: equipment.facing,
            })
            .collect();
        let floor = FloorPlan {
            edges: Vec::new(),
            level: 0,
            cells,
            props,
        };
        if floor.props.iter().any(|slot| {
            !matches!(floor.cell(slot.point), Some(FloorCellKind::Room(_)))
                || floor
                    .props
                    .iter()
                    .filter(|other| other.point == slot.point)
                    .count()
                    != 1
        }) {
            return None;
        }

        let mut local_stands = vec![Point::new(0, front + 1)];
        for station in [corn, meal, grinder, process, press, finished] {
            let last = *local_stands.last()?;
            let stand = frame.local(station.stand);
            append_line(&mut local_stands, Point::new(0, last.y));
            append_line(&mut local_stands, Point::new(0, stand.y));
            append_line(&mut local_stands, stand);
        }
        let operating_route = project(frame, local_stands);
        if !operating_route.iter().all(|&p| {
            matches!(floor.cell(p), Some(FloorCellKind::Room(_)))
                && floor.props.iter().all(|slot| slot.point != p)
        }) {
            return None;
        }
        let plan = BuildingPlan {
            id,
            kind: BuildingKind::Workshop,
            storeys: 1,
            door: id,
            supply: corn.point,
            tiles: floor.cells.iter().map(|c| c.point).collect(),
            room_tiles: rooms,
            props: floor.props.clone(),
            resolved_storeys: Some(Box::new(BuildingStoreys {
                upper_home: Default::default(),
                lodging: Default::default(),
                kitchen_runs: Default::default(),
                domestic_rooms: Default::default(),
                seating: Default::default(),
                id,
                floors: vec![floor],
                stairs: Vec::new(),
            })),
            dwellings: Vec::new(),
            detached_family: None,
            storefront: None,
        };
        let wings = [
            (
                FeedZone::Receiving,
                front,
                receive_end - 1,
                profile.wing_height,
            ),
            (
                FeedZone::Process,
                receive_end,
                core_end,
                profile.core_height,
            ),
            (FeedZone::Dispatch, core_end + 1, back, profile.wing_height),
        ];
        let volumes = wings.map(|(zone, a, b, height)| {
            let p = frame.at(-half, a);
            let q = frame.at(half, b);
            FeedVolume {
                min: Point::new(p.x.min(q.x), p.y.min(q.y)),
                max: Point::new(p.x.max(q.x), p.y.max(q.y)),
                height,
                zone,
            }
        });
        Some(Self {
            plan,
            volumes,
            equipment,
            corn,
            meal,
            process,
            finished,
            receiving_doors: receiving.map(|p| frame.at(p.x, p.y)),
            dispatch_door: frame.at(dispatch.x, dispatch.y),
            operating_route,
        })
    }
}

fn station(frame: Frame, local: Point, side: i32, capacity: u16) -> GrainStation {
    let point = frame.at(local.x, local.y);
    let stand = frame.at(local.x + side, local.y);
    let facing = match (stand.x - point.x, stand.y - point.y) {
        (0, -1) => 0,
        (1, 0) => 1,
        (0, 1) => 2,
        (-1, 0) => 3,
        _ => unreachable!(),
    };
    GrainStation {
        point,
        stand,
        facing,
        capacity,
    }
}

fn equipment(station: GrainStation, kind: FeedEquipmentKind) -> FeedEquipment {
    FeedEquipment {
        point: station.point,
        facing: station.facing,
        kind,
    }
}

fn equipment_at(frame: Frame, local: Point, side: i32, kind: FeedEquipmentKind) -> FeedEquipment {
    equipment(station(frame, local, side, 0), kind)
}
