use std::collections::{BTreeSet, VecDeque};
use worldgen::{
    Point, PropRole,
    regional::{
        FactoryMachineKind, FactorySector, MILL_GALLERY_REGION_GENERATOR_VERSION, RegionalWorld,
        TWIN_CINEMA_REGION_GENERATOR_VERSION,
    },
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan, StoreyPosition},
};

fn neighbors(p: Point) -> impl Iterator<Item = Point> {
    [(-1, 0), (1, 0), (0, -1), (0, 1)]
        .map(|(x, y)| Point::new(p.x + x, p.y + y))
        .into_iter()
}

fn reachable(floor: &FloorPlan, start: Point, pass_gallery_chairs: bool) -> BTreeSet<Point> {
    let fixtures: BTreeSet<_> = floor
        .props
        .iter()
        .filter(|p| !pass_gallery_chairs || p.role != PropRole::Chair)
        .map(|p| p.point)
        .collect();
    let mut seen = BTreeSet::from([start]);
    let mut todo = VecDeque::from([start]);
    while let Some(p) = todo.pop_front() {
        for q in neighbors(p) {
            if !fixtures.contains(&q)
                && floor.cell(q).is_some_and(FloorCellKind::walkable)
                && !floor
                    .edge_between(p, q)
                    .is_some_and(|e| e.kind == FloorEdgeKind::Wall)
                && seen.insert(q)
            {
                todo.push_back(q);
            }
        }
    }
    seen
}

