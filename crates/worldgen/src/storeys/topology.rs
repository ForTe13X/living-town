//! Room connectivity derived from resolved cells and stair landings.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::{BuildingStoreys, DIRECTIONS, FloorCellKind, FloorEdgeKind, FloorPlan, StoreyPosition};
use crate::{Point, RoomKind};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RoomNodeKind {
    Room(RoomKind),
    Door,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RoomNode {
    /// The component's lowest ordered point on its storey.
    pub anchor: StoreyPosition,
    pub kind: RoomNodeKind,
    pub cells: Vec<Point>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum RoomConnectionKind {
    Open,
    Door,
    Stair,
}

/// Phase 5 (`v20`) Stormveil-grade compound 3D spatial traversal edge kinds supporting
/// multi-level verticality, interlocking shortcuts, gated loops, and asymmetrical drop-downs.
#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum SpatialEdgeKind {
    OpenArchway,
    Door,
    /// Heavy iron portcullis raised once the player reaches `lever_zone`.
    Portcullis {
        lever_zone: usize,
    },
    /// Classic Stormveil one-way barred gate: impassable from `from` until opened from `unlock_side`.
    OneWayBarredGate {
        unlock_side: usize,
    },
    GrandStair,
    SpiralTowerStair,
    Ladder,
    TrapdoorHatch,
    SplitPlinthStep,
    CounterweightLift,
    /// Unidirectional drop from an elevated rampart or ledge down to a lower terrace/courtyard.
    DropDownLedge,
}

impl SpatialEdgeKind {
    /// True when the edge can be traversed without climbing steps or ladders (mobility-accessible).
    pub const fn is_step_free(self) -> bool {
        matches!(
            self,
            Self::OpenArchway | Self::Door | Self::CounterweightLift
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpatialZone {
    pub id: usize,
    pub name: &'static str,
    pub floor_level: i8,
    pub elevation_m: f32,
    pub ceiling_height_m: f32,
    pub is_atrium_void: bool,
    /// Local axis-aligned footprint `[min_x, min_z, max_x, max_z]` relative to compound anchor.
    pub footprint_m: [f32; 4],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SpatialEdge {
    pub from: usize,
    pub to: usize,
    pub kind: SpatialEdgeKind,
    pub bidirectional: bool,
}

/// Directed compound 3D spatial graph modeling castles, citadels, and interlocking megastructures.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpatialGraph {
    pub zones: Vec<SpatialZone>,
    pub edges: Vec<SpatialEdge>,
}

impl SpatialGraph {
    /// Compute all reachable zone indices from `start` given the set of currently unlocked
    /// edge indices (`Portcullis` / `OneWayBarredGate`).
    pub fn reachable_from(
        &self,
        start: usize,
        unlocked_edges: &BTreeSet<usize>,
    ) -> BTreeSet<usize> {
        if start >= self.zones.len() {
            return BTreeSet::new();
        }
        let mut reached = BTreeSet::from([start]);
        let mut queue = VecDeque::from([start]);
        while let Some(u) = queue.pop_front() {
            for (edge_idx, edge) in self.edges.iter().enumerate() {
                let traversable = match edge.kind {
                    SpatialEdgeKind::Portcullis { .. } => unlocked_edges.contains(&edge_idx),
                    SpatialEdgeKind::OneWayBarredGate { unlock_side } => {
                        unlocked_edges.contains(&edge_idx) || u == unlock_side
                    }
                    SpatialEdgeKind::DropDownLedge => u == edge.from,
                    _ => true,
                };
                if !traversable {
                    continue;
                }
                if edge.from == u && reached.insert(edge.to) {
                    queue.push_back(edge.to);
                } else if edge.bidirectional && edge.to == u && reached.insert(edge.from) {
                    queue.push_back(edge.from);
                }
            }
        }
        reached
    }

    /// Simulates progressive Stormveil exploration from `start`: whenever a zone containing a
    /// `Portcullis { lever_zone }` or `OneWayBarredGate { unlock_side }` is reached, that shortcut
    /// unlocks permanently, continuing until fixed-point reachability. Returns `(unlocked, reached)`.
    pub fn explore_and_unlock_shortcuts(&self, start: usize) -> (BTreeSet<usize>, BTreeSet<usize>) {
        let mut unlocked = BTreeSet::new();
        loop {
            let reached = self.reachable_from(start, &unlocked);
            let mut newly_unlocked = false;
            for (edge_idx, edge) in self.edges.iter().enumerate() {
                if unlocked.contains(&edge_idx) {
                    continue;
                }
                let can_unlock = match edge.kind {
                    SpatialEdgeKind::Portcullis { lever_zone } => reached.contains(&lever_zone),
                    SpatialEdgeKind::OneWayBarredGate { unlock_side } => {
                        reached.contains(&unlock_side)
                    }
                    _ => false,
                };
                if can_unlock {
                    unlocked.insert(edge_idx);
                    newly_unlocked = true;
                }
            }
            if !newly_unlocked {
                return (unlocked, reached);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct RoomConnection {
    /// Two indices into the topology's node slice, in ascending order.
    pub nodes: [usize; 2],
    pub kind: RoomConnectionKind,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RoomTopology {
    nodes: Vec<RoomNode>,
    connections: Vec<RoomConnection>,
    at: BTreeMap<StoreyPosition, usize>,
}

impl RoomTopology {
    /// Connected same-role rooms and single-cell doors, ordered by level and anchor.
    pub fn nodes(&self) -> &[RoomNode] {
        &self.nodes
    }

    pub fn connections(&self) -> &[RoomConnection] {
        &self.connections
    }

    pub fn node_at(&self, position: StoreyPosition) -> Option<usize> {
        self.at.get(&position).copied()
    }
}

impl FloorPlan {
    /// The same-role component reached from a room cell through the allowed region.
    /// Each step must remain inside the region.
    pub fn room_region(&self, start: Point, allowed: impl Fn(Point) -> bool) -> BTreeSet<Point> {
        let Some(kind @ FloorCellKind::Room(_)) = self.cell(start) else {
            return BTreeSet::new();
        };
        flood_fill(
            start,
            |at| {
                cardinal(at)
                    .into_iter()
                    .filter(move |&next| self.edge_between(at, next).is_none())
            },
            |point| allowed(point) && self.cell(point) == Some(kind),
        )
    }
}

impl BuildingStoreys {
    /// Structural graph with doors represented as nodes and stair landings as links.
    /// Prop slots and simulation state do not affect its room components.
    pub fn room_topology(&self) -> RoomTopology {
        let mut topology = RoomTopology::default();
        let mut floors: Vec<_> = self.floors.iter().collect();
        floors.sort_unstable_by_key(|floor| floor.level);
        for floor in floors {
            let level = floor.level;
            for cell in &floor.cells {
                let anchor = StoreyPosition {
                    point: cell.point,
                    level,
                };
                if topology.at.contains_key(&anchor) {
                    continue;
                }
                let (kind, cells) = match cell.kind {
                    FloorCellKind::Room(role) => (
                        RoomNodeKind::Room(role),
                        floor
                            .room_region(cell.point, |_| true)
                            .into_iter()
                            .collect::<Vec<_>>(),
                    ),
                    FloorCellKind::Door => (RoomNodeKind::Door, vec![cell.point]),
                    FloorCellKind::Wall | FloorCellKind::Opening => continue,
                };
                let index = topology.nodes.len();
                for &point in &cells {
                    topology.at.insert(StoreyPosition { point, level }, index);
                }
                topology.nodes.push(RoomNode {
                    anchor,
                    kind,
                    cells,
                });
            }
        }

        let mut links = BTreeSet::new();
        for (&position, &from) in &topology.at {
            for point in cardinal(position.point) {
                let neighbor = StoreyPosition {
                    point,
                    level: position.level,
                };
                if let Some(to) = topology.node_at(neighbor)
                    && from < to
                {
                    let edge = self
                        .floor(position.level)
                        .and_then(|floor| floor.edge_between(position.point, point))
                        .map(|e| e.kind);
                    let kind = if matches!(edge, Some(FloorEdgeKind::Wall | FloorEdgeKind::Window))
                    {
                        continue;
                    } else if matches!(edge, Some(FloorEdgeKind::Door { .. }))
                        || topology.nodes[from].kind == RoomNodeKind::Door
                        || topology.nodes[to].kind == RoomNodeKind::Door
                    {
                        RoomConnectionKind::Door
                    } else {
                        RoomConnectionKind::Open
                    };
                    links.insert(RoomConnection {
                        nodes: [from, to],
                        kind,
                    });
                }
            }
        }
        for flight in &self.stairs {
            if let (Some(lower), Some(upper)) = (
                topology.node_at(flight.lower),
                topology.node_at(flight.upper),
            ) {
                let mut nodes = [lower, upper];
                nodes.sort_unstable();
                links.insert(RoomConnection {
                    nodes,
                    kind: RoomConnectionKind::Stair,
                });
            }
        }
        topology.connections = links.into_iter().collect();
        topology
    }

    /// Cells reachable with every furnishing slot solid and doors controlled by
    /// the caller. Stair travel is possible only between traversable landings.
    pub fn reachable_cells(
        &self,
        start: StoreyPosition,
        door_open: impl Fn(StoreyPosition) -> bool,
    ) -> BTreeSet<StoreyPosition> {
        let door_open = &door_open;
        flood_fill(
            start,
            |at| {
                cardinal(at.point)
                    .into_iter()
                    .filter(move |point| {
                        match self
                            .floor(at.level)
                            .and_then(|floor| floor.edge_between(at.point, *point))
                            .map(|e| e.kind)
                        {
                            None => true,
                            Some(FloorEdgeKind::Door { anchor }) => door_open(StoreyPosition {
                                point: anchor,
                                level: at.level,
                            }),
                            Some(FloorEdgeKind::Wall | FloorEdgeKind::Window) => false,
                        }
                    })
                    .map(move |point| StoreyPosition {
                        point,
                        level: at.level,
                    })
                    .chain(self.stair_at(at, true))
                    .chain(self.stair_at(at, false))
            },
            |at| {
                self.floor(at.level).is_some_and(|floor| {
                    let access = match floor.cell(at.point) {
                        Some(FloorCellKind::Room(_)) => true,
                        Some(FloorCellKind::Door) => door_open(at),
                        _ => false,
                    };
                    access && floor.props.iter().all(|prop| prop.point != at.point)
                })
            },
        )
    }
}

pub(super) fn cardinal(point: Point) -> [Point; 4] {
    DIRECTIONS.map(|(dx, dy)| Point::new(point.x.saturating_add(dx), point.y.saturating_add(dy)))
}

pub(super) fn flood_fill<T: Copy + Ord, I: IntoIterator<Item = T>>(
    start: T,
    neighbors: impl Fn(T) -> I,
    allowed: impl Fn(T) -> bool,
) -> BTreeSet<T> {
    if !allowed(start) {
        return BTreeSet::new();
    }
    let mut reached = BTreeSet::from([start]);
    let mut pending = VecDeque::from([start]);
    while let Some(point) = pending.pop_front() {
        for next in neighbors(point) {
            if !reached.contains(&next) && allowed(next) {
                reached.insert(next);
                pending.push_back(next);
            }
        }
    }
    reached
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        PropRole, PropSlot,
        storeys::{FloorCell, StairFlight},
    };

    #[test]
    fn topology_preserves_room_components_and_typed_links_across_floor_order() {
        let mut plan = sample_building();
        let graph = plan.room_topology();
        plan.floors.reverse();
        assert_eq!(graph, plan.room_topology());
        assert_eq!(graph.nodes.len(), 5);
        let door = graph.node_at(position(0, 0)).unwrap();
        let hall = graph.node_at(position(1, 0)).unwrap();
        let living = graph.node_at(position(2, 0)).unwrap();
        let landing = graph.node_at(position(5, 1)).unwrap();
        let rest = graph.node_at(position(7, 1)).unwrap();
        assert_eq!(graph.node_at(position(4, 0)), Some(living));
        assert_eq!(
            graph.nodes[living].cells,
            [2, 3, 4, 5].map(|x| position(x, 0).point)
        );
        assert_eq!(graph.nodes[rest].kind, RoomNodeKind::Room(RoomKind::Rest));
        assert_eq!(graph.node_at(position(4, 1)), None);
        assert_eq!(
            graph.connections,
            [
                (door, hall, RoomConnectionKind::Door),
                (hall, living, RoomConnectionKind::Open),
                (hall, landing, RoomConnectionKind::Stair),
                (landing, rest, RoomConnectionKind::Open),
            ]
            .map(|(a, b, kind)| RoomConnection {
                nodes: [a, b],
                kind
            })
        );
    }

    #[test]
    fn reachability_obeys_portal_state_and_furnishing_clearance() {
        let mut plan = sample_building();
        assert!(plan.reachable_cells(position(0, 0), |_| false).is_empty());
        let path = plan.reachable_cells(position(0, 0), |_| true);
        assert!(path.contains(&position(7, 1)));
        assert!(!path.contains(&position(4, 1)));
        let return_path = plan.reachable_cells(position(7, 1), |at| at != position(0, 0));
        assert!(return_path.contains(&position(1, 0)));
        assert!(!return_path.contains(&position(0, 0)));

        plan.floors[1].props.push(PropSlot {
            point: position(6, 1).point,
            role: PropRole::Shelf,
            facing: 0,
        });
        let blocked = plan.reachable_cells(position(0, 0), |_| true);
        assert!(blocked.contains(&position(5, 1)));
        assert!(!blocked.contains(&position(7, 1)));
        assert_eq!(
            plan.room_topology().node_at(position(6, 1)),
            plan.room_topology().node_at(position(7, 1))
        );
    }

    #[test]
    fn bounded_room_region_checks_each_step() {
        let plan = sample_building();
        let ground = plan.floor(0).unwrap();
        let start = position(2, 0).point;
        let region = ground.room_region(start, |point| point != position(3, 0).point);
        assert_eq!(region, BTreeSet::from([start]));
    }

    fn position(x: i32, level: i8) -> StoreyPosition {
        StoreyPosition {
            point: Point::new(x, 0),
            level,
        }
    }

    fn sample_building() -> BuildingStoreys {
        use FloorCellKind::{Door, Opening, Room};
        use RoomKind::{Circulation, Living, Rest};

        let floor = |level, first_x, kinds: &[FloorCellKind]| FloorPlan {
            edges: Vec::new(),
            level,
            cells: (first_x..)
                .zip(kinds.iter().copied())
                .map(|(x, kind)| FloorCell {
                    point: position(x, level).point,
                    kind,
                })
                .collect(),
            props: Vec::new(),
        };
        BuildingStoreys {
            upper_home: Default::default(),
            lodging: Default::default(),
            kitchen_runs: Default::default(),
            domestic_rooms: Default::default(),
            seating: Default::default(),
            id: position(0, 0).point,
            floors: vec![
                floor(
                    0,
                    0,
                    &[
                        Door,
                        Room(Circulation),
                        Room(Living),
                        Room(Living),
                        Room(Living),
                        Room(Living),
                    ],
                ),
                floor(
                    1,
                    2,
                    &[
                        Opening,
                        Opening,
                        Opening,
                        Room(Circulation),
                        Room(Rest),
                        Room(Rest),
                    ],
                ),
            ],
            stairs: vec![StairFlight {
                lower: position(1, 0),
                upper: position(5, 1),
                treads: [2, 3, 4].map(|x| position(x, 0).point),
            }],
        }
    }
}
