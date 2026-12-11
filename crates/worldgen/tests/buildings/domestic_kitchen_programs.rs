use std::collections::{BTreeMap, BTreeSet, VecDeque, btree_map::Entry};

use worldgen::{
    BuildingPlan, Point, PropSlot, RoomKind,
    furnishing::{
        dressing::room_dressings,
        kitchen::{KitchenLayout, KitchenProgram, KitchenRun, KitchenZoneKind},
        stock_surface,
    },
    regional::{DOMESTIC_KITCHEN_PROGRAM_REGION_GENERATOR_VERSION as VERSION, RegionalWorld},
    storeys::{FloorCellKind as Cell, FloorEdgeKind as Edge, FloorPlan},
    windows::{compact_window_bay, upper_window_face},
};

fn step(p: Point, facing: u8) -> Point {
    let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(facing)];
    Point::new(p.x + dx, p.y + dy)
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

fn building(world: &RegionalWorld, id: Point) -> BuildingPlan {
    world
        .buildings_in_chunk(id.chunk())
        .into_iter()
        .find(|b| b.id == id)
        .unwrap_or_else(|| panic!("missing ordinary kitchen property at {id:?}"))
}

fn same_room_distances(
    floor: &FloorPlan,
    room: &BTreeSet<Point>,
    start: Point,
) -> BTreeMap<Point, usize> {
    let bodies: BTreeSet<_> = floor.props.iter().map(|slot| slot.point).collect();
    assert!(room.contains(&start) && !bodies.contains(&start));
    let mut queue = VecDeque::from([start]);
    let mut found = BTreeMap::from([(start, 0)]);
    while let Some(point) = queue.pop_front() {
        let length = found[&point];
        for next in (0..4).map(|side| step(point, side)) {
            if room.contains(&next)
                && !bodies.contains(&next)
                && floor
                    .edge_between(point, next)
                    .is_none_or(|edge| matches!(edge.kind, Edge::Door { .. }))
                && let Entry::Vacant(entry) = found.entry(next)
            {
                entry.insert(length + 1);
                queue.push_back(next);
            }
        }
    }
    found
}

fn verify_room(
    seed: u64,
    building: &BuildingPlan,
    before: &FloorPlan,
    after: &FloorPlan,
    old: &KitchenRun,
    run: &KitchenRun,
    program: &KitchenProgram,
) {
    assert_eq!(
        (old.kind, old.corner, old.room),
        (run.kind, run.corner, run.room)
    );
    assert!(old.program.is_none());
    assert_eq!(
        run.modules.strip_prefix(old.modules.as_slice()),
        Some(program.extra.as_slice())
    );
    let cells = after.room_region(run.room, |_| true);
    assert_eq!(cells.len(), program.area);
    let zoned: Vec<_> = program
        .zones
        .iter()
        .flat_map(|z| z.cells.iter().copied())
        .collect();
    assert_eq!(zoned.len(), program.area);
    assert_eq!(zoned.into_iter().collect::<BTreeSet<_>>(), cells);
    assert!(
        program
            .zones
            .iter()
            .any(|z| z.kind == KitchenZoneKind::Entry && z.cells == [program.threshold])
    );
    if program.threshold != program.threshold_from {
        assert_eq!(distance(program.threshold, program.threshold_from), 1);
        assert!(!cells.contains(&program.threshold_from));
        assert!(
            after
                .cell(program.threshold_from)
                .is_some_and(Cell::walkable)
        );
        assert!(
            after
                .edge_between(program.threshold, program.threshold_from)
                .is_none_or(|edge| matches!(edge.kind, Edge::Door { .. }))
        );
    }
    let old_reach = same_room_distances(before, &cells, program.threshold);
    let new_reach = same_room_distances(after, &cells, program.threshold);
    let footprint: BTreeSet<_> = program.extra.iter().map(|m| m.point).collect();
    assert_eq!(new_reach.len(), program.clear_area);
    assert_eq!(
        new_reach.keys().copied().collect::<BTreeSet<_>>(),
        old_reach
            .keys()
            .filter(|p| !footprint.contains(p))
            .copied()
            .collect()
    );

    for module in &run.modules {
        assert!(
            program
                .contacts
                .iter()
                .any(|contact| contact.module == *module)
        );
    }
    for contact in &program.contacts {
        let m = contact.module;
        assert_eq!(after.cell(m.point), Some(Cell::Room(RoomKind::Kitchen)));
        assert!(after.props.contains(&PropSlot {
            point: m.point,
            role: m.role,
            facing: m.facing
        }));
        assert_eq!(step(m.point, m.facing), m.approach);
        assert!(after.edge_between(m.point, m.approach).is_none());
        assert_eq!(contact.route.first(), Some(&program.threshold));
        assert_eq!(contact.route.last(), Some(&m.approach));
        assert_eq!(contact.route.len() - 1, new_reach[&m.approach]);
        assert!(contact.route.iter().all(|p| new_reach.contains_key(p)));
        assert!(contact.route.windows(2).all(|w| {
            distance(w[0], w[1]) == 1
                && after
                    .edge_between(w[0], w[1])
                    .is_none_or(|edge| matches!(edge.kind, Edge::Door { .. }))
        }));
        assert!(stock_surface(RoomKind::Kitchen, m.role).is_some());
        if !footprint.contains(&m.point) {
            assert_eq!(old_reach[&m.approach], new_reach[&m.approach]);
        } else {
            assert!(!m.reused);
            assert!(old_reach.contains_key(&m.point));
            assert!(
                before
                    .props
                    .iter()
                    .all(|slot| m.point != step(slot.point, slot.facing))
            );
        }
    }
    match program.layout {
        KitchenLayout::Galley => {
            assert!(program.join.is_none());
            assert!(!program.extra.is_empty());
            assert!(
                program
                    .zones
                    .iter()
                    .any(|z| z.kind == KitchenZoneKind::Utility)
            );
            for addition in &program.extra {
                assert!(old.modules.iter().any(|m| {
                    let distance = distance(m.point, addition.point);
                    distance >= 3
                        && (m.facing + 2) % 4 == addition.facing
                        && (0..distance).fold(m.point, |p, _| step(p, m.facing)) == addition.point
                }));
            }
        }
        KitchenLayout::Peninsula => {
            let join = program.join.unwrap();
            assert!(before.props.iter().any(|slot| slot.point == join));
            assert!(matches!(program.extra.len(), 1..=2));
            assert_eq!(distance(join, program.extra[0].point), 1);
            assert!(
                program
                    .extra
                    .windows(2)
                    .all(|m| distance(m[0].point, m[1].point) == 1)
            );
            assert!(program.extra.iter().all(|m| {
                let passing = step(m.approach, m.facing);
                new_reach.contains_key(&passing)
                    && after.edge_between(passing, m.approach).is_none()
            }));
        }
        _ => assert!(program.extra.is_empty() && program.join.is_none()),
    }
    for accent in &program.accents {
        let outward = (accent.facing + 2) % 4;
        assert!(cells.contains(&accent.inside));
        assert_eq!(accent.wall, step(accent.inside, outward));
        assert!(match after.edge_between(accent.inside, accent.wall) {
            Some(edge) => edge.kind == Edge::Wall,
            None => after.cell(accent.wall) == Some(Cell::Wall),
        });
        let normal = (
            accent.wall.x - accent.inside.x,
            accent.wall.y - accent.inside.y,
        );
        if let Some(window) = upper_window_face(building, after.level, accent.inside, normal) {
            assert!(window.is_none());
        } else if after.cell(step(accent.wall, outward)).is_none() {
            assert_ne!(
                building.domestic_window_side(seed, after, accent.wall),
                Some(normal)
            );
            assert!(compact_window_bay(after, accent.wall, usize::from(outward)).is_none());
        }
    }
}

