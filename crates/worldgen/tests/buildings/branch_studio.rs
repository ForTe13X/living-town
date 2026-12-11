use std::collections::{BTreeMap, BTreeSet};
use worldgen::{
    Point, PropRole, RoomKind,
    storeys::{FloorCellKind, FloorEdgeKind, StoreyPosition},
    studio::StudioSite,
};

fn at(p: Point, z: i8) -> StoreyPosition {
    StoreyPosition { point: p, level: z }
}

#[test]
fn branching_halls_keep_all_private_rooms_and_public_landings_accessible() {
    for (seed, inward) in [
        (42, Point::new(1, 0)),
        (101, Point::new(-1, 0)),
        (731, Point::new(0, 1)),
        (343, Point::new(1, 0)),
        (20261117, Point::new(0, -1)),
    ] {
        for units in [52, 66] {
            let site = StudioSite {
                entrance: Point::new(51921, -212423),
                inward,
                units,
            };
            let building = site.branched_plan(seed);
            let stack = building.resolved_storeys.as_ref().unwrap();
            let doors: BTreeSet<_> = building.dwellings.iter().map(|d| d.entrance).collect();
            assert_eq!(doors.len(), usize::from(units));
            let public = stack.reachable_cells(at(building.door, 0), |p| !doors.contains(&p));
            let served = stack.reachable_cells(at(building.door, 0), |_| true);
            for f in &stack.stairs {
                assert!(public.contains(&f.lower) && public.contains(&f.upper));
            }
            for floor in &stack.floors {
                let z = floor.level;
                let fixtures: BTreeMap<_, _> =
                    floor.props.iter().map(|p| (p.point, p.role)).collect();
                let edged: BTreeMap<_, _> = floor
                    .edges
                    .iter()
                    .filter_map(|e| match e.kind {
                        FloorEdgeKind::Door { anchor } => Some((anchor, e)),
                        _ => None,
                    })
                    .collect();
                assert!(floor.cells.iter().all(|c| !c.kind.walkable()
                    || fixtures.contains_key(&c.point)
                    || served.contains(&at(c.point, z))));
                let units: Vec<_> = building
                    .dwellings
                    .iter()
                    .filter(|d| d.entrance.level == z)
                    .collect();
                let supported = floor.cells.iter().filter(|c| c.kind.walkable()).count();
                let landing = if z == 0 {
                    stack.stairs[0].lower
                } else {
                    stack.stairs[(z - 1) as usize].upper
                };
                let enclosed = stack.reachable_cells(landing, |_| false);
                assert_eq!(
                    enclosed.iter().filter(|p| p.level == z).count(),
                    if z == 0 { 10 } else { 7 }
                );
                let hall = if units.is_empty() {
                    BTreeSet::new()
                } else {
                    let common_doors: Vec<_> = edged
                        .values()
                        .filter(|e| {
                            [e.a, e.b].into_iter().all(|p| {
                                floor.cell(p) == Some(FloorCellKind::Room(RoomKind::Circulation))
                            })
                        })
                        .collect();
                    assert_eq!(common_doors.len(), 1);
                    let edge = common_doors[0];
                    let a = at(edge.a, z);
                    let b = at(edge.b, z);
                    assert_ne!(enclosed.contains(&a), enclosed.contains(&b));
                    stack.reachable_cells(if enclosed.contains(&a) { b } else { a }, |_| false)
                };
                let mut private = 0;
                for unit in &units {
                    let entry = edged[&unit.entrance.point];
                    let approach = if entry.a == unit.entrance.point {
                        entry.b
                    } else {
                        entry.a
                    };
                    let approach = at(approach, z);
                    assert!(public.contains(&approach) && hall.contains(&approach));
                    assert!(!enclosed.contains(&approach));
                    let complete: BTreeSet<_> = unit
                        .cells
                        .iter()
                        .copied()
                        .chain([unit.entrance.point])
                        .collect();
                    private += complete.len();
                    let free: BTreeSet<_> = complete
                        .iter()
                        .filter(|p| !fixtures.contains_key(p))
                        .map(|p| at(*p, z))
                        .collect();
                    assert_eq!(
                        free,
                        stack.reachable_cells(unit.entrance, |p| !doors.contains(&p))
                    );
                    for (room, prop) in [
                        (RoomKind::Living, PropRole::Cot),
                        (RoomKind::Bath, PropRole::Counter),
                        (RoomKind::Kitchen, PropRole::Counter),
                    ] {
                        assert!(
                            complete
                                .iter()
                                .any(|p| floor.cell(*p) == Some(FloorCellKind::Room(room))
                                    && fixtures.get(p) == Some(&prop))
                        );
                        if room != RoomKind::Living {
                            assert_eq!(
                                complete
                                    .iter()
                                    .filter(|p| floor.cell(**p) == Some(FloorCellKind::Room(room)))
                                    .count(),
                                6
                            );
                        }
                    }
                }
                if z == 0 {
                    assert_eq!(units.len(), 10);
                    assert_eq!(supported, 852);
                    assert!(private.abs_diff(480) <= 4);
                } else if z == building.storeys as i8 - 1 {
                    assert!(units.is_empty());
                    assert_eq!(supported, 7);
                } else {
                    assert_eq!(
                        (units.len(), private, supported, edged.len()),
                        (14, 686, 845, 30)
                    );
                }
            }
        }
    }
}

