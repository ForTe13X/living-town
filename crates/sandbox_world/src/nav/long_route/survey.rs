//! A bounded survey is useful for a delivery or itinerary whose end must
//! be reachable before setting out. Ordinary exploration can still stream
//! a continent at a time. Both consume exactly the same ground edges.
use super::*;
use rustc_hash::FxHashMap;

const STATION_INTERVAL: usize = 128;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Survey {
    tail: Point,
    directions: VecDeque<u8>,
}

impl Survey {
    pub(super) fn remaining(&self) -> u32 {
        self.directions.len() as u32
    }

    /// Fill only the live window. A new obstacle can invalidate the plan
    /// at any step, in which case local routing takes over from that tile.
    pub(super) fn extend(
        &mut self,
        from: Point,
        window: &mut VecDeque<Point>,
        length: usize,
    ) -> bool {
        if from != self.tail {
            return false;
        }
        while window.len() < length {
            let Some(index) = self.directions.pop_front() else {
                break;
            };
            let Some(&(dx, dy, _)) = crate::nav::DIRS.get(usize::from(index)) else {
                return false;
            };
            self.tail = Point::new(self.tail.x + dx, self.tail.y + dy);
            window.push_back(self.tail);
        }
        true
    }

    pub(super) fn next_station(&self, total: u32, count: usize) -> usize {
        if self.directions.is_empty() {
            count
        } else {
            (total.saturating_sub(self.remaining()) as usize / STATION_INTERVAL + 1)
                .min(count.saturating_sub(1))
        }
    }
}

fn record(path: &mut Vec<Point>, indexes: &mut FxHashMap<Point, usize>, point: Point) {
    if let Some(&back) = indexes.get(&point) {
        // A macro guide may land on the wrong side of a junction.
        // Erase the closed walk only, leaving both real boundary edges.
        for p in path.drain(back + 1..) {
            indexes.remove(&p);
        }
    } else {
        indexes.insert(point, path.len());
        path.push(point);
    }
}

impl Sandbox {
    /// Resolve a bounded drive all the way to the requested curb. The
    /// returned length counts physical one-metre steps, excluding stops.
    /// This query never moves an actor, reserves a bay or starts a vehicle.
    pub fn survey_drive(
        &mut self,
        start: Point,
        end: Point,
        kind: VehicleKind,
        max_metres: u32,
    ) -> Option<LongHorizonRoute> {
        self.survey_drive_stage(start, end, kind, max_metres, |_, p, _| p == start)
    }

