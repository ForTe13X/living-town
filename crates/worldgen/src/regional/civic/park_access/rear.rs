//! Fit a short handcart route from the equipment door to a public street.

use std::collections::{BTreeMap, BTreeSet};

use crate::Point;

const MAX_WALK: usize = 24;
const MAX_SIDEWALK_ROWS: i32 = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Surface {
    Turf,
    Sidewalk,
    Street,
}

#[derive(Debug, Eq, PartialEq)]
pub(super) struct RearAccess {
    /// Rear door, outdoor centerline, sidewalk and first street cell, in order.
    pub(super) walk: Vec<Point>,
    /// Existing turf reserved for the three-metre-wide route.
    pub(super) paving: Vec<Point>,
    /// Retained sidewalk cells across the full route width.
    pub(super) crossing: Vec<Point>,
    pub(super) street: Point,
}

impl RearAccess {
    fn cost(&self) -> (usize, usize, usize) {
        (self.paving.len(), self.crossing.len(), self.walk.len())
    }
}

pub(super) fn fit(
    door: Point,
    inward: [i32; 2],
    door_grade: u16,
    mut classify: impl FnMut(Point) -> Option<(Surface, u16)>,
) -> Option<RearAccess> {
    let [dx, dy] = inward;
    if !matches!(inward, [-1, 0] | [1, 0] | [0, -1] | [0, 1]) {
        return None;
    }

    let mut sampled = BTreeMap::new();
    let mut ground = |point| *sampled.entry(point).or_insert_with(|| classify(point));
    let mut best = None;
    let mut first = Vec::new();
    for length in 1..MAX_WALK {
        let point = shift(door, inward, length as i32);
        if !row_is(point, inward, Surface::Turf, &mut ground) {
            break;
        }
        first.push(point);
        let straight = Strip {
            centers: &first,
            heading: inward,
        };
        consider((door, door_grade), straight, None, &mut best, &mut ground);

        // A cart turns on a complete 3 × 3 landing rather than cutting through
        // the unreserved outside corner between the two strips.
        if !corner(point).all(|p| ground(p).is_some_and(|tile| tile.0 == Surface::Turf)) {
            continue;
        }
        for heading in [[dy, -dx], [-dy, dx]] {
            let mut second = Vec::new();
            for extension in 1..MAX_WALK - length {
                let center = shift(point, heading, extension as i32);
                if !row_is(center, heading, Surface::Turf, &mut ground) {
                    break;
                }
                second.push(center);
                let turn = Strip {
                    centers: &second,
                    heading,
                };
                consider(
                    (door, door_grade),
                    straight,
                    Some(turn),
                    &mut best,
                    &mut ground,
                );
            }
        }
    }
    best
}

#[derive(Clone, Copy)]
struct Strip<'a> {
    centers: &'a [Point],
    heading: [i32; 2],
}

fn consider(
    (door, door_grade): (Point, u16),
    first: Strip<'_>,
    turn: Option<Strip<'_>>,
    best: &mut Option<RearAccess>,
    ground: &mut impl FnMut(Point) -> Option<(Surface, u16)>,
) {
    let last = turn.unwrap_or(first);
    let tip = *last
        .centers
        .last()
        .expect("each strip has at least one row");
    let Some(contact) = street_contact(tip, last.heading, ground) else {
        return;
    };
    let walking_steps = first.centers.len()
        + turn.map_or(0, |strip| strip.centers.len())
        + contact.centers.len()
        + 1;
    if walking_steps > MAX_WALK {
        return;
    }

    let strips = std::iter::once(first).chain(turn);
    let mut paving: BTreeSet<_> = strips
        .clone()
        .flat_map(|strip| {
            strip
                .centers
                .iter()
                .flat_map(move |&p| row(p, strip.heading))
        })
        .collect();
    if turn.is_some() {
        paving.extend(corner(*first.centers.last().unwrap()));
    }
    let crossing: BTreeSet<_> = contact
        .centers
        .iter()
        .flat_map(|&p| row(p, last.heading))
        .collect();
    let cost = (paving.len(), crossing.len(), walking_steps + 1);
    if best
        .as_ref()
        .is_some_and(|existing| existing.cost() <= cost)
    {
        return;
    }
    let outdoor = paving
        .iter()
        .chain(crossing.iter())
        .copied()
        .chain(row(contact.street, last.heading));
    if !fits_grade(door, door_grade, outdoor, ground) {
        return;
    }

    *best = Some(RearAccess {
        walk: std::iter::once(door)
            .chain(strips.flat_map(|strip| strip.centers.iter().copied()))
            .chain(contact.centers)
            .chain(std::iter::once(contact.street))
            .collect(),
        paving: paving.into_iter().collect(),
        crossing: crossing.into_iter().collect(),
        street: contact.street,
    });
}

struct StreetContact {
    centers: Vec<Point>,
    street: Point,
}