#[test]
fn adding_an_ordinary_floor_preserves_existing_addresses_and_beds() {
    let site = StudioSite {
        entrance: Point::new(51921, -212423),
        inward: Point::new(1, 0),
        units: 52,
    };
    let small = site.branched_plan(42);
    let big = StudioSite { units: 66, ..site }.branched_plan(42);
    assert_eq!(big.dwellings[..52], small.dwellings);
    let a = small.resolved_storeys.unwrap();
    let b = big.resolved_storeys.unwrap();
    assert_eq!(a.floors[..4], b.floors[..4]);
    assert_eq!(a.stairs, b.stairs[..4]);
    let beds = |i: usize| {
        b.floors[i]
            .props
            .iter()
            .filter(|p| p.role == PropRole::Cot)
            .map(|p| p.point)
            .collect::<BTreeSet<_>>()
    };
    for (below, changed) in [(1, 4), (2, 4), (3, 9)] {
        assert_eq!(b.floors[below].edges, b.floors[below + 1].edges);
        assert_eq!(beds(below).difference(&beds(below + 1)).count(), changed);
    }
}

#[test]
fn perpendicular_galleries_serve_broad_apartments_with_shorter_party_walls() {
    let site = StudioSite {
        entrance: Point::new(51921, -212423),
        inward: Point::new(1, 0),
        units: 52,
    };
    for seed in [42, 101, 343, 731, 271828] {
        let plan = site.branched_plan(seed);
        let floor = plan.resolved_storeys.as_ref().unwrap().floor(1).unwrap();
        let mut owners = BTreeMap::new();
        let mut aspects = Vec::new();
        for d in plan.dwellings.iter().filter(|d| d.entrance.level == 1) {
            let cells: Vec<_> = d.cells.iter().copied().chain([d.entrance.point]).collect();
            for &p in &cells {
                assert!(owners.insert(p, d.entrance.point).is_none());
            }
            let width = cells.iter().map(|p| p.x).max().unwrap()
                - cells.iter().map(|p| p.x).min().unwrap()
                + 1;
            let depth = cells.iter().map(|p| p.y).max().unwrap()
                - cells.iter().map(|p| p.y).min().unwrap()
                + 1;
            aspects.push(100 * width.max(depth) / width.min(depth));
        }
        aspects.sort_unstable();
        assert!((aspects[6] + aspects[7]) / 2 <= 155);
        let party = floor
            .edges
            .iter()
            .filter(|e| matches!((owners.get(&e.a),owners.get(&e.b)),(Some(a),Some(b)) if a!=b))
            .count();
        assert!(party <= 84);
        let common: BTreeSet<_> = floor
            .cells
            .iter()
            .filter(|c| c.kind == FloorCellKind::Room(RoomKind::Circulation))
            .map(|c| c.point)
            .collect();
        for (dx, dy) in [(1, 0), (0, 1)] {
            assert!(common.iter().any(|p| {
                (1..14).all(|n| common.contains(&Point::new(p.x + n * dx, p.y + n * dy)))
            }));
        }
    }
}
