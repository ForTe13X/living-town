use std::collections::{BTreeMap, BTreeSet};

#[path = "canonical_branches.rs"]
mod branches;

use worldgen::{
    Point, RoomKind,
    storeys::{BuildingStoreys, FloorCellKind, FloorPlan, RoomConnectionKind, RoomNodeKind},
};

const OPEN_EDGE: u8 = 1;
const DOOR_EDGE: u8 = 2;
const STAIR_EDGE: u8 = 4;
const REGULAR_DOOR: u8 = 32;
const STREET_DOOR: u8 = 33;

pub(super) struct Signatures {
    pub(super) occupied: u128,
    pub(super) partition: u128,
    pub(super) portal_graph: u128,
}

pub(super) fn signatures(
    plan: &BuildingStoreys,
    entrances: &[Point],
    include_openings: bool,
) -> Signatures {
    let (occupied, partition) = normalized_cells(plan, include_openings);
    let portal_graph = Graph::from_plan(plan, entrances).canonical_code();
    Signatures {
        occupied: fingerprint(cell_bytes(occupied)),
        partition: fingerprint(cell_bytes(partition)),
        portal_graph: fingerprint(portal_graph),
    }
}

fn fingerprint(bytes: impl IntoIterator<Item = u8>) -> u128 {
    bytes
        .into_iter()
        .fold(0x6c62_272e_07bb_0142_62b8_2175_6295_c58d, |hash, byte| {
            (hash ^ u128::from(byte)).wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b)
        })
}

type CellKey = (i8, i32, i32, u8);

fn cell_bytes(cells: Vec<CellKey>) -> impl Iterator<Item = u8> {
    cells.into_iter().flat_map(|(level, x, y, role)| {
        [level as u8, role]
            .into_iter()
            .chain(x.to_le_bytes())
            .chain(y.to_le_bytes())
    })
}

fn normalized_cells(
    plan: &BuildingStoreys,
    include_openings: bool,
) -> (Vec<CellKey>, Vec<CellKey>) {
    let mut least_occupied = None;
    let mut least_partition = None;
    for orientation in 0..8 {
        let transform = |point: Point| {
            let (x, y) = if orientation & 1 == 0 {
                (point.x, point.y)
            } else {
                (point.y, point.x)
            };
            let x = if orientation & 2 == 0 { x } else { -x };
            let y = if orientation & 4 == 0 { y } else { -y };
            (x, y)
        };
        let mut partition = Vec::new();
        let mut occupied = Vec::new();
        for floor in &plan.floors {
            for cell in &floor.cells {
                let (x, y) = transform(cell.point);
                let role = match cell.kind {
                    FloorCellKind::Room(room) => room_tag(room),
                    FloorCellKind::Wall => 16,
                    FloorCellKind::Door => 17,
                    FloorCellKind::Opening => 18,
                };
                partition.push((floor.level, x, y, role));
                if include_openings || cell.kind != FloorCellKind::Opening {
                    occupied.push((floor.level, x, y, 0));
                }
            }
        }
        normalize(&mut occupied);
        normalize(&mut partition);
        if least_occupied
            .as_ref()
            .is_none_or(|least| occupied < *least)
        {
            least_occupied = Some(occupied);
        }
        if least_partition
            .as_ref()
            .is_none_or(|least| partition < *least)
        {
            least_partition = Some(partition);
        }
    }
    (
        least_occupied.unwrap_or_default(),
        least_partition.unwrap_or_default(),
    )
}

fn normalize(cells: &mut [CellKey]) {
    let x0 = cells.iter().map(|cell| cell.1).min().unwrap_or_default();
    let y0 = cells.iter().map(|cell| cell.2).min().unwrap_or_default();
    for (_, x, y, _) in cells.iter_mut() {
        *x -= x0;
        *y -= y0;
    }
    cells.sort_unstable();
}

pub(super) struct UpperCoverage {
    pub(super) ground_tiles: usize,
    pub(super) upper_tiles: usize,
    pub(super) omitted_beyond_stair_treads: usize,
    pub(super) upper_only_tiles: usize,
}

impl UpperCoverage {
    pub(super) fn of(plan: &BuildingStoreys) -> Option<Self> {
        Self::between(plan, 1)
    }

    pub(super) fn between(plan: &BuildingStoreys, level: i8) -> Option<Self> {
        fn occupied(floor: &FloorPlan) -> BTreeSet<Point> {
            floor
                .cells
                .iter()
                .filter_map(|cell| (cell.kind != FloorCellKind::Opening).then_some(cell.point))
                .collect()
        }
        let ground = occupied(plan.floor(level.checked_sub(1)?)?);
        let upper_floor = plan.floor(level)?;
        let upper = occupied(upper_floor);
        let ordinary_openings = plan
            .stairs
            .iter()
            .filter(|flight| flight.upper.level == level)
            .flat_map(|flight| flight.treads)
            .filter(|&point| upper_floor.cell(point) == Some(FloorCellKind::Opening))
            .collect::<BTreeSet<_>>();
        Some(Self {
            ground_tiles: ground.len(),
            upper_tiles: upper.len(),
            omitted_beyond_stair_treads: ground
                .difference(&upper)
                .filter(|point| !ordinary_openings.contains(point))
                .count(),
            upper_only_tiles: upper.difference(&ground).count(),
        })
    }
}

