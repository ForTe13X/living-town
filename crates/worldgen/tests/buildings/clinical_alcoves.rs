use std::collections::{BTreeSet, VecDeque};
use worldgen::{
    Point, PropRole, PropSlot, RoomKind,
    furnishing::{StockSurface, SupplyFamily, stock_surface},
    regional::{ClinicalAlcove, RegionalWorld},
    storeys::{FloorCellKind, FloorPlan, StoreyPosition},
};

fn neighbors(p: Point) -> [Point; 4] {
    [
        Point::new(p.x, p.y - 1),
        Point::new(p.x + 1, p.y),
        Point::new(p.x, p.y + 1),
        Point::new(p.x - 1, p.y),
    ]
}
fn reachable(f: &FloorPlan, at: Point, closed: Option<Point>) -> BTreeSet<Point> {
    let solid: BTreeSet<_> = f.props.iter().map(|s| s.point).chain(closed).collect();
    let mut seen = BTreeSet::from([at]);
    let mut q = VecDeque::from([at]);
    while let Some(p) = q.pop_front() {
        for n in neighbors(p) {
            if !solid.contains(&n) && f.cell(n).is_some_and(|c| c.walkable()) && seen.insert(n) {
                q.push_back(n);
            }
        }
    }
    seen
}
fn fixture(f: &FloorPlan, p: PropSlot, from: &BTreeSet<Point>) {
    assert!(f.props.contains(&p), "unregistered {p:?}");
    let front = neighbors(p.point)[usize::from(p.facing)];
    assert!(
        from.contains(&front),
        "unreachable {p:?} working square {front:?}"
    );
    assert!(!from.contains(&p.point), "missing collision at {p:?}");
}
fn district_fit(world: &RegionalWorld, f: &FloorPlan, a: &ClinicalAlcove, landing: Point) {
    use FloorCellKind::{Door, Room, Wall};
    assert_eq!(f.cell(a.public_door), Some(Door));
    assert_eq!(f.cell(a.store_door), Some(Door));
    assert_ne!(a.store_door, a.public_door);
    assert_eq!(a.work_cells.len(), 16);
    assert_eq!(a.store_cells.len(), 16);
    assert_eq!(
        f.room_region(a.chair.point, |_| true),
        a.work_cells.iter().copied().collect()
    );
    assert_eq!(
        f.room_region(a.shelves[0].point, |_| true),
        a.store_cells.iter().copied().collect()
    );
    let doors = |cells: &[Point]| {
        cells
            .iter()
            .flat_map(|&p| neighbors(p))
            .filter(|&n| f.cell(n) == Some(Door))
            .collect::<BTreeSet<_>>()
    };
    assert_eq!(
        doors(&a.work_cells),
        BTreeSet::from([a.public_door, a.store_door])
    );
    assert_eq!(doors(&a.store_cells), BTreeSet::from([a.store_door]));
    assert!(
        neighbors(a.public_door)
            .iter()
            .any(|&p| f.cell(p) == Some(Room(RoomKind::Circulation)))
    );
    let from = reachable(f, landing, None);
    assert!(from.contains(&a.public_door) && from.contains(&a.store_door));
    for p in &a.work_cells {
        assert_eq!(f.cell(*p), Some(Room(RoomKind::Nursing)));
    }
    for p in &a.store_cells {
        assert_eq!(f.cell(*p), Some(Room(RoomKind::Storage)));
        assert_eq!(
            world.clinical_reserve(StoreyPosition {
                point: *p,
                level: f.level
            }),
            Some(SupplyFamily::Medical)
        );
    }
    for c in a.counters {
        fixture(f, c, &from);
        assert_eq!(
            stock_surface(RoomKind::Nursing, c.role),
            Some(StockSurface::Worktop)
        )
    }
    let [p, q, r, s, t] = a.counters.map(|s| s.point);
    let delta = |p: Point, q: Point| (p.x - q.x, p.y - q.y);
    let (u, v) = delta(p, q);
    let (x, y) = delta(r, s);
    assert_eq!(delta(q, r), (u, v));
    assert_eq!(delta(s, t), (x, y));
    assert_eq!(u.abs() + v.abs(), 1);
    assert_eq!(x.abs() + y.abs(), 1);
    assert_eq!(u * x + v * y, 0);
    for s in a.shelves {
        fixture(f, s, &from);
        assert_eq!(
            stock_surface(RoomKind::Storage, s.role),
            Some(StockSurface::Reserve)
        );
    }
    for s in [a.chair, a.work_cart, a.store_cart, a.iv_stand] {
        fixture(f, s, &from);
    }
    assert_eq!(a.chair.role, PropRole::Chair);
    for s in a.notice_table.into_iter().chain(a.desk_computer) {
        fixture(f, s, &from);
        let back = neighbors(s.point)[(usize::from(s.facing) + 2) % 4];
        assert_eq!(f.cell(s.point), Some(Room(RoomKind::Circulation)));
        assert_eq!(f.cell(back), Some(Wall));
    }
    let working = neighbors(a.counters[0].point)[usize::from(a.counters[0].facing)];
    let shelf = neighbors(a.shelves[0].point)[usize::from(a.shelves[0].facing)];
    let shut_store = reachable(f, landing, Some(a.store_door));
    assert!(shut_store.contains(&working));
    assert!(!shut_store.contains(&shelf));
    assert!(!reachable(f, landing, Some(a.public_door)).contains(&working));
}

