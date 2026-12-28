use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use worldgen::{
    BuildingKind, Point, PropRole,
    hotel::{HotelGuest, HotelProgram, HotelSite, HotelSpace},
    storeys::{BuildingStoreys, FloorCellKind, FloorEdgeKind, StoreyPosition},
};

fn pos(point: Point, level: i8) -> StoreyPosition {
    StoreyPosition { point, level }
}
fn neighbors(p: Point) -> [Point; 4] {
    [
        Point::new(p.x - 1, p.y),
        Point::new(p.x + 1, p.y),
        Point::new(p.x, p.y - 1),
        Point::new(p.x, p.y + 1),
    ]
}
fn room_owner(r: HotelSpace) -> Option<u8> {
    match r {
        HotelSpace::Guest { index }
        | HotelSpace::Bath { index }
        | HotelSpace::Balcony { index } => Some(index),
        _ => None,
    }
}
struct Survey {
    supported: Vec<usize>,
    enclosed: Vec<usize>,
    private_sizes: [Vec<usize>; 5],
    bath_sizes: BTreeSet<usize>,
    balcony_sizes: Vec<usize>,
    latch_states: BTreeSet<bool>,
    furniture: BTreeSet<u8>,
    public_paths: usize,
}

fn analyze(seed: u64, site: HotelSite) -> Survey {
    let building = site.plan(seed);
    assert_eq!(building.kind, BuildingKind::Hotel);
    assert_eq!(building.storeys, 8);
    assert!(building.dwellings.is_empty());
    let storeys = building.resolved_storeys.as_ref().unwrap();
    assert_eq!(storeys.stairs.len(), 28);
    let mut rooms = HashMap::new();
    let mut props = HashMap::new();
    let mut supported = Vec::new();
    for floor in &storeys.floors {
        let level = floor.level;
        let mut count = 0;
        for cell in &floor.cells {
            let at = pos(cell.point, level);
            let role = site.space_at(seed, cell.point, level);
            if let FloorCellKind::Room(kind) = cell.kind {
                assert_eq!(role.unwrap().room_kind(), kind);
                assert!(rooms.insert(at, role.unwrap()).is_none());
                count += 1;
            } else {
                assert_eq!(cell.kind, FloorCellKind::Opening);
                assert_eq!(role, None);
            }
            for to in neighbors(cell.point) {
                if floor.cell(to).is_none() {
                    assert!(
                        floor.edge_between(cell.point, to).is_some(),
                        "unsealed exterior edge {at:?}"
                    );
                }
            }
        }
        supported.push(count);
        for prop in &floor.props {
            let at = pos(prop.point, level);
            assert!(
                rooms.contains_key(&at),
                "fixture over opening/outside at {at:?}"
            );
            assert!(props.insert(at, prop.role).is_none());
        }
        let mut anchors = BTreeSet::new();
        for edge in &floor.edges {
            if let FloorEdgeKind::Door { anchor } = edge.kind {
                assert!(
                    anchors.insert(anchor),
                    "two doors use same save key at {anchor:?} level {level}"
                );
                assert!(edge.a == anchor || edge.b == anchor);
                for p in [edge.a, edge.b] {
                    assert!(
                        !props.contains_key(&pos(p, level)),
                        "fixture on doorway {p:?}"
                    );
                }
            }
        }
    }
    assert!(supported[0] > 2900 && supported[1] < 1500 && supported[2] > 2900);
    let revised = site.version >= worldgen::regional::HOTEL_INTERIOR_REGION_GENERATOR_VERSION;
    for (lo, hi) in [(3, 4), (5, 6)] {
        let footprint = |level| {
            storeys
                .floor(level)
                .unwrap()
                .cells
                .iter()
                .filter(|c| {
                    !revised
                        || !matches!(
                            rooms.get(&pos(c.point, level)),
                            Some(HotelSpace::Terrace | HotelSpace::Balcony { .. })
                        )
                })
                .map(|c| c.point)
                .collect::<Vec<_>>()
        };
        assert_eq!(footprint(lo), footprint(hi));
    }
    let mut suites = Vec::new();
    let mut strict = BTreeMap::new();
    let mut private_doors = HashSet::new();
    let mut latch_states = BTreeSet::new();
    let mut furniture = BTreeSet::new();
    for (i, (strict_count, extra)) in [(26, 0), (12, 12), (24, 0), (18, 5), (17, 5)]
        .into_iter()
        .enumerate()
    {
        let level = i as i8 + 2;
        let ordinary = site.guest_rooms(seed, level);
        let balconies = site.terrace_rooms(seed, level);
        if site.program(seed) == HotelProgram::Grand {
            assert_eq!((ordinary.len(), balconies.len()), (strict_count, extra));
        } else {
            let removed = if site.program(seed) == HotelProgram::BroadSuites {
                4
            } else {
                2
            };
            assert_eq!(
                ordinary.len() + balconies.len(),
                strict_count + extra - removed
            );
        }
        strict.insert(level, ordinary.clone());
        for g in ordinary.into_iter().chain(balconies) {
            let floor = storeys.floor(level).unwrap();
            for (inside, outside) in [(g.entrance, g.outside), (g.bath_door, g.bath_approach)]
                .into_iter()
                .chain(g.terrace_door)
            {
                assert_eq!(
                    floor.edge_between(inside, outside).map(|e| e.kind),
                    Some(FloorEdgeKind::Door { anchor: inside })
                );
                private_doors.insert(pos(inside, level));
            }
            for inside in [g.entrance, g.bath_door] {
                let (anchor, locked) = site.private_latch(seed, pos(inside, level)).unwrap();
                assert_eq!(anchor, inside);
                latch_states.insert(locked);
            }
            if let Some((balcony_anchor, landing)) = g.terrace_door {
                let (private_side, locked) = site
                    .private_latch(seed, pos(balcony_anchor, level))
                    .unwrap();
                assert_eq!(private_side, balcony_anchor);
                latch_states.insert(locked);
                assert_eq!(
                    rooms[&pos(landing, level)],
                    HotelSpace::Balcony { index: g.index }
                );
            }
            furniture.insert(g.furnishing);
            suites.push(g);
        }
    }

    // Repeated plates retain the same interior entry and bath partition even when
    // the next level adds or closes a balcony door or refurnishes the room.
    for (small, large) in [(3, 4), (6, 5)] {
        for a in &strict[&small] {
            assert!(strict[&large].iter().any(|b| b.index == a.index
                && b.entrance == a.entrance
                && b.bath_door == a.bath_door));
        }
    }
    let mut stairs: HashMap<_, Vec<_>> = HashMap::new();
    for flight in &storeys.stairs {
        assert!(rooms.contains_key(&flight.lower) && rooms.contains_key(&flight.upper));
        assert!(!props.contains_key(&flight.lower) && !props.contains_key(&flight.upper));
        for tread in flight.treads {
            assert_eq!(
                storeys.floor(flight.upper.level).unwrap().cell(tread),
                Some(FloorCellKind::Opening)
            );
        }
        stairs.entry(flight.lower).or_default().push(flight.upper);
        stairs.entry(flight.upper).or_default().push(flight.lower);
    }
    // 0–1 breadth-first search from the actual lobby square. All movable
    // furniture blocks its cell, private doors stay shut, and every other
    // shut door must be opened. Stair edges use the runtime endpoint contract.
    let start = pos(site.entrance, 0);
    assert_eq!(rooms[&start], HotelSpace::Lobby);
    let mut costs = HashMap::from([(start, 0u16)]);
    let mut queue = VecDeque::from([start]);
    while let Some(at) = queue.pop_front() {
        let cost = costs[&at];
        let mut relax = |to, edge_cost| {
            let next = cost + edge_cost;
            if next < costs.get(&to).copied().unwrap_or(u16::MAX) {
                costs.insert(to, next);
                if edge_cost == 0 {
                    queue.push_front(to)
                } else {
                    queue.push_back(to)
                }
            }
        };
        for to in neighbors(at.point) {
            let next = pos(to, at.level);
            if !rooms.contains_key(&next) || props.contains_key(&next) {
                continue;
            }
            let edge_cost = match storeys
                .floor(at.level)
                .unwrap()
                .edge_between(at.point, to)
                .map(|e| e.kind)
            {
                None => 0,
                Some(FloorEdgeKind::Door { anchor })
                    if !private_doors.contains(&pos(anchor, at.level)) =>
                {
                    1
                }
                _ => continue,
            };
            relax(next, edge_cost);
        }
        for next in stairs.get(&at).into_iter().flatten() {
            relax(*next, 0)
        }
    }
    if revised {
        for (&at, &role) in &rooms {
            if room_owner(role).is_none() && !props.contains_key(&at) {
                assert!(
                    costs.contains_key(&at),
                    "trapped public space or isolated service pocket {at:?} {role:?} seed {seed}"
                );
            }
        }
        let minimum = |room| {
            costs
                .iter()
                .filter(|(at, _)| at.level == 0 && rooms[at] == room)
                .map(|(_, cost)| *cost)
                .min()
                .unwrap()
        };
        assert_eq!(
            (
                minimum(HotelSpace::Bar),
                minimum(HotelSpace::Dining),
                minimum(HotelSpace::Kitchen)
            ),
            (1, 1, 2)
        );
        let grade = storeys.floor(0).unwrap();
        let connects = |a_role, b_role, want_door: bool| {
            rooms.iter().any(|(&at, &label)| {
                at.level == 0
                    && label == a_role
                    && !props.contains_key(&at)
                    && neighbors(at.point).iter().any(|&p| {
                        let b = pos(p, 0);
                        if rooms.get(&b) != Some(&b_role) || props.contains_key(&b) {
                            return false;
                        }
                        match grade.edge_between(at.point, p) {
                            None => !want_door,
                            Some(edge) => {
                                want_door && matches!(edge.kind, FloorEdgeKind::Door { .. })
                            }
                        }
                    })
            })
        };
        assert!(connects(HotelSpace::Lobby, HotelSpace::Bar, true));
        assert!(connects(HotelSpace::Bar, HotelSpace::Dining, false));
        assert!(connects(HotelSpace::Dining, HotelSpace::Kitchen, true));
        let mut bar_entry = None;
        let mut kitchen_approaches = Vec::new();
        for edge in &grade.edges {
            if !matches!(edge.kind, FloorEdgeKind::Door { .. }) {
                continue;
            }
            for (a, b) in [(edge.a, edge.b), (edge.b, edge.a)] {
                let pair = (site.space_at(seed, a, 0), site.space_at(seed, b, 0));
                if pair == (Some(HotelSpace::Lobby), Some(HotelSpace::Bar)) {
                    bar_entry = Some(b)
                }
                if pair == (Some(HotelSpace::Dining), Some(HotelSpace::Kitchen)) {
                    kitchen_approaches.push(a)
                }
            }
        }
        let start = bar_entry.unwrap();
        let mut seen = HashSet::from([start]);
        let mut open = VecDeque::from([start]);
        while let Some(a) = open.pop_front() {
            for b in neighbors(a) {
                if !matches!(
                    rooms.get(&pos(b, 0)),
                    Some(HotelSpace::Bar | HotelSpace::Dining)
                ) || props.contains_key(&pos(b, 0))
                    || grade.edge_between(a, b).is_some()
                {
                    continue;
                }
                if seen.insert(b) {
                    open.push_back(b)
                }
            }
        }
        assert!(kitchen_approaches.iter().all(|p| seen.contains(p)));
        assert_eq!(
            seen.len(),
            rooms
                .iter()
                .filter(|(at, role)| at.level == 0
                    && matches!(role, HotelSpace::Dining | HotelSpace::Bar)
                    && !props.contains_key(at))
                .count()
        );
        let mut stations = [0; 4];
        for prop in &grade.props {
            if let Some(s) = site.kitchen_station(prop.point) {
                use worldgen::hotel::HotelKitchenStation::*;
                stations[match s {
                    Prep => 0,
                    Sink => 1,
                    Range => 2,
                    Fridge => 3,
                }] += 1;
                let toward = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(prop.facing)];
                let at = pos(
                    Point::new(prop.point.x + toward.0, prop.point.y + toward.1),
                    0,
                );
                assert_eq!(rooms[&at], HotelSpace::Kitchen);
                assert!(costs.contains_key(&at));
            }
        }
        assert_eq!(stations, [3, 3, 4, 3]);
        for (role, area) in [
            (HotelSpace::Lobby, 655),
            (HotelSpace::Bar, 30),
            (HotelSpace::Dining, 401),
            (HotelSpace::Kitchen, 74),
            (HotelSpace::Hall, 1491),
        ] {
            assert_eq!(
                rooms
                    .iter()
                    .filter(|(at, r)| at.level == 0 && **r == role)
                    .count(),
                area
            );
        }
    }
    assert!(costs.keys().all(|at| room_owner(rooms[at]).is_none()));
    for label in [
        HotelSpace::Bar,
        HotelSpace::Kitchen,
        HotelSpace::Dining,
        HotelSpace::Staff,
        HotelSpace::Storage,
    ] {
        assert!(costs.keys().any(|at| at.level == 0 && rooms[at] == label));
    }
    assert!(costs.keys().any(|at| at.level == 7));
    let mut private_sizes: [Vec<usize>; 5] = Default::default();
    let mut bath_sizes = BTreeSet::new();
    let mut balcony_sizes = Vec::new();
    let mut assigned: HashMap<(i8, u8), Vec<StoreyPosition>> = HashMap::new();
    for (&at, &label) in &rooms {
        if let Some(index) = room_owner(label) {
            assigned.entry((at.level, index)).or_default().push(at)
        }
    }
    let mut expected_private_edges = HashSet::new();
    for g in &suites {
        for (a, b) in [(g.entrance, g.outside), (g.bath_door, g.bath_approach)]
            .into_iter()
            .chain(g.terrace_door)
        {
            expected_private_edges.insert((g.level, a.min(b), a.max(b)));
        }
    }
    for floor in &storeys.floors[1..7] {
        let level = floor.level;
        let gates: HashSet<_> = site
            .public_gates(seed, level)
            .into_iter()
            .map(|(a, b)| {
                assert_eq!(rooms[&pos(a, level)], HotelSpace::Stairwell);
                assert_eq!(
                    floor.edge_between(a, b).unwrap().kind,
                    FloorEdgeKind::Door { anchor: a }
                );
                (a.min(b), a.max(b))
            })
            .collect();
        assert_eq!(gates.len(), 2);
        for c in &floor.cells {
            let Some(&role) = rooms.get(&pos(c.point, level)) else {
                continue;
            };
            for q in neighbors(c.point) {
                let other = rooms.get(&pos(q, level)).copied();
                if other == Some(role) {
                    continue;
                }
                let edge = floor.edge_between(c.point, q);
                if room_owner(role).is_some() {
                    let door =
                        expected_private_edges.contains(&(level, c.point.min(q), c.point.max(q)));
                    assert_eq!(
                        edge.map(|e| matches!(e.kind, FloorEdgeKind::Door { .. })),
                        Some(door),
                        "private room or balcony boundary {role:?} at {level} {:?} to {q:?}",
                        c.point
                    );
                } else if role == HotelSpace::Stairwell && other.is_some() {
                    let gate = gates.contains(&(c.point.min(q), c.point.max(q)));
                    assert_eq!(
                        edge.map(|e| matches!(e.kind, FloorEdgeKind::Door { .. })),
                        Some(gate)
                    );
                }
            }
        }
    }
    for (small, large) in [(3, 4), (6, 5)] {
        for g in &strict[&small] {
            let a = &assigned[&(small, g.index)];
            let b = &assigned[&(large, g.index)];
            assert_eq!(a.len(), b.len());
            for at in a {
                assert_eq!(rooms[at], rooms[&pos(at.point, large)]);
            }
        }
    }
    for g in &suites {
        assert_eq!(
            costs.get(&pos(g.outside, g.level)),
            Some(&2),
            "hall approach needs two public gates: {g:?}"
        );
        let cells = &assigned[&(g.level, g.index)];
        let count = |role| cells.iter().filter(|at| rooms[at] == role).count();
        let bath = count(HotelSpace::Bath { index: g.index });
        let balcony = count(HotelSpace::Balcony { index: g.index });
        assert!(matches!(bath, 6 | 8));
        bath_sizes.insert(bath);
        if g.terrace_door.is_some() {
            assert!(balcony >= 12);
            balcony_sizes.push(balcony)
        } else {
            assert_eq!(balcony, 0);
            private_sizes[(g.level - 2) as usize].push(cells.len());
        }
        check_guest(g, storeys, &rooms, &props, cells);
    }
    let enclosed = (0..=7)
        .map(|level| {
            rooms
                .iter()
                .filter(|(at, role)| {
                    at.level == level
                        && !matches!(role, HotelSpace::Terrace | HotelSpace::Balcony { .. })
                })
                .count()
        })
        .collect::<Vec<_>>();
    if revised {
        assert!(enclosed[2].abs_diff(3032) <= 16);
        for (z, expected) in [(3, 2352usize), (4, 2352), (5, 2220), (6, 2220)] {
            assert!(
                enclosed[z].abs_diff(expected) <= 30,
                "enclosed area {enclosed:?} seed {seed}"
            );
            let floor = storeys.floor(z as i8).unwrap();
            let terrace: HashSet<_> = floor
                .cells
                .iter()
                .filter_map(|c| {
                    (rooms.get(&pos(c.point, z as i8)) == Some(&HotelSpace::Terrace))
                        .then_some(c.point)
                })
                .collect();
            assert_eq!(terrace.len(), 14);
            let mut public_doors = 0;
            for a in &terrace {
                for b in neighbors(*a) {
                    if !terrace.contains(&b) {
                        let kind = floor
                            .edge_between(*a, b)
                            .expect("shared loggia needs rails and an operable doorway")
                            .kind;
                        if let FloorEdgeKind::Door { anchor } = kind {
                            assert_eq!(anchor, *a);
                            assert_eq!(rooms[&pos(b, z as i8)], HotelSpace::Hall);
                            public_doors += 1
                        }
                    }
                }
            }
            assert_eq!(public_doors, 1);
        }
    }
    Survey {
        supported,
        enclosed,
        private_sizes,
        bath_sizes,
        balcony_sizes,
        latch_states,
        furniture,
        public_paths: suites.len(),
    }
}

