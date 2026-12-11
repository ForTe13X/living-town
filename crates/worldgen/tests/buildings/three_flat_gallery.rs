use std::collections::BTreeSet;
use worldgen::{
    BuildingKind, BuildingPlan, Point, PropRole, RoomKind,
    regional::{
        FRINGE_ENVELOPE_REGION_GENERATOR_VERSION, GALLERY_LIVING_ENTRY_REGION_GENERATOR_VERSION,
        RegionalWorld, ShopAccess, THREE_FLAT_SHOP_REGION_GENERATOR_VERSION,
    },
    storeys::{FloorCellKind, FloorEdgeKind},
};

fn neighbors(p: Point) -> [Point; 4] {
    [
        Point::new(p.x, p.y - 1),
        Point::new(p.x + 1, p.y),
        Point::new(p.x, p.y + 1),
        Point::new(p.x - 1, p.y),
    ]
}

fn shop(world: &RegionalWorld, sale: Point) -> BuildingPlan {
    world
        .buildings_in_chunk(sale.chunk())
        .into_iter()
        .find(|p| p.kind == BuildingKind::Shop && p.door == sale)
        .unwrap()
}

fn verify(plan: &BuildingPlan, access: &ShopAccess, living_entries: [bool; 3]) {
    let floors = plan.resolved_storeys.as_ref().unwrap();
    let [flight] = floors.stairs.as_slice() else {
        panic!("expected one public flight")
    };
    assert_eq!(flight.lower.point, access.resident_entrance);
    let upper = floors.floor(1).unwrap();
    let reached_upstairs = |shut: &BTreeSet<Point>| -> BTreeSet<Point> {
        floors
            .reachable_cells(flight.lower, |at| {
                if at.level == 0 {
                    at.point != plan.door && at.point != access.stockroom_door
                } else {
                    !shut.contains(&at.point)
                }
            })
            .into_iter()
            .filter(|at| at.level == 1)
            .map(|at| at.point)
            .collect()
    };
    let doors: Vec<_> = access.dwelling_doors().collect();
    assert_eq!(
        doors,
        plan.dwellings
            .iter()
            .map(|d| d.entrance)
            .collect::<Vec<_>>()
    );
    assert_eq!(doors.len(), 3);
    let props: BTreeSet<_> = upper.props.iter().map(|p| p.point).collect();
    assert_eq!(props.len(), upper.props.len());
    let free: BTreeSet<_> = upper
        .cells
        .iter()
        .filter(|c| c.kind.walkable() && !props.contains(&c.point))
        .map(|c| c.point)
        .collect();
    let deck: BTreeSet<_> = free
        .iter()
        .copied()
        .filter(|p| access.is_exterior_stair_cell(*p, 1))
        .collect();
    let hall: BTreeSet<_> = free
        .iter()
        .copied()
        .filter(|p| access.is_gallery_hall_cell(*p, 1))
        .collect();
    let mut public = deck.clone();
    public.extend(&hall);
    let gate = access.gallery_hall_door;
    if let Some(gate) = gate {
        assert_eq!(upper.cell(gate.point), Some(FloorCellKind::Door));
        assert_eq!(access.gallery_latch_side(gate), None);
        public.insert(gate.point);
        assert!(!hall.is_empty());
        assert!(upper.edges.len() >= 2);
        for window in &upper.edges {
            assert_eq!(window.kind, FloorEdgeKind::Window);
            let (inside, outside) = if hall.contains(&window.a) {
                (window.a, window.b)
            } else {
                (window.b, window.a)
            };
            assert!(hall.contains(&inside));
            assert_eq!(upper.cell(outside), None);
        }
    }
    let closed: BTreeSet<_> = doors.iter().map(|d| d.point).collect();
    let mut closed_public = closed.clone();
    closed_public.extend(gate.map(|g| g.point));
    assert_eq!(reached_upstairs(&closed_public), deck);
    assert_eq!(reached_upstairs(&closed), public);
    for (i, d) in plan.dwellings.iter().enumerate() {
        let inside = access.gallery_latch_side(d.entrance).unwrap();
        let entry_use = if living_entries[i] {
            RoomKind::Living
        } else {
            RoomKind::Kitchen
        };
        assert_eq!(upper.cell(inside), Some(FloorCellKind::Room(entry_use)));
        let outside = Point::new(
            d.entrance.point.x * 2 - inside.x,
            d.entrance.point.y * 2 - inside.y,
        );
        assert!(if gate.is_some() {
            hall.contains(&outside)
        } else {
            deck.contains(&outside)
        });
        let mut shut = closed.clone();
        shut.remove(&d.entrance.point);
        let reached = reached_upstairs(&shut);
        let mut expected = public.clone();
        expected.extend(d.cells.iter().copied().filter(|p| !props.contains(p)));
        assert_eq!(reached, expected, "flat {} {:?}", i, plan.id);

        for &p in &d.cells {
            assert!(
                plan.dwellings
                    .iter()
                    .enumerate()
                    .filter(|(n, _)| *n != i)
                    .all(|(_, other)| other.cells.binary_search(&p).is_err())
            );
            if p != d.entrance.point {
                for n in neighbors(p) {
                    assert!(
                        matches!(upper.cell(n), Some(FloorCellKind::Wall))
                            || d.cells.binary_search(&n).is_ok(),
                        "open side at {p:?} -> {n:?} in {:?} flat {i}",
                        plan.id
                    );
                }
            }
        }
        for (room, role) in [
            (RoomKind::Living, PropRole::Table),
            (RoomKind::Kitchen, PropRole::Counter),
            (RoomKind::Rest, PropRole::Cot),
            (RoomKind::Bath, PropRole::Counter),
        ] {
            assert!(
                upper.props.iter().any(|s| s.role == role
                    && d.cells.binary_search(&s.point).is_ok()
                    && upper.cell(s.point) == Some(FloorCellKind::Room(room))),
                "missing {room:?} {role:?} in {:?} flat {i}",
                plan.id
            );
        }
        for s in upper
            .props
            .iter()
            .filter(|s| d.cells.binary_search(&s.point).is_ok())
        {
            let aisle = neighbors(s.point)[usize::from(s.facing)];
            assert!(
                reached.contains(&aisle) && d.cells.binary_search(&aisle).is_ok(),
                "inaccessible working side {s:?}"
            );
        }
        for use_ in [RoomKind::Bath, RoomKind::Rest] {
            let mut remaining: BTreeSet<_> = d
                .cells
                .iter()
                .copied()
                .filter(|p| upper.cell(*p) == Some(FloorCellKind::Room(use_)))
                .collect();
            while let Some(p) = remaining.pop_first() {
                let room = upper.room_region(p, |q| d.cells.binary_search(&q).is_ok());
                let mut entrances = BTreeSet::new();
                for &q in &room {
                    remaining.remove(&q);
                    for n in neighbors(q) {
                        match upper.cell(n) {
                            Some(FloorCellKind::Room(_)) => assert!(room.contains(&n)),
                            Some(FloorCellKind::Door) => {
                                entrances.insert(n);
                            }
                            other => assert_eq!(other, Some(FloorCellKind::Wall)),
                        }
                    }
                }
                assert_eq!(entrances.len(), 1);
                let role = if use_ == RoomKind::Rest {
                    PropRole::Cot
                } else {
                    PropRole::Counter
                };
                assert_eq!(
                    upper
                        .props
                        .iter()
                        .filter(|s| room.contains(&s.point) && s.role == role)
                        .count(),
                    1
                );
            }
        }
    }
    assert_eq!(reached_upstairs(&BTreeSet::new()), free);
    assert!(upper.props.iter().all(|s| {
        plan.dwellings
            .iter()
            .any(|d| d.cells.binary_search(&s.point).is_ok())
    }));
}

