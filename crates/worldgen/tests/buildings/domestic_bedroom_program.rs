use std::collections::{BTreeMap, BTreeSet, VecDeque, btree_map::Entry};

use worldgen::{
    BuildingPlan, Point, PropRole, RoomKind,
    furnishing::{
        domestic::{
            BedroomContactKind, BedroomDecorMount, BedroomLayout, BedroomZoneKind,
            DomesticBedroomPlan, DomesticRoom,
        },
        dressing::room_dressings,
        stock_surface, wall_groups,
    },
    regional::{DOMESTIC_BEDROOM_PROGRAM_REGION_GENERATOR_VERSION as VERSION, RegionalWorld},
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

fn open(floor: &FloorPlan, a: Point, b: Point) -> bool {
    floor
        .edge_between(a, b)
        .is_none_or(|edge| matches!(edge.kind, Edge::Door { .. }))
}

fn blockers(plan: &BuildingPlan, floor: &FloorPlan) -> BTreeSet<Point> {
    floor
        .props
        .iter()
        .map(|s| s.point)
        .chain(plan.domestic_rooms(floor.level).iter().flat_map(|room| {
            room.fixtures
                .iter()
                .flat_map(|f| f.footprint.iter().copied())
        }))
        .collect()
}

fn paths(floor: &FloorPlan, start: Point, free: &BTreeSet<Point>) -> BTreeMap<Point, usize> {
    let mut known = BTreeMap::from([(start, 0)]);
    let mut queue = VecDeque::from([start]);
    while let Some(point) = queue.pop_front() {
        let length = known[&point];
        for next in (0..4).map(|facing| step(point, facing)) {
            if free.contains(&next)
                && open(floor, point, next)
                && let Entry::Vacant(node) = known.entry(next)
            {
                node.insert(length + 1);
                queue.push_back(next);
            }
        }
    }
    known
}

fn verify(
    world: &RegionalWorld,
    old_plan: &BuildingPlan,
    plan: &BuildingPlan,
    before: &FloorPlan,
    after: &FloorPlan,
    room: &DomesticRoom,
    program: &DomesticBedroomPlan,
) {
    let cells = after.room_region(room.anchor, |_| true);
    let old_solids = blockers(old_plan, before);
    let new_solids = blockers(plan, after);
    let old_free: BTreeSet<_> = cells.difference(&old_solids).copied().collect();
    let new_free: BTreeSet<_> = cells.difference(&new_solids).copied().collect();
    let added: BTreeSet<_> = program
        .storage
        .iter()
        .filter(|bay| !bay.reused)
        .map(|bay| bay.slot.point)
        .collect();
    let start = program.threshold.inside;
    assert!(old_free.contains(&start) && new_free.contains(&start));
    if start != program.threshold.outside {
        assert_eq!(distance(start, program.threshold.outside), 1);
        assert!(open(after, start, program.threshold.outside));
    }
    let entries: BTreeSet<_> = old_free
        .iter()
        .copied()
        .filter(|&p| {
            (0..4).map(|side| step(p, side)).any(|q| {
                !cells.contains(&q)
                    && before.cell(q).is_some_and(Cell::walkable)
                    && !old_solids.contains(&q)
                    && open(before, p, q)
            })
        })
        .chain([start])
        .collect();
    let preserved: BTreeSet<_> = room
        .fixtures
        .iter()
        .flat_map(|fixture| &fixture.working)
        .copied()
        .chain(before.props.iter().filter_map(|slot| {
            let stand = step(slot.point, slot.facing);
            (cells.contains(&slot.point)
                && old_free.contains(&stand)
                && before.edge_between(slot.point, stand).is_none())
            .then_some(stand)
        }))
        .chain(entries.iter().copied())
        .collect();
    for &entry in &entries {
        let old_reached = paths(before, entry, &old_free);
        let new_reached = paths(after, entry, &new_free);
        assert_eq!(
            new_reached.keys().copied().collect::<BTreeSet<_>>(),
            old_reached
                .keys()
                .filter(|p| !added.contains(p))
                .copied()
                .collect()
        );
        for target in &preserved {
            assert_eq!(old_reached.get(target), new_reached.get(target));
        }
        if entry == start {
            assert_eq!(program.clear_area, new_reached.len());
            for contact in &program.contacts {
                assert_eq!(contact.route.first(), Some(&start));
                assert_eq!(contact.route.last(), Some(&contact.stand));
                assert_eq!(contact.route.len() - 1, new_reached[&contact.stand]);
                assert_eq!(distance(contact.stand, contact.fixture), 1);
                assert!(
                    contact
                        .route
                        .windows(2)
                        .all(|w| distance(w[0], w[1]) == 1 && open(after, w[0], w[1]))
                );
                assert!(contact.route.iter().all(|p| new_free.contains(p)));
            }
        }
    }
    assert_eq!(program.area, cells.len());
    let zoned: Vec<_> = program
        .zones
        .iter()
        .flat_map(|z| &z.cells)
        .copied()
        .collect();
    assert_eq!(zoned.len(), cells.len());
    assert_eq!(zoned.into_iter().collect::<BTreeSet<_>>(), cells);
    assert!(
        program
            .contacts
            .iter()
            .any(|c| c.kind == BedroomContactKind::Bed)
    );
    for bay in &program.storage {
        let slot = bay.slot;
        assert_eq!(slot.role, PropRole::Shelf);
        assert!(stock_surface(RoomKind::Rest, slot.role).is_some());
        assert_eq!(bay.stand, step(slot.point, slot.facing));
        assert!(after.props.contains(&slot));
        assert_eq!(before.props.contains(&slot), bay.reused);
        assert!(plan.domestic_blocks_at(after.level, slot.point));
        assert!(after.edge_between(slot.point, bay.stand).is_none());
        if after.level == 0 {
            assert!(plan.props.contains(&slot));
            assert!(world.ground_detail_blocks_at(slot.point));
        }
        assert!(program.contacts.iter().any(|contact| {
            contact.kind == BedroomContactKind::Storage
                && contact.fixture == slot.point
                && contact.stand == bay.stand
        }));
    }
    let pad = program
        .zones
        .iter()
        .find(|z| z.kind == BedroomZoneKind::Dressing);
    match program.layout {
        BedroomLayout::Bedside => assert!(program.storage.is_empty() && pad.is_none()),
        BedroomLayout::Wardrobe => assert!(program.storage.len() == 1 && pad.is_none()),
        BedroomLayout::Dressing => {
            let [a, b] = program.storage.as_slice() else {
                panic!("dressing needs two bays")
            };
            assert_eq!(a.slot.facing, b.slot.facing);
            assert_eq!(distance(a.slot.point, b.slot.point), 1);
            let pad = &pad.unwrap().cells;
            assert_eq!(pad.len(), 4);
            let expected = [
                a.stand,
                b.stand,
                step(a.stand, a.slot.facing),
                step(b.stand, b.slot.facing),
            ];
            assert!(
                expected
                    .iter()
                    .all(|p| pad.contains(p) && new_free.contains(p) && !preserved.contains(p))
            );
        }
    }
    for decoration in &program.decorations {
        match decoration.mount {
            BedroomDecorMount::Wall {
                inside,
                wall,
                facing,
                height_mm,
            } => {
                let outward = (facing + 2) % 4;
                assert_eq!(wall, step(inside, outward));
                assert!(matches!(height_mm, 1470 | 1550));
                assert!(match after.edge_between(inside, wall) {
                    Some(edge) => edge.kind == Edge::Wall,
                    None => after.cell(wall) == Some(Cell::Wall),
                });
                let direction = (wall.x - inside.x, wall.y - inside.y);
                if let Some(window) = upper_window_face(plan, after.level, inside, direction) {
                    assert!(window.is_none());
                } else if after.cell(step(wall, outward)).is_none() {
                    assert_ne!(
                        plan.domestic_window_side(world.seed(), after, wall),
                        Some(direction)
                    );
                    assert!(compact_window_bay(after, wall, usize::from(outward)).is_none());
                }
            }
            BedroomDecorMount::Surface {
                support,
                offset_mm,
                height_mm,
            } => {
                assert_eq!(support, program.storage[0].slot);
                assert_eq!(offset_mm, [-190, 95]);
                assert_eq!(height_mm, 2020);
            }
        }
    }
}

fn at(world: &RegionalWorld, id: Point) -> BuildingPlan {
    world
        .buildings_in_chunk(id.chunk())
        .into_iter()
        .find(|b| b.id == id)
        .unwrap()
}

fn has_new_storage(plan: &BuildingPlan) -> bool {
    plan.resolved_storeys.as_deref().is_some_and(|stack| {
        stack.floors.iter().any(|floor| {
            plan.domestic_rooms(floor.level).iter().any(|room| {
                room.bedroom
                    .as_ref()
                    .is_some_and(|program| program.storage.iter().any(|bay| !bay.reused))
            })
        })
    })
}

fn eagerly_fitted_witnesses(world: &RegionalWorld) -> [Point; 3] {
    let tract = world
        .settlement_tracts()
        .iter()
        .flat_map(|site| &site.parcels)
        .filter_map(|parcel| parcel.plan())
        .find(has_new_storage)
        .expect("seed has a stocked tract bedroom");
    let urban = world
        .urban_districts()
        .iter()
        .flat_map(|site| &site.parcels)
        .filter_map(|parcel| parcel.plan())
        .find(has_new_storage)
        .expect("seed has a stocked urban bedroom");
    let fringe = world
        .fringe_sites()
        .iter()
        .filter_map(|site| world.fringe_house_plan(site.id))
        .find(has_new_storage)
        .expect("seed has a stocked fringe bedroom");
    [tract.id, urban.id, fringe.id]
}

#[test]
fn wardrobes_preserve_movement_and_existing_private_bedrooms_across_versions() {
    let mut sizes = BTreeSet::new();
    let mut tiers = BTreeSet::new();
    let mut layouts = BTreeSet::new();
    let mut decor = BTreeSet::new();
    let mut same_layout_tiers = BTreeMap::<_, BTreeSet<_>>::new();
    let mut new_grade_shelf = false;
    let mut new_upper_shelf = false;
    for (seed, sites) in [
        (
            42,
            &[
                (63138, -212120),
                (63114, -212303),
                (63027, -212303),
                (63027, -212289),
                (-112600, 294557),
            ][..],
        ),
        (20261117, &[(118811, 87787)][..]),
    ] {
        let archive = RegionalWorld::with_version(seed, VERSION - 1).unwrap();
        let world = RegionalWorld::with_version(seed, VERSION).unwrap();
        let mut ids: Vec<_> = sites.iter().map(|&(x, y)| Point::new(x, y)).collect();
        if seed == 42 {
            let study = Point::new(63114, -212303);
            assert!(archive.highstreet_study(study).is_some());
            assert_eq!(
                archive.highstreet_study(study),
                world.highstreet_study(study)
            );
            ids.extend(eagerly_fitted_witnesses(&world));
        }
        for id in ids {
            let old = at(&archive, id);
            let plan = at(&world, id);
            let old_stack = old.resolved_storeys.as_deref().unwrap();
            let new_stack = plan.resolved_storeys.as_deref().unwrap();
            assert_eq!(old_stack.stairs, new_stack.stairs);
            assert!(old.dwellings == plan.dwellings, "dwelling fit at {id:?}");
            for floor in &new_stack.floors {
                let old_floor = old_stack.floor(floor.level).unwrap();
                assert_eq!(old_floor.cells, floor.cells);
                assert_eq!(old_floor.edges, floor.edges);
                let previous = old.domestic_rooms(floor.level);
                let current = plan.domestic_rooms(floor.level);
                assert_eq!(previous.len(), current.len());
                let mut added = Vec::new();
                for (old_room, room) in previous.iter().zip(current) {
                    assert!(old_room.bedroom.is_none());
                    assert_eq!(old_room.anchor, room.anchor);
                    assert_eq!(old_room.variant, room.variant);
                    assert_eq!(old_room.fixtures, room.fixtures);
                    assert_eq!(old_room.bath, room.bath);
                    let Some(program) = &room.bedroom else {
                        continue;
                    };
                    verify(&world, &old, &plan, old_floor, floor, room, program);
                    sizes.insert(program.size);
                    tiers.insert(program.tier);
                    layouts.insert(program.layout);
                    same_layout_tiers
                        .entry((id, room.anchor, program.layout, program.area))
                        .or_default()
                        .insert(program.tier);
                    decor.extend(program.decorations.iter().map(|d| d.kind));
                    let extras = program
                        .storage
                        .iter()
                        .filter(|bay| !bay.reused)
                        .map(|bay| bay.slot);
                    if extras.clone().next().is_some() {
                        new_grade_shelf |= floor.level == 0;
                        new_upper_shelf |= floor.level > 0;
                    }
                    added.extend(extras);
                }
                assert_eq!(
                    floor.props.strip_prefix(old_floor.props.as_slice()),
                    Some(added.as_slice())
                );
                if floor.level == 0 {
                    assert_eq!(
                        plan.props.strip_prefix(old.props.as_slice()),
                        Some(added.as_slice())
                    );
                }
                assert_eq!(
                    room_dressings(seed, VERSION - 1, &old, old_floor),
                    room_dressings(seed, VERSION, &plan, floor)
                );
                assert_eq!(
                    wall_groups::fit(VERSION - 1, seed, &old, old_floor, None),
                    wall_groups::fit(VERSION, seed, &plan, floor, None)
                );
            }
        }
    }
    assert_eq!(layouts.len(), 3);
    assert_eq!(sizes.len(), 3);
    assert_eq!(tiers.len(), 3);
    assert_eq!(decor.len(), 4);
    assert!(same_layout_tiers.values().any(|tiers| tiers.len() == 3));
    assert!(new_grade_shelf && new_upper_shelf);
}
