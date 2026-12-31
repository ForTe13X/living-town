//! Consolidated integer/grid geometry primitives shared across `worldgen`.

use crate::Point;

/// Cardinal directions in clockwise order starting North: `(dx, dy)` where North is `(0, -1)`.
pub const CARDINAL: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

/// Cardinal directions as `(i32, i32)` tuples in clockwise order starting North.
pub const CARDINAL_TUPLES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

/// Cardinal unit offsets as `Point`s in clockwise order starting North.
pub const CARDINAL_POINTS: [Point; 4] = [
    Point::new(0, -1),
    Point::new(1, 0),
    Point::new(0, 1),
    Point::new(-1, 0),
];

/// Advance `point` by one cardinal tile in clockwise quarter-turn `facing` (`0=N, 1=E, 2=S, 3=W`).
/// Wraps `facing` modulo 4 so malformed facing indices never panic.
#[inline]
pub const fn cardinal_step(point: Point, facing: u8) -> Point {
    let [dx, dy] = CARDINAL[(facing as usize) & 3];
    Point::new(point.x + dx, point.y + dy)
}

/// Map a unit cardinal offset `(dx, dy)` to its clockwise facing index (`0=N, 1=E, 2=S, 3=W`).
#[inline]
pub const fn facing_from_delta(dx: i32, dy: i32) -> Option<u8> {
    match (dx, dy) {
        (0, -1) => Some(0),
        (1, 0) => Some(1),
        (0, 1) => Some(2),
        (-1, 0) => Some(3),
        _ => None,
    }
}

/// Map two cardinally adjacent points (`from -> to`) to the clockwise facing index (`0..=3`).
#[inline]
pub const fn facing_between(from: Point, to: Point) -> Option<u8> {
    facing_from_delta(to.x.saturating_sub(from.x), to.y.saturating_sub(from.y))
}

/// Orthogonal local coordinate frame anchored at `origin` with unit cardinal `forward`.
///
/// `right` is 90 degrees clockwise from `forward` in screen/world-XY coordinates (`y` south):
/// `right = [-forward[1], forward[0]]`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LocalFrame {
    pub origin: Point,
    pub forward: [i32; 2],
    pub right: [i32; 2],
}

impl LocalFrame {
    #[inline]
    pub const fn new(origin: Point, forward: [i32; 2]) -> Self {
        Self {
            origin,
            forward,
            right: [-forward[1], forward[0]],
        }
    }

    #[inline]
    pub const fn from_facing(origin: Point, facing: u8) -> Self {
        let forward = CARDINAL[(facing as usize) & 3];
        Self::new(origin, forward)
    }

    /// Maps `(along, right_offset)` in local frame coordinates to a world `Point`.
    #[inline]
    pub const fn to_world(self, along: i32, right: i32) -> Point {
        Point::new(
            self.origin.x + self.forward[0] * along + self.right[0] * right,
            self.origin.y + self.forward[1] * along + self.right[1] * right,
        )
    }

    /// Maps a world `Point` to `(along, right_offset)` in local frame coordinates.
    #[inline]
    pub const fn to_local(self, world: Point) -> (i32, i32) {
        let dx = world.x - self.origin.x;
        let dy = world.y - self.origin.y;
        (
            dx * self.forward[0] + dy * self.forward[1],
            dx * self.right[0] + dy * self.right[1],
        )
    }

    /// Clockwise quarter-turn facing index (`0=N, 1=E, 2=S, 3=W`).
    #[inline]
    pub const fn facing_index(self) -> u8 {
        match self.forward {
            [0, -1] => 0,
            [1, 0] => 1,
            [0, 1] => 2,
            [-1, 0] => 3,
            _ => 0,
        }
    }
}

#[inline]
pub const fn distance_squared(a: Point, b: Point) -> i64 {
    let dx = (a.x as i64) - (b.x as i64);
    let dy = (a.y as i64) - (b.y as i64);
    dx * dx + dy * dy
}

#[inline]
pub fn distance(a: Point, b: Point) -> u64 {
    distance_squared(a, b).isqrt() as u64
}

/// Inclusive-min, exclusive-max bounds for two points with optional `margin`.
#[inline]
pub fn bounds_with_margin(a: Point, b: Point, margin: i32) -> (Point, Point) {
    (
        Point::new(a.x.min(b.x) - margin, a.y.min(b.y) - margin),
        Point::new(a.x.max(b.x) + margin + 1, a.y.max(b.y) + margin + 1),
    )
}

/// Inclusive min and max `(min, max)` over an iterator of points.
pub fn bounds(points: impl IntoIterator<Item = Point>) -> Option<(Point, Point)> {
    let mut iter = points.into_iter();
    let first = iter.next()?;
    let (mut min_x, mut min_y) = (first.x, first.y);
    let (mut max_x, mut max_y) = (first.x, first.y);
    for p in iter {
        min_x = min_x.min(p.x);
        min_y = min_y.min(p.y);
        max_x = max_x.max(p.x);
        max_y = max_y.max(p.y);
    }
    Some((Point::new(min_x, min_y), Point::new(max_x, max_y)))
}

