use std::collections::BTreeSet;

use crate::Point;

/// Test the circular projected envelope against every one-metre cell it touches.
pub(super) fn envelope_clear(p: Point, radius_dm: i32, allowed: impl Fn(Point) -> bool) -> bool {
    let extent = (radius_dm + 5) / 10;
    for y in -extent..=extent {
        for x in -extent..=extent {
            if cell_gap_squared(x, y) <= radius_dm * radius_dm
                && !allowed(Point::new(p.x + x, p.y + y))
            {
                return false;
            }
        }
    }
    true
}

/// Squared decimetres to the closest protected cell edge, capped at 2.5 m.
pub(super) fn clearance_squared(p: Point, allowed: impl Fn(Point) -> bool) -> i32 {
    let mut nearest = 625;
    for y in -3..=3 {
        for x in -3..=3 {
            let gap = cell_gap_squared(x, y);
            if gap < nearest && !allowed(Point::new(p.x + x, p.y + y)) {
                nearest = gap;
            }
        }
    }
    nearest
}

fn cell_gap_squared(x: i32, y: i32) -> i32 {
    (10 * x.abs() - 5).max(0).pow(2) + (10 * y.abs() - 5).max(0).pow(2)
}

/// Collect four-connected bed cells in a stable order across chunk boundaries.
pub(super) fn beds(points: impl IntoIterator<Item = Point>) -> Vec<Vec<Point>> {
    let mut pending: BTreeSet<_> = points.into_iter().collect();
    let mut beds = Vec::new();
    while let Some(start) = pending.pop_first() {
        let mut bed = Vec::new();
        let mut frontier = vec![start];
        while let Some(p) = frontier.pop() {
            bed.push(p);
            for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                let next = Point::new(p.x + dx, p.y + dy);
                if pending.remove(&next) {
                    frontier.push(next);
                }
            }
        }
        beds.push(bed);
    }
    beds
}
