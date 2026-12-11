use std::collections::{BTreeSet, VecDeque};
use worldgen::{
    Point, PropRole, RoomKind,
    regional::{WorksTenant, WorksTenantKind},
    storeys::FloorCellKind,
};

const STEPS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn island_sizes(mut cells: BTreeSet<Point>) -> Vec<usize> {
    let mut sizes = Vec::new();
    while let Some(start) = cells.pop_first() {
        let mut size = 0;
        let mut queue = VecDeque::from([start]);
        while let Some(p) = queue.pop_front() {
            size += 1;
            for (dx, dy) in STEPS {
                let q = Point::new(p.x + dx, p.y + dy);
                if cells.remove(&q) {
                    queue.push_back(q);
                }
            }
        }
        sizes.push(size);
    }
    sizes.sort_unstable();
    sizes
}

#[test]
fn showroom_settings_share_connected_aisles_and_accessible_stock_faces() {
    use worldgen::regional::{RegionalWorld, WORKS_DISTRICT_REGION_GENERATOR_VERSION};
    let region =
        RegionalWorld::with_version(170219, WORKS_DISTRICT_REGION_GENERATOR_VERSION).unwrap();
    let site = region
        .works_districts()
        .iter()
        .flat_map(|d| &d.tenants)
        .find(|a| a.tenant.kind == WorksTenantKind::Retail && a.tenant.width == 18)
        .unwrap();
    for tenant in [
        site.tenant,
        WorksTenant::new(
            WorksTenantKind::Retail,
            Point::new(-49, 128),
            [1, 0],
            13,
            16,
        ),
    ] {
        for inward in [[1, 0], [0, 1], [-1, 0], [0, -1]] {
            let t = WorksTenant { inward, ..tenant };
            let b = t.plan();
            let floor = b.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
            let sales: BTreeSet<_> = floor
                .cells
                .iter()
                .filter(|c| c.kind == FloorCellKind::Room(RoomKind::Retail))
                .map(|c| c.point)
                .collect();
            let displays: BTreeSet<_> = floor
                .props
                .iter()
                .filter(|s| sales.contains(&s.point))
                .map(|s| s.point)
                .collect();
            let open: BTreeSet<_> = sales.difference(&displays).copied().collect();
            let sizes = island_sizes(displays.clone());
            println!(
                "showroom {}x{}: {}/{} display cells, islands {:?}, free {}",
                t.width,
                t.depth,
                displays.len(),
                sales.len(),
                sizes,
                open.len()
            );
            let coverage = displays.len() * 100 / sales.len();
            assert!(
                (18..=32).contains(&coverage),
                "sale fixtures cover {coverage}%"
            );
            assert!((displays.len() / 5..=displays.len() / 2).contains(&sizes.len()));
            assert_eq!(island_sizes(open.clone()), vec![open.len()]);
            assert!(sizes.contains(&1) && sizes.iter().any(|&s| s >= 3));
            assert!(
                displays
                    .iter()
                    .any(|p| (-t.width / 2..t.width / 2).any(|x| *p == t.point(x, 4)))
            );
            for slot in floor.props.iter().filter(|s| displays.contains(&s.point)) {
                let (dx, dy) = STEPS[usize::from(slot.facing)];
                assert!(
                    open.contains(&Point::new(slot.point.x + dx, slot.point.y + dy)),
                    "blocked {slot:?}"
                );
                assert!(!t.showroom_entry_tile(slot.point) || slot.role == PropRole::Counter);
            }
            for depth in 1..t.depth - 1 {
                assert!(!displays.contains(&t.point(0, depth)));
            }
            assert!(
                floor
                    .props
                    .iter()
                    .any(|s| s.point == t.receiving_rack() && s.role == PropRole::Shelf)
            );
        }
    }
}

#[test]
fn every_employer_floor_has_reachable_workstations_rooms_and_receiving_aisles() {
    use WorksTenantKind::*;
    for kind in [Office, Warehouse, Retail, Service] {
        for (w, d) in [
            (7, 7),
            (9, 11),
            (11, 9),
            (13, 15),
            (19, 12),
            (18, 14),
            (24, 33),
            (31, 21),
        ] {
            for inward in [[1, 0], [0, 1], [-1, 0], [0, -1]] {
                let tenant = WorksTenant::new(kind, Point::new(80, 96), inward, w, d);
                let b = tenant.plan();
                let floor = b.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
                let occupied: BTreeSet<_> = floor.props.iter().map(|s| s.point).collect();
                let free: BTreeSet<_> = floor
                    .cells
                    .iter()
                    .filter(|c| c.kind.walkable() && !occupied.contains(&c.point))
                    .map(|c| c.point)
                    .collect();
                let mut queue = VecDeque::from([b.door]);
                let mut seen = BTreeSet::from([b.door]);
                while let Some(p) = queue.pop_front() {
                    for (dx, dy) in STEPS {
                        let q = Point::new(p.x + dx, p.y + dy);
                        if free.contains(&q) && seen.insert(q) {
                            queue.push_back(q);
                        }
                    }
                }
                assert_eq!(
                    free.difference(&seen).next(),
                    None,
                    "isolated floor at {tenant:?}"
                );
                assert!(seen.contains(&tenant.service_door()));
                let rack = floor
                    .props
                    .iter()
                    .find(|p| p.point == tenant.receiving_rack())
                    .unwrap();
                assert_eq!(rack.role, PropRole::Shelf);
                for p in &floor.props {
                    assert!(
                        STEPS
                            .iter()
                            .any(|(x, y)| seen.contains(&Point::new(p.point.x + x, p.point.y + y))),
                        "inaccessible {:?} at {tenant:?}",
                        p
                    );
                }
                assert!(floor.cells.iter().any(|c| matches!(c.kind,FloorCellKind::Room(r) if r == match kind { Office=>RoomKind::Reading,Warehouse=>RoomKind::Storage,Retail=>RoomKind::Retail,Service=>RoomKind::Workshop })));
                if w >= 11 && d >= 9 {
                    assert!(
                        floor
                            .cells
                            .iter()
                            .any(|c| c.kind == FloorCellKind::Room(RoomKind::Bath))
                    );
                }
                if kind == Retail {
                    assert_eq!(
                        floor.cell(rack.point),
                        Some(FloorCellKind::Room(RoomKind::Storage))
                    );
                }
            }
        }
    }
}
