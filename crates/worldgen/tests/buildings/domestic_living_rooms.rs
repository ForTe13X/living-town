use std::collections::{BTreeMap, BTreeSet};

use worldgen::{
    BuildingKind, BuildingPlan, ChunkCoord, Point, PropRole, RoomKind,
    furnishing::{
        activity::{ActivityKind, ActivityRole, activity_groups},
        dressing::{DressingMount, room_dressings},
        houseplants::{PlantMount, houseplants},
        living::{LivingDecorKind, LivingDecorMount, LivingLayout, LivingRoomPlan, LivingZoneKind},
        seating::seating_groups,
    },
    regional::{DOMESTIC_LIVING_PROGRAM_REGION_GENERATOR_VERSION as VERSION, RegionalWorld},
    storeys::{FloorCellKind as Cell, FloorEdgeKind as Edge, FloorPlan},
    windows::{compact_window_bay, upper_window_face},
};

fn adjacent(a: Point, b: Point) -> bool {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y) == 1
}

fn step(p: Point, facing: u8) -> Point {
    let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(facing)];
    Point::new(p.x + dx, p.y + dy)
}

fn verify_room(seed: u64, b: &BuildingPlan, floor: &FloorPlan, room: &LivingRoomPlan) {
    let cells = floor.room_region(room.anchor, |_| true);
    assert_eq!(cells.len(), room.area);
    assert_eq!(
        floor.cell(room.threshold),
        Some(Cell::Room(RoomKind::Living))
    );
    assert!(b.dwellings.iter().any(|unit| {
        unit.entrance == room.entrance
            && (floor.level > unit.entrance.level
                || cells
                    .iter()
                    .all(|p| *p == unit.entrance.point || unit.cells.contains(p)))
    }));
    if room.threshold_from != room.threshold {
        assert!(!cells.contains(&room.threshold_from));
        assert!(adjacent(room.threshold_from, room.threshold));
        assert!(floor.cell(room.threshold_from).is_some_and(Cell::walkable));
        assert!(
            floor
                .edge_between(room.threshold_from, room.threshold)
                .is_none_or(|edge| matches!(edge.kind, Edge::Door { .. }))
        );
    }
    let mut occupied: BTreeSet<_> = floor.props.iter().map(|slot| slot.point).collect();
    occupied.extend(
        b.domestic_rooms(floor.level)
            .iter()
            .flat_map(|room| &room.fixtures)
            .flat_map(|fixture| fixture.footprint.iter().copied()),
    );
    let plants = houseplants(seed, VERSION, b, floor);
    occupied.extend(
        plants
            .iter()
            .filter(|p| p.mount == PlantMount::Floor)
            .map(|p| p.anchor),
    );
    assert!(room.clear_area <= cells.difference(&occupied).count());
    assert!(
        room.zones
            .iter()
            .filter(|zone| zone.kind == LivingZoneKind::Entry)
            .any(|zone| zone.cells == [room.threshold])
    );
    let zoned: Vec<_> = room
        .zones
        .iter()
        .flat_map(|zone| &zone.cells)
        .copied()
        .collect();
    assert_eq!(zoned.len(), room.area);
    assert_eq!(zoned.into_iter().collect::<BTreeSet<_>>(), cells);

    for c in &room.contacts {
        assert!(floor.props.contains(&c.fixture));
        assert!(cells.contains(&c.fixture.point));
        assert!(adjacent(c.fixture.point, c.stand));
        assert!(floor.edge_between(c.fixture.point, c.stand).is_none());
        assert_eq!(c.route.first(), Some(&room.threshold));
        assert_eq!(c.route.last(), Some(&c.stand));
        assert!(
            c.route
                .iter()
                .all(|p| cells.contains(p) && !occupied.contains(p))
        );
        assert!(c.route.windows(2).all(|w| {
            adjacent(w[0], w[1])
                && floor
                    .edge_between(w[0], w[1])
                    .is_none_or(|edge| matches!(edge.kind, Edge::Door { .. }))
        }));
        if c.fixture.role == PropRole::Shelf {
            assert_eq!(step(c.fixture.point, c.fixture.facing), c.stand);
        }
    }
    if room.layout == LivingLayout::Dining {
        assert!(
            activity_groups(b, floor.level).any(|g| g.kind == ActivityKind::Dining
                && g.entrance == room.entrance
                && cells.contains(&g.anchor)
                && g.fixtures.iter().any(|fixture| {
                    fixture.role == ActivityRole::DiningChair
                        && room.contacts.iter().any(|c| {
                            c.fixture.point == fixture.point && c.stand == fixture.approach
                        })
                }))
        );
    }
    let old_marks = room_dressings(seed, VERSION - 1, b, floor);
    let groups = seating_groups(seed, VERSION - 1, b, floor);
    for decor in &room.decorations {
        match decor.mount {
            LivingDecorMount::Wall {
                inside,
                wall,
                facing,
                height_mm,
            } => {
                let outward = (facing + 2) % 4;
                assert!(cells.contains(&inside));
                assert_eq!(wall, step(inside, outward));
                assert_eq!(
                    height_mm,
                    if decor.kind == LivingDecorKind::Ledge {
                        1450
                    } else {
                        1570
                    }
                );
                assert!(match floor.edge_between(inside, wall) {
                    Some(edge) => edge.kind == Edge::Wall,
                    None => floor.cell(wall) == Some(Cell::Wall),
                });
                let direction = (wall.x - inside.x, wall.y - inside.y);
                if let Some(window) = upper_window_face(b, floor.level, inside, direction) {
                    assert!(window.is_none());
                } else if floor.cell(wall) == Some(Cell::Wall)
                    && floor.cell(step(wall, outward)).is_none()
                {
                    assert_ne!(b.domestic_window_side(seed, floor, wall), Some(direction));
                    assert!(compact_window_bay(floor, wall, usize::from(outward)).is_none());
                }
                assert!(!old_marks.iter().any(|d| {
                    d.mount == DressingMount::Wall && d.anchor == inside && d.facing == outward
                }));
            }
            LivingDecorMount::Surface { support, offset_mm } => {
                assert!(
                    groups
                        .iter()
                        .any(|group| group.side_table == Some(support.point))
                );
                assert!(
                    groups
                        .iter()
                        .all(|group| group.coffee_table != Some(support))
                );
                assert!(room.contacts.iter().any(|c| c.fixture == support));
                assert_eq!(offset_mm, [-205, 120]);
                assert!(!plants.iter().any(|plant| plant.anchor == support.point));
                assert!(!old_marks.iter().any(|d| {
                    d.anchor == support.point && matches!(d.mount, DressingMount::Furniture { .. })
                }));
            }
        }
    }
}