fn street_contact(
    tip: Point,
    heading: [i32; 2],
    ground: &mut impl FnMut(Point) -> Option<(Surface, u16)>,
) -> Option<StreetContact> {
    let mut centers = Vec::new();
    for step in 1..=MAX_SIDEWALK_ROWS + 1 {
        let point = shift(tip, heading, step);
        if !centers.is_empty() && row_is(point, heading, Surface::Street, ground) {
            return Some(StreetContact {
                centers,
                street: point,
            });
        }
        if step > MAX_SIDEWALK_ROWS || !row_is(point, heading, Surface::Sidewalk, ground) {
            break;
        }
        centers.push(point);
    }
    None
}

fn fits_grade(
    door: Point,
    door_grade: u16,
    outdoor: impl Iterator<Item = Point>,
    ground: &mut impl FnMut(Point) -> Option<(Surface, u16)>,
) -> bool {
    let mut grades = BTreeMap::from([(door, door_grade)]);
    let mut low = door_grade;
    let mut high = door_grade;
    for point in outdoor {
        let Some((_, grade)) = ground(point) else {
            return false;
        };
        low = low.min(grade);
        high = high.max(grade);
        if high - low > 2 {
            return false;
        }
        grades.insert(point, grade);
    }
    grades.iter().all(|(&point, &grade)| {
        [[1, 0], [0, 1]].into_iter().all(|heading| {
            grades
                .get(&shift(point, heading, 1))
                .is_none_or(|&neighbor| grade.abs_diff(neighbor) <= 1)
        })
    })
}

fn row_is(
    point: Point,
    heading: [i32; 2],
    surface: Surface,
    ground: &mut impl FnMut(Point) -> Option<(Surface, u16)>,
) -> bool {
    row(point, heading)
        .into_iter()
        .all(|p| ground(p).is_some_and(|tile| tile.0 == surface))
}

fn row(point: Point, [dx, dy]: [i32; 2]) -> [Point; 3] {
    [-1, 0, 1].map(|offset| shift(point, [dy, -dx], offset))
}

fn corner(point: Point) -> impl Iterator<Item = Point> {
    (-1..=1).flat_map(move |x| (-1..=1).map(move |y| Point::new(point.x + x, point.y + y)))
}

fn shift(point: Point, [dx, dy]: [i32; 2], steps: i32) -> Point {
    Point::new(point.x + dx * steps, point.y + dy * steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_reserves_its_landing_and_preserves_the_sidewalk() {
        let door = Point::new(0, 0);
        let route = fit(door, [1, 0], 20, |point| {
            if !(1..=3).contains(&point.x) {
                return None;
            }
            let surface = match point.y {
                -1..=5 => Surface::Turf,
                6..=7 => Surface::Sidewalk,
                8 => Surface::Street,
                _ => return None,
            };
            Some((surface, 20))
        })
        .unwrap();

        let expected_walk = [door, Point::new(1, 0)]
            .into_iter()
            .chain((0..=8).map(|y| Point::new(2, y)))
            .collect::<Vec<_>>();
        assert_eq!(route.walk, expected_walk);
        assert_eq!(route.paving.len(), 21);
        assert!(route.paving.contains(&Point::new(3, -1)));
        assert_eq!(route.crossing.len(), 6);
        assert!(route.crossing.iter().all(|p| (6..=7).contains(&p.y)));
        assert_eq!(route.street, Point::new(2, 8));
    }

    #[test]
    fn grade_continuity_and_street_width_cover_the_entire_strip() {
        let terrain = |point: Point| {
            if !(-1..=1).contains(&point.y) {
                return None;
            }
            let surface = match point.x {
                1..=4 => Surface::Turf,
                5 => Surface::Sidewalk,
                6 => Surface::Street,
                _ => return None,
            };
            Some((surface, 20))
        };
        let door = Point::new(0, 0);
        assert!(fit(door, [1, 0], 20, terrain).is_some());
        assert!(fit(door, [1, 0], 22, terrain).is_none());
        assert!(
            fit(door, [1, 0], 20, |point| {
                terrain(point).map(|(surface, grade)| {
                    (surface, if point == Point::new(3, 1) { 22 } else { grade })
                })
            })
            .is_none()
        );
        assert!(
            fit(door, [1, 0], 20, |point| {
                (point != Point::new(6, 1))
                    .then(|| terrain(point))
                    .flatten()
            })
            .is_none()
        );
    }

    #[test]
    fn road_access_beyond_the_walk_budget_is_rejected() {
        let terrain = |point: Point, street| {
            if !(-1..=1).contains(&point.y) {
                return None;
            }
            let surface = if point.x == street {
                Surface::Street
            } else if point.x == street - 1 {
                Surface::Sidewalk
            } else if (1..street - 1).contains(&point.x) {
                Surface::Turf
            } else {
                return None;
            };
            Some((surface, 20))
        };
        let door = Point::new(0, 0);
        assert!(fit(door, [1, 0], 20, |point| terrain(point, 24)).is_some());
        assert!(fit(door, [1, 0], 20, |point| terrain(point, 25)).is_none());
    }
}
