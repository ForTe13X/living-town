//! Grid coverage of the centered 1.95 m by .64 m wheeled stretcher.
use super::{MedicalStretcherAction, Point};

pub(super) const HEADINGS: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct Pose {
    pub at: Point,
    pub heading: u8,
}

impl Pose {
    fn axis(self) -> [i32; 2] {
        HEADINGS[usize::from(self.heading)]
    }

    pub fn rear(self) -> Point {
        shift(self.at, self.axis(), -2)
    }

    pub fn footprint(self) -> [Point; 3] {
        [
            self.at,
            shift(self.at, self.axis(), -1),
            shift(self.at, self.axis(), 1),
        ]
    }

    pub fn moved(self, action: MedicalStretcherAction) -> Self {
        use MedicalStretcherAction::{Advance, PivotLeft, PivotRight, Reverse, Start};
        match action {
            Start => self,
            Advance | Reverse => Self {
                at: shift(self.at, self.axis(), if action == Advance { 1 } else { -1 }),
                ..self
            },
            PivotLeft | PivotRight => Self {
                heading: (self.heading + if action == PivotLeft { 3 } else { 1 }) % 4,
                ..self
            },
        }
    }

    pub fn swept_to(self, next: Self) -> Vec<Point> {
        let mut swept = self.footprint().to_vec();
        swept.extend(next.footprint());
        if self.heading != next.heading {
            // The half-diagonal is 1.027 m, so only neighboring squares can
            // intersect. The opposite pair of diagonal squares lies at least
            // .5 m outside the long axis throughout this quarter-turn.
            let a = self.axis();
            let b = next.axis();
            let diagonal = [a[0] + b[0], a[1] + b[1]];
            swept.extend([-1, 1].map(|n| shift(self.at, diagonal, n)));
        }
        swept.sort_unstable();
        swept.dedup();
        swept
    }

    pub fn control_pairs(self, next: Self) -> Vec<[Point; 2]> {
        if self.heading == next.heading {
            return vec![[self.rear(), next.rear()]];
        }

        let a = self.axis();
        let b = next.axis();
        let corners = [a[0] - b[0], a[1] - b[1]];
        let at = self.at;
        [
            shift(at, corners, -1),
            shift(at, corners, 1),
            shift(at, a, -2),
            shift(at, a, 2),
            shift(at, b, -2),
            shift(at, b, 2),
        ]
        .map(|p| [p, p])
        .to_vec()
    }
}

pub(super) fn shift(p: Point, [x, y]: [i32; 2], n: i32) -> Point {
    Point::new(p.x + x * n, p.y + y * n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocked_turning_corner_rejects_two_separately_clear_poses() {
        let center = Point::new(-25, -23);
        for heading in 0..4 {
            let from = Pose {
                at: center,
                heading,
            };
            let to = from.moved(MedicalStretcherAction::PivotRight);
            let sweep = from.swept_to(to);
            let [x, y] = from.axis();
            let [u, v] = to.axis();
            let corner = Point::new(center.x + x + u, center.y + y + v);
            let opposite_turn = from.moved(MedicalStretcherAction::PivotLeft);
            assert!(!from.footprint().contains(&corner));
            assert!(!to.footprint().contains(&corner));
            let clear = |cell: &Point| *cell != corner;
            assert!(from.footprint().iter().all(clear));
            assert!(to.footprint().iter().all(clear));
            assert_eq!(sweep.len(), 7);
            assert!(!sweep.iter().all(clear));
            assert!(from.swept_to(opposite_turn).iter().all(clear));
            assert_eq!(
                from.swept_to(from.moved(MedicalStretcherAction::Advance))
                    .len(),
                4
            );
        }
    }
}
