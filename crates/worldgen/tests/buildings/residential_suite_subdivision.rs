use std::collections::{BTreeMap, BTreeSet, VecDeque, btree_map::Entry};

use worldgen::{
    BuildingPlan, Point, PropRole, RoomKind,
    furnishing::domestic::{BedroomContactKind, BedroomZoneKind, ResidentialSubroomKind},
    regional::{RESIDENTIAL_SUITE_SUBDIVISION_REGION_GENERATOR_VERSION as VERSION, RegionalWorld},
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan, RoomConnectionKind, StoreyPosition},
    windows::compact_window_bay,
};

const CARDINALS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn plan(world: &RegionalWorld, id: Point) -> BuildingPlan {
    world
        .buildings_in_chunk(id.chunk())
        .into_iter()
        .find(|plan| plan.id == id)
        .unwrap()
}

fn neighbors(p: Point) -> impl Iterator<Item = Point> {
    CARDINALS
        .into_iter()
        .map(move |(dx, dy)| Point::new(p.x + dx, p.y + dy))
}

fn paths(
    floor: &FloorPlan,
    cells: &BTreeSet<Point>,
    solid: &BTreeSet<Point>,
    start: Point,
    active_door: impl Fn(Point) -> bool,
) -> BTreeMap<Point, usize> {
    let mut known = BTreeMap::from([(start, 0)]);
    let mut queue = VecDeque::from([start]);
    while let Some(p) = queue.pop_front() {
        let distance = known[&p];
        for next in neighbors(p) {
            if cells.contains(&next)
                && !solid.contains(&next)
                && floor.edge_between(p, next).is_none_or(|edge| {
                    matches!(edge.kind, FloorEdgeKind::Door { anchor } if active_door(anchor))
                })
                && let Entry::Vacant(entry) = known.entry(next)
            {
                entry.insert(distance + 1);
                queue.push_back(next);
            }
        }
    }
    known
}

