use sandbox_world::{ActionResult, Sandbox};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use worldgen::{
    Point,
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan, StoreyPosition},
};

pub fn adjacent(p: Point) -> [Point; 4] {
    [
        Point::new(p.x, p.y - 1),
        Point::new(p.x + 1, p.y),
        Point::new(p.x, p.y + 1),
        Point::new(p.x - 1, p.y),
    ]
}

// Follow the structural map, opening each ordinary door from an adjacent
// tile, while letting the sandbox adjudicate every actual movement.
pub fn walk(world: &mut Sandbox, floor: &FloorPlan, goal: Point) {
    let route = route(world, floor, goal)
        .unwrap_or_else(|| panic!("no route {:?} → {goal:?}", world.player()));
    follow(world, &route);
}

pub fn route(world: &Sandbox, floor: &FloorPlan, goal: Point) -> Option<Vec<Point>> {
    let start = world.player();
    let mut queue = VecDeque::from([start]);
    let mut previous = BTreeMap::from([(start, start)]);
    let occupied: BTreeSet<_> = world
        .inhabitants()
        .iter()
        .map(|p| p.at.point)
        .chain(floor.props.iter().map(|p| p.point))
        .collect();
    while let Some(p) = queue.pop_front() {
        if p == goal {
            break;
        }
        for next in adjacent(p) {
            if !previous.contains_key(&next)
                && !occupied.contains(&next)
                && !world.stair_side_blocks(p, next)
                && floor.cell(next).is_some_and(FloorCellKind::walkable)
            {
                let openable = match floor.edge_between(p, next).map(|e| e.kind) {
                    Some(FloorEdgeKind::Wall | FloorEdgeKind::Window) => false,
                    Some(FloorEdgeKind::Door { anchor }) => !world.door_locked_at(StoreyPosition {
                        point: anchor,
                        level: floor.level,
                    }),
                    None => {
                        floor.cell(next) == Some(FloorCellKind::Door)
                            && !world.door_locked_at(StoreyPosition {
                                point: next,
                                level: floor.level,
                            })
                    }
                };
                if openable || world.can_step_between(p, next) {
                    previous.insert(next, p);
                    queue.push_back(next);
                }
            }
        }
    }
    previous.get(&goal)?;
    let mut route = vec![];
    let mut p = goal;
    while p != start {
        route.push(p);
        p = previous[&p];
    }
    route.reverse();
    Some(route)
}

pub fn follow(world: &mut Sandbox, route: &[Point]) {
    for &next in route {
        let p = world.player();
        if !world.can_step_between(p, next) {
            assert_eq!(world.interact(next), ActionResult::DoorOpened);
        }
        assert!(world.step(next.x - p.x, next.y - p.y));
    }
}