#[test]
fn ordinary_living_rooms_preserve_contacts_and_support_distinct_programs() {
    let mut sizes = BTreeSet::new();
    let mut layouts = BTreeSet::new();
    let mut tiers = BTreeSet::new();
    let mut combos = BTreeSet::new();
    let mut by_area = BTreeMap::<_, BTreeSet<_>>::new();
    let mut houses = 0;
    let mut upstairs = 0;
    for (seed, witnesses) in [
        (
            42,
            &[
                (63138, -212120),
                (55821, -192356),
                (63027, -212303),
                (52015, -212955),
            ][..],
        ),
        (99173, &[(63473, -209052)][..]),
    ] {
        let current = RegionalWorld::with_version(seed, VERSION).unwrap();
        let archive = RegionalWorld::with_version(seed, VERSION - 1).unwrap();
        let mut sampled = BTreeMap::new();
        for &(x, y) in witnesses {
            let center = Point::new(x, y).chunk();
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for b in
                        current.buildings_in_chunk(ChunkCoord::new(center.x + dx, center.y + dy))
                    {
                        if matches!(
                            b.kind,
                            BuildingKind::House | BuildingKind::Shop | BuildingKind::Apartment
                        ) && !b.dwellings.is_empty()
                        {
                            sampled.insert(b.id, b);
                        }
                    }
                }
            }
        }
        let mut admitted = 0;
        for b in sampled.values() {
            let Some(storeys) = b.resolved_storeys.as_deref() else {
                continue;
            };
            for floor in &storeys.floors {
                let rooms = current.domestic_living(b, floor);
                if rooms.is_empty() {
                    continue;
                }
                let old = archive
                    .buildings_in_chunk(b.id.chunk())
                    .into_iter()
                    .find(|candidate| candidate.id == b.id)
                    .unwrap();
                let old_floor = old
                    .resolved_storeys
                    .as_deref()
                    .unwrap()
                    .floor(floor.level)
                    .unwrap();
                assert_eq!(*floor, *old_floor);
                assert_eq!(old.dwellings, b.dwellings);
                assert_eq!(old.props, b.props);
                assert!(archive.domestic_living(&old, old_floor).is_empty());
                assert_eq!(rooms, current.domestic_living(b, floor));
                for room in rooms {
                    admitted += 1;
                    houses += usize::from(b.kind == BuildingKind::House && floor.level == 0);
                    upstairs += usize::from(b.kind != BuildingKind::House && floor.level > 0);
                    sizes.insert(room.size);
                    layouts.insert(room.layout);
                    tiers.insert(room.tier);
                    by_area.entry(room.area).or_default().insert(room.tier);
                    combos.insert(room.decorations.iter().map(|d| d.kind).collect::<Vec<_>>());
                    verify_room(seed, b, floor, &room);
                }
            }
        }
        assert!(admitted > 0, "no rooms for seed {seed}");
    }
    assert!(houses > 0 && upstairs > 0);
    assert_eq!(sizes.len(), 3, "{sizes:?}");
    assert_eq!(tiers.len(), 3, "{tiers:?}");
    assert_eq!(layouts.len(), 4, "{layouts:?}");
    assert!(
        by_area.values().any(|tiers| tiers.len() == 3),
        "{by_area:?}"
    );
    assert!(combos.len() >= 3, "{combos:?}");
    assert!(
        combos
            .iter()
            .any(|combination| combination.contains(&LivingDecorKind::Bonsai))
    );
}
