//! Independent fixtures can compete for the same square. Assign each
//! accepted control a distinct, reachable place for its occupant. The
//! caller supplies the order of preference and the floor's reservation
//! rule, including any previously occupied spaces.
use worldgen::{Point, furnishing::service::reserve_approaches};

pub(crate) fn assign(
    controls: impl IntoIterator<Item = Point>,
    free: &[Point],
    contact: impl Fn(Point, Point) -> bool,
    mut reserve: impl FnMut(Point) -> bool,
) -> Vec<(Point, Point)> {
    let mut places = Vec::new();
    let mut alternatives = Vec::new();
    for at in controls {
        if reserve(at) {
            places.push((at, at));
        } else {
            // The set of sides is small. Use the surveyed order to break
            // ties and account for an earlier reservation when taking one.
            let sides: smallvec::SmallVec<[Point; 4]> = free
                .iter()
                .copied()
                .filter(|&p| crate::cardinal_neighbors(p, at) && contact(p, at))
                .collect();
            if !sides.is_empty() {
                alternatives.push((sides.len(), at, sides));
            }
        }
    }
    // No fallback can take a direct contact. Give the most constrained
    // fixtures their choice first, independently of registration order.
    alternatives.sort_unstable();
    let choices: Vec<_> = alternatives
        .iter()
        .map(|(_, _, sides)| sides.as_slice())
        .collect();
    let selected = reserve_approaches(&choices, |p| p, reserve);
    for ((_, at, _), side) in alternatives.into_iter().zip(selected) {
        if let Some(p) = side {
            places.push((at, p));
        }
    }
    places
}

/// An independent flood from the landing with all reserved places taken.
/// Check every reachable square, including untaken controls and the way
/// out for the last occupant.
#[cfg(test)]
pub(crate) fn check_routes(
    fx: &worldgen::regional::NonGridInteriorFixtures,
    level: i8,
    busy: &[Point],
) {
    use std::collections::BTreeSet;
    let mut queue = vec![fx.landing(level)];
    let mut reached = BTreeSet::new();
    let mut exits = BTreeSet::new();
    while let Some(a) = queue.pop() {
        assert!(!busy.contains(&a));
        if !reached.insert(a) {
            continue;
        }
        for (dx, dy, _) in crate::nav::DIRS {
            let b = Point::new(a.x + dx, a.y + dy);
            if b == fx.door || !fx.allows_step(level, a, b) {
                continue;
            }
            if busy.contains(&b) {
                exits.insert(b);
            } else if !reached.contains(&b) {
                queue.push(b);
            }
        }
    }
    assert_eq!(exits.len(), busy.len());
    assert!(
        fx.reachable_tiles(level)
            .all(|p| reached.contains(&p) || exits.contains(&p))
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn equally_constrained_posts_can_trade_access_when_the_last_person_arrives() {
        let p = Point::new;
        let free = [p(1, 0), p(-1, 0), p(2, 1)];
        let a = p(0, 0);
        let b = p(2, 0);
        let c = p(1, 1);
        for order in [[a, b, c], [b, c, a], [c, b, a]] {
            let mut clear = BTreeSet::from(free);
            let sides = assign(order, &free, |_, _| true, |q| clear.remove(&q));
            assert_eq!(sides.len(), 3);
            assert!(sides.contains(&(a, p(-1, 0))));
            assert!(
                sides
                    .iter()
                    .all(|&(at, side)| crate::cardinal_neighbors(at, side))
            );
            assert!(clear.is_empty());
        }
    }

    #[test]
    fn two_bays_share_one_side_and_a_wall_blocks_another() {
        let p = Point::new;
        let free = [p(1, 0), p(0, 1), p(2, 1)];
        for controls in [[p(0, 0), p(2, 0)], [p(2, 0), p(0, 0)]] {
            let mut clear = BTreeSet::from(free);
            let sides = assign(controls, &free, |q, _| q != p(2, 1), |q| clear.remove(&q));
            assert_eq!(sides, [(p(2, 0), p(1, 0)), (p(0, 0), p(0, 1))]);
        }
    }
}
