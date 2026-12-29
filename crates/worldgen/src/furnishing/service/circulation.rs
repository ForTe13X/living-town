//! Can a person stay here while everyone else gets through?
//!
//! The input is a surveyed set of cells and the actual edges between
//! them. Beds, queues and overnight positions can ask the same question
//! without changing the underlying walkability of a floor.
use crate::Point;

#[derive(Default)]
struct Neighbours {
    slots: [usize; 4],
    count: usize,
}

impl Neighbours {
    fn iter(&self) -> std::slice::Iter<'_, usize> {
        self.slots[..self.count].iter()
    }
}

/// A short-lived survey. Reservations are local to an arrangement under
/// consideration. Live claims and time limits belong to the simulation.
pub struct Circulation<'a> {
    cells: &'a [Point],
    edges: Vec<Neighbours>,
    busy: Vec<bool>,
    seen: Vec<usize>,
    mark: usize,
    queue: Vec<usize>,
}

impl<'a> Circulation<'a> {
    /// Supply sorted distinct floor cells and a symmetric passage test.
    pub fn new(cells: &'a [Point], step: impl Fn(Point, Point) -> bool) -> Self {
        debug_assert!(cells.windows(2).all(|pair| pair[0] < pair[1]));
        let mut edges: Vec<_> = (0..cells.len()).map(|_| Neighbours::default()).collect();
        for (i, &p) in cells.iter().enumerate() {
            // Add both ends of each undirected edge exactly once.
            for (dx, dy) in [(0, 1), (1, 0)] {
                let (Some(x), Some(y)) = (p.x.checked_add(dx), p.y.checked_add(dy)) else {
                    continue;
                };
                let q = Point::new(x, y);
                if let Ok(j) = cells.binary_search(&q)
                    && step(p, q)
                {
                    for (a, b) in [(i, j), (j, i)] {
                        let list = &mut edges[a];
                        list.slots[list.count] = b;
                        list.count += 1;
                    }
                }
            }
        }
        Self {
            cells,
            busy: vec![false; cells.len()],
            seen: vec![0; cells.len()],
            mark: 0,
            queue: Vec::new(),
            edges,
        }
    }

    pub fn degree(&self, p: Point) -> usize {
        self.cells
            .binary_search(&p)
            .map_or(0, |i| self.edges[i].count)
    }

    /// Check one candidate without taking it.
    pub fn can_pause(&mut self, p: Point) -> bool {
        self.cells.binary_search(&p).is_ok_and(|i| self.permits(i))
    }

    /// Check the whole arrangement after each addition. Removing a cell
    /// must preserve both the open routes and a way out for every occupant.
    pub fn reserve(&mut self, p: Point) -> bool {
        let Ok(i) = self.cells.binary_search(&p) else {
            return false;
        };
        if !self.permits(i) {
            return false;
        }
        self.busy[i] = true;
        true
    }

    /// Could this whole group be occupied alongside the current
    /// reservations? Leave the survey unchanged on both success and
    /// failure, so another floor or a different arrangement can veto it.
    pub fn can_hold(&mut self, positions: &[Point]) -> bool {
        let mut accepted = 0;
        for &p in positions {
            if !self.reserve(p) {
                break;
            }
            accepted += 1;
        }
        for p in &positions[..accepted] {
            let i = self.cells.binary_search(p).expect("reserved cell");
            self.busy[i] = false;
        }
        accepted == positions.len()
    }

    // Only neighbours of the removed vertex can lose connectivity.
    // Reuse one walk buffer and stop as soon as all those exits meet.
    fn permits(&mut self, i: usize) -> bool {
        if self.busy[i]
            || self.edges[i]
                .iter()
                .any(|&k| self.busy[k] && !self.edges[k].iter().any(|&j| j != i && !self.busy[j]))
        {
            return false;
        }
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
                for &next in self.edges[here].iter() {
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
    fn trying_a_group_preserves_only_the_existing_reservations() {
        let p = Point::new;
        let cells = [
            p(0, 0),
            p(0, 1),
            p(0, 2),
            p(1, 0),
            p(1, 1),
            p(1, 2),
            p(2, 0),
            p(2, 1),
            p(2, 2),
        ];
        let mut graph = Circulation::new(&cells, |_, _| true);
        assert!(graph.reserve(p(0, 0)));
        let can_pause = cells.map(|p| graph.can_pause(p));
        for a in cells {
            for b in cells {
                for c in cells {
                    let mut witness = Circulation::new(&cells, |_, _| true);
                    assert!(witness.reserve(p(0, 0)));
                    let group = [a, b, c];
                    let expected = group.into_iter().all(|p| witness.reserve(p));
                    assert_eq!(graph.can_hold(&group), expected, "{group:?}");
                    assert_eq!(cells.map(|p| graph.can_pause(p)), can_pause);
                }
            }
        }
    }

    #[test]
    fn a_second_occupant_cannot_seal_a_corner_or_remove_the_detour() {
        let p = Point::new;
        let mut cells = [p(0, 0), p(0, 1), p(1, 0), p(1, 1), p(2, 1)];
        cells.sort_unstable();
        let mut floor = Circulation::new(&cells, |_, _| true);
        assert_eq!(floor.degree(p(0, 0)), 2);
        assert!(!floor.can_pause(p(1, 1)));
        assert!(floor.can_pause(p(1, 0)));
        assert!(floor.reserve(p(0, 1)));
        assert!(!floor.reserve(p(0, 1)));
        assert!(!floor.reserve(p(1, 0)));
        assert!(floor.reserve(p(0, 0)));
        assert!(
            !floor.reserve(p(1, 0)),
            "leave the first corner occupant an exit"
        );
        assert!(!floor.reserve(p(3, 1)));
    }

    #[test]
    fn a_wall_is_not_a_shortcut_and_disconnected_rooms_stay_independent() {
        let p = Point::new;
        let mut cells = [p(-1, -1), p(-1, 0), p(0, -1), p(0, 0), p(3, 3), p(4, 3)];
        cells.sort_unstable();
        let mut floor = Circulation::new(&cells, |a, b| a.y != 0 || b.y != 0);
        assert!(!floor.reserve(p(0, -1)));
        assert!(floor.reserve(p(-1, 0)));
        assert!(floor.reserve(p(3, 3)));
        assert!(!floor.reserve(p(4, 3)));
    }
}
