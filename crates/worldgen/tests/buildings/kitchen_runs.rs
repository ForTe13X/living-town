use std::collections::{BTreeSet, VecDeque};
use worldgen::{
    BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    furnishing::kitchen::{KitchenRun, KitchenRunKind},
    regional::{
        HIGHSTREET_WINDOW_REGION_GENERATOR_VERSION as ARCHIVE,
        KITCHEN_WALL_RUN_REGION_GENERATOR_VERSION as CURRENT, RegionalWorld,
    },
    storeys::{FloorCellKind as Cell, FloorEdgeKind as Edge, FloorPlan, StoreyPosition},
};

const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn at(p: Point, (dx, dy): (i32, i32)) -> Point {
    Point::new(p.x + dx, p.y + dy)
}

fn plan(world: &RegionalWorld, id: Point) -> BuildingPlan {
    world
        .buildings_in_chunk(id.chunk())
        .into_iter()
        .find(|plan| plan.id == id)
        .expect("generated building")
}

fn floor(building: &BuildingPlan, level: i8) -> &FloorPlan {
    building
        .resolved_storeys
        .as_ref()
        .unwrap()
        .floor(level)
        .unwrap()
}

fn at_run(building: &BuildingPlan, level: i8, kitchen: Point) -> &KitchenRun {
    building
        .kitchen_runs(level)
        .iter()
        .find(|run| run.room == kitchen)
        .expect("room has a signed kitchen run")
}

fn reachable(floor: &FloorPlan, entrance: Point) -> BTreeSet<Point> {
    let is_open = |p| {
        floor.cell(p).is_some_and(Cell::walkable) && !floor.props.iter().any(|slot| slot.point == p)
    };
    assert!(is_open(entrance));
    let mut seen = BTreeSet::from([entrance]);
    let mut pending = VecDeque::from([entrance]);
    while let Some(p) = pending.pop_front() {
        for next in SIDES.map(|direction| at(p, direction)) {
            if is_open(next)
                && !matches!(
                    floor.edge_between(p, next).map(|edge| edge.kind),
                    Some(Edge::Wall | Edge::Window)
                )
                && seen.insert(next)
            {
                pending.push_back(next);
            }
        }
    }
    seen
}

fn verify_change(archive: &BuildingPlan, current: &BuildingPlan, entrance: StoreyPosition) {
    let before = floor(archive, entrance.level);
    let after = floor(current, entrance.level);
    assert_eq!(before.cells, after.cells);
    assert_eq!(before.edges, after.edges);
    assert!(archive.kitchen_runs(entrance.level).is_empty());
    let runs = current.kitchen_runs(entrance.level);
    assert!(!runs.is_empty());
    let mut reached = reachable(before, entrance.point);
    let mut new_slots = Vec::new();
    for run in runs {
        assert_eq!(after.cell(run.room), Some(Cell::Room(RoomKind::Kitchen)));
        for module in &run.modules {
            assert_eq!(
                at(module.point, SIDES[usize::from(module.facing)]),
                module.approach
            );
            assert_eq!(
                after.cell(module.approach),
                Some(Cell::Room(RoomKind::Kitchen))
            );
            let fixture = PropSlot {
                point: module.point,
                facing: module.facing,
                role: module.role,
            };
            assert!(after.props.contains(&fixture));
            if module.reused {
                assert!(before.props.contains(&fixture));
            } else {
                assert!(before.props.iter().all(|old| old.point != module.point));
                assert!(reached.remove(&module.point));
                assert!(before.props.iter().all(|slot| {
                    at(slot.point, SIDES[usize::from(slot.facing)]) != module.point
                }));
                assert!(SIDES.into_iter().all(|side| {
                    before
                        .edge_between(module.point, at(module.point, side))
                        .is_none_or(|e| e.kind != Edge::Window)
                }));
                new_slots.push(fixture);
            }
        }
    }
    assert_eq!(reachable(after, entrance.point), reached);
    assert!(
        runs.iter()
            .flat_map(|r| &r.modules)
            .all(|module| reached.contains(&module.approach))
    );
    assert_eq!(
        after.props.strip_prefix(before.props.as_slice()),
        Some(new_slots.as_slice())
    );
    if entrance.level == 0 {
        assert_eq!(
            current.props.strip_prefix(archive.props.as_slice()),
            Some(new_slots.as_slice())
        );
    }
}

