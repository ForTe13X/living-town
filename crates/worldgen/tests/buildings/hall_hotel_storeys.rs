use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use worldgen::{
    BuildingKind, Point, PropRole,
    hall_hotel::{HallHotelProgram as Program, HallHotelSite, HallHotelSpace as Space},
    storeys::{FloorCellKind, FloorEdgeKind, StoreyPosition},
};

const DIRS: [Point; 4] = [
    Point::new(0, -1),
    Point::new(1, 0),
    Point::new(0, 1),
    Point::new(-1, 0),
];
fn pos(point: Point, level: i8) -> StoreyPosition {
    StoreyPosition { point, level }
}
fn offset(point: Point, dir: Point) -> Point {
    Point::new(point.x + dir.x, point.y + dir.y)
}

struct Walk {
    edges: HashMap<StoreyPosition, Vec<(StoreyPosition, Link)>>,
}
#[derive(Clone, Copy)]
enum Link {
    Passage,
    Door,
    Flight(usize),
}
impl Walk {
    fn visit(
        &self,
        start: StoreyPosition,
        doors: bool,
        lanes: [bool; 2],
    ) -> HashSet<StoreyPosition> {
        let mut seen = HashSet::from([start]);
        let mut queue = VecDeque::from([start]);
        while let Some(at) = queue.pop_front() {
            for &(to, link) in &self.edges[&at] {
                let open = match link {
                    Link::Passage => true,
                    Link::Door => doors,
                    Link::Flight(lane) => lanes[lane],
                };
                if open && seen.insert(to) {
                    queue.push_back(to);
                }
            }
        }
        seen
    }
}