#[test]
fn oversized_private_suites_gain_real_rooms_while_kept_contacts_remain_exact() {
    for (seed, id, level, anchor, state_key, source, room_area) in [
        (
            731,
            Point::new(87318, 116363),
            0,
            Point::new(87304, 116374),
            Point::new(87312, 116375),
            Point::new(87313, 116375),
            179,
        ),
        (
            20261117,
            Point::new(-41510, -66975),
            1,
            Point::new(-41523, -66994),
            Point::new(-41516, -66992),
            Point::new(-41516, -66991),
            222,
        ),
        (
            42,
            Point::new(62354, -269399),
            0,
            Point::new(62341, -269414),
            Point::new(62345, -269409),
            Point::new(62346, -269409),
            91,
        ),
    ] {
        let archive = RegionalWorld::with_version(seed, VERSION - 1).unwrap();
        let current = RegionalWorld::with_version(seed, VERSION).unwrap();
        let before = plan(&archive, id);
        let after = plan(&current, id);
        assert_eq!(before.door, after.door);
        assert_eq!(before.dwellings, after.dwellings);
        assert_eq!(before.tiles, after.tiles);
        assert_eq!(before.room_tiles, after.room_tiles);
        assert_eq!(before.props, after.props);
        let old_stack = before.resolved_storeys.as_deref().unwrap();
        let new_stack = after.resolved_storeys.as_deref().unwrap();
        assert_eq!(old_stack.stairs, new_stack.stairs);
        let old_floor = old_stack.floor(level).unwrap();
        let new_floor = new_stack.floor(level).unwrap();
        assert_eq!(old_floor.cells, new_floor.cells);
        assert_eq!(old_floor.props, new_floor.props);
        let get = |plan: &'_ BuildingPlan| {
            plan.domestic_rooms(level)
                .iter()
                .position(|room| room.anchor == anchor)
                .unwrap()
        };
        let before_room = &before.domestic_rooms(level)[get(&before)];
        let after_room = &after.domestic_rooms(level)[get(&after)];
        assert_eq!(before_room.fixtures, after_room.fixtures);
        let old_bedroom = before_room.bedroom.as_ref().unwrap();
        let bedroom = after_room.bedroom.as_ref().unwrap();
        assert!(old_bedroom.subdivision.is_none());
        assert_eq!(old_bedroom.area, room_area);
        assert_eq!(bedroom.area, room_area);
        assert_eq!(old_bedroom.size, bedroom.size);
        assert_eq!(old_bedroom.tier, bedroom.tier);
        assert_eq!(old_bedroom.layout, bedroom.layout);
        assert_eq!(old_bedroom.threshold, bedroom.threshold);
        assert_eq!(old_bedroom.storage, bedroom.storage);
        assert_eq!(old_bedroom.decorations, bedroom.decorations);
        let pad = |b: &worldgen::furnishing::domestic::DomesticBedroomPlan| {
            b.zones
                .iter()
                .find(|z| z.kind == BedroomZoneKind::Dressing)
                .into_iter()
                .flat_map(|z| z.cells.iter().copied())
                .collect::<BTreeSet<_>>()
        };
        assert_eq!(pad(old_bedroom), pad(bedroom));

        let subdivision = bedroom
            .subdivision
            .as_ref()
            .expect("oversized room is divided");
        assert!(subdivision.partitions.len() >= 10);
        assert_eq!(subdivision.doors.len() + 1, subdivision.rooms.len());
        let mut expected_edges = old_floor.edges.clone();
        expected_edges.extend(&subdivision.partitions);
        expected_edges.sort_unstable();
        assert_eq!(expected_edges, new_floor.edges);
        let topology = new_stack.room_topology();
        let at = |point| StoreyPosition { point, level };
        let old_region = old_floor.room_region(anchor, |_| true);
        let mut measured = BTreeSet::new();
        for room in &subdivision.rooms {
            let cells: BTreeSet<_> = room.cells.iter().copied().collect();
            assert!(measured.is_disjoint(&cells));
            measured.extend(&cells);
            let origin = room.cells[0];
            assert_eq!(new_floor.room_region(origin, |_| true), cells);
            let node = topology.node_at(at(origin)).unwrap();
            assert_eq!(topology.nodes()[node].cells, room.cells);
            assert!(
                cells
                    .iter()
                    .all(|&p| new_floor.cell(p) == Some(FloorCellKind::Room(RoomKind::Rest)))
            );
        }
        assert_eq!(measured, old_region);
        let sleep = subdivision
            .rooms
            .iter()
            .find(|p| p.kind == ResidentialSubroomKind::Sleeping)
            .unwrap();
        let dress = subdivision
            .rooms
            .iter()
            .find(|p| p.kind == ResidentialSubroomKind::Dressing)
            .unwrap();
        for contact in bedroom
            .contacts
            .iter()
            .filter(|c| c.kind == BedroomContactKind::Bed)
        {
            assert!(sleep.cells.contains(&contact.fixture) && sleep.cells.contains(&contact.stand));
        }
        assert!(bedroom.storage.iter().all(|bay| {
            dress.cells.contains(&bay.slot.point) && dress.cells.contains(&bay.stand)
        }));
        assert!(pad(bedroom).iter().all(|p| dress.cells.contains(p)));

        let door = subdivision.doors[0];
        assert_eq!(
            (door.from, door.to, door.anchor),
            (source, state_key, state_key)
        );
        assert!(old_floor.edge_between(door.from, door.to).is_none());
        let mut linked = [
            topology.node_at(at(door.from)).unwrap(),
            topology.node_at(at(door.to)).unwrap(),
        ];
        linked.sort_unstable();
        assert_ne!(linked[0], linked[1]);
        assert!(topology.connections().iter().any(|connection| {
            connection.nodes == linked && connection.kind == RoomConnectionKind::Door
        }));
        let occupied: BTreeSet<_> = old_floor
            .props
            .iter()
            .map(|slot| slot.point)
            .chain(
                before_room
                    .fixtures
                    .iter()
                    .flat_map(|f| f.footprint.iter().copied()),
            )
            .collect();
        let inside = bedroom.threshold.inside;
        let closed = paths(new_floor, &old_region, &occupied, inside, |anchor| {
            anchor != state_key
        });
        assert!(closed.contains_key(&door.from));
        assert!(!closed.contains_key(&door.to));
        let old_paths = paths(old_floor, &old_region, &occupied, inside, |_| true);
        let new_paths = paths(new_floor, &old_region, &occupied, inside, |_| true);
        assert!(old_paths.keys().eq(new_paths.keys()));
        for (old_contact, new_contact) in old_bedroom.contacts.iter().zip(&bedroom.contacts) {
            let point = new_contact.stand;
            assert_eq!(old_contact.stand, point);
            assert_eq!(old_contact.fixture, new_contact.fixture);
            assert_eq!(old_contact.kind, new_contact.kind);
            assert_eq!(old_paths[&point], new_paths[&point]);
            assert_eq!(old_contact.route.len(), new_contact.route.len());
            assert!(new_contact.route.windows(2).all(|edge| {
                neighbors(edge[0]).any(|p| p == edge[1])
                    && new_floor
                        .edge_between(edge[0], edge[1])
                        .is_none_or(|edge| matches!(edge.kind, FloorEdgeKind::Door { .. }))
            }));
        }
        if seed == 42 {
            let flex = subdivision
                .rooms
                .iter()
                .find(|room| room.kind == ResidentialSubroomKind::Flex)
                .expect("ordinary site fits a separate daylight work and seating room");
            assert_eq!(flex.cells.len(), 32);
            let flex_door = subdivision.doors[1];
            assert_eq!(flex_door.from, Point::new(62351, -269410));
            assert_eq!(flex_door.to, Point::new(62351, -269411));
            assert_eq!(flex_door.anchor, flex_door.to);
            let isolated = paths(new_floor, &old_region, &occupied, inside, |anchor| {
                anchor != flex_door.anchor
            });
            assert!(isolated.contains_key(&flex_door.from));
            assert!(!isolated.contains_key(&flex_door.to));
            for role in [PropRole::Chair, PropRole::Table] {
                assert!(old_floor.props.iter().any(|fixture| {
                    let (dx, dy) = CARDINALS[usize::from(fixture.facing)];
                    let stand = Point::new(fixture.point.x + dx, fixture.point.y + dy);
                    fixture.role == role
                        && flex.cells.contains(&fixture.point)
                        && flex.cells.contains(&stand)
                        && new_paths.contains_key(&stand)
                        && new_floor.edge_between(fixture.point, stand).is_none()
                }));
            }
            assert!(flex.cells.iter().any(|&p| CARDINALS.iter().enumerate().any(
                |(side, &(dx, dy))| {
                    let wall = Point::new(p.x + dx, p.y + dy);
                    new_floor
                        .edge_between(p, wall)
                        .is_some_and(|e| e.kind == FloorEdgeKind::Window)
                        || new_floor.cell(wall) == Some(FloorCellKind::Wall)
                            && new_floor
                                .cell(Point::new(wall.x + dx, wall.y + dy))
                                .is_none()
                            && (after.domestic_window_side(seed, new_floor, wall) == Some((dx, dy))
                                || compact_window_bay(new_floor, wall, side).is_some())
                }
            )));
        }
        if seed == 731 {
            let small = Point::new(-102764, -210035);
            let old_small = plan(&archive, small);
            assert!(
                old_small
                    .domestic_rooms(0)
                    .iter()
                    .any(|r| r.bedroom.as_ref().is_some_and(|b| b.area == 9))
            );
            assert_eq!(old_small, plan(&current, small));
        }
    }
}