#[test]
fn independent_three_flat_routes_preserve_the_archived_shop_and_flight() {
    for (seed, cases) in [
        (
            42,
            [
                (Point::new(45284, -39208), false),
                (Point::new(80105, -99107), true),
            ],
        ),
        (
            31122026,
            [
                (Point::new(-85892, -164025), false),
                (Point::new(20233, -110742), true),
            ],
        ),
    ] {
        let old =
            RegionalWorld::with_version(seed, FRINGE_ENVELOPE_REGION_GENERATOR_VERSION).unwrap();
        let new =
            RegionalWorld::with_version(seed, THREE_FLAT_SHOP_REGION_GENERATOR_VERSION).unwrap();
        for (sale, is_hall) in cases {
            let plan = shop(&new, sale);
            let prior = shop(&old, sale);
            let previous = old.shop_access_at(sale).unwrap();
            let access = new.shop_access_at(sale).unwrap();
            assert_eq!(access.gallery_hall_door.is_some(), is_hall);
            assert_eq!(
                access.gallery_hall_door.unwrap_or(access.dwelling_door),
                previous.dwelling_door
            );
            assert_eq!(access.second_dwelling_door, previous.second_dwelling_door);
            assert_eq!(access.resident_approach, previous.resident_approach);
            assert_eq!(plan.supply, prior.supply);
            let floors = plan.resolved_storeys.as_ref().unwrap();
            let old_floors = prior.resolved_storeys.as_ref().unwrap();
            assert_eq!(floors.floor(0), old_floors.floor(0));
            assert_eq!(floors.stairs, old_floors.stairs);
            assert_eq!(prior.dwellings.len(), 2);
            verify(&plan, &access, [is_hall; 3]);
        }
    }
}