#[derive(Debug)]
struct Survey {
    supported: Vec<usize>,
    fixture_count: usize,
}
fn audit(site: HallHotelSite, seed: u64) -> Survey {
    let plan = site.plan(seed);
    assert_eq!(plan.door, site.entrance);
    assert_eq!(plan.kind, BuildingKind::Hotel);
    assert_eq!(plan.storeys, 3);
    assert!(plan.dwellings.is_empty());
    let storeys = plan.resolved_storeys.unwrap();
    let mut roles = HashMap::new();
    let mut props = HashSet::new();
    let mut support = Vec::new();
    let mut private_outline: BTreeMap<(i8, u8), HashSet<(Point, bool)>> = BTreeMap::new();
    let mut hall_approaches = Vec::new();
    let mut floor_totals = Vec::new();
    let mut entries_by_level = Vec::new();
    let mut working_sides = Vec::new();
    let mut graph = Walk {
        edges: HashMap::new(),
    };
    let mut treads = HashSet::new();
    assert_eq!(storeys.stairs.len(), 4);
    let lane_distance = match site.program {
        Program::Compact32 => 1,
        Program::Dining34 => 46,
    };
    for pair in storeys.stairs.chunks_exact(2) {
        let a = pair[0].lower.point;
        let b = pair[1].lower.point;
        assert_eq!(a.x.abs_diff(b.x) + a.y.abs_diff(b.y), lane_distance);
    }
    for stair in &storeys.stairs {
        let upper = storeys.floor(stair.upper.level).unwrap();
        let lower = storeys.floor(stair.lower.level).unwrap();
        for q in stair.treads {
            assert_eq!(upper.cell(q), Some(FloorCellKind::Opening));
            assert!(lower.cell(q).is_some());
            treads.insert(pos(q, stair.lower.level));
        }
    }
    let grade_entries = site.exterior_doors(seed);
    assert_eq!(grade_entries[0].0, site.entrance);
    for floor in &storeys.floors {
        let level = floor.level;
        let mut n = 0;
        for cell in &floor.cells {
            let at = pos(cell.point, level);
            let role = site.space_at(seed, cell.point, level);
            match cell.kind {
                FloorCellKind::Room(kind) => {
                    let role = role.expect("supported room has a semantic use");
                    assert_eq!(role.room_kind(), kind);
                    roles.insert(at, role);
                    n += 1;
                    match role {
                        Space::Guest { index } | Space::Bath { index } => {
                            private_outline
                                .entry((level, index))
                                .or_default()
                                .insert((cell.point, matches!(role, Space::Bath { .. })));
                        }
                        _ => {}
                    }
                }
                FloorCellKind::Opening => assert!(role.is_none()),
                _ => panic!("expected thin-edge floor"),
            }
            for d in DIRS {
                let near = offset(cell.point, d);
                if floor.cell(near).is_none() {
                    assert!(
                        floor.edge_between(cell.point, near).is_some(),
                        "unsealed exterior at {at:?}"
                    );
                }
            }
        }
        support.push(n);
        for prop in &floor.props {
            let at = pos(prop.point, level);
            assert!(roles.contains_key(&at));
            assert!(props.insert(at), "stacked fixture {at:?}");
            assert!(!treads.contains(&at));
            working_sides.push((
                at,
                pos(offset(prop.point, DIRS[usize::from(prop.facing)]), level),
            ));
        }
        let mut exterior = HashSet::new();
        let mut anchors = HashSet::new();
        for edge in &floor.edges {
            if let FloorEdgeKind::Door { anchor } = edge.kind {
                assert!(anchors.insert(anchor));
                for at in [edge.a, edge.b] {
                    assert!(
                        !props.contains(&pos(at, level)),
                        "fixture blocks {edge:?} on {level}"
                    );
                }
                if floor.cell(edge.a).is_none() || floor.cell(edge.b).is_none() {
                    exterior.insert((anchor, if anchor == edge.a { edge.b } else { edge.a }));
                }
            }
        }
        assert_eq!(
            exterior,
            if level == 0 {
                grade_entries.iter().copied().collect()
            } else {
                HashSet::new()
            }
        );
        let rooms = site.guest_rooms(seed, level);
        entries_by_level.push(rooms.iter().map(|g| g.entrance).collect::<HashSet<_>>());
        for g in &rooms {
            assert_eq!(roles[&pos(g.outside, level)], Space::Hall);
            assert_eq!(
                roles[&pos(g.entrance, level)],
                Space::Guest { index: g.index }
            );
            assert_eq!(
                roles[&pos(g.bath_approach, level)],
                Space::Guest { index: g.index }
            );
            assert_eq!(
                roles[&pos(g.bath_door, level)],
                Space::Bath { index: g.index }
            );
            assert!(g.terrace_door.is_none());
            for (inside, outside) in [(g.entrance, g.outside), (g.bath_door, g.bath_approach)] {
                assert_eq!(
                    floor.edge_between(inside, outside).unwrap().kind,
                    FloorEdgeKind::Door { anchor: inside }
                );
                assert_eq!(
                    site.private_latch(seed, pos(inside, level)).unwrap().0,
                    inside
                );
            }
            hall_approaches.push(pos(g.outside, level));
            let cells = &private_outline[&(level, g.index)];
            let mut guest_exits = Vec::new();
            let mut bath_exits = Vec::new();
            for &(q, bath) in cells {
                for d in DIRS {
                    let near = offset(q, d);
                    if cells.contains(&(near, bath)) {
                        continue;
                    }
                    let boundary = floor.edge_between(q, near).expect("private room enclosure");
                    if let FloorEdgeKind::Door { anchor } = boundary.kind {
                        if bath {
                            bath_exits.push(anchor)
                        } else {
                            guest_exits.push(anchor)
                        }
                    }
                }
            }
            guest_exits.sort_unstable();
            let mut gateways = [g.entrance, g.bath_door];
            gateways.sort_unstable();
            assert_eq!(guest_exits, gateways);
            assert_eq!(bath_exits, [g.bath_door]);
            assert_eq!(cells.iter().filter(|(_, bath)| *bath).count(), 6);
            let beds = floor
                .props
                .iter()
                .filter(|slot| slot.role == PropRole::Cot && cells.contains(&(slot.point, false)))
                .count();
            let twin = site.program == Program::Compact32 && cells.len() > 36;
            assert_eq!(beds, 1 + usize::from(twin));
            let has_sink = floor
                .props
                .iter()
                .any(|slot| slot.role == PropRole::Counter && cells.contains(&(slot.point, true)));
            assert!(has_sink);
        }
        floor_totals.push(rooms.len());
    }
    assert_eq!(
        floor_totals,
        match site.program {
            Program::Compact32 => [8, 12, 12],
            Program::Dining34 => [10, 12, 12],
        }
    );
    for level in 0..3 {
        let mut sizes: Vec<_> = private_outline
            .iter()
            .filter(|((z, _), _)| *z == level)
            .map(|(_, cells)| cells.len())
            .collect();
        sizes.sort_unstable();
        let mut expected = match (site.program, level) {
            (Program::Compact32, 0) => vec![36; 8],
            (Program::Compact32, _) => [vec![36; 8], vec![48], vec![54; 3]].concat(),
            (Program::Dining34, 0) => vec![48; 10],
            (Program::Dining34, _) => [vec![48; 11], vec![64]].concat(),
        };
        expected.sort_unstable();
        assert_eq!(sizes, expected);
    }
    let repeated = |z| {
        private_outline
            .iter()
            .filter(|((level, id), cells)| {
                *level == z && private_outline.get(&(z + 1, *id)) == Some(cells)
            })
            .count()
    };
    assert_eq!(
        repeated(0),
        if site.program == Program::Compact32 {
            6
        } else {
            9
        }
    );
    assert_eq!(repeated(1), 12);
    assert_eq!(
        entries_by_level[0]
            .intersection(&entries_by_level[1])
            .count(),
        if site.program == Program::Compact32 {
            6
        } else {
            10
        }
    );
    assert_eq!(entries_by_level[1], entries_by_level[2]);
    for &at in roles.keys() {
        if props.contains(&at) || treads.contains(&at) {
            continue;
        }
        let links = graph.edges.entry(at).or_default();
        let floor = storeys.floor(at.level).unwrap();
        for d in DIRS {
            let to = pos(offset(at.point, d), at.level);
            if !roles.contains_key(&to) || props.contains(&to) || treads.contains(&to) {
                continue;
            }
            let link = match floor.edge_between(at.point, to.point).map(|e| e.kind) {
                Some(FloorEdgeKind::Wall | FloorEdgeKind::Window) => continue,
                Some(FloorEdgeKind::Door { .. }) => Link::Door,
                None => Link::Passage,
            };
            links.push((to, link));
        }
    }
    for (i, stair) in storeys.stairs.iter().enumerate() {
        let a = stair.lower;
        let b = stair.upper;
        assert_eq!(roles[&a], Space::Hall);
        assert_eq!(roles[&b], Space::Hall);
        graph
            .edges
            .get_mut(&a)
            .unwrap()
            .push((b, Link::Flight(i % 2)));
        graph
            .edges
            .get_mut(&b)
            .unwrap()
            .push((a, Link::Flight(i % 2)));
    }
    let start = pos(site.entrance, 0);
    let ground_only = graph.visit(start, false, [false; 2]);
    for at in &hall_approaches {
        assert_eq!(ground_only.contains(at), at.level == 0);
    }
    for removed in [0, 1] {
        let mut lanes = [true; 2];
        lanes[removed] = false;
        let hall = graph.visit(start, false, lanes);
        for &(entry, _) in &grade_entries {
            assert!(hall.contains(&pos(entry, 0)));
        }
        for at in &hall_approaches {
            assert!(
                hall.contains(at),
                "guest approach {at:?}, closed lane {removed:?}"
            );
        }
        assert!(hall.iter().all(|x| roles[x] == Space::Hall));
    }
    let open = graph.visit(start, true, [true; 2]);
    assert_eq!(
        open.len(),
        graph.edges.len(),
        "isolated walkable cells: {:?}",
        graph
            .edges
            .keys()
            .filter(|p| !open.contains(p))
            .collect::<Vec<_>>()
    );
    for (from, side) in working_sides {
        let floor = storeys.floor(from.level).unwrap();
        assert!(
            open.contains(&side),
            "occupied or unreachable working side {side:?} of fixture {from:?}"
        );
        assert_eq!(
            roles[&from], roles[&side],
            "fixture faces another room {from:?}"
        );
        assert!(
            floor.edge_between(from.point, side.point).is_none(),
            "fixture faces wall {from:?}"
        );
    }
    Survey {
        supported: support,
        fixture_count: props.len(),
    }
}

