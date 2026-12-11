use std::collections::{BTreeSet, VecDeque};
use worldgen::{
    BuildingPlan, Point, RoomKind,
    furnishing::{
        dressing::{DressingKind, room_dressings},
        houseplants::houseplants,
        seating::seating_groups,
        upper_home::{UpperProgram, upper_rooms},
    },
    regional::{RegionalWorld, UPPER_HOME_REGION_GENERATOR_VERSION as VERSION},
    storeys::{FloorCellKind as Cell, FloorEdgeKind as Edge, FloorPlan},
};

fn building(w: &RegionalWorld, door: Point) -> BuildingPlan {
    w.buildings_in_chunk(door.chunk())
        .into_iter()
        .find(|b| b.id == door)
        .unwrap()
}
fn side(p: Point, dir: u8) -> Point {
    let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(dir % 4)];
    Point::new(p.x + dx, p.y + dy)
}
fn reachable(f: &FloorPlan, origin: Point) -> BTreeSet<Point> {
    let occupied: BTreeSet<_> = f.props.iter().map(|s| s.point).collect();
    let mut reached = BTreeSet::from([origin]);
    let mut q = VecDeque::from([origin]);
    while let Some(p) = q.pop_front() {
        for i in 0..4 {
            let n = side(p, i);
            if f.cell(n).is_some_and(Cell::walkable)
                && !occupied.contains(&n)
                && f.edge_between(p, n)
                    .is_none_or(|e| matches!(e.kind, Edge::Door { .. }))
                && reached.insert(n)
            {
                q.push_back(n);
            }
        }
    }
    reached
}
#[test]
fn registered_rows_share_a_22_square_landing_program_but_keep_separate_private_thresholds_and_stock()
 {
    let mut paired = 0;
    let mut empty = 0;
    for (seed, door) in [
        (42, Point::new(52008, -213124)),
        (99173, Point::new(63259, -209051)),
    ] {
        let w = RegionalWorld::with_version(seed, VERSION).unwrap();
        let previous = RegionalWorld::with_version(seed, VERSION - 1).unwrap();
        let row = w.attached_homes_at(door).unwrap();
        assert_eq!(Some(row.clone()), previous.attached_homes_at(door));
        let mut signed = BTreeSet::new();
        for bay in &row.bays {
            let b = building(&w, bay.door);
            let old = building(&previous, b.id);
            let s = b.resolved_storeys.as_ref().unwrap();
            let old_s = old.resolved_storeys.as_ref().unwrap();
            assert_eq!(s.floor(0), old_s.floor(0));
            assert_eq!(s.stairs, old_s.stairs);
            let f = s.floor(1).unwrap();
            let rooms = upper_rooms(seed, VERSION, &b, f);
            assert!(upper_rooms(seed, VERSION - 1, &old, old_s.floor(1).unwrap()).is_empty());
            assert_eq!(rooms.len(), 1);
            let r = &rooms[0];
            assert_eq!(r.program, UpperProgram::StairLanding);
            assert_eq!(r.cells.len(), 22);
            assert_eq!(r.entrance.point, bay.door);
            assert_eq!(r.entrance.level, 0);
            assert_eq!(
                r.landing,
                s.stairs.iter().find(|s| s.upper.level == 1).unwrap().upper
            );
            let scope = f.room_region(r.landing.point, |_| true);
            assert_eq!(scope.iter().copied().collect::<Vec<_>>(), r.cells);
            assert!(f.props.iter().all(|p| !scope.contains(&p.point)));
            let from_top = reachable(f, r.landing.point);
            assert!(scope.is_subset(&from_top));
            // Bedroom, bathroom and storage working sides still connect to the private stair.
            let old_f = old_s.floor(1).unwrap();
            let historic_reach = reachable(old_f, r.landing.point);
            for p in &f.props {
                if old_f.props.contains(p)
                    && !(0..4).any(|d| {
                        let q = side(p.point, d);
                        historic_reach.contains(&q) && old_f.edge_between(p.point, q).is_none()
                    })
                {
                    continue;
                }
                assert!(
                    (0..4).any(|d| {
                        let q = side(p.point, d);
                        from_top.contains(&q) && f.edge_between(p.point, q).is_none()
                    }),
                    "{seed} {:?} {p:?}",
                    b.id
                );
            }
            for e in &f.edges {
                assert_eq!(
                    w.compact_edge_between(e.a, e.b, 1).map(|x| x.kind),
                    Some(e.kind),
                    "edge lookup must match the registered partition"
                );
            }
            assert!(
                houseplants(seed, VERSION, &b, f)
                    .iter()
                    .all(|p| !scope.contains(&p.anchor))
            );
            assert!(
                room_dressings(seed, VERSION, &b, f)
                    .iter()
                    .all(|p| !scope.contains(&p.anchor))
            );
            assert!(seating_groups(seed, VERSION, &b, f).is_empty());
            match r.shelves.as_slice() {
                [] => empty += 1,
                [left, right] => {
                    paired += 1;
                    assert_eq!(left.facing, right.facing);
                    assert_eq!(right.anchor, side(left.anchor, left.facing + 1));
                    for s in [left, right] {
                        assert!(signed.insert(s.anchor));
                        assert_eq!(s.wall, side(s.anchor, s.facing + 2));
                        assert_eq!(s.approach, side(s.anchor, s.facing));
                        assert!(from_top.contains(&s.approach) && scope.contains(&s.anchor));
                        assert!(
                            f.edge_between(s.anchor, s.wall)
                                .is_some_and(|e| e.kind == Edge::Wall)
                                || f.cell(s.wall) == Some(Cell::Wall)
                        );
                        assert_eq!(w.compact_owner_at(s.anchor, 1), Some(b.id));
                    }
                }
                _ => panic!("split shelf bank"),
            }
        }
    }
    assert!(paired > 0 && empty > 0);
}