#[test]
fn direct_gallery_living_entries_keep_three_independent_front_doors_and_furnished_rooms() {
    for (seed, sale, living_entries) in [
        (42, Point::new(45284, -39208), [false, false, true]),
        (31122026, Point::new(-52345, 100151), [true, false, true]),
    ] {
        let old =
            RegionalWorld::with_version(seed, THREE_FLAT_SHOP_REGION_GENERATOR_VERSION).unwrap();
        let new = RegionalWorld::with_version(seed, GALLERY_LIVING_ENTRY_REGION_GENERATOR_VERSION)
            .unwrap();
        let before = shop(&old, sale);
        let after = shop(&new, sale);
        let access = new.shop_access_at(sale).unwrap();
        assert!(access.gallery_hall_door.is_none());
        assert_eq!(access, old.shop_access_at(sale).unwrap());
        let a = before.resolved_storeys.as_ref().unwrap();
        let b = after.resolved_storeys.as_ref().unwrap();
        assert_eq!(a.floor(0), b.floor(0));
        assert_eq!(a.stairs, b.stairs);
        let old_upper = a.floor(1).unwrap();
        let new_upper = b.floor(1).unwrap();
        assert_eq!(old_upper.cells.len(), new_upper.cells.len());
        for (prior, current) in old_upper.cells.iter().zip(&new_upper.cells) {
            assert_eq!(prior.point, current.point);
            if !matches!(
                prior.kind,
                FloorCellKind::Room(RoomKind::Kitchen | RoomKind::Living)
            ) {
                assert_eq!(prior.kind, current.kind);
            }
        }
        verify(&before, &access, [false; 3]);
        verify(&after, &access, living_entries);
        if seed == 31122026 {
            let seat = new_upper
                .props
                .iter()
                .find(|p| {
                    p.role == PropRole::Chair
                        && after.dwellings[2].cells.binary_search(&p.point).is_ok()
                })
                .expect("perimeter seat in the held-out living room");
            assert_eq!(
                new_upper.cell(seat.point),
                Some(FloorCellKind::Room(RoomKind::Living))
            );
            let sides = neighbors(seat.point);
            assert_eq!(
                new_upper.cell(sides[usize::from((seat.facing + 2) % 4)]),
                Some(FloorCellKind::Wall)
            );
            assert_eq!(
                new_upper.cell(sides[usize::from(seat.facing)]),
                Some(FloorCellKind::Room(RoomKind::Living))
            );
        }
    }
}
