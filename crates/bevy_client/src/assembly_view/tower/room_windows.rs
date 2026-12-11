//! Presentation-only window placement derived from a resolved tower floor stack.

use std::collections::{BTreeMap, BTreeSet};

use worldgen::{
    BuildingKind, BuildingPlan, Point, RoomKind,
    storeys::{
        BuildingStoreys, FloorCellKind, FloorEdgeKind, FloorPlan, RoomTopology, StoreyPosition,
    },
    windows::facade_sample,
};

use super::super::SIDES;

const ROOM_TONE: u64 = 0xc144_60da_a720_5d2b;
const LANDING_RADIUS: u32 = 2;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(in crate::assembly_view) enum BayUse {
    #[default]
    Opaque,
    Lobby,
    Corridor,
    Landing,
    Living,
    Rest,
    Service,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(in crate::assembly_view) struct BayDetail {
    pub(in crate::assembly_view) purpose: BayUse,
    pub(in crate::assembly_view) room_key: u64,
}

#[derive(Default)]
pub(in crate::assembly_view) struct FacadeSchedule {
    bays: BTreeMap<(u8, Point, usize), BayDetail>,
}

#[derive(Clone, Copy)]
struct Candidate {
    room: usize,
    detail: BayDetail,
    authored: bool,
}

struct Boundary {
    point: Point,
    along: i32,
    candidate: Option<Candidate>,
}

impl FacadeSchedule {
    pub(in crate::assembly_view) fn from_plan(plan: &BuildingPlan, seed: u64) -> Self {
        let mut schedule = Self::default();
        let Some(stack) = plan.resolved_storeys.as_deref() else {
            return schedule;
        };
        if plan.kind != BuildingKind::Apartment || plan.storeys < 7 {
            return schedule;
        }
        let footprint: BTreeSet<_> = plan.tiles.iter().copied().collect();
        let topology = stack.room_topology();
        let lobby = lobby_room(stack, &topology, plan.door);
        for floor in &stack.floors {
            let Ok(level) = u8::try_from(floor.level) else {
                continue;
            };
            if level >= plan.storeys {
                continue;
            }
            let mut walls = BTreeMap::<(usize, i32), Vec<Boundary>>::new();
            for cell in &floor.cells {
                if !footprint.contains(&cell.point) {
                    continue;
                }
                let outside =
                    SIDES.map(|direction| floor.cell(offset(cell.point, direction, 1)).is_none());
                let corner = outside.into_iter().filter(|&exposed| exposed).count() > 1;
                for (side, exposed) in outside.into_iter().enumerate() {
                    if !exposed {
                        continue;
                    }
                    let point = cell.point;
                    let (row, along) = if side % 2 == 0 {
                        (point.y, point.x)
                    } else {
                        (point.x, point.y)
                    };
                    let candidate = room_behind(floor, point, SIDES[side], corner).and_then(
                        |(inside, room, authored)| {
                            let position = StoreyPosition {
                                point: inside,
                                level: floor.level,
                            };
                            let node = topology.node_at(position)?;
                            let purpose = match room {
                                RoomKind::Circulation if Some(node) == lobby => BayUse::Lobby,
                                RoomKind::Circulation
                                    if near_landing(stack, &topology, position, node) =>
                                {
                                    BayUse::Landing
                                }
                                RoomKind::Circulation => BayUse::Corridor,
                                RoomKind::Living => BayUse::Living,
                                RoomKind::Rest => BayUse::Rest,
                                RoomKind::Reception if level == 0 => BayUse::Lobby,
                                RoomKind::Kitchen | RoomKind::Bath => BayUse::Service,
                                _ if authored => BayUse::Service,
                                _ => return None,
                            };
                            let anchor = topology.nodes()[node].anchor.point;
                            Some(Candidate {
                                room: node,
                                detail: BayDetail {
                                    purpose,
                                    room_key: facade_sample(
                                        seed ^ ROOM_TONE ^ u64::from(level),
                                        anchor,
                                    ),
                                },
                                authored,
                            })
                        },
                    );
                    walls.entry((side, row)).or_default().push(Boundary {
                        point,
                        along,
                        candidate,
                    });
                }
            }
            for ((side, _), mut faces) in walls {
                faces.sort_unstable_by_key(|face| face.along);
                for run in faces.chunk_by(|a, b| a.along + 1 == b.along) {
                    let start = run[0].along;
                    for room_span in run
                        .chunk_by(|a, b| a.candidate.map(|c| c.room) == b.candidate.map(|c| c.room))
                    {
                        for (index, face) in room_span.iter().enumerate() {
                            if let Some(candidate) = face.candidate
                                && admits(candidate, face.along - start, index, room_span.len())
                            {
                                schedule
                                    .bays
                                    .insert((level, face.point, side), candidate.detail);
                            }
                        }
                    }
                }
            }
        }
        schedule
    }

    pub(in crate::assembly_view) fn at(&self, point: Point, level: u8, side: usize) -> BayDetail {
        self.bays
            .get(&(level, point, side))
            .copied()
            .unwrap_or_default()
    }
}

fn offset(point: Point, direction: (i32, i32), distance: i32) -> Point {
    Point::new(
        point.x + direction.0 * distance,
        point.y + direction.1 * distance,
    )
}

fn room_behind(
    floor: &FloorPlan,
    point: Point,
    outward: (i32, i32),
    corner: bool,
) -> Option<(Point, RoomKind, bool)> {
    let outside = offset(point, outward, 1);
    if floor.cell(outside).is_some() {
        return None;
    }
    let edge = floor.edge_between(point, outside).map(|edge| edge.kind);
    match (floor.cell(point), edge) {
        // Edge-based façades emit the signed window from its interior cell.
        (Some(FloorCellKind::Room(room)), Some(FloorEdgeKind::Window)) => Some((point, room, true)),
        (Some(FloorCellKind::Wall), None) if !corner => {
            let inside = offset(point, outward, -1);
            let Some(FloorCellKind::Room(room)) = floor.cell(inside) else {
                return None;
            };
            floor
                .edge_between(point, inside)
                .is_none()
                .then_some((inside, room, false))
        }
        _ => None,
    }
}

fn lobby_room(stack: &BuildingStoreys, topology: &RoomTopology, door: Point) -> Option<usize> {
    let floor = stack.floor(0)?;
    if floor.cell(door) == Some(FloorCellKind::Room(RoomKind::Circulation)) {
        return topology.node_at(StoreyPosition {
            point: door,
            level: 0,
        });
    }
    if floor.cell(door) != Some(FloorCellKind::Door) {
        return None;
    }
    SIDES.into_iter().find_map(|outward| {
        let inside = offset(door, outward, -1);
        (floor.cell(offset(door, outward, 1)).is_none()
            && floor.cell(inside) == Some(FloorCellKind::Room(RoomKind::Circulation))
            && floor.edge_between(door, inside).is_none())
        .then(|| {
            topology.node_at(StoreyPosition {
                point: inside,
                level: 0,
            })
        })
        .flatten()
    })
}

fn near_landing(
    stack: &BuildingStoreys,
    topology: &RoomTopology,
    inside: StoreyPosition,
    room: usize,
) -> bool {
    let near = |point: Point| {
        point.x.abs_diff(inside.point.x) + point.y.abs_diff(inside.point.y) <= LANDING_RADIUS
    };
    stack.stairs.iter().any(|flight| {
        [flight.lower, flight.upper].into_iter().any(|landing| {
            landing.level == inside.level
                && topology.node_at(landing) == Some(room)
                && (near(landing.point) || flight.treads.into_iter().any(near))
        })
    })
}

fn admits(candidate: Candidate, along: i32, index: usize, span: usize) -> bool {
    if candidate.authored {
        return true;
    }
    match candidate.detail.purpose {
        BayUse::Lobby | BayUse::Corridor | BayUse::Landing => along.rem_euclid(3) != 0 || span == 1,
        BayUse::Living => span <= 3 || index % 3 != 2,
        BayUse::Rest if span >= 5 => index == span / 3 || index == span - 1 - span / 3,
        BayUse::Rest | BayUse::Service => index == span / 2,
        BayUse::Opaque => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::storeys::{FloorCell, FloorEdge, StairFlight};

    fn tower_plan() -> BuildingPlan {
        let door = Point::new(4, 4);
        let tiles = (0..=8)
            .flat_map(|x| (0..=4).map(move |y| Point::new(x, y)))
            .collect::<Vec<_>>();
        let floors = (0..8)
            .map(|level| FloorPlan {
                level,
                cells: tiles
                    .iter()
                    .map(|&point| FloorCell {
                        point,
                        kind: if level == 0 && point == door {
                            FloorCellKind::Door
                        } else if [0, 8].contains(&point.x) || [0, 4].contains(&point.y) {
                            FloorCellKind::Wall
                        } else {
                            FloorCellKind::Room(RoomKind::Circulation)
                        },
                    })
                    .collect(),
                edges: Vec::new(),
                props: Vec::new(),
            })
            .collect();
        let landing = Point::new(2, 2);
        BuildingPlan {
            id: door,
            kind: BuildingKind::Apartment,
            door,
            supply: Point::new(3, 3),
            storeys: 8,
            tiles,
            room_tiles: Vec::new(),
            props: Vec::new(),
            dwellings: Vec::new(),
            detached_family: None,
            storefront: None,
            resolved_storeys: Some(Box::new(BuildingStoreys {
                id: door,
                floors,
                stairs: vec![StairFlight {
                    lower: StoreyPosition {
                        point: landing,
                        level: 0,
                    },
                    upper: StoreyPosition {
                        point: landing,
                        level: 1,
                    },
                    treads: [Point::new(2, 3), Point::new(2, 2), Point::new(2, 1)],
                }],
                upper_home: Default::default(),
                lodging: Default::default(),
                kitchen_runs: Default::default(),
                domestic_rooms: Default::default(),
                seating: Default::default(),
            })),
        }
    }

    #[test]
    fn common_halls_align_vertically_and_only_nearby_flight_cells_make_landing_windows() {
        let plan = tower_plan();
        let schedule = FacadeSchedule::from_plan(&plan, 42);
        let at = |level, x| schedule.at(Point::new(x, 4), level, 2);
        for level in 1..plan.storeys {
            let visible: Vec<_> = (0..=8)
                .filter(|&x| at(level, x).purpose != BayUse::Opaque)
                .collect();
            assert_eq!(visible, [1, 2, 4, 5, 7]);
        }
        assert_eq!(at(0, 1).purpose, BayUse::Lobby);
        assert_eq!(at(0, 5).purpose, BayUse::Lobby);
        assert_eq!(at(0, 4), BayDetail::default());
        assert_eq!(at(1, 2).purpose, BayUse::Landing);
        assert_eq!(at(1, 7).purpose, BayUse::Corridor);
        assert_eq!(at(2, 2).purpose, BayUse::Corridor);
        assert_eq!(at(1, 2).room_key, at(1, 7).room_key);
        assert_ne!(at(1, 2).room_key, at(2, 2).room_key);
        assert_eq!(schedule.at(Point::new(9, 4), 9, 2), BayDetail::default());
    }

    #[test]
    fn signed_window_edges_use_the_room_cell_and_protected_boundaries_stay_opaque() {
        let mut plan = tower_plan();
        let floor = &mut plan.resolved_storeys.as_deref_mut().unwrap().floors[1];
        for (point, kind) in [
            (Point::new(2, 4), FloorCellKind::Door),
            (Point::new(4, 3), FloorCellKind::Room(RoomKind::Living)),
            (Point::new(5, 3), FloorCellKind::Room(RoomKind::Storage)),
            (Point::new(6, 4), FloorCellKind::Room(RoomKind::Storage)),
            (Point::new(7, 3), FloorCellKind::Opening),
        ] {
            floor
                .cells
                .iter_mut()
                .find(|cell| cell.point == point)
                .unwrap()
                .kind = kind;
        }
        floor.edges = [
            (1, FloorEdgeKind::Wall),
            (2, FloorEdgeKind::Window),
            (6, FloorEdgeKind::Window),
        ]
        .map(|(x, kind)| FloorEdge {
            a: Point::new(x, 4),
            b: Point::new(x, 5),
            kind,
        })
        .to_vec();

        let schedule = FacadeSchedule::from_plan(&plan, 42);
        let at = |x| schedule.at(Point::new(x, 4), 1, 2).purpose;
        for x in [0, 1, 2, 5, 7, 8] {
            assert_eq!(at(x), BayUse::Opaque, "boundary x={x}");
        }
        assert_eq!(at(4), BayUse::Living);
        assert_eq!(at(6), BayUse::Service);
        assert_eq!(schedule.at(Point::new(6, 5), 1, 2).purpose, BayUse::Opaque);
    }
}