#[test]
fn both_programs_furnish_reachable_repeated_guest_floors() {
    for seed in 0..8 {
        for inward in DIRS {
            for program in [Program::Compact32, Program::Dining34] {
                let site = HallHotelSite {
                    program,
                    inward,
                    entrance: Point::new(-271, 421),
                };
                let result = audit(site, seed);
                assert!(result.fixture_count >= 160);
                assert_eq!(
                    result.supported,
                    match program {
                        Program::Compact32 => [635, 654, 654],
                        Program::Dining34 => [842, 780, 836],
                    }
                );
            }
        }
    }
}

/// Register a suite on its particular hall door, and compare both possible
/// left/right reflections. Count the bathroom, every fixed barrier and each
/// operable boundary independently of furnishing and exterior window treatment.
#[test]
fn suites_reuse_a_small_set_of_partition_templates() {
    for program in [Program::Compact32, Program::Dining34] {
        let site = HallHotelSite {
            program,
            entrance: Point::new(18, -37),
            inward: DIRS[0],
        };
        for seed in 0..16 {
            let stack = site.plan(seed).resolved_storeys.unwrap();
            for floor in &stack.floors {
                let mut shapes = BTreeMap::new();
                for guest in site.guest_rooms(seed, floor.level) {
                    let inward = Point::new(
                        guest.entrance.x - guest.outside.x,
                        guest.entrance.y - guest.outside.y,
                    );
                    let mut marks = HashSet::new();
                    for cell in &floor.cells {
                        let at = cell.point;
                        let is_bath = match site.space_at(seed, at, floor.level) {
                            Some(Space::Guest { index }) if index == guest.index => false,
                            Some(Space::Bath { index }) if index == guest.index => true,
                            _ => continue,
                        };
                        marks.insert((at.x * 2, at.y * 2, u8::from(is_bath)));
                        for dir in DIRS {
                            let to = offset(at, dir);
                            if let Some(edge) = floor.edge_between(at, to) {
                                marks.insert((
                                    at.x + to.x,
                                    at.y + to.y,
                                    if matches!(edge.kind, FloorEdgeKind::Door { .. }) {
                                        3
                                    } else {
                                        2
                                    },
                                ));
                            }
                        }
                    }
                    let key = [-1, 1]
                        .into_iter()
                        .map(|sign| {
                            let mut view: Vec<_> = marks
                                .iter()
                                .map(|&(x, y, role)| {
                                    let dx = x - 2 * guest.entrance.x;
                                    let dy = y - 2 * guest.entrance.y;
                                    (
                                        (dx * inward.y - dy * inward.x) * sign,
                                        dx * inward.x + dy * inward.y,
                                        role,
                                    )
                                })
                                .collect();
                            view.sort_unstable();
                            view
                        })
                        .min()
                        .unwrap();
                    *shapes.entry(key).or_insert(0) += 1;
                }
                let mut copies: Vec<_> = shapes.into_values().collect();
                copies.sort_unstable();
                let expected = match (program, floor.level) {
                    (Program::Compact32, 0) => vec![8],
                    (Program::Compact32, _) => vec![1, 1, 2, 8],
                    (Program::Dining34, 0) => vec![10],
                    (Program::Dining34, _) => vec![1, 11],
                };
                assert_eq!(copies, expected);
            }
        }
    }
}

