//! A contact can have several legal approaches. Allocate them together on
//! one floor. A chain of earlier occupants can trade sides without ever
//! removing an already reserved square from the circulation survey.
use crate::Point;
use std::collections::{BTreeMap, VecDeque};

/// One group per fixture in priority order. Each group ranks that
/// fixture's own contacts. Only the caller knows whether a new square
/// can be occupied alongside the ones already taken. A failed reservation
/// must leave its survey unchanged.
///
/// With independent squares this gives a maximum matching. When the
/// caller also protects passage, each successful addition preserves
/// those routes. Reassigning an earlier contact never consumes another
/// place or depends on a rollback of the caller's state.
pub fn reserve_approaches<T: Copy>(
    choices: &[impl AsRef<[T]>],
    point: impl Fn(T) -> Point,
    mut reserve: impl FnMut(Point) -> bool,
) -> Vec<Option<T>> {
    let mut owner = BTreeMap::<Point, usize>::new();
    let mut selected = vec![None; choices.len()];
    let mut parent = vec![None; choices.len()];
    let mut seen = vec![usize::MAX; choices.len()];
    let mut queue = VecDeque::new();

    for next in 0..choices.len() {
        // Breadth first preserves existing contacts whenever a free
        // approach works. Each earlier control enters the queue once.
        queue.clear();
        queue.push_back(next);
        seen[next] = next;
        'search: while let Some(i) = queue.pop_front() {
            for &side in choices[i].as_ref() {
                let p = point(side);
                if let Some(&other) = owner.get(&p) {
                    if seen[other] != next {
                        seen[other] = next;
                        parent[other] = Some((i, side));
                        queue.push_back(other);
                    }
                    continue;
                }
                if !reserve(p) {
                    continue;
                }
                // Only this final square is new. Everyone else steps
                // into a square belonging to the next person in line.
                let mut change = Some((i, side));
                while let Some((who, contact)) = change {
                    selected[who] = Some(contact);
                    owner.insert(point(contact), who);
                    change = parent[who].take();
                }
                break 'search;
            }
        }
    }
    selected
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::furnishing::service::Circulation;
    use std::collections::BTreeSet;

    #[test]
    fn every_three_control_layout_reaches_the_best_disjoint_fit_on_independent_squares() {
        let cells = [Point::new(1, 0), Point::new(0, 1), Point::new(1, 2)];
        for mask in 0..512 {
            let options: Vec<Vec<_>> = (0..3)
                .map(|i| {
                    cells
                        .iter()
                        .enumerate()
                        .filter_map(|(j, &p)| (mask & (1 << (i * 3 + j)) != 0).then_some((i, p)))
                        .collect()
                })
                .collect();
            let mut reserved = BTreeSet::new();
            let result = reserve_approaches(
                &options,
                |(_, p)| p,
                |p| {
                    assert!(reserved.insert(p));
                    true
                },
            );
            let n = result.iter().flatten().count();
            assert_eq!(n, reserved.len());
            for (i, place) in result.iter().enumerate() {
                if let Some(&choice) = place.as_ref() {
                    assert!(options[i].contains(&choice));
                    assert!(reserved.remove(&choice.1));
                }
            }
            // Enumerate independent assignments, including an unused slot.
            let mut best = 0;
            for a in 0..4 {
                for b in 0..4 {
                    for c in 0..4 {
                        let mut used = 0u8;
                        if [a, b, c].iter().enumerate().all(|(i, &slot)| {
                            if slot == 3 {
                                return true;
                            }
                            let available =
                                used & (1 << slot) == 0 && mask & (1 << (3 * i + slot)) != 0;
                            used |= 1 << slot;
                            available
                        }) {
                            best = best.max(used.count_ones() as usize);
                        }
                    }
                }
            }
            assert_eq!(n, best, "mask {mask}");
        }
    }

    #[test]
    fn the_first_choice_can_become_a_cut_when_another_fitting_is_occupied() {
        let [a, b, c, d] = [
            Point::new(0, 0),
            Point::new(0, 1),
            Point::new(1, 0),
            Point::new(1, 1),
        ];
        let mut cells = [a, b, c, d];
        cells.sort_unstable();
        let mut floor = Circulation::new(&cells, |_, _| true);
        assert!(floor.can_pause(d));
        let selected =
            reserve_approaches(&[vec![a], vec![d, c], vec![d]], |p| p, |p| floor.reserve(p));
        assert_eq!(selected, [Some(a), Some(c), None]);
        assert!(!floor.can_pause(d));
    }

    #[test]
    fn reassignment_uses_one_new_reservation_even_when_many_contacts_have_to_shift() {
        let cell = |x| Point::new(x, 0);
        let mut choices: Vec<_> = (0..256).map(|x| vec![cell(x), cell(x + 1)]).collect();
        choices.push(vec![cell(0)]);
        let mut added = Vec::new();
        let assignment = reserve_approaches(
            &choices,
            |p| p,
            |p| {
                added.push(p);
                true
            },
        );
        assert_eq!(added, (0..=256).map(cell).collect::<Vec<_>>());
        assert_eq!(assignment[256], Some(cell(0)));
        for i in 0..256 {
            assert_eq!(assignment[i], Some(choices[i][1]));
        }
    }
}
