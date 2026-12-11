use super::offset;
use std::collections::BTreeSet;
use worldgen::{
    Point,
    storeys::{FloorEdgeKind as Kind, StoreyPosition as At},
};

pub(super) fn at(point: Point, level: i8) -> At {
    At { point, level }
}

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

/// Minimize operated architectural thresholds, then cardinal distance. Fixtures,
/// windows, landings and the set of permitted public gates come from the plan.
pub(super) struct Graph<'a> {
    pub(super) stack: &'a worldgen::storeys::BuildingStoreys,
    pub(super) furnishings: BTreeSet<At>,
    portals: BTreeSet<At>,
    pub(super) stairs: HashMap<At, Vec<At>>,
}
impl<'a> Graph<'a> {
    pub(super) fn new(
        stack: &'a worldgen::storeys::BuildingStoreys,
        portals: BTreeSet<At>,
    ) -> Self {
        let furnishings = stack
            .floors
            .iter()
            .flat_map(|f| f.props.iter().map(|p| at(p.point, f.level)))
            .collect();
        let mut stairs = HashMap::<At, Vec<At>>::new();
        for s in &stack.stairs {
            stairs.entry(s.lower).or_default().push(s.upper);
            stairs.entry(s.upper).or_default().push(s.lower);
        }
        Self {
            stack,
            furnishings,
            portals,
            stairs,
        }
    }
    pub(super) fn route(&self, start: At, end: At) -> Option<Vec<At>> {
        let mut open = BinaryHeap::from([Reverse((0u32, start))]);
        let mut best = HashMap::from([(start, (0u32, start))]);
        while let Some(Reverse((cost, p))) = open.pop() {
            if best[&p].0 != cost {
                continue;
            }
            if p == end {
                let mut path = vec![end];
                let mut v = end;
                while v != start {
                    v = best[&v].1;
                    path.push(v);
                }
                path.reverse();
                return Some(path);
            }
            let floor = self.stack.floor(p.level)?;
            let mut consider = |to, new_cost| {
                if best.get(&to).is_none_or(|(old, _)| new_cost < *old) {
                    best.insert(to, (new_cost, p));
                    open.push(Reverse((new_cost, to)));
                }
            };
            for (x, y) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                let q = at(offset(p.point, x, y), p.level);
                if !floor.cell(q.point).is_some_and(|c| c.walkable())
                    || self.furnishings.contains(&q)
                {
                    continue;
                }
                let step = match floor.edge_between(p.point, q.point).map(|e| e.kind) {
                    None => 1,
                    Some(Kind::Door { anchor }) if self.portals.contains(&at(anchor, p.level)) => {
                        10001
                    }
                    _ => continue,
                };
                consider(q, cost + step);
            }
            if let Some(next) = self.stairs.get(&p) {
                for &q in next {
                    consider(q, cost + 5);
                }
            }
        }
        None
    }
}
