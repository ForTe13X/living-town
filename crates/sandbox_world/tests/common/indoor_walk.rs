use super::venue_walk;
use sandbox_world::Sandbox;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use worldgen::{
    Point,
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan, StoreyPosition},
};

// A candidate is reached through actual open passages and operable doors.
// Static chairs, stock furniture, closed private locks and solid edge partitions are respected.
pub fn paths(world: &Sandbox, floor: &FloorPlan) -> BTreeMap<Point, Point> {
    paths_from(world, floor, world.player())
}

/// Reachable interior squares when entering at a given actual threshold.
pub fn paths_from(world: &Sandbox, floor: &FloorPlan, start: Point) -> BTreeMap<Point, Point> {
    let mut previous = BTreeMap::from([(start, start)]);
    let mut queue = VecDeque::from([start]);
    let occupied: BTreeSet<_> = floor
        .props
        .iter()
        .map(|s| s.point)
        .chain(
            world
                .inhabitants()
                .iter()
                .filter(|n| n.at.level == floor.level)
                .map(|n| n.at.point),
        )
        .collect();
    while let Some(at) = queue.pop_front() {
        for p in venue_walk::adjacent(at) {
            if previous.contains_key(&p)
                || occupied.contains(&p)
                || !floor.cell(p).is_some_and(|c| c.walkable())
            {
                continue;
            }
            let openable = match floor.edge_between(at, p).map(|e| e.kind) {
                Some(FloorEdgeKind::Wall | FloorEdgeKind::Window) => false,
                Some(FloorEdgeKind::Door { anchor }) => !world.door_locked_at(StoreyPosition {
                    point: anchor,
                    level: floor.level,
                }),
                None => {
                    floor.cell(p) == Some(FloorCellKind::Door)
                        && !world.door_locked_at(StoreyPosition {
                            point: p,
                            level: floor.level,
                        })
                }
            };
            if openable || world.can_step_between(at, p) {
                previous.insert(p, at);
                queue.push_back(p);
            }
        }
    }
    previous
}

pub fn path_to(route: &BTreeMap<Point, Point>, mut p: Point) -> Vec<Point> {
    let mut path = Vec::new();
    while route[&p] != p {
        path.push(p);
        p = route[&p];
    }
    path.reverse();
    path
}
