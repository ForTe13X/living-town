//! A civic forecourt that widens the existing sidewalk-to-door route.

use super::{CARDINAL, NeighborhoodHall, NeighborhoodHallProgram, Point, TractParcel, contains};
use crate::regional::TractParcelKind;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct NeighborhoodForecourt {
    pub hall: Point,
    pub min: Point,
    /// Exclusive maximum in world coordinates.
    pub max: Point,
    pub forward: [i32; 2],
    pub width: u8,
}

pub(in crate::regional) fn fit(
    hall: &NeighborhoodHall,
    parcel: &TractParcel,
    clear: impl Fn(Point) -> bool,
) -> Option<NeighborhoodForecourt> {
    let [dx, dy] = hall.forward;
    let (path_min, path_max) = parcel.path;
    if parcel.kind != TractParcelKind::Service
        || parcel.id != hall.entrance
        || parcel.forward != hall.forward
        || parcel.approach != hall.approach
        || !CARDINAL.contains(&hall.forward)
        || hall.approach != Point::new(hall.entrance.x - dx, hall.entrance.y - dy)
        || path_min.x >= path_max.x
        || path_min.y >= path_max.y
    {
        return None;
    }

    // In the hall frame the original walk spans three centred lanes and
    // ends exactly one cell before the public threshold.
    let relative = |point: Point| {
        let (x, y) = (point.x - hall.approach.x, point.y - hall.approach.y);
        (x * dy - y * dx, x * dx + y * dy)
    };
    let (across_a, along_a) = relative(path_min);
    let (across_b, along_b) = relative(Point::new(path_max.x - 1, path_max.y - 1));
    if (across_a.min(across_b), across_a.max(across_b)) != (-1, 1) || along_a.max(along_b) != 0 {
        return None;
    }

    let wings: &[(i32, i32)] = match hall.program {
        NeighborhoodHallProgram::Local => &[(1, 1), (2, 0), (0, 2)],
        NeighborhoodHallProgram::District | NeighborhoodHallProgram::Community => {
            &[(2, 2), (1, 1), (2, 0), (0, 2)]
        }
    };
    for &(left, right) in wings {
        // Try symmetric sides first. If one side is reserved, keep the old
        // three lanes and place both additional lanes on the clear side.
        let limits = |lo, hi, along: i32| {
            (
                lo - along.max(0) * left + along.min(0) * right,
                hi + along.max(0) * right - along.min(0) * left,
            )
        };
        let (min_x, max_x) = limits(path_min.x, path_max.x, dy);
        let (min_y, max_y) = limits(path_min.y, path_max.y, -dx);
        let min = Point::new(min_x, min_y);
        let max = Point::new(max_x, max_y);
        if !contains(parcel.min, parcel.max, min)
            || !contains(parcel.min, parcel.max, Point::new(max.x - 1, max.y - 1))
        {
            continue;
        }
        let legal = (min.x..max.x).all(|x| {
            (min.y..max.y).all(|y| {
                let point = Point::new(x, y);
                !contains(hall.min, hall.max, point)
                    && (contains(path_min, path_max, point) || clear(point))
            })
        });
        if legal {
            return Some(NeighborhoodForecourt {
                hall: hall.entrance,
                min,
                max,
                forward: hall.forward,
                width: (3 + left + right) as u8,
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regional::{DEEP_CIVIC_PARCEL_REGION_GENERATOR_VERSION, neighborhood_hall::Frame};

    fn bounds(a: Point, b: Point) -> (Point, Point) {
        (
            Point::new(a.x.min(b.x), a.y.min(b.y)),
            Point::new(a.x.max(b.x) + 1, a.y.max(b.y) + 1),
        )
    }

    fn setup(forward: [i32; 2], depth: i32) -> (Frame, NeighborhoodHall, TractParcel) {
        let id = Point::new(-38, 56);
        let frame = Frame::new(id, forward, 1, (15, 10, 5));
        let approach = frame.at(0, -1);
        let (plan, hall) = frame
            .plan(
                frame.at(0, 2),
                approach,
                NeighborhoodHallProgram::District,
                DEEP_CIVIC_PARCEL_REGION_GENERATOR_VERSION,
            )
            .unwrap();
        let (min, max) = bounds(frame.at(-8, -depth), frame.at(8, 10));
        let parcel = TractParcel {
            id,
            kind: TractParcelKind::Service,
            donor: None,
            approach,
            forward,
            min,
            max,
            compact: None,
            plan: Some(plan),
            donor_lot: None,
            path: bounds(frame.at(-1, -depth), frame.at(1, -1)),
        };
        (frame, hall, parcel)
    }

    #[test]
    fn expands_only_the_sides_of_the_signed_walk_in_every_heading() {
        for forward in CARDINAL {
            for depth in [2, 6] {
                let (frame, hall, parcel) = setup(forward, depth);
                let (path_min, path_max) = parcel.path;
                let court = fit(&hall, &parcel, |point| {
                    assert!(!contains(path_min, path_max, point));
                    true
                })
                .unwrap();
                assert_eq!(
                    (court.hall, court.forward, court.width),
                    (hall.entrance, forward, 7)
                );
                assert_eq!(
                    (court.min, court.max),
                    bounds(frame.at(-3, -depth), frame.at(3, -1))
                );
                assert!(contains(court.min, court.max, hall.approach));
                assert!(!contains(court.min, court.max, hall.entrance));
            }
        }
    }

    #[test]
    fn wider_fit_falls_back_symmetrically_and_local_uses_five_metres() {
        let (frame, mut hall, mut parcel) = setup([1, 0], 6);
        let outer = frame.at(-3, -2);
        let inner = frame.at(2, -2);
        assert_eq!(
            fit(&hall, &parcel, |point| point != outer).unwrap().width,
            5
        );
        let side = fit(&hall, &parcel, |point| point != inner).unwrap();
        assert_eq!(
            (side.min, side.max),
            bounds(frame.at(-3, -6), frame.at(1, -1))
        );
        assert!(fit(&hall, &parcel, |point| point != inner && point != outer).is_none());
        hall.program = NeighborhoodHallProgram::Local;
        assert_eq!(fit(&hall, &parcel, |_| true).unwrap().width, 5);
        hall.program = NeighborhoodHallProgram::Community;
        assert_eq!(fit(&hall, &parcel, |_| true).unwrap().width, 7);

        // A sixth lane only available on one side does not shift the centre.
        (parcel.min, parcel.max) = bounds(frame.at(-3, -6), frame.at(2, 10));
        let court = fit(&hall, &parcel, |_| true).unwrap();
        assert_eq!(
            (court.min, court.max),
            bounds(frame.at(-2, -6), frame.at(2, -1))
        );
    }

    #[test]
    fn rejects_offset_or_short_walks_and_keeps_the_existing_hall_clear() {
        let (frame, mut hall, mut parcel) = setup([0, -1], 4);
        let must_not_check = |_| panic!("invalid existing path");
        parcel.path = bounds(frame.at(0, -4), frame.at(2, -1));
        assert!(fit(&hall, &parcel, must_not_check).is_none());
        parcel.path = bounds(frame.at(-1, -4), frame.at(1, -2));
        assert!(fit(&hall, &parcel, must_not_check).is_none());
        parcel.path = bounds(frame.at(-1, -4), frame.at(1, 0));
        assert!(fit(&hall, &parcel, must_not_check).is_none());
        parcel.path = bounds(frame.at(-1, -4), frame.at(1, -1));
        (hall.min, hall.max) = bounds(frame.at(-7, -2), frame.at(7, 9));
        assert!(fit(&hall, &parcel, |_| true).is_none());
    }
}