fn check_guest(
    g: &HotelGuest,
    storeys: &BuildingStoreys,
    rooms: &HashMap<StoreyPosition, HotelSpace>,
    props: &HashMap<StoreyPosition, PropRole>,
    cells: &[StoreyPosition],
) {
    // Open just this guest's bath and balcony. Its front door stays closed
    // behind the visitor; no room in the hotel may have an undeclared exit.
    let floor = storeys.floor(g.level).unwrap();
    let entry = pos(g.entrance, g.level);
    let mut seen = HashSet::from([entry]);
    let mut queue = VecDeque::from([entry]);
    while let Some(at) = queue.pop_front() {
        for to in neighbors(at.point) {
            let next = pos(to, g.level);
            if seen.contains(&next) || !rooms.contains_key(&next) || props.contains_key(&next) {
                continue;
            }
            match floor.edge_between(at.point, to).map(|e| e.kind) {
                None => {}
                Some(FloorEdgeKind::Door { anchor })
                    if anchor == g.bath_door || g.terrace_door.is_some_and(|d| d.0 == anchor) => {}
                _ => continue,
            }
            assert_eq!(
                room_owner(rooms[&next]),
                Some(g.index),
                "undeclared closure failure: {g:?}"
            );
            seen.insert(next);
            queue.push_back(next);
        }
    }
    assert_eq!(
        seen.len(),
        cells.iter().filter(|at| !props.contains_key(at)).count(),
        "isolated furnished room: {g:?}"
    );
    for role in [PropRole::Cot, PropRole::Counter] {
        assert!(cells.iter().any(|at| {
            props.get(at) == Some(&role)
                && neighbors(at.point)
                    .iter()
                    .any(|p| seen.contains(&pos(*p, g.level)))
        }));
    }
}

