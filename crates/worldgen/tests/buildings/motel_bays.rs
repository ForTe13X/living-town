use std::collections::{BTreeMap, BTreeSet, VecDeque};
use worldgen::{
    BuildingKind, Point, PropRole,
    motel::{MotelPaving, MotelSite, MotelSpace},
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan, StoreyPosition},
};

const DIRECTIONS: [Point; 4] = [
    Point::new(0, -1),
    Point::new(1, 0),
    Point::new(0, 1),
    Point::new(-1, 0),
];

fn adjacent(point: Point, offset: Point) -> Point {
    Point::new(point.x + offset.x, point.y + offset.y)
}

/// Combine the same indoor floor and outdoor masks used by regional tile
/// projection. This includes walks around the unequal ends of the two rows.
fn walk(
    floor: &FloorPlan,
    supported: &BTreeSet<Point>,
    start: Point,
    doors_open: bool,
) -> BTreeSet<Point> {
    let mut reached = BTreeSet::from([start]);
    let mut pending = VecDeque::from([start]);
    while let Some(p) = pending.pop_front() {
        for dir in DIRECTIONS {
            let to = adjacent(p, dir);
            if !supported.contains(&to) || reached.contains(&to) {
                continue;
            }
            let traversable = match floor.edge_between(p, to).map(|e| e.kind) {
                Some(FloorEdgeKind::Door { .. }) => doors_open,
                None => true,
                _ => false,
            };
            if traversable {
                reached.insert(to);
                pending.push_back(to);
            }
        }
    }
    reached
}

#[test]
fn exterior_approaches_and_furnished_enclosures_hold_in_all_orientations() {
    let mut furniture = BTreeSet::new();
    let mut lock_patterns = BTreeSet::new();
    let mut suites = 0;
    let mut locked = 0;
    for seed in 0..512_u64 {
        let site = MotelSite {
            entrance: Point::new(10500 - 29 * seed as i32, -81000 + 37 * seed as i32),
            inward: DIRECTIONS[seed as usize % 4],
            front_bays: (1 + (seed * 13 + 11) % 16) as u8,
            rear_bays: (1 + (seed * 7 + 8) % 15) as u8,
            grade_bay_depth: 9,
        };
        let plan = site.plan(seed);
        assert_eq!(
            (plan.kind, plan.storeys, plan.door, plan.id),
            (BuildingKind::Motel, 1, site.entrance, site.entrance)
        );
        assert!(plan.dwellings.is_empty());
        let stack = plan.resolved_storeys.as_ref().unwrap();
        assert_eq!(stack.floors.len(), 1);
        assert!(stack.stairs.is_empty());
        let floor = &stack.floors[0];
        let roles: BTreeMap<_, _> = floor.props.iter().map(|p| (p.point, p.role)).collect();
        assert_eq!(roles.len(), floor.props.len());
        assert!(
            site.space_at(seed, plan.supply) == Some(MotelSpace::Storage)
                && !roles.contains_key(&plan.supply)
        );
        let (a, b) = site.bounds();
        let mut open = BTreeSet::new();
        let mut outside = BTreeSet::new();
        let mut spaces = BTreeMap::new();
        for x in a.x..b.x {
            for y in a.y..b.y {
                let p = Point::new(x, y);
                let room = site.space_at(seed, p);
                assert_eq!(site.paving_at(p).is_some(), room.is_none());
                assert_eq!(
                    floor.cell(p),
                    room.map(|r| FloorCellKind::Room(r.room_kind()))
                );
                if let Some(r) = room {
                    spaces.insert(p, r);
                } else {
                    outside.insert(p);
                }
                if !roles.contains_key(&p) {
                    open.insert(p);
                }
            }
        }
        assert_eq!(spaces.len(), plan.tiles.len());
        assert_eq!(
            spaces.len(),
            108 + 36 * usize::from(site.front_bays + site.rear_bays)
        );
        let approach = Point::new(
            site.entrance.x - site.inward.x,
            site.entrance.y - site.inward.y,
        );
        assert_eq!(site.paving_at(approach), Some(MotelPaving::Walkway));
        assert_eq!(walk(floor, &open, approach, false), outside);
        assert_eq!(walk(floor, &open, approach, true), open);
        for prop in &floor.props {
            let front = adjacent(prop.point, DIRECTIONS[prop.facing as usize]);
            assert!(open.contains(&front));
            assert_eq!(spaces.get(&prop.point), spaces.get(&front));
            assert!(floor.edge_between(prop.point, front).is_none());
        }
        let guests = site.guest_rooms(seed);
        assert_eq!(guests.len(), usize::from(site.front_bays + site.rear_bays));
        for pair in guests.windows(2).filter(|pair| pair[0].row == pair[1].row) {
            let (a, b) = (pair[0].entrance, pair[1].entrance);
            assert_eq!(
                (a.x.abs_diff(b.x), a.y.abs_diff(b.y)),
                (
                    4 * site.inward.y.unsigned_abs(),
                    4 * site.inward.x.unsigned_abs()
                )
            );
        }
        let mut private = BTreeSet::new();
        for g in guests {
            suites += 1;
            furniture.insert((g.occupied_dressing, g.furnishing));
            let mut flags = Vec::new();
            for (inside, outer) in [(g.entrance, g.outside), (g.bath_door, g.bath_approach)] {
                assert!(private.insert(inside));
                assert_eq!(
                    floor.edge_between(inside, outer).map(|e| e.kind),
                    Some(FloorEdgeKind::Door { anchor: inside })
                );
                assert_eq!(site.private_side_for_lock(seed, inside), Some(inside));
                let state = site.initially_locked(seed, inside);
                flags.push(state);
                locked += usize::from(state);
            }
            lock_patterns.insert(flags);
            assert!(outside.contains(&g.outside));
            let guest = MotelSpace::Guest {
                row: g.row,
                index: g.index,
            };
            let bath = MotelSpace::Bath {
                row: g.row,
                index: g.index,
            };
            let rooms: Vec<_> = spaces
                .iter()
                .filter(|(_, r)| **r == guest || **r == bath)
                .collect();
            assert_eq!(rooms.iter().filter(|(_, r)| **r == guest).count(), 28);
            assert_eq!(rooms.iter().filter(|(_, r)| **r == bath).count(), 8);
            assert!(
                rooms
                    .iter()
                    .any(|(p, r)| **r == guest && roles.get(*p) == Some(&PropRole::Cot))
            );
            assert!(
                rooms
                    .iter()
                    .any(|(p, r)| **r == bath && roles.get(*p) == Some(&PropRole::Counter))
            );
            let start = StoreyPosition {
                point: g.entrance,
                level: 0,
            };
            for bath_open in [false, true] {
                let reached = stack.reachable_cells(start, |p| bath_open && p.point == g.bath_door);
                let expected: BTreeSet<_> = rooms
                    .iter()
                    .filter(|(p, r)| open.contains(*p) && (bath_open || **r == guest))
                    .map(|(p, _)| StoreyPosition {
                        point: **p,
                        level: 0,
                    })
                    .collect();
                assert_eq!(reached, expected);
            }
        }
        let doors: Vec<_> = floor
            .edges
            .iter()
            .filter_map(|e| match e.kind {
                FloorEdgeKind::Door { anchor } => Some(anchor),
                _ => None,
            })
            .collect();
        assert_eq!(doors.len(), private.len() + 6);
        for anchor in doors {
            if !private.contains(&anchor) {
                assert!(site.private_side_for_lock(seed, anchor).is_none());
                assert!(!site.initially_locked(seed, anchor));
            }
        }
    }
    assert_eq!(furniture.len(), 10);
    assert_eq!(lock_patterns.len(), 4);
    assert!((0.48..=0.52).contains(&(locked as f64 / (2 * suites) as f64)));
    println!(
        "512 addressed motels, {suites} guest bays, {locked} initially locked of {} private thresholds",
        2 * suites
    );
}

