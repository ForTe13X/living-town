use std::collections::{BTreeMap, BTreeSet};
use worldgen::{
    BuildingKind, BuildingPlan, Point, PropRole, RoomKind,
    storeys::{FloorCellKind, FloorEdgeKind, StoreyPosition},
    studio::StudioSite,
};

const ENTRANCE: Point = Point::new(51921, -212423);

fn position(level: i8, point: Point) -> StoreyPosition {
    StoreyPosition { level, point }
}

fn neighbors(p: Point) -> [Point; 4] {
    [(0, 1), (0, -1), (1, 0), (-1, 0)].map(|(dx, dy)| Point::new(p.x + dx, p.y + dy))
}

fn verify(plan: &BuildingPlan, capacity: u8) {
    assert_eq!(plan.kind, BuildingKind::Apartment);
    let stack = plan.resolved_storeys.as_ref().unwrap();
    assert_eq!(stack.floors.len(), if capacity == 52 { 5 } else { 6 });
    assert_eq!(plan.dwellings.len(), usize::from(capacity));
    assert_eq!(stack.stairs.len() + 1, stack.floors.len());
    let doors: BTreeSet<_> = plan.dwellings.iter().map(|d| d.entrance).collect();
    assert_eq!(doors.len(), plan.dwellings.len());
    let street = position(0, plan.door);
    let common = stack.reachable_cells(street, |at| !doors.contains(&at));
    let all = stack.reachable_cells(street, |_| true);
    let mut accounted = common.clone();
    for floor in &stack.floors {
        let level = floor.level;
        let fixtures: BTreeMap<_, _> = floor.props.iter().map(|p| (p.point, p.role)).collect();
        assert_eq!(fixtures.len(), floor.props.len());
        let suite_count = plan
            .dwellings
            .iter()
            .filter(|d| d.entrance.level == level)
            .count();
        let roof = level == plan.storeys as i8 - 1;
        assert_eq!(
            suite_count,
            if roof {
                0
            } else if level == 0 {
                10
            } else {
                14
            }
        );
        if roof {
            assert_eq!(floor.cells.iter().filter(|c| c.kind.walkable()).count(), 7);
            assert_eq!(
                floor
                    .cells
                    .iter()
                    .filter(|c| c.kind == FloorCellKind::Opening)
                    .count(),
                3
            );
        } else {
            assert_eq!(floor.cells.len(), if level == 0 { 852 } else { 848 });
        }
        for cell in &floor.cells {
            if cell.kind.walkable() && !fixtures.contains_key(&cell.point) {
                assert!(
                    all.contains(&position(level, cell.point)),
                    "stranded floor at {cell:?}"
                );
            }
            for outside in neighbors(cell.point)
                .into_iter()
                .filter(|&p| floor.cell(p).is_none())
            {
                let edge = floor
                    .edge_between(cell.point, outside)
                    .expect("every exterior edge is enclosed");
                if let FloorEdgeKind::Door { anchor } = edge.kind {
                    assert_eq!((level, cell.point, anchor), (0, plan.door, plan.door));
                }
            }
        }
        let edges: BTreeMap<_, _> = floor
            .edges
            .iter()
            .filter_map(|e| {
                if let FloorEdgeKind::Door { anchor } = e.kind {
                    Some((anchor, e))
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(
            floor
                .edges
                .iter()
                .filter(|e| matches!(e.kind, FloorEdgeKind::Door { .. }))
                .count(),
            edges.len()
        );
        let mut private_area = 0;
        for prop in &floor.props {
            assert!(matches!(
                floor.cell(prop.point),
                Some(FloorCellKind::Room(_))
            ));
            assert!(
                neighbors(prop.point)
                    .iter()
                    .any(|p| all.contains(&position(level, *p)))
            );
        }
        for d in plan.dwellings.iter().filter(|d| d.entrance.level == level) {
            let entry = edges[&d.entrance.point];
            let hall = if entry.a == d.entrance.point {
                entry.b
            } else {
                entry.a
            };
            assert!(common.contains(&position(level, hall)));
            assert!(!d.cells.contains(&d.entrance.point));
            let physical: BTreeSet<_> = d.cells.iter().copied().chain([d.entrance.point]).collect();
            private_area += physical.len();
            let free: BTreeSet<_> = physical
                .iter()
                .filter(|p| !fixtures.contains_key(p))
                .map(|p| position(level, *p))
                .collect();
            let reachable =
                stack.reachable_cells(*free.first().unwrap(), |at| !doors.contains(&at));
            assert_eq!(
                free, reachable,
                "the closed private threshold must isolate exactly one furnished suite"
            );
            assert!(free.iter().all(|p| accounted.insert(*p)));
            for (room, role) in [
                (RoomKind::Living, PropRole::Cot),
                (RoomKind::Kitchen, PropRole::Counter),
                (RoomKind::Bath, PropRole::Counter),
            ] {
                assert!(d.cells.iter().any(|&at| fixtures.get(&at) == Some(&role)
                    && floor.cell(at) == Some(FloorCellKind::Room(room))));
            }
            for room in [RoomKind::Kitchen, RoomKind::Bath] {
                assert_eq!(
                    physical
                        .iter()
                        .filter(|&&p| floor.cell(p) == Some(FloorCellKind::Room(room)))
                        .count(),
                    6
                );
            }
            let baths: Vec<_> = physical
                .iter()
                .copied()
                .filter(|&p| floor.cell(p) == Some(FloorCellKind::Room(RoomKind::Bath)))
                .collect();
            let bath_doors: Vec<_> = baths.iter().filter(|p| edges.contains_key(p)).collect();
            assert_eq!(bath_doors.len(), 1);
            let bath = position(level, **bath_doors.first().unwrap());
            let closed = stack.reachable_cells(bath, |at| at != bath && !doors.contains(&at));
            assert_eq!(
                closed,
                baths
                    .into_iter()
                    .filter(|p| !fixtures.contains_key(p))
                    .map(|p| position(level, p))
                    .collect()
            );
        }
        if level == 0 {
            assert!(
                private_area.abs_diff(480) <= 4,
                "ground private area {private_area}"
            );
        } else if !roof {
            assert_eq!(private_area, 686);
            assert_eq!(
                floor.cells.iter().filter(|c| c.kind.walkable()).count() - private_area,
                159
            );
            assert_eq!(edges.len(), 30);
        }
    }
    assert_eq!(all, accounted);
    for f in &stack.stairs {
        assert!(common.contains(&f.lower) && common.contains(&f.upper));
        let floor = stack.floor(f.upper.level).unwrap();
        assert!(
            f.treads
                .iter()
                .all(|&at| floor.cell(at) == Some(FloorCellKind::Opening))
        );
    }
}

#[test]
fn streets_serve_every_private_suite_and_the_roof_with_all_other_apartments_closed() {
    for (seed, inward) in [
        (42, Point::new(1, 0)),
        (101, Point::new(-1, 0)),
        (2026, Point::new(0, 1)),
        (731, Point::new(0, -1)),
    ] {
        for units in [52, 66] {
            let site = StudioSite {
                entrance: ENTRANCE,
                inward,
                units,
            };
            let plan = site.plan(seed);
            let (min, end) = site.bounds();
            assert_eq!(plan.tiles.len(), 852);
            assert!(plan.tiles.iter().all(|&p| site.contains(p)));
            assert!(!site.contains(end));
            assert_eq!((end.x - min.x) * (end.y - min.y), 896);
            if inward == Point::new(1, 0) {
                assert_eq!(
                    (min, end),
                    (Point::new(51921, -212437), Point::new(51953, -212409))
                );
            }
            verify(&plan, units);
        }
    }
}

#[test]
fn a_new_storey_preserves_existing_addresses_and_furniture_below_the_old_roof() {
    let site = StudioSite {
        entrance: ENTRANCE,
        inward: Point::new(1, 0),
        units: 52,
    };
    let short = site.plan(42);
    assert_eq!(short, site.plan(42));
    let tall = StudioSite { units: 66, ..site }.plan(42);
    let a = short.resolved_storeys.as_ref().unwrap();
    let b = tall.resolved_storeys.as_ref().unwrap();
    assert_eq!(short.dwellings, tall.dwellings[..52]);
    assert_eq!(a.floors[..4], b.floors[..4]);
    assert_eq!(a.stairs, b.stairs[..4]);
    assert_eq!(
        a.floors.last().unwrap().cells,
        b.floors.last().unwrap().cells
    );
    assert!(
        a.floors[1..4]
            .windows(2)
            .all(|pair| pair[0].cells == pair[1].cells && pair[0].edges == pair[1].edges)
    );
    let beds = |level| {
        b.floor(level)
            .unwrap()
            .props
            .iter()
            .filter(|p| p.role == PropRole::Cot)
            .map(|p| p.point)
            .collect::<BTreeSet<_>>()
    };
    let changes: Vec<_> = (1..4)
        .map(|lower| beds(lower).difference(&beds(lower + 1)).count())
        .collect();
    assert_eq!(changes, [4, 4, 9]);
    let room_count = a
        .room_topology()
        .nodes()
        .iter()
        .filter(|n| {
            n.anchor.level == 1 && matches!(n.kind, worldgen::storeys::RoomNodeKind::Room(_))
        })
        .count();
    assert_eq!(room_count, 46);
    let signatures: BTreeSet<_> = (0..8)
        .map(|seed| site.plan(seed).resolved_storeys.unwrap().floors[1].canonical_cells(true))
        .collect();
    assert!(signatures.len() >= 4);
}

#[test]
fn wing_fits_preserve_rooms_and_area_across_building_draws() {
    let site = StudioSite {
        entrance: ENTRANCE,
        inward: Point::new(1, 0),
        units: 52,
    };
    let mut sizes = BTreeSet::new();
    let mut fixture_count = 0;
    for seed in 0..64 {
        let plan = site.plan(seed);
        let stack = plan.resolved_storeys.unwrap();
        for d in &plan.dwellings {
            let floor = stack.floor(d.entrance.level).unwrap();
            sizes.insert(d.cells.len());
            fixture_count += d
                .cells
                .iter()
                .filter(|&p| {
                    floor
                        .props
                        .iter()
                        .any(|f| f.point == *p && f.role == PropRole::Cot)
                })
                .count();
        }
    }
    assert_eq!(fixture_count, 64 * 52);
    assert!(sizes.len() >= 8);
}
