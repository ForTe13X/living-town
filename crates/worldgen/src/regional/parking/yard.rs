use super::{ParkingBay, ParkingUse};
use crate::{
    Point,
    regional::{FrontageYard, FrontageYardKind},
};

/// Only the surplus square metres of a retired frontage can become stalls.
/// The three-tile throat and an internal aisle remain available to the operator.
pub(in crate::regional) struct YardParking {
    yard: FrontageYard,
    forward: i32,
    front: i32,
    depth: i32,
    left: i32,
    right: i32,
    layout: Layout,
}

#[derive(Clone, Copy)]
enum Layout {
    SideRows,
    RearRow,
    Parallel,
}

impl FrontageYard {
    pub fn parking_pavement_at(self, point: Point) -> bool {
        YardParking::fit(self).is_some_and(|court| court.paved(point))
    }
}
impl YardParking {
    pub(in crate::regional) fn fit(yard: FrontageYard) -> Option<Self> {
        let forward = (yard.entrance.y - yard.street.y).signum();
        let front = if forward > 0 {
            yard.min.y
        } else {
            yard.max.y - 1
        };
        let depth = yard.max.y - yard.min.y;
        let left = yard.entrance.x - yard.min.x;
        let right = yard.max.x - 1 - yard.entrance.x;
        let width = left + right + 1;
        let layout = if depth >= 5 && left.max(right) >= 8 {
            Layout::SideRows
        } else if width >= 5 && depth >= 10 {
            Layout::RearRow
        } else if depth >= 7 && left.max(right) >= 5 {
            Layout::Parallel
        } else {
            return None;
        };
        Some(Self {
            yard,
            forward,
            front,
            depth,
            left,
            right,
            layout,
        })
    }
    fn at(&self, x: i32, d: i32) -> Point {
        Point::new(self.yard.entrance.x + x, self.front + self.forward * d)
    }

    pub(in crate::regional) fn bays(&self, seed: u64) -> Vec<ParkingBay> {
        let mut bays = Vec::new();
        let use_kind = match self.yard.kind {
            FrontageYardKind::ServiceYard => ParkingUse::Workplace,
            FrontageYardKind::ShopCourt => ParkingUse::Retail,
        };
        let mut add = |x, d, f| {
            bays.push(ParkingBay::new(
                seed,
                self.yard.operator,
                self.at(x, d),
                f,
                use_kind,
                true,
            ))
        };
        match self.layout {
            Layout::SideRows => {
                for (sign, width) in [(-1, self.left), (1, self.right)] {
                    if width >= 8 {
                        for d in (2..self.depth - 2).step_by(3) {
                            add(sign * 5, d, [sign, 0]);
                        }
                    }
                }
            }
            Layout::RearRow => {
                for x in (-self.left + 2..=self.right - 2).step_by(3) {
                    add(x, self.depth - 3, [0, self.forward]);
                }
            }
            Layout::Parallel => {
                for (sign, width) in [(-1, self.left), (1, self.right)] {
                    if width >= 5 {
                        for d in (3..=self.depth - 4).step_by(6) {
                            add(sign * 3, d, [0, self.forward]);
                        }
                    }
                }
            }
        }
        bays
    }

    pub(in crate::regional) fn paved(&self, p: Point) -> bool {
        let x = p.x - self.yard.entrance.x;
        let d = (p.y - self.front) * self.forward;
        if !(0..self.depth).contains(&d) || !(-self.left..=self.right).contains(&x) {
            return false;
        }
        match self.layout {
            Layout::SideRows => {
                x.abs() <= 2
                    || (((3..=7).contains(&x) && self.right >= 8)
                        || ((-7..=-3).contains(&x) && self.left >= 8))
                        && (1..=3 * ((self.depth - 2) / 3)).contains(&d)
            }
            Layout::RearRow => {
                x.abs() <= 1 || (d >= self.depth - 10 && x > -self.left && x < self.right)
            }
            Layout::Parallel => {
                x.abs() <= 1
                    || (((2..=4).contains(&x) && self.right >= 5)
                        || ((-4..=-2).contains(&x) && self.left >= 5))
                        && (1..=self.depth - 2).contains(&d)
            }
        }
    }
}