#[inline]
pub const fn rect_intersects(a_min: Point, a_max: Point, b_min: Point, b_max: Point) -> bool {
    a_min.x < b_max.x && a_min.y < b_max.y && a_max.x > b_min.x && a_max.y > b_min.y
}

#[inline]
pub fn in_corridor(point: Point, from: Point, to: Point, radius: i32) -> bool {
    let [dx, dy] = [i64::from(to.x - from.x), i64::from(to.y - from.y)];
    let [px, py] = [i64::from(point.x - from.x), i64::from(point.y - from.y)];
    let projection = dx * px + dy * py;
    let length = dx * dx + dy * dy;
    let radius_squared = i64::from(radius).pow(2);
    if projection <= 0 {
        distance_squared(point, from) <= radius_squared
    } else if projection >= length {
        distance_squared(point, to) <= radius_squared
    } else {
        i128::from(dx * py - dy * px).pow(2) <= i128::from(radius_squared) * i128::from(length)
    }
}

/// Conservative test for any covered point in the inclusive rectangle.
/// A negative result proves clearance. A hit near a rounded endpoint
/// still needs the exact point or footprint test.
pub(crate) fn corridor_near_rect(
    from: Point,
    to: Point,
    radius: i32,
    min: Point,
    last: Point,
) -> bool {
    let min = Point::new(min.x - radius, min.y - radius);
    let last = Point::new(last.x + radius, last.y + radius);
    if from.x.max(to.x) < min.x
        || from.x.min(to.x) > last.x
        || from.y.max(to.y) < min.y
        || from.y.min(to.y) > last.y
    {
        return false;
    }
    // A square expansion encloses the round reserve. After the axis bounds,
    // test the segment's normal against the rectangle's projection interval.
    let dx = i64::from(to.x - from.x);
    let dy = i64::from(to.y - from.y);
    let center =
        dx * i64::from(min.y + last.y - 2 * from.y) - dy * i64::from(min.x + last.x - 2 * from.x);
    let support = dx.abs() * i64::from(last.y - min.y) + dy.abs() * i64::from(last.x - min.x);
    center.abs() <= support
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_frame_roundtrips_all_four_orientations() {
        let origin = Point::new(-17, 42);
        for facing in 0..4u8 {
            let frame = LocalFrame::from_facing(origin, facing);
            assert_eq!(frame.facing_index(), facing);
            for along in -4..=4 {
                for right in -3..=3 {
                    let world = frame.to_world(along, right);
                    assert_eq!(frame.to_local(world), (along, right));
                }
            }
        }
    }

    #[test]
    fn bounds_and_corridor_work_across_signed_coordinates() {
        let b = bounds([Point::new(-5, 3), Point::new(2, -8), Point::new(0, 0)]).unwrap();
        assert_eq!(b, (Point::new(-5, -8), Point::new(2, 3)));
        assert!(in_corridor(
            Point::new(0, 1),
            Point::new(-10, 0),
            Point::new(10, 0),
            2
        ));
        assert!(!in_corridor(
            Point::new(0, 3),
            Point::new(-10, 0),
            Point::new(10, 0),
            2
        ));
    }

    #[test]
    fn rectangle_test_never_skips_a_covered_tile() {
        let min = Point::new(-15, -7);
        for last in [min, Point::new(1, 8), Point::new(5, -7)] {
            for (from, to) in [
                (Point::new(-23, -9), Point::new(6, 7)),
                (Point::new(-15, -10), Point::new(-15, -10)),
                (Point::new(3, 16), Point::new(-17, 9)),
                (Point::new(-20, -7), Point::new(-18, -7)),
                (Point::new(-16, 7), Point::new(-16, -10)),
            ] {
                for radius in 0..=5 {
                    if !corridor_near_rect(from, to, radius, min, last) {
                        assert!(
                            (min.x..=last.x).all(|x| (min.y..=last.y).all(|y| !in_corridor(
                                Point::new(x, y),
                                from,
                                to,
                                radius
                            )))
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn cardinal_facing_helpers_handle_valid_and_out_of_range_inputs() {
        let origin = Point::new(10, -20);
        for facing in 0..4u8 {
            let next = cardinal_step(origin, facing);
            assert_eq!(facing_between(origin, next), Some(facing));
            assert_eq!(cardinal_step(origin, facing + 4), next);
        }
        assert_eq!(facing_from_delta(0, 0), None);
        assert_eq!(facing_from_delta(1, 1), None);
        assert_eq!(facing_between(origin, origin), None);
        assert_eq!(facing_between(origin, Point::new(12, -20)), None);
    }
}