fn survey_version() -> u32 {
    std::env::var("HOTEL_SURVEY_VERSION")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(worldgen::regional::HOTEL_INTERIOR_REGION_GENERATOR_VERSION)
}

fn survey_sites() -> Vec<(u64, HotelSite)> {
    if let Ok(path) = std::env::var("HOTEL_SURVEY_CATALOGUE") {
        let csv = std::fs::read_to_string(path).unwrap();
        let mut lines = csv.lines();
        let header: Vec<_> = lines.next().unwrap().split(',').collect();
        let column = |label| header.iter().position(|name| *name == label).unwrap();
        let (seed, x, y, dx, dy) = (
            column("seed"),
            column("entrance_x"),
            column("entrance_y"),
            column("inward_x"),
            column("inward_y"),
        );
        return lines
            .map(|line| {
                let values: Vec<_> = line.split(',').collect();
                let coord = |i: usize| values[i].parse::<i32>().unwrap();
                (
                    values[seed].parse().unwrap(),
                    HotelSite {
                        version: survey_version(),
                        entrance: Point::new(coord(x), coord(y)),
                        inward: Point::new(coord(dx), coord(dy)),
                    },
                )
            })
            .collect();
    }
    let count: u64 = std::env::var("HOTEL_SURVEY_SITES")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(8);
    let directions = [
        Point::new(0, -1),
        Point::new(0, 1),
        Point::new(1, 0),
        Point::new(-1, 0),
    ];
    (0..count)
        .map(|i| {
            (
                42 + i,
                HotelSite {
                    version: survey_version(),
                    entrance: Point::new(-112841 + 32 * i as i32, 296509 - 13 * i as i32),
                    inward: directions[(i % 4) as usize],
                },
            )
        })
        .collect()
}

