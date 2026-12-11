//! Threshold-oriented pedestrian hardstands on the campus grounds.
use super::{MedicalCampus, RegionalWorld, Site, approaches::adjacent, buildable};
use crate::{Point, sample};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub(super) fn fit(world: &RegionalWorld, campus: &MedicalCampus) -> BTreeSet<Point> {
    let mut paved = BTreeSet::new();
    for approach in &campus.approaches {
        let door = approach.door;
        let outside = approach.points[approach.points.len() - 2];
        let outward = [outside.x - door.x, outside.y - door.y];
        let frame = Site {
            entrance: outside,
            inward: outward,
        };
        let hash = sample(world.seed, 0xc143_b235, door.x, door.y);
        let hand = if hash & 1 == 0 { 1 } else { -1 };
        let extra = ((hash >> 1) % 3) as i32;
        // Ordinary hall forecourts, short staff landings and office doorways
        // opening into a wider walkway are distinct profiles on the measured site.
        let profile = if door == campus.entrance {
            Profile::Entrance
        } else if approach.receiving {
            Profile::Service
        } else if outward == campus.inward {
            Profile::Secondary
        } else {
            Profile::Court
        };
        let mut surface = BTreeMap::new();
        for depth in 0..profile.depth(extra) {
            let (left, right) = profile.span(depth, extra);
            for side in -left..=right {
                let point = frame.at(hand * side, depth);
                if campus.grade_cell(point).is_none()
                    && let Some(height) = buildable(world, point)
                {
                    surface.insert(point, height);
                }
            }
        }
        // Keep only surfaces physically continuous with this door's outside square.
        let mut queue = VecDeque::from([outside]);
        let mut reached = BTreeSet::from([outside]);
        while let Some(p) = queue.pop_front() {
            let Some(&height) = surface.get(&p) else {
                continue;
            };
            paved.insert(p);
            for q in adjacent(p) {
                if surface.get(&q).is_some_and(|h| h.abs_diff(height) <= 1) && reached.insert(q) {
                    queue.push_back(q);
                }
            }
        }
    }
    paved
}

#[derive(Clone, Copy)]
enum Profile {
    Entrance,
    Service,
    Secondary,
    Court,
}

impl Profile {
    fn depth(self, extra: i32) -> i32 {
        match self {
            Self::Service => 8 + extra,
            _ => 13 + extra,
        }
    }

    /// Lateral reach on either side of the outward axis at this depth.
    fn span(self, depth: i32, extra: i32) -> (i32, i32) {
        match self {
            Self::Entrance if depth < 4 => (4 + extra, 6),
            Self::Entrance => (7 + extra, 8),
            Self::Service => (5 + extra, 6),
            Self::Secondary if depth < 2 => (1, 2),
            Self::Secondary if depth < 4 => (4 + extra, 7),
            Self::Secondary => (9 + extra, 9),
            Self::Court => (7 + extra, 9 + extra),
        }
    }
}
