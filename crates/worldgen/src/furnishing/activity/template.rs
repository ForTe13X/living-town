use super::{
    ActivityDetail, ActivityDetailKind, ActivityFixture, ActivityGroup, ActivityKind, ActivityRole,
};
use crate::{Point, storeys::StoreyPosition};

pub(super) const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

pub(super) fn step(p: Point, side: u8) -> Point {
    let (x, y) = SIDES[usize::from(side % 4)];
    Point::new(p.x + x, p.y + y)
}

#[derive(Clone, Copy)]
pub(super) enum Template {
    Study { second_desk: bool, rug_depth: i32 },
    Dining { chairs: DiningSeats, rug: bool },
    Music { bookcases: u8 },
}

#[derive(Clone, Copy)]
pub(super) enum DiningSeats {
    FourAlong,
    FourAround,
    Three,
    OppositePair,
    CornerPair,
}

impl Template {
    /// Signed masks rotate as a group. Point is the northwest desk, dining tabletop,
    /// or north end of an east-facing keyboard in the unrotated arrangements.
    pub(super) fn place(self, entrance: StoreyPosition, origin: Point, turn: u8) -> ActivityGroup {
        let at = |x: i32, y: i32| {
            let (dx, dy) = match turn {
                0 => (x, y),
                1 => (-y, x),
                2 => (-x, -y),
                _ => (y, -x),
            };
            Point::new(origin.x + dx, origin.y + dy)
        };
        let mut fixtures = Vec::new();
        let mut add = |role, x, y, facing| {
            let point = at(x, y);
            fixtures.push(ActivityFixture {
                role,
                point,
                facing: (facing + turn) % 4,
                approach: point,
            });
        };
        let mut details = Vec::new();
        let mut detail = |kind, x, y, facing| {
            details.push(ActivityDetail {
                kind,
                point: at(x, y),
                facing: (facing + turn) % 4,
            })
        };
        let mut rug = Vec::new();
        let mut carpet = |xs: std::ops::Range<i32>, ys: std::ops::Range<i32>| {
            for y in ys {
                rug.extend(xs.clone().map(|x| at(x, y)));
            }
        };
        use ActivityDetailKind::*;
        use ActivityRole::*;
        let (kind, anchor) = match self {
            Self::Study {
                second_desk,
                rug_depth,
            } => {
                let x = i32::from(second_desk);
                if second_desk {
                    add(LampDesk, 0, 0, 2);
                    detail(DeskLamp, 0, 0, 2);
                    detail(Pinboard, 0, 0, 2);
                }
                add(ComputerDesk, x, 0, 2);
                add(FileCabinet, x + 1, 0, 2);
                add(DeskChair, x, 1, 0);
                detail(Computer, x, 0, 2);
                detail(Pinboard, x, 0, 2);
                carpet(0..x + 2, 0..rug_depth);
                (ActivityKind::Study, at(x, 0))
            }
            Self::Dining {
                chairs,
                rug: has_rug,
            } => {
                // Both halves of a long tabletop are worked from the same
                // seated side. Neither short end needs a service square.
                let along = matches!(chairs, DiningSeats::FourAlong);
                add(DiningTable, 0, 0, if along { 2 } else { 3 });
                add(DiningChair, 0, -1, 2);
                if !matches!(chairs, DiningSeats::CornerPair) {
                    add(DiningChair, 0, 1, 0);
                }
                if matches!(
                    chairs,
                    DiningSeats::Three | DiningSeats::CornerPair | DiningSeats::FourAround
                ) {
                    add(DiningChair, 1, 0, 3);
                }
                if matches!(chairs, DiningSeats::FourAround) {
                    add(DiningChair, -1, 0, 1);
                }
                if matches!(chairs, DiningSeats::FourAlong) {
                    add(DiningTable, 1, 0, 2);
                    add(DiningChair, 1, -1, 2);
                    add(DiningChair, 1, 1, 0);
                }
                if has_rug {
                    let x_min = if matches!(chairs, DiningSeats::FourAround) {
                        -1
                    } else {
                        0
                    };
                    carpet(x_min..2, -1..2);
                }
                (ActivityKind::Dining, origin)
            }
            Self::Music { bookcases } => {
                add(PianoRight, 0, 0, 1);
                add(PianoLeft, 0, 1, 1);
                detail(Picture, 0, 0, 1);
                detail(Picture, 0, 1, 1);
                if bookcases >= 1 {
                    add(Bookcase, 0, -1, 1);
                }
                if bookcases >= 2 {
                    add(Bookcase, 0, 2, 1);
                }
                (ActivityKind::Music, at(0, 1))
            }
        };
        ActivityGroup {
            kind,
            entrance,
            anchor,
            fixtures,
            details,
            rug,
        }
    }
}