#[test]
fn rebuilding_the_same_address_keeps_private_anchors_and_floor_payload() {
    let site = MotelSite {
        entrance: Point::new(295, -920),
        inward: Point::new(-1, 0),
        front_bays: 12,
        rear_bays: 9,
        grade_bay_depth: 9,
    };
    let original = site.plan(78);
    let guests = site.guest_rooms(78);
    let other = MotelSite {
        entrance: Point::new(-48632, 87103),
        ..site
    };
    let _ = other.plan(78);
    assert_eq!(site.guest_rooms(78), guests);
    assert_eq!(site.plan(78), original);
    let (a, b) = site.bounds();
    assert_eq!((b.x - a.x, b.y - a.y), (24, 58));
    for g in guests {
        let state = site.initially_locked(78, g.entrance);
        assert_eq!(site.private_side_for_lock(78, g.entrance), Some(g.entrance));
        assert_eq!(site.initially_locked(78, g.entrance), state);
    }
}

#[test]
fn lodging_dressing_varies_within_a_fixed_partition() {
    let site = MotelSite {
        entrance: Point::new(-1130, 21541),
        inward: Point::new(0, -1),
        front_bays: 12,
        rear_bays: 9,
        grade_bay_depth: 9,
    };
    let mut finishes = BTreeMap::<_, BTreeSet<_>>::new();
    for seed in 0..64 {
        let plan = site.plan(seed);
        let floor = &plan.resolved_storeys.as_ref().unwrap().floors[0];
        let furnishing: Vec<_> = floor
            .props
            .iter()
            .map(|p| (p.point, p.role as u8, p.facing))
            .collect();
        finishes
            .entry(floor.canonical_cells(true))
            .or_default()
            .insert(furnishing);
    }
    assert!((2..=4).contains(&finishes.len()));
    assert!(finishes.values().all(|placements| placements.len() >= 4));
}
