use std::collections::{BTreeMap, BTreeSet, VecDeque};
use worldgen::{
    Point, PropRole, RoomKind,
    regional::{OfficeStation, RegionalWorld, WorksTenant, WorksTenantKind},
    storeys::FloorCellKind,
};

const STEPS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
fn office_test(t: WorksTenant) -> BTreeMap<&'static str, usize> {
    use OfficeStation::*;
    let b = t.plan();
    let f = b.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
    let free: BTreeSet<_> = f
        .cells
        .iter()
        .filter(|c| c.kind.walkable())
        .map(|c| c.point)
        .filter(|p| !f.props.iter().any(|s| s.point == *p))
        .collect();
    let mut visited = BTreeSet::from([b.door]);
    let mut todo = VecDeque::from([b.door]);
    while let Some(p) = todo.pop_front() {
        for (dx, dy) in STEPS {
            let q = Point::new(p.x + dx, p.y + dy);
            if free.contains(&q) && visited.insert(q) {
                todo.push_back(q);
            }
        }
    }
    assert_eq!(
        free.difference(&visited).next(),
        None,
        "isolated open tile in {t:?}"
    );
    assert!(visited.contains(&t.service_door()));
    let mut stations = BTreeMap::new();
    for s in &f.props {
        let Some(FloorCellKind::Room(room)) = f.cell(s.point) else {
            panic!("fixture isn't in a room")
        };
        let Some(st) = t.office_station(room, s.role) else {
            assert_eq!(room, RoomKind::Bath, "unknown office fixture {s:?} {t:?}");
            continue;
        };
        let (dx, dy) = STEPS[usize::from(s.facing)];
        let front = Point::new(s.point.x + dx, s.point.y + dy);
        assert!(
            visited.contains(&front),
            "blocked {st:?} at {s:?} facing {front:?} in {t:?}"
        );
        if st == ClerkDesk {
            let chair = Point::new(front.x + dx, front.y + dy);
            assert!(f.props.iter().any(|s| s.point == chair
                && s.role == PropRole::Chair
                && STEPS[usize::from(s.facing)] == (-dx, -dy)));
        }
        let name = match st {
            ReceptionDesk => "reception",
            VisitorSeat => "visitor",
            ClerkDesk => "desk",
            DeskChair => "task chair",
            ArchiveFiles => "archive",
            Copier => "copier",
            Refreshments => "drinks",
            BreakSeat => "staff seat",
        };
        *stations.entry(name).or_default() += 1;
    }
    for name in ["reception", "visitor", "archive"] {
        assert!(stations.contains_key(name), "{name} {t:?}");
    }
    if t.depth >= 9 && t.width >= 9 {
        assert!(stations.contains_key("desk"), "{t:?}");
    }
    assert_eq!(stations.get("desk"), stations.get("task chair"));
    assert_eq!(
        f.cell(t.receiving_rack()),
        Some(FloorCellKind::Room(RoomKind::Storage))
    );
    for y in 1..t.depth - 1 {
        assert!(visited.contains(&t.point(0, y)), "blocked hall");
    }
    stations
}
#[test]
fn all_work_areas_and_their_operating_sides_reach_both_entries() {
    for (w, d) in [
        (7, 7),
        (9, 9),
        (9, 11),
        (11, 9),
        (13, 10),
        (13, 12),
        (13, 15),
        (15, 12),
        (19, 14),
        (20, 13),
        (29, 19),
        (24, 33),
        (29, 20),
        (31, 21),
    ] {
        let mut baseline = None;
        for inward in [[0, 1], [1, 0], [0, -1], [-1, 0]] {
            let t = WorksTenant::new(WorksTenantKind::Office, Point::new(80, 96), inward, w, d);
            let counts = office_test(t);
            if let Some(old) = &baseline {
                assert_eq!(&counts, old)
            } else {
                println!("{w}x{d} {counts:?}");
                baseline = Some(counts);
            }
        }
    }
}
#[test]
fn generated_offices_keep_the_site_and_upgrade_only_the_new_version() {
    for seed in [170219, 191] {
        let old = RegionalWorld::with_version(seed, 52).unwrap();
        let fitted = RegionalWorld::with_version(seed, 53).unwrap();
        let mut offices = 0;
        let old_districts = old.works_districts();
        assert_eq!(old_districts.len(), fitted.works_districts().len());
        for (before, after) in old_districts.iter().zip(fitted.works_districts()) {
            assert_eq!(
                (before.mill, before.road, before.tenants.len()),
                (after.mill, after.road, after.tenants.len())
            );
            for (a, b) in before.tenants.iter().zip(&after.tenants) {
                assert_eq!(a.tenant.door, b.tenant.door);
                assert_eq!(a.public_route, b.public_route);
                if b.tenant.kind != WorksTenantKind::Office {
                    assert_eq!(a.plan(), b.plan());
                    continue;
                }
                assert!(!a.tenant.fitted_office && b.tenant.fitted_office);
                assert_eq!(a.plan(), &b.tenant.with_region_version(52).plan());
                assert_ne!(a.plan(), b.plan());
                println!(
                    "seed {seed} {:?} {}x{} {:?}",
                    b.tenant.door,
                    b.tenant.width,
                    b.tenant.depth,
                    office_test(b.tenant)
                );
                offices += 1;
            }
        }
        assert!(offices > 0);
    }
}

#[test]
fn archive_generation_52_reproduces_the_recorded_plans() {
    // Complete structural plan fingerprints from v52, including occupied cells,
    // room kinds, prop positions and directions, and the underlying floor.
    for (w, d, digest) in [
        (19, 14, 0x30b7_009b_5491_7e38),
        (29, 20, 0xdffc_f4f3_d794_473f),
        (13, 10, 0x8922_aa1b_9abd_58a7),
    ] {
        let t = WorksTenant::new(WorksTenantKind::Office, Point::new(80, 96), [0, 1], w, d)
            .with_region_version(52);
        let plan = format!("{:?}", t.plan());
        assert_eq!(
            plan.bytes().fold(0xcbf29ce484222325_u64, |hash, byte| (hash
                ^ u64::from(byte))
            .wrapping_mul(0x100000001b3)),
            digest
        );
    }
}