#[test]
fn furnished_hotels_reach_every_guest_via_two_public_gates() {
    let sites = survey_sites();
    let count = sites.len();
    let mut families = BTreeMap::new();
    let mut dressing = BTreeSet::new();
    let mut gross: [Vec<usize>; 5] = Default::default();
    let mut balcony_sizes = Vec::new();
    let mut paths = 0;
    let mut enclosed: [Vec<usize>; 8] = Default::default();
    for (i, (seed, site)) in sites.into_iter().enumerate() {
        let data = analyze(seed, site);
        *families
            .entry(format!("{:?}", site.program(seed)))
            .or_insert(0) += 1;
        if i == 0 {
            println!(
                "supported by level {:?}; enclosed {:?}",
                data.supported, data.enclosed
            )
        }
        for (samples, value) in enclosed.iter_mut().zip(data.enclosed) {
            samples.push(value)
        }
        assert_eq!(data.latch_states, BTreeSet::from([false, true]));
        assert_eq!(data.bath_sizes, BTreeSet::from([6, 8]));
        dressing.extend(data.furniture);
        for (out, nums) in gross.iter_mut().zip(data.private_sizes) {
            out.extend(nums)
        }
        balcony_sizes.extend(data.balcony_sizes);
        paths += data.public_paths;
    }
    assert_eq!(dressing.len(), 8);
    println!(
        "programs {families:?}; {} strict / {} private balcony suites",
        paths - balcony_sizes.len(),
        balcony_sizes.len()
    );
    let summary = |mut v: Vec<usize>| {
        v.sort();
        (v[0], v[v.len() / 2], v[v.len() - 1])
    };
    println!(
        "enclosed min/median/max by level {:?}",
        enclosed.map(summary)
    );
    println!(
        "{count} sites, {paths} physical guest+bath routes; gross area min/median/max by level {:?}; balcony areas {:?}",
        gross.map(summary),
        summary(balcony_sizes)
    );
}

