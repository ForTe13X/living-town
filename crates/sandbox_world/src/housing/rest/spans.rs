//! A room has firm controls, long supports and single resting places.
//! Fit them in that order without reducing the number of people housed.
//! Trial positions stay local to this survey, never to a route or a save.
use super::{HOUSEHOLD_CAPACITY, HomeFloor, Point};
use smallvec::SmallVec;
use worldgen::{
    RoomKind,
    regional::{
        NonGridBuilding,
        town_interior::{FloorRect, TownFloor},
    },
};

type Places = SmallVec<[Point; HOUSEHOLD_CAPACITY]>;
type Occupied = SmallVec<[Point; HOUSEHOLD_CAPACITY * 2]>;

impl HomeFloor {
    pub(super) fn fit_places(
        &mut self,
        mut fixed: Vec<Point>,
        spare: &[Point],
        fits: impl Fn(Point, Point) -> bool,
        mut permits: impl FnMut(&[Point]) -> bool,
    ) {
        let room = HOUSEHOLD_CAPACITY - fixed.len();
        if spare.is_empty() || room == 0 {
            self.rest = fixed.into();
            return;
        }
        // A compact layout sets the capacity we must preserve. For each
        // extension prove that a later arrival still has somewhere to go.
        // The working sides of all fitted beds are already held.
        let mut supports = Occupied::new();
        let mut fill = |held: &mut Occupied, count: usize| {
            if !held.is_empty() && !permits(held) {
                return None;
            }
            let start = held.len();
            for &p in spare {
                if held.len() == start + count {
                    break;
                }
                if held.contains(&p) {
                    continue;
                }
                held.push(p);
                if !permits(held) {
                    held.pop();
                }
            }
            let result: Places = held[start..].iter().copied().collect();
            held.truncate(start);
            Some(result)
        };
        let mut singles = fill(&mut supports, room).expect("no additions");
        let capacity = singles.len();
        let mut pairs = Vec::new();
        if capacity > 0 {
            // Preserve the survey order without a quadratic scan on a
            // large open upper storey. Each undirected edge is tried once.
            let order: rustc_hash::FxHashMap<_, _> =
                spare.iter().enumerate().map(|(i, &p)| (p, i)).collect();
            for (i, &a) in spare.iter().enumerate() {
                if pairs.len() == capacity {
                    break;
                }
                if supports.contains(&a) {
                    continue;
                }
                let mut candidates: SmallVec<[(usize, Point); 4]> =
                    [(0, -1), (1, 0), (0, 1), (-1, 0)]
                        .into_iter()
                        .filter_map(|(dx, dy)| {
                            let b = Point::new(a.x + dx, a.y + dy);
                            let &rank = order.get(&b)?;
                            (rank > i && !supports.contains(&b) && fits(a, b)).then_some((rank, b))
                        })
                        .collect();
                candidates.sort_unstable();
                for (_, b) in candidates {
                    supports.extend([a, b]);
                    let remaining = capacity - pairs.len() - 1;
                    if let Some(next) = fill(&mut supports, remaining)
                        && next.len() == remaining
                    {
                        pairs.push((a, b));
                        singles = next;
                        break;
                    }
                    supports.truncate(2 * pairs.len());
                }
            }
        }
        fixed.extend(pairs.iter().map(|&(p, _)| p));
        fixed.extend(singles);
        self.rest = fixed.into();
        self.extensions = pairs.into();
    }
}

/// Test the envelope of a 1.96 by 0.76 m spread. A walking disc is
/// narrower. In a rotated building neither the centre nor endpoints
/// alone tell us that its edges miss a wall or a dresser.
pub(super) fn room_for_spread(b: &NonGridBuilding, floor: &TownFloor, a: Point, z: Point) -> bool {
    let p = b.interior_point_mm(a);
    let q = b.interior_point_mm(z);
    let dx = (p[0] - q[0]).abs();
    let dy = (p[1] - q[1]).abs();
    // Round outwards in the local frame. Account for endpoint rounding
    // at both ends of the 1 m centre line.
    let extent = |along, across| (980 * along + 380 * across + 999) / 1000 + 3;
    let hx = extent(dx, dy);
    let hy = extent(dy, dx);
    let x = (p[0] + q[0]).div_euclid(2);
    let y = (p[1] + q[1]).div_euclid(2);
    let envelope = FloorRect {
        min: [x - hx, y - hy],
        max: [x + hx, y + hy],
    };
    floor.room_at(p).is_some_and(|r| {
        matches!(r.kind, RoomKind::Rest | RoomKind::Living) && r.encloses(envelope)
    }) && !floor.obstacles().any(|o| o.intersects(envelope))
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::furnishing::service::Circulation;

    #[test]
    fn move_a_single_place_off_a_long_support_without_displacing_a_bed() {
        let p = Point::new;
        let mut cells = Vec::new();
        for x in 0..5 {
            for y in 0..4 {
                cells.push(p(x, y));
            }
        }
        let bed = p(0, 0);
        let short = [p(4, 0), p(3, 0), p(0, 3), p(4, 3), p(2, 3), p(1, 3)];
        for (i, j) in [(0, 1), (4, 5)] {
            let mut graph = Circulation::new(&cells, |_, _| true);
            assert!(graph.reserve(bed));
            let mut floor = HomeFloor::from_points(2, cells.clone());
            floor.fit_places(
                vec![bed],
                &short,
                |a, b| (a, b) == (short[i], short[j]),
                |held| graph.can_hold(held),
            );
            assert_eq!(floor.rest.len(), HOUSEHOLD_CAPACITY);
            assert_eq!(floor.rest[0], bed);
            assert!(floor.rest.contains(&short[i]));
            assert!(!floor.rest.contains(&short[j]));
            assert_eq!(&*floor.extensions, &[(short[i], short[j])]);
            assert!(graph.reserve(short[j]));
            assert!(floor.rest[1..].iter().all(|&a| graph.reserve(a)));
        }
    }

    #[test]
    fn filling_a_room_never_costs_an_occupant_or_assumes_permission() {
        let points: Vec<_> = (0..=HOUSEHOLD_CAPACITY)
            .map(|i| Point::new(i as i32, 3))
            .collect();
        for n in 1..=points.len() {
            for allowed in [false, true] {
                let mut floor = HomeFloor::from_points(4, points.clone());
                floor.fit_places(vec![], &points[..n], |_, _| allowed, |_| true);
                assert_eq!(floor.rest.len(), n.min(HOUSEHOLD_CAPACITY));
                assert_eq!(
                    floor.extensions.len(),
                    usize::from(n > HOUSEHOLD_CAPACITY && allowed)
                );
            }
        }
    }
}