    /// Select the first acceptable departure along a surveyed road. The
    /// predicate receives the exact remaining driving distance, and can
    /// check a parking space or a pickup radius without routing again.
    pub fn survey_drive_stage(
        &mut self,
        start: Point,
        end: Point,
        kind: VehicleKind,
        max_metres: u32,
        mut accept: impl FnMut(&Self, Point, u32) -> bool,
    ) -> Option<LongHorizonRoute> {
        if !kind.is_player_drivable() || max_metres == 0 || manhattan(start, end) > max_metres {
            return None;
        }
        let exit = self.curb_access(end, kind)?.pedestrian_exit;
        let mut route =
            self.plan_long_horizon_route(start, end, LongRouteMode::from_vehicle_kind(kind))?;
        if route.start != start
            || route.goal != end
            || route.adjacent_goal
            || route.total_distance_m > max_metres.saturating_add(max_metres / 2)
        {
            return None;
        }
        let mut path = vec![start];
        let mut indexes = FxHashMap::default();
        indexes.insert(start, 0);
        let mut here = start;
        let mut budget = max_metres.saturating_mul(2);
        while here != end {
            if budget == 0
                || path.len() as u32 > max_metres.saturating_add(CORRIDOR_WINDOW_METRES as u32)
            {
                return None;
            }
            budget -= 1;
            if route.local_window.len() <= REFILL_LOW_WATERMARK
                && !self.refill_corridor_window(&mut route, here)
            {
                return None;
            }
            let next = route.local_window.pop_front()?;
            if !crate::cardinal_neighbors(here, next) {
                return None;
            }
            record(&mut path, &mut indexes, next);
            here = next;
        }
        // A through-road can admit the vehicle yet leave its door facing
        // a wall. Constrain only the final edge and re-solve a short tail
        // if the long route approached across the desired parking axis.
        let prior = *path.iter().rev().nth(1)?;
        if self.arrival_exit(prior, end, kind) != Some(exit) {
            let pivot = path
                .len()
                .saturating_sub(1 + 2 * worldgen::CHUNK_SIZE as usize);
            let anchor = path[pivot];
            let bounds = corridor_bounds(anchor, end, 2 * worldgen::CHUNK_SIZE);
            let suffix =
                local_astar_weighted(anchor, end, false, Some(bounds), 8192, 1, None, |a, b| {
                    if indexes.get(&b).is_some_and(|&i| i < pivot)
                        || (b == end && self.arrival_exit(a, b, kind) != Some(exit))
                    {
                        return None;
                    }
                    self.drive_step_cost_at_ground(a, b, kind).ok()
                })?;
            path.truncate(pivot + 1);
            path.extend(suffix);
        }
        let length = path.len() - 1;
        if length == 0 || length > max_metres as usize {
            return None;
        }
        let first = path[..length]
            .iter()
            .enumerate()
            .position(|(i, &p)| accept(self, p, (length - i) as u32))?;
        let path = &path[first..];
        let length = length - first;
        route.start = path[0];
        route.total_distance_m = length as u32;
        // This is now one continuous vehicle leg with a surveyed end.
        // Coarse graph guides can include a detour no longer on the route.
        route.legs = vec![LongHorizonLeg {
            from: route.start,
            to: end,
            mode: match kind {
                VehicleKind::Car => TravelMode::Car,
                VehicleKind::Rv => TravelMode::Rv,
                VehicleKind::Bicycle => TravelMode::Bicycle,
                VehicleKind::Ferry => return None,
            },
            portal_kind: PortalKind::StreetBoundary,
            distance_m: length as u32,
        }];
        route.macro_waypoints = path.iter().step_by(STATION_INTERVAL).copied().collect();
        if route.macro_waypoints.last() != Some(&end) {
            route.macro_waypoints.push(end);
        }
        let take = length.min(CORRIDOR_WINDOW_METRES as usize);
        route.local_window = path[1..=take].iter().copied().collect();
        let mut directions = VecDeque::with_capacity(length - take);
        for edge in path[take..].windows(2) {
            let (dx, dy) = (edge[1].x - edge[0].x, edge[1].y - edge[0].y);
            directions.push_back(
                crate::nav::DIRS
                    .iter()
                    .position(|&(x, y, _)| (x, y) == (dx, dy))? as u8,
            );
        }
        let survey = Survey {
            tail: path[take],
            directions,
        };
        route.macro_cursor =
            survey.next_station(route.total_distance_m, route.macro_waypoints.len());
        route.survey = Some(survey);
        Some(route)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_survey_counts_drivable_edges_and_preserves_a_bounded_live_window() {
        let mut world = Sandbox::new_region_version(42, 400).expect("world");
        let start = Point::new(-38677, -68255);
        let end = Point::new(-38619, -70968);
        let car = VehicleKind::Car;
        let before = world.player();
        assert!(world.survey_drive(start, end, car, 2000).is_none());
        let mut route = world
            .survey_drive(start, end, car, 6500)
            .expect("county shortcut");
        assert_eq!(world.player(), before);
        assert_eq!(route.remaining_distance_m(start), route.total_distance_m);
        let mut seen = rustc_hash::FxHashSet::default();
        let mut at = start;
        for i in 0..route.total_distance_m {
            assert!(seen.insert(at), "closed loop at {at:?}");
            if i == 817 {
                route = serde_json::from_slice(
                    &serde_json::to_vec(&route).expect("serialize rolling window"),
                )
                .expect("restore rolling window");
            }
            if route.local_window.len() <= REFILL_LOW_WATERMARK {
                assert!(world.refill_corridor_window(&mut route, at));
            }
            assert!(route.local_window.len() <= CORRIDOR_WINDOW_METRES as usize);
            assert_eq!(route.remaining_distance_m(at), route.total_distance_m - i);
            let to = route.local_window.pop_front().expect("next steering input");
            assert!(
                world.can_drive_vehicle_kind_between(at, to, car),
                "{at:?} -> {to:?}"
            );
            at = to;
        }
        assert!(route.is_finished(at));
        assert_eq!(at, end);
        assert_eq!(world.player(), before);
    }

    #[test]
    fn deleting_a_closed_walk_preserves_the_junction_itself() {
        let (mut path, mut index) = (Vec::new(), FxHashMap::default());
        for x in [0, 1, 2, 3, 4, 3, 2, 1, 2, 3] {
            record(&mut path, &mut index, Point::new(x, 0));
        }
        assert_eq!(path.iter().map(|p| p.x).collect::<Vec<_>>(), [0, 1, 2, 3]);
        assert_eq!(index.len(), path.len());
        for (i, p) in path.iter().enumerate() {
            assert_eq!(index[p], i);
        }
    }
}
