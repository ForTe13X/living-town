//! A good place to spawn or stand is not always a good place to sleep.
//! Fit the whole household together, keeping paths to the door, services
//! and the free side of every earlier bed open throughout the night.
use super::{HOUSEHOLD_CAPACITY, HomeFloor, Point, StoreyPosition};
use worldgen::furnishing::service::Circulation;

mod spans;
mod town;
pub(crate) use town::town_bed_sides;

/// Preserve working sides before considering the surface of the room.
/// A bedroom's clear floor is not itself a registered bed.
#[derive(Clone, Copy, PartialEq, Eq, Ord, PartialOrd)]
pub(super) enum Place {
    Control,
    Bedroom,
    Living,
    Other,
}

impl Place {
    pub(super) fn in_room(room: super::RoomKind) -> Option<Self> {
        match room {
            super::RoomKind::Rest => Some(Self::Bedroom),
            super::RoomKind::Living => Some(Self::Living),
            super::RoomKind::Bath => None,
            _ => Some(Self::Other),
        }
    }
}

impl HomeFloor {
    pub(crate) fn rest_for(&self, member: usize) -> Option<StoreyPosition> {
        // A save from before capacity checks can already contain a large
        // family in a small flat. Preserve its lease and give the overflow
        // distinct remaining positions within the same private floor.
        self.rest
            .get(member)
            .copied()
            .or_else(|| {
                self.points
                    .iter()
                    .filter(|p| !self.rest.contains(p) && !self.floor_pots.contains(p))
                    .nth(member.saturating_sub(self.rest.len()))
                    .copied()
            })
            .map(|point| StoreyPosition {
                point,
                level: self.level,
            })
    }

    pub(super) fn with_rest(
        mut self,
        rank: impl Fn(Point) -> Option<Place>,
        step: impl Fn(Point, Point) -> bool,
    ) -> Self {
        let points = self.points.clone();
        let mut graph = Circulation::new(&points, &step);
        let options = self.pause_options(&mut graph, &rank);
        let mut fixed = Vec::new();
        let mut spare = Vec::new();
        for (class, _, p) in options {
            if class == Place::Control {
                if fixed.len() < HOUSEHOLD_CAPACITY && graph.reserve(p) {
                    fixed.push(p);
                }
            } else {
                spare.push(p);
            }
        }
        self.fit_places(
            fixed,
            &spare,
            |a, b| {
                matches!(rank(a), Some(Place::Bedroom | Place::Living))
                    && rank(a) == rank(b)
                    && step(a, b)
            },
            |held| graph.can_hold(held),
        );
        self
    }

    fn pause_options(
        &mut self,
        graph: &mut Circulation<'_>,
        rank: impl Fn(Point) -> Option<Place>,
    ) -> Vec<(Place, usize, Point)> {
        // Keep long-lived resting and standing positions off the only
        // route to a room. Choose the edge before the middle and use
        // point order to break ties, including on a loaded lease.
        let mut options = Vec::with_capacity(self.points.len());
        let mut passages = Vec::new();
        for &p in self.points.iter() {
            if !graph.can_pause(p) {
                passages.push(p);
            } else if !self.floor_pots.contains(&p)
                && let Some(priority) = rank(p)
            {
                options.push((priority, graph.degree(p), p));
            }
        }
        options.sort_unstable();
        self.passages = passages.into();
        options
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sleeping_family_preserves_the_only_passage_and_each_wake_route() {
        // Both rooms share the one-cell throat at (3,1). Treat it as a
        // preferred bed to exercise the topology check independently.
        let mut cells = vec![Point::new(3, 1)];
        for x in [0, 1, 2, 4, 5, 6] {
            for y in 0..3 {
                cells.push(Point::new(x, y));
            }
        }
        let floor = HomeFloor::from_points(3, cells).with_rest(
            |p| {
                Some(if p.x == 3 {
                    Place::Control
                } else {
                    Place::Bedroom
                })
            },
            |_, _| true,
        );
        assert_eq!(floor.rest.len(), HOUSEHOLD_CAPACITY);
        assert!(!floor.rest.contains(&Point::new(3, 1)));
        assert!(floor.passages.contains(&Point::new(3, 1)));
        assert!(!floor.passages.contains(&Point::new(1, 1)));
        for &bed in floor.rest.iter() {
            assert!(
                floor
                    .points
                    .iter()
                    .any(|&q| !floor.rest.contains(&q) && crate::cardinal_neighbors(bed, q))
            );
        }
        let mut open = vec![Point::new(3, 1)];
        let mut cursor = 0;
        while cursor < open.len() {
            for &q in floor.points.iter() {
                if !floor.rest.contains(&q)
                    && !open.contains(&q)
                    && crate::cardinal_neighbors(open[cursor], q)
                {
                    open.push(q);
                }
            }
            cursor += 1;
        }
        assert_eq!(open.len() + floor.rest.len(), floor.points.len());
    }
}
