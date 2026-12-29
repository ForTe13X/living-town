//! One wall, doorway and plumbing schedule for each storey of a corner
//! washroom. Keep the doorway clear on both sides, including the hall.
use super::{FixtureKind, FloorEdge, FloorEdgeKind, Point};

#[derive(Clone, Copy)]
pub(super) struct Washroom {
    first: Point,
    last: Point,
    front: i32,
    back: i32,
    interior: i32,
}

impl Washroom {
    pub(super) fn fit(min: Point, max: Point, facing: u8, shower: bool) -> Option<Self> {
        let (width, depth) = (max.x - min.x, max.y - min.y);
        if width < 6 || depth < 6 {
            return None;
        }
        let w = if width >= 10 { 3 } else { 2 };
        let d = if shower || width >= 10 && depth >= 10 {
            3
        } else {
            2
        };
        let x = if facing == 3 { min.x } else { max.x - w };
        let y = if facing == 0 { min.y } else { max.y - d };
        let first = Point::new(x, y);
        let last = Point::new(x + w - 1, y + d - 1);
        let (front, back) = if x == min.x {
            (last.x, first.x)
        } else {
            (first.x, last.x)
        };
        let interior = if y == min.y { last.y } else { first.y };
        Some(Self {
            first,
            last,
            front,
            back,
            interior,
        })
    }

    pub(super) fn contains(self, p: Point) -> bool {
        (self.first.x..=self.last.x).contains(&p.x) && (self.first.y..=self.last.y).contains(&p.y)
    }

    fn door(self) -> Point {
        Point::new(self.front, self.first.y + 1)
    }

    fn outside(self) -> i32 {
        self.front + (self.front - self.back).signum()
    }

    pub(super) fn threshold(self, p: Point) -> bool {
        p.y == self.door().y && (p.x == self.front || p.x == self.outside())
    }

    pub(super) fn partition(self, edges: &mut Vec<FloorEdge>) {
        for y in self.first.y..=self.last.y {
            let anchor = Point::new(self.front, y);
            let kind = if anchor == self.door() {
                FloorEdgeKind::Door { anchor }
            } else {
                FloorEdgeKind::Wall
            };
            edges.push(FloorEdge::new(anchor, Point::new(self.outside(), y), kind));
        }
        let dy = if self.interior == self.first.y { -1 } else { 1 };
        for x in self.first.x..=self.last.x {
            edges.push(FloorEdge::new(
                Point::new(x, self.interior),
                Point::new(x, self.interior + dy),
                FloorEdgeKind::Wall,
            ));
        }
    }

    pub(super) fn fittings(self, shower: bool) -> impl Iterator<Item = (Point, FixtureKind, u8)> {
        // In a shallow room both bays face the entrance. On a deeper
        // floor the basin turns the corner, leaving a shower wall.
        let facing = if self.front < self.back { 3 } else { 1 };
        let (sink, turn) = if self.last.y == self.door().y {
            (self.back, facing)
        } else {
            (self.front, 0)
        };
        [
            (
                Point::new(self.back, self.first.y),
                FixtureKind::Toilet,
                facing,
            ),
            (Point::new(sink, self.last.y), FixtureKind::Vanity, turn),
        ]
        .into_iter()
        .chain(shower.then_some((
            Point::new(self.back, self.last.y),
            FixtureKind::Shower,
            0,
        )))
    }
}