#[test]
fn genuine_shop_dwelling_keeps_private_approach_and_fits_usable_sitting_furniture() {
    for (seed, door) in [
        (42, Point::new(62890, -212215)),
        (191, Point::new(56756, -205378)),
        (99173, Point::new(63473, -209052)),
    ] {
        let w = RegionalWorld::with_version(seed, VERSION).unwrap();
        let archived = RegionalWorld::with_version(seed, VERSION - 1).unwrap();
        let b = building(&w, door);
        let old = building(&archived, door);
        let levels = b.resolved_storeys.as_ref().unwrap();
        let historical = old.resolved_storeys.as_ref().unwrap();
        assert_eq!(levels.floor(0), historical.floor(0));
        assert_eq!(levels.stairs, historical.stairs);
        let mut witnessed = false;
        let mut single_shelf = false;
        for f in &levels.floors {
            assert!(
                upper_rooms(seed, VERSION - 1, &old, historical.floor(f.level).unwrap()).is_empty()
            );
            for r in upper_rooms(seed, VERSION, &b, f) {
                assert!(matches!(r.program, UpperProgram::ShopSitting));
                if let [a, b] = r.shelves.as_slice() {
                    assert_eq!(a.facing, b.facing);
                    assert!([2, 4].contains(
                        &(a.anchor.x.abs_diff(b.anchor.x) + a.anchor.y.abs_diff(b.anchor.y))
                    ));
                }
                assert!(!r.cells.contains(&r.landing.point));
                let d = b
                    .dwellings
                    .iter()
                    .find(|u| u.entrance == r.entrance)
                    .unwrap();
                assert!(r.cells.iter().all(|q| d.cells.binary_search(q).is_ok()
                    && f.cell(*q) == Some(Cell::Room(RoomKind::Living))));
                let front = reachable(f, r.landing.point);
                for shelf in &r.shelves {
                    assert!(front.contains(&shelf.anchor) && front.contains(&shelf.approach));
                    assert!(
                        !houseplants(seed, VERSION, &b, f)
                            .iter()
                            .any(|p| [p.anchor, p.approach].contains(&shelf.anchor))
                    );
                    assert!(
                        !room_dressings(seed, VERSION, &b, f)
                            .iter()
                            .any(|m| m.anchor == shelf.anchor)
                    );
                }
                single_shelf |= r.shelves.len() == 1;
                assert!(front.contains(&d.entrance.point));
                assert!(r.cells.iter().any(|p| front.contains(p)));
                let owns = |p| r.cells.binary_search(&p).is_ok();
                let green = houseplants(seed, VERSION, &b, f)
                    .iter()
                    .any(|p| owns(p.anchor) && front.contains(&p.approach));
                let pic = room_dressings(seed, VERSION, &b, f)
                    .iter()
                    .any(|p| p.kind == DressingKind::Painting && owns(p.anchor));
                let furnished = seating_groups(seed, VERSION, &b, f).iter().any(|g| {
                    owns(g.seats[0]) && g.television.is_some() && g.coffee_table.is_some()
                });
                witnessed |= green && pic && furnished;
            }
        }
        assert!(witnessed);
        if seed == 191 {
            assert!(single_shelf);
        }
    }
}