#[test]
fn public_washroom_is_an_epoch_scoped_refit_with_a_reachable_working_side() {
    use worldgen::regional::{
        PCG_V2_REGION_GENERATOR_VERSION, PCG_V3_REGION_GENERATOR_VERSION, REGION_GENERATOR_VERSION,
    };
    for (seed, inward) in [
        (42, Point::new(0, -1)),
        (573114, Point::new(1, 0)),
        (731, Point::new(0, 1)),
    ] {
        let old = HotelSite {
            version: REGION_GENERATOR_VERSION,
            entrance: Point::new(1024, -1024),
            inward,
        };
        let baseline = old.plan(seed);
        let grade = baseline
            .resolved_storeys
            .as_ref()
            .unwrap()
            .floor(0)
            .unwrap();
        assert!(
            !grade
                .cells
                .iter()
                .any(|c| old.space_at(seed, c.point, 0) == Some(HotelSpace::Bath { index: 0 }))
        );
        for version in [
            PCG_V2_REGION_GENERATOR_VERSION,
            PCG_V3_REGION_GENERATOR_VERSION,
        ] {
            let hotel = HotelSite { version, ..old };
            let building = hotel.plan(seed);
            assert_eq!(building.door, baseline.door);
            assert_eq!(building.tiles, baseline.tiles);
            let structure = building.resolved_storeys.as_ref().unwrap();
            let floor = structure.floor(0).unwrap();
            let public = structure.reachable_cells(pos(building.door, 0), |p| {
                hotel.private_latch(seed, p).is_none()
            });
            let bath: BTreeSet<_> = floor
                .cells
                .iter()
                .filter(|c| hotel.space_at(seed, c.point, 0) == Some(HotelSpace::Bath { index: 0 }))
                .map(|c| c.point)
                .collect();
            assert_eq!(bath.len(), 16);
            assert!(
                bath.iter()
                    .all(|&p| old.space_at(seed, p, 0) == Some(HotelSpace::Hall))
            );
            for role in [PropRole::Shelf, PropRole::Counter] {
                let fixture = floor
                    .props
                    .iter()
                    .find(|f| bath.contains(&f.point) && f.role == role)
                    .expect("public fitting");
                let [west, east, north, south] = neighbors(fixture.point);
                let side = [north, east, south, west][usize::from(fixture.facing)];
                assert!(bath.contains(&side) && public.contains(&pos(side, 0)));
                assert!(!floor.props.iter().any(|p| p.point == side));
                assert!(floor.edge_between(fixture.point, side).is_none());
            }
        }
    }
}
