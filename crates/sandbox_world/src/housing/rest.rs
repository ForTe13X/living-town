//! A good place to spawn or stand is not always a good place to sleep.
//! Fit the whole household together, keeping paths to the door, services
//! and the free side of every earlier bed open throughout the night.
use super::{HOUSEHOLD_CAPACITY, HomeFloor, Point, StoreyPosition};
use smallvec::SmallVec;

impl HomeFloor {
    pub(crate) fn rest_for(&self, member: usize) -> Option<StoreyPosition> {
        // A save from before capacity checks can already contain a large
        // family in a small flat. Preserve its lease and give the overflow
        // distinct remaining positions within the same private floor.
        self.rest
            .get(member)
            .copied()
            .or_else(|| {
                self.points
                    .iter()
                    .filter(|p| !self.rest.contains(p))
                    .nth(member.saturating_sub(self.rest.len()))
                    .copied()
            })
            .map(|point| StoreyPosition {
                point,
                level: self.level,
            })
    }

    pub(super) fn with_rest(
        mut self,
        rank: impl Fn(Point) -> Option<u8>,
        step: impl Fn(Point, Point) -> bool,
    ) -> Self {
        let mut graph = Vec::with_capacity(self.points.len());
        let mut options = Vec::with_capacity(self.points.len());
        for (i, &p) in self.points.iter().enumerate() {
            let mut edges = SmallVec::<[usize; 4]>::new();
            for (dx, dy) in [(0, 1), (0, -1), (1, 0), (-1, 0)] {
                let q = Point::new(p.x + dx, p.y + dy);
                if let Ok(j) = self.points.binary_search(&q)
                    && step(p, q)
                {
                    edges.push(j);
                }
            }
            if let Some(priority) = rank(p) {
                options.push((priority, edges.len(), i));
            }
            graph.push(edges);
        }
        // Prefer the side of a room to its centre. Stable point order is
        // the final tie break, including when rebuilding a loaded home.
        // One long-lived standing position (including the pantry or a
        // returning household member) must not sever the only passage to
        // another room. A fixture anchor is not necessarily safe to occupy.
        let mut graph = Circulation::new(graph);
        self.passages = (0..self.points.len())
            .filter(|&i| !graph.can_pause(i))
            .map(|i| self.points[i])
            .collect();

        options.sort_unstable();
        let mut sleepers = SmallVec::<[usize; HOUSEHOLD_CAPACITY]>::new();
        for (_, _, i) in options {
            if !graph.can_pause(i) {
                continue;
            }
            graph.busy[i] = true;
            if !sleepers.iter().all(|&s| graph.has_exit(s)) {
                graph.busy[i] = false;
                continue;
            }
            sleepers.push(i);
            if sleepers.len() == HOUSEHOLD_CAPACITY {
                break;
            }
        }
        self.rest = sleepers.into_iter().map(|i| self.points[i]).collect();
        self
    }
}

/// Local articulation tests share one traversal buffer. Only neighbours of
/// the removed vertex can lose connectivity, so stop once they meet again.
struct Circulation {
    edges: Vec<SmallVec<[usize; 4]>>,
    busy: Vec<bool>,
    seen: Vec<usize>,
    mark: usize,
    queue: Vec<usize>,
}

impl Circulation {
    fn new(edges: Vec<SmallVec<[usize; 4]>>) -> Self {
        Self {
            busy: vec![false; edges.len()],
            seen: vec![0; edges.len()],
            mark: 0,
            queue: Vec::new(),
            edges,
        }
    }

    fn has_exit(&self, i: usize) -> bool {
        self.edges[i].iter().any(|&j| !self.busy[j])
    }

    fn can_pause(&mut self, i: usize) -> bool {
        let mut exits = self.edges[i].iter().copied().filter(|&v| !self.busy[v]);
        let Some(first) = exits.next() else {
            return false;
        };
        self.mark += 1;
        self.seen[first] = self.mark;
        self.queue.clear();
        self.queue.push(first);
        let mut cursor = 0;
        for target in exits {
            while self.seen[target] != self.mark && cursor < self.queue.len() {
                let here = self.queue[cursor];
                cursor += 1;
                for &next in &self.edges[here] {
                    if next != i && !self.busy[next] && self.seen[next] != self.mark {
                        self.seen[next] = self.mark;
                        self.queue.push(next);
                    }
                }
            }
            if self.seen[target] != self.mark {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sleeping_family_preserves_the_only_passage_and_each_wake_route() {
        // Both rooms share the one-cell throat at (3,1). Treat it as a
        // preferred bed to exercise the topology check independently.
        let mut cells = vec![Point::new(3, 1)];
        for x in [0, 1, 2, 4, 5, 6] {
            for y in 0..3 {
                cells.push(Point::new(x, y));
            }
        }
        let floor =
            HomeFloor::from_points(3, cells).with_rest(|p| Some(u8::from(p.x != 3)), |_, _| true);
        assert_eq!(floor.rest.len(), HOUSEHOLD_CAPACITY);
        assert!(!floor.rest.contains(&Point::new(3, 1)));
        assert!(floor.passages.contains(&Point::new(3, 1)));
        assert!(!floor.passages.contains(&Point::new(1, 1)));
        for &bed in floor.rest.iter() {
            assert!(
                floor
                    .points
                    .iter()
                    .any(|&q| !floor.rest.contains(&q) && crate::cardinal_neighbors(bed, q))
            );
        }
        let mut open = vec![Point::new(3, 1)];
        let mut cursor = 0;
        while cursor < open.len() {
            for &q in floor.points.iter() {
                if !floor.rest.contains(&q)
                    && !open.contains(&q)
                    && crate::cardinal_neighbors(open[cursor], q)
                {
                    open.push(q);
                }
            }
            cursor += 1;
        }
        assert_eq!(open.len() + floor.rest.len(), floor.points.len());
    }
}