fn room_tag(room: RoomKind) -> u8 {
    match room {
        RoomKind::Circulation => 0,
        RoomKind::Storage => 1,
        RoomKind::Workshop => 2,
        RoomKind::Rest => 3,
        RoomKind::Living => 4,
        RoomKind::Kitchen => 5,
        RoomKind::Bath => 6,
        RoomKind::Retail => 7,
        RoomKind::Reading => 8,
        RoomKind::Meeting => 9,
        RoomKind::Staff => 10,
        RoomKind::Service => 11,
        RoomKind::Reception => 12,
        RoomKind::Examination => 13,
        RoomKind::Nursing => 14,
        RoomKind::Ward => 15,
    }
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
struct Node {
    level: i8,
    tag: u8,
}

#[derive(Default)]
struct Graph {
    nodes: Vec<Node>,
    edges: Vec<Vec<u8>>,
}

impl Graph {
    fn from_plan(plan: &BuildingStoreys, entries: &[Point]) -> Self {
        let topology = plan.room_topology();
        let nodes: Vec<_> = topology
            .nodes()
            .iter()
            .map(|node| {
                let level = node.anchor.level;
                let tag = match node.kind {
                    RoomNodeKind::Room(role) => room_tag(role),
                    RoomNodeKind::Door if level == 0 && entries.contains(&node.anchor.point) => {
                        STREET_DOOR
                    }
                    RoomNodeKind::Door => REGULAR_DOOR,
                };
                Node { level, tag }
            })
            .collect();
        let edges = vec![vec![0; nodes.len()]; nodes.len()];
        let mut result = Self { nodes, edges };
        for connection in topology.connections() {
            let [a, b] = connection.nodes;
            let class = match connection.kind {
                RoomConnectionKind::Open => OPEN_EDGE,
                RoomConnectionKind::Door => DOOR_EDGE,
                RoomConnectionKind::Stair => STAIR_EDGE,
            };
            result.connect(a, b, class);
        }
        result
    }

    fn connect(&mut self, a: usize, b: usize, class: u8) {
        self.edges[a][b] |= class;
        self.edges[b][a] |= class;
    }

    fn canonical_code(&self) -> Vec<u8> {
        let neighbors = self
            .edges
            .iter()
            .map(|row| {
                row.iter()
                    .copied()
                    .enumerate()
                    .filter(|(_, tag)| *tag != 0)
                    .collect()
            })
            .collect::<Vec<_>>();
        self.canonical(rank(&self.nodes), &neighbors)
    }

    fn canonical(&self, mut colors: Vec<usize>, neighbors: &[Vec<(usize, u8)>]) -> Vec<u8> {
        loop {
            let keys = neighbors
                .iter()
                .enumerate()
                .map(|(index, row)| {
                    let mut neighborhood = row
                        .iter()
                        .map(|&(other, edge)| (colors[other], edge))
                        .collect::<Vec<_>>();
                    neighborhood.sort_unstable();
                    (colors[index], neighborhood)
                })
                .collect::<Vec<_>>();
            let refined = rank(&keys);
            if refined == colors {
                break;
            }
            colors = refined;
        }
        let mut groups = BTreeMap::<usize, Vec<usize>>::new();
        for (node, &color) in colors.iter().enumerate() {
            groups.entry(color).or_default().push(node);
        }
        if let Some(group) = groups
            .values()
            .filter(|group| group.len() > 1)
            .min_by_key(|group| group.len())
        {
            let branches = branches::Branches::new(&colors, &groups, neighbors);
            let mut tested = Vec::new();
            let mut least = None;
            for &node in group {
                // Equal-colored twins can be exchanged without changing any edge.
                if tested.iter().any(|&other| {
                    self.twins(node, other) || branches.can_exchange(self, &colors, node, other)
                }) {
                    continue;
                }
                tested.push(node);
                let mut split = colors.clone();
                split[node] = groups.len();
                let code = self.canonical(split, neighbors);
                if least.as_ref().is_none_or(|best| code < *best) {
                    least = Some(code);
                }
            }
            return least.expect("a nonempty color class has a representative");
        }
        let ordered = groups.values().map(|nodes| nodes[0]).collect::<Vec<_>>();
        let mut code = (self.nodes.len() as u32).to_le_bytes().to_vec();
        for &i in &ordered {
            code.extend([self.nodes[i].level as u8, self.nodes[i].tag]);
            code.extend(ordered.iter().map(|&j| self.edges[i][j]));
        }
        code
    }

    fn twins(&self, a: usize, b: usize) -> bool {
        self.edges[a][a] == self.edges[b][b]
            && self.edges[a]
                .iter()
                .zip(&self.edges[b])
                .enumerate()
                .all(|(neighbor, (&x, &y))| neighbor == a || neighbor == b || x == y)
    }
}

fn rank<T: Ord>(keys: &[T]) -> Vec<usize> {
    let mut ordered = (0..keys.len()).collect::<Vec<_>>();
    ordered.sort_unstable_by(|&a, &b| keys[a].cmp(&keys[b]));
    let mut colors = vec![0; keys.len()];
    let mut class = 0;
    for (i, &node) in ordered.iter().enumerate() {
        if i > 0 && keys[node] != keys[ordered[i - 1]] {
            class += 1;
        }
        colors[node] = class;
    }
    colors
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::storeys::{FloorCell, StairFlight, StoreyPosition};

    #[test]
    fn translating_reflecting_and_rotating_all_floors_keeps_both_geometry_keys() {
        let original = plan(0, true);
        let initial = signatures(&original, &[Point::new(0, 0)], false);
        let mut transformed = original;
        let transform = |point: Point| Point::new(312 - point.y, -716 - point.x);
        for floor in &mut transformed.floors {
            for cell in &mut floor.cells {
                cell.point = transform(cell.point);
            }
            floor.cells.sort_unstable_by_key(|cell| cell.point);
        }
        for flight in &mut transformed.stairs {
            flight.lower.point = transform(flight.lower.point);
            flight.upper.point = transform(flight.upper.point);
            flight.treads = flight.treads.map(transform);
        }
        let later = signatures(&transformed, &[transform(Point::new(0, 0))], false);
        assert_eq!(initial.occupied, later.occupied);
        assert_eq!(initial.partition, later.partition);
        assert_eq!(initial.portal_graph, later.portal_graph);
    }

    #[test]
    fn width_and_door_change_independent_signatures() {
        let ground_entry = Point::new(0, 0);
        let standard = signatures(&plan(0, true), &[ground_entry], false);
        let widened = signatures(&plan(2, true), &[ground_entry], false);
        assert_ne!(standard.occupied, widened.occupied);
        assert_ne!(standard.partition, widened.partition);
        assert_eq!(standard.portal_graph, widened.portal_graph);
        let open_plan = signatures(&plan(0, false), &[ground_entry], false);
        assert_eq!(standard.occupied, open_plan.occupied);
        assert_ne!(standard.partition, open_plan.partition);
        assert_ne!(standard.portal_graph, open_plan.portal_graph);
    }

    #[test]
    fn graph_codes_distinguish_graphs_with_the_same_degrees() {
        let make = || Graph {
            nodes: vec![Node { level: 0, tag: 0 }; 6],
            edges: vec![vec![0; 6]; 6],
        };
        let mut cycle = make();
        let mut triangles = make();
        for node in 0..6 {
            cycle.connect(node, (node + 1) % 6, OPEN_EDGE);
            triangles.connect(node, node / 3 * 3 + (node + 1) % 3, OPEN_EDGE);
        }
        assert_ne!(cycle.canonical_code(), triangles.canonical_code());
    }

    #[test]
    fn footprint_difference_separates_stair_treads_from_partial_floor() {
        let sample = plan(2, true);
        let coverage = UpperCoverage::of(&sample).unwrap();
        assert_eq!(coverage.ground_tiles, 7);
        assert_eq!(coverage.upper_tiles, 1);
        assert_eq!(coverage.omitted_beyond_stair_treads, 3);
        assert_eq!(coverage.upper_only_tiles, 0);
    }

    fn plan(extra: i32, door: bool) -> BuildingStoreys {
        let point = |x| Point::new(x, 0);
        let mut ground = vec![
            FloorCell {
                point: point(0),
                kind: FloorCellKind::Door,
            },
            FloorCell {
                point: point(1),
                kind: FloorCellKind::Room(RoomKind::Circulation),
            },
            FloorCell {
                point: point(2),
                kind: if door {
                    FloorCellKind::Door
                } else {
                    FloorCellKind::Room(RoomKind::Kitchen)
                },
            },
        ];
        ground.extend((3..5 + extra).map(|x| FloorCell {
            point: point(x),
            kind: FloorCellKind::Room(RoomKind::Kitchen),
        }));
        let mut upper = (2..5)
            .map(|x| FloorCell {
                point: point(x),
                kind: FloorCellKind::Opening,
            })
            .collect::<Vec<_>>();
        upper.insert(
            0,
            FloorCell {
                point: point(1),
                kind: FloorCellKind::Room(RoomKind::Rest),
            },
        );
        BuildingStoreys {
            upper_home: Default::default(),
            lodging: Default::default(),
            kitchen_runs: Default::default(),
            domestic_rooms: Default::default(),
            seating: Default::default(),
            id: point(0),
            floors: vec![
                FloorPlan {
                    edges: Vec::new(),
                    level: 0,
                    cells: ground,
                    props: Vec::new(),
                },
                FloorPlan {
                    edges: Vec::new(),
                    level: 1,
                    cells: upper,
                    props: Vec::new(),
                },
            ],
            stairs: vec![StairFlight {
                lower: StoreyPosition {
                    point: point(1),
                    level: 0,
                },
                upper: StoreyPosition {
                    point: point(1),
                    level: 1,
                },
                treads: [point(2), point(3), point(4)],
            }],
        }
    }
}
