use super::{indoor_walk, venue_walk};
use sandbox_world::Sandbox;
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BinaryHeap},
};
use worldgen::{Point, Terrain, storeys::StoreyPosition};
pub fn dist(p: Point, q: Point) -> u32 {
    p.x.abs_diff(q.x) + p.y.abs_diff(q.y)
}
pub fn street_path(w: &Sandbox, to: Point) -> Option<Vec<Point>> {
    let start = w.player();
    let mut prev = BTreeMap::from([(start, start)]);
    let mut costs = BTreeMap::from([(start, 0)]);
    let mut q = BinaryHeap::from([Reverse((dist(start, to), 0, start))]);
    while let Some(Reverse((_, n, p))) = q.pop() {
        if p == to {
            return Some(indoor_walk::path_to(&prev, to));
        }
        if n > costs[&p] || n > dist(start, to) + 65 {
            continue;
        }
        for b in venue_walk::adjacent(p) {
            if b == to || w.tile(b).terrain != Terrain::Floor && w.can_step_between(p, b) {
                let cost = n + 1;
                if costs.get(&b).is_some_and(|&old| old <= cost) {
                    continue;
                }
                if b == to && w.door_locked_at(StoreyPosition { point: b, level: 0 }) {
                    continue;
                }
                costs.insert(b, cost);
                prev.insert(b, p);
                q.push(Reverse((cost + dist(b, to), cost, b)));
            }
        }
    }
    None
}