#[test]
fn fitted_galleries_have_two_clear_flights_guarded_voids_and_a_view_of_a_real_machine() {
    let mut facings = BTreeSet::new();
    for (seed, expected) in [(191, 4), (57241, 2), (42, 0)] {
        let a = RegionalWorld::with_version(seed, TWIN_CINEMA_REGION_GENERATOR_VERSION).unwrap();
        let b = RegionalWorld::with_version(seed, MILL_GALLERY_REGION_GENERATOR_VERSION).unwrap();
        assert_eq!(a.industrial_sites().len(), b.industrial_sites().len());
        let mut fits = 0;
        for (&old, &new) in a.industrial_sites().iter().zip(b.industrial_sites()) {
            assert!(old.mill_gallery().is_none());
            let old_plan = old.plan();
            let new_plan = new.plan();
            let Some(g) = new.mill_gallery() else {
                assert_eq!(old, new);
                assert_eq!(old_plan, new_plan);
                continue;
            };
            fits += 1;
            facings.insert(new.forward);
            assert_eq!(new.factory, Some(FactorySector::WoodProducts));
            assert_eq!(new.id, old.id);
            assert_eq!(new.loading_door, old.loading_door);
            assert_eq!(new.stockroom_door, old.stockroom_door);
            assert_eq!(
                new.tiles().collect::<Vec<_>>(),
                old.tiles().collect::<Vec<_>>()
            );
            assert_eq!(
                new.machines().collect::<Vec<_>>(),
                old.machines().collect::<Vec<_>>()
            );
            let levels = new_plan.resolved_storeys.as_ref().unwrap();
            let grade = levels.floor(0).unwrap();
            assert_eq!(
                Some(grade),
                old_plan.resolved_storeys.as_ref().unwrap().floor(0)
            );
            assert_eq!(new_plan.storeys, 3);
            let first = g.stairs()[0];
            let upper = g.stairs()[1];
            assert_eq!(levels.stairs, g.stairs());
            let from_road = reachable(grade, new.id, false);
            for p in [first.lower.point, new.loading_door, new.stockroom_door]
                .into_iter()
                .chain(new.machines().map(|m| m.operator))
            {
                assert!(from_road.contains(&p));
            }
            let direction = |s: worldgen::storeys::StairFlight| {
                (
                    s.upper.point.x - s.lower.point.x,
                    s.upper.point.y - s.lower.point.y,
                )
            };
            let (ax, ay) = direction(first);
            let (bx, by) = direction(upper);
            assert_eq!(ax * bx + ay * by, 0);
            for flight in g.stairs() {
                let lower = levels.floor(flight.lower.level).unwrap();
                let floor = levels.floor(flight.upper.level).unwrap();
                assert_eq!(levels.stair_at(flight.lower, true), Some(flight.upper));
                assert_eq!(levels.stair_at(flight.upper, false), Some(flight.lower));
                assert!(
                    flight
                        .treads
                        .into_iter()
                        .all(|p| lower.cell(p).is_some_and(FloorCellKind::walkable)
                            && floor.cell(p) == Some(FloorCellKind::Opening))
                );
                assert!(
                    !g.rail_neighbors(flight.upper)
                        .any(|q| q == flight.treads[2])
                );
                let free = reachable(floor, flight.upper.point, true);
                let top = floor.level == 2;
                assert_eq!(free.len(), if top { 12 } else { 60 });
                let position = |point| StoreyPosition {
                    point,
                    level: floor.level,
                };
                assert_eq!(
                    floor
                        .cells
                        .iter()
                        .filter(|c| g.supports(position(c.point)))
                        .count(),
                    if top { 12 } else { 66 }
                );
                assert!(floor.cells.iter().all(|c| g.in_room(position(c.point))));
                assert!(
                    floor
                        .cells
                        .iter()
                        .all(|c| g.supports(position(c.point)) == c.kind.walkable()
                            && g.is_opening(position(c.point))
                                == (c.kind == FloorCellKind::Opening))
                );
                let rail_count: usize = floor
                    .cells
                    .iter()
                    .map(|c| g.rail_neighbors(position(c.point)).count())
                    .sum();
                if top {
                    assert_eq!(floor.cells.len(), 15);
                    assert_eq!(rail_count, 3);
                } else {
                    assert_eq!(reachable(floor, flight.upper.point, false).len(), 56);
                    let tables: BTreeSet<_> = g.tables().into_iter().flatten().collect();
                    let chairs: Vec<_> = floor
                        .props
                        .iter()
                        .filter(|p| p.role == PropRole::Chair)
                        .collect();
                    assert_eq!(tables.len(), 4);
                    assert_eq!(chairs.len(), 4);
                    assert_eq!(
                        floor
                            .props
                            .iter()
                            .filter(|p| p.role == PropRole::Table)
                            .map(|p| p.point)
                            .collect::<BTreeSet<_>>(),
                        tables
                    );
                    assert_eq!(
                        floor
                            .props
                            .iter()
                            .filter(|p| p.role == PropRole::Shelf)
                            .map(|p| p.point)
                            .collect::<BTreeSet<_>>(),
                        BTreeSet::from(g.rack())
                    );
                    let mut clear = 0;
                    let mut occupied = 0;
                    let mut lookouts = 0;
                    for chair in chairs {
                        let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][chair.facing as usize];
                        let facing = Point::new(chair.point.x + dx, chair.point.y + dy);
                        lookouts += usize::from(
                            g.rail_neighbors(position(chair.point)).any(|q| q == facing),
                        );
                        for q in neighbors(chair.point) {
                            clear += usize::from(free.contains(&q));
                            occupied += usize::from(tables.contains(&q));
                        }
                    }
                    assert_eq!((clear, occupied, lookouts), (12, 2, 2));
                    assert!(free.contains(&upper.lower.point));
                    assert!(free.contains(&g.overlook().point));
                    assert!((27..=33).contains(&rail_count));
                }
                for c in floor.cells.iter().filter(|c| c.kind.walkable()) {
                    let at = position(c.point);
                    for n in neighbors(at.point).filter(|&n| g.is_opening(position(n))) {
                        let rail = g.rail_neighbors(at).any(|q| q == n);
                        let wall = floor
                            .edge_between(at.point, n)
                            .is_some_and(|e| e.kind == FloorEdgeKind::Wall);
                        let stair = flight.upper == at && flight.treads[2] == n;
                        assert_eq!(
                            usize::from(rail) + usize::from(wall) + usize::from(stair),
                            1
                        );
                    }
                }
            }
            let saw = g.machine_below();
            assert_eq!(saw.kind, FactoryMachineKind::HeadSaw);
            assert!(neighbors(g.overlook().point).any(|p| p == saw.anchor));
            assert!(g.is_opening(StoreyPosition {
                point: saw.anchor,
                level: 1
            }));
            assert_eq!(b.building_id_at(saw.operator), Some(new.id));
            assert!(b.buildings_in_chunk(saw.anchor.chunk()).contains(&new_plan));
        }
        assert_eq!(fits, expected);
    }
    assert_eq!(facings.len(), 4);
}