#[test]
fn generated_kitchens_keep_old_contacts_and_fit_a_measured_extension() {
    let mut sizes = BTreeSet::new();
    let mut layouts = BTreeSet::new();
    let mut tiers = BTreeSet::new();
    let mut accents = BTreeSet::new();
    let mut upper_extension = false;
    for (seed, sites) in [
        (
            42,
            &[
                (63114, -212303),
                (63138, -212120),
                (63124, -212050),
                (34582, 60311),
                (-110693, -26242),
            ][..],
        ),
        (731, &[(53743, -206245), (-115990, 291517)][..]),
    ] {
        let current = RegionalWorld::with_version(seed, VERSION).unwrap();
        let archive = RegionalWorld::with_version(seed, VERSION - 1).unwrap();
        for &(x, y) in sites {
            let id = Point::new(x, y);
            let before = building(&archive, id);
            let after = building(&current, id);
            let old_floors = before.resolved_storeys.as_deref().unwrap();
            let new_floors = after.resolved_storeys.as_deref().unwrap();
            assert_eq!(new_floors.stairs, old_floors.stairs);
            assert_eq!(after.dwellings, before.dwellings);
            assert_eq!(new_floors.domestic_rooms, old_floors.domestic_rooms);

            for floor in &new_floors.floors {
                let old_floor = old_floors.floor(floor.level).unwrap();
                assert_eq!(floor.cells, old_floor.cells);
                assert_eq!(floor.edges, old_floor.edges);
                let runs = after.kitchen_runs(floor.level);
                let old_runs = before.kitchen_runs(floor.level);
                assert_eq!(runs.len(), old_runs.len());
                let mut new_slots = Vec::new();
                for (run, old) in runs.iter().zip(old_runs) {
                    let Some(program) = &run.program else {
                        assert_eq!(run, old);
                        continue;
                    };
                    verify_room(seed, &after, old_floor, floor, old, run, program);
                    sizes.insert(program.size);
                    layouts.insert(program.layout);
                    tiers.insert(program.tier);
                    accents.extend(program.accents.iter().map(|decor| decor.kind));
                    upper_extension |= floor.level > 0 && program.extra.len() == 2;
                    new_slots.extend(program.extra.iter().map(|m| PropSlot {
                        point: m.point,
                        role: m.role,
                        facing: m.facing,
                    }));
                }
                assert_eq!(
                    floor.props.strip_prefix(old_floor.props.as_slice()),
                    Some(new_slots.as_slice())
                );
                if floor.level == 0 {
                    assert_eq!(
                        after.props.strip_prefix(before.props.as_slice()),
                        Some(new_slots.as_slice())
                    );
                }
                assert_eq!(
                    room_dressings(seed, VERSION - 1, &before, old_floor),
                    room_dressings(seed, VERSION, &after, floor)
                );
            }
        }
    }
    assert_eq!(sizes.len(), 3);
    assert_eq!(tiers.len(), 3);
    assert!(layouts.contains(&KitchenLayout::Single));
    assert!(layouts.contains(&KitchenLayout::Straight));
    assert!(layouts.contains(&KitchenLayout::Return));
    assert!(layouts.contains(&KitchenLayout::Galley));
    assert!(layouts.contains(&KitchenLayout::Peninsula));
    assert_eq!(accents.len(), 3);
    assert!(upper_extension);
}