fn corpus() -> Vec<(u64, HallHotelSite)> {
    if let Ok(file) = std::env::var("HALL_HOTEL_SURVEY_CATALOGUE") {
        let csv = std::fs::read_to_string(file).unwrap();
        let mut lines = csv.lines();
        let columns: Vec<_> = lines
            .next()
            .unwrap()
            .trim_start_matches('\u{feff}')
            .split(',')
            .collect();
        return lines
            .map(|line| {
                let cells: Vec<_> = line.split(',').collect();
                let value =
                    |name| cells[columns.iter().position(|&column| column == name).unwrap()];
                let number = |name| value(name).parse::<i32>().unwrap();
                let program = match value("program") {
                    "Compact32" => Program::Compact32,
                    "Dining34" => Program::Dining34,
                    p => panic!("unknown hall hotel program {p}"),
                };
                (
                    value("seed").parse().unwrap(),
                    HallHotelSite {
                        program,
                        inward: Point::new(number("inward_x"), number("inward_y")),
                        entrance: Point::new(number("entrance_x"), number("entrance_y")),
                    },
                )
            })
            .collect();
    }
    let mut addresses = Vec::new();
    for seed in 0..128 {
        for inward in DIRS {
            for program in [Program::Compact32, Program::Dining34] {
                let site = HallHotelSite {
                    program,
                    inward,
                    entrance: Point::new(-17 * seed as i32, 23 * seed as i32 + 2),
                };
                addresses.push((seed, site));
            }
        }
    }
    addresses
}

#[test]
#[ignore = "release corpus of suite routes, working sides, stair lanes and physical storey reuse"]
fn seeded_corpus() {
    let sites = corpus();
    let total = sites.len();
    assert!(total > 0);
    let mut fixtures = 0;
    let mut supports = BTreeMap::new();
    for (seed, site) in sites {
        let result = audit(site, seed);
        fixtures += result.fixture_count;
        *supports.entry(result.supported).or_insert(0) += 1;
    }
    println!("{total} site plans, {fixtures} fixtures, supported floor cells {supports:?}");
}