#[test]
fn regional_upper_counters_connect_the_hall_to_one_finite_medical_store() {
    for seed in [42, 191, 170219] {
        let old = RegionalWorld::with_version(seed, 60).unwrap();
        let w = RegionalWorld::with_version(seed, 61).unwrap();
        let mut fits = 0;
        for plan in w.hospitals() {
            let cases = w.clinical_alcoves(plan.id);
            assert!(
                cases
                    .iter()
                    .filter(|a| a.waiting.as_ref().is_some_and(|w| w.facing_seats.is_some()))
                    .count()
                    <= 1
            );
            assert!(cases.iter().filter(|a| a.hall_plant.is_some()).count() <= 1);
            let previous = old.hospitals().find(|p| p.id == plan.id).unwrap();
            assert!(old.clinical_alcoves(plan.id).is_empty());
            assert_eq!(plan.patient_rooms(), previous.patient_rooms());
            let floors = plan.resolved_storeys.as_ref().unwrap();
            let archive = previous.resolved_storeys.as_ref().unwrap();
            assert_eq!(floors.floor(0), archive.floor(0));
            assert_eq!(floors.stairs, archive.stairs);
            for a in w.clinical_alcoves(plan.id) {
                let f = floors.floor(a.level).unwrap();
                let p = archive.floor(a.level).unwrap();
                let landing = floors
                    .stairs
                    .iter()
                    .find(|s| s.upper.level == a.level)
                    .unwrap()
                    .upper
                    .point;
                district_fit(&w, f, a, landing);
                let reached = reachable(f, landing, None);
                if let Some(plant) = a.hall_plant {
                    assert_eq!(plant.role, PropRole::PottedFicus);
                    fixture(f, plant, &reached);
                    assert!(f.cells.iter().any(|c| c.kind == FloorCellKind::Door
                        && (c.point.x.abs_diff(plant.point.x)
                            + c.point.y.abs_diff(plant.point.y))
                            == 2));
                }
                if let Some(waiting) = &a.waiting {
                    use worldgen::furnishing::{
                        dressing::{DressingKind, room_dressings},
                        seating::seating_groups,
                    };
                    let groups = seating_groups(seed, 61, plan, f);
                    assert!(
                        groups
                            .iter()
                            .any(|g| g.seats == waiting.sofa.map(|s| s.point))
                    );
                    for (slot, wall) in waiting.sofa.iter().zip(waiting.picture_wall) {
                        assert_eq!(f.cell(wall), Some(FloorCellKind::Wall));
                        assert_eq!(
                            neighbors(slot.point)[(usize::from(slot.facing) + 2) % 4],
                            wall
                        );
                    }
                    for slot in waiting
                        .sofa
                        .into_iter()
                        .chain(waiting.facing_seats.into_iter().flatten())
                        .chain(waiting.low_table)
                        .chain(waiting.bookcase)
                    {
                        fixture(f, slot, &reached);
                        assert_eq!(
                            f.cell(slot.point),
                            Some(FloorCellKind::Room(RoomKind::Circulation))
                        );
                        if let Some(plant) = a.hall_plant {
                            assert!(
                                plant.point.x.abs_diff(slot.point.x)
                                    + plant.point.y.abs_diff(slot.point.y)
                                    >= 6
                            );
                        }
                    }
                    assert_eq!(
                        waiting.rug.len(),
                        if waiting.facing_seats.is_some() { 6 } else { 0 }
                    );
                    assert_eq!(waiting.low_table.is_some(), waiting.facing_seats.is_some());
                    if let Some(bookcase) = waiting.bookcase {
                        assert!(room_dressings(seed, 61, plan, f).iter().any(|m| m.anchor
                            == bookcase.point
                            && m.kind == DressingKind::Bookcase));
                    }
                }
                let old_route = reachable(p, landing, None);
                let now_solid: BTreeSet<_> = f.props.iter().map(|s| s.point).collect();
                assert!(
                    old_route
                        .iter()
                        .filter(
                            |q| p.cell(**q) == Some(FloorCellKind::Room(RoomKind::Circulation))
                                && !now_solid.contains(q)
                        )
                        .all(|q| reached.contains(q))
                );
                assert!(
                    w.buildings_in_chunk(a.store_door.chunk())
                        .into_iter()
                        .any(|b| b.id == plan.id
                            && b.resolved_storeys
                                .unwrap()
                                .floor(a.level)
                                .unwrap()
                                .cell(a.store_door)
                                == Some(FloorCellKind::Door))
                );
                assert!(
                    p.cells
                        .iter()
                        .filter(|c| c.kind == FloorCellKind::Room(RoomKind::Ward))
                        .all(|c| f.cell(c.point) == Some(c.kind))
                );
                let ward = |p: &FloorPlan| {
                    p.props
                        .iter()
                        .copied()
                        .filter(|s| p.cell(s.point) == Some(FloorCellKind::Room(RoomKind::Ward)))
                        .collect::<Vec<_>>()
                };
                assert_eq!(ward(f), ward(p));
                fits += 1;
            }
        }
        assert!(fits > 0, "seed {seed}");
        assert!(w.clinics().all(|c| w.clinical_alcoves(c.id).is_empty()));
    }
}