#[test]
fn generated_homes_keep_signed_kitchen_access_and_fit_a_run_before_chunk_projection() {
    let original = RegionalWorld::with_version(42, ARCHIVE).unwrap();
    let current = RegionalWorld::with_version(42, CURRENT).unwrap();
    let detached = Point::new(63138, -212120);
    let old_turn = plan(&original, detached);
    let new_turn = plan(&current, detached);
    verify_change(
        &old_turn,
        &new_turn,
        StoreyPosition {
            level: 0,
            point: detached,
        },
    );
    let turn = at_run(&new_turn, 0, Point::new(63137, -212113));
    assert_eq!(turn.kind, KitchenRunKind::Return);
    assert_eq!(turn.corner, Some(Point::new(63142, -212111)));
    let corner = PropSlot {
        point: turn.corner.unwrap(),
        role: PropRole::Counter,
        facing: 0,
    };
    assert!(old_turn.props.contains(&corner) && new_turn.props.contains(&corner));
    assert!(turn.modules.iter().any(|m| !m.reused
        && m.role == PropRole::Shelf
        && m.point == Point::new(63142, -212113)
        && m.approach == Point::new(63141, -212113)));
    assert!(
        !new_turn
            .props
            .iter()
            .any(|p| p.point == Point::new(63142, -212112))
    );

    let omission = Point::new(62835, -212210);
    let no_fit = plan(&current, omission);
    assert_eq!(plan(&original, omission), no_fit);
    assert!(no_fit.kitchen_runs(0).is_empty());

    let lobby = Point::new(63114, -212303);
    let old_flat = plan(&original, lobby);
    let new_flat = plan(&current, lobby);
    for unit in &old_flat.dwellings {
        verify_change(&old_flat, &new_flat, unit.entrance);
        let [run] = new_flat.kitchen_runs(unit.entrance.level) else {
            panic!("one compact kitchen");
        };
        assert_eq!(run.kind, KitchenRunKind::Single);
        let [module] = run.modules.as_slice() else {
            panic!("the shallow strip can accept one new slot");
        };
        assert_eq!(module.role, PropRole::Shelf);
        assert!(!module.reused);
    }

    let seam = plan(&current, Point::new(62972, -212368));
    let mut crossed_chunk = false;
    for floor in &seam.resolved_storeys.as_ref().unwrap().floors {
        for run in seam.kitchen_runs(floor.level) {
            let chunks: BTreeSet<_> = run.modules.iter().map(|m| m.point.chunk()).collect();
            if chunks.len() > 1 {
                crossed_chunk = true;
                for chunk in chunks {
                    assert!(current.buildings_in_chunk(chunk).contains(&seam));
                }
            }
        }
    }
    assert!(crossed_chunk, "a real apartment run crosses a seam");
}

#[test]
fn broad_detached_kitchen_reuses_three_operating_addresses_in_a_straight_wall_run() {
    let original = RegionalWorld::with_version(731, ARCHIVE).unwrap();
    let current = RegionalWorld::with_version(731, CURRENT).unwrap();
    let id = Point::new(53743, -206245);
    let old = plan(&original, id);
    let new = plan(&current, id);
    verify_change(
        &old,
        &new,
        StoreyPosition {
            level: 0,
            point: id,
        },
    );
    let [run] = new.kitchen_runs(0) else {
        panic!("one broad kitchen run");
    };
    assert_eq!(run.kind, KitchenRunKind::Straight);
    assert_eq!(run.modules.len(), 4);
    assert!(
        new.props
            .iter()
            .all(|slot| slot.point != Point::new(53743, -206264))
    );
    assert!(run.modules.iter().all(|m| m.facing == 1));
    assert_eq!(run.modules.iter().filter(|m| m.reused).count(), 3);
    assert_eq!(
        run.modules.iter().map(|m| m.point).collect::<Vec<_>>(),
        (-206263..=-206260)
            .map(|y| Point::new(53743, y))
            .collect::<Vec<_>>()
    );
}
