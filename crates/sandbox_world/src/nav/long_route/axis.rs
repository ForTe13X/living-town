//! A painted road is a cheap guide. Only a contiguous run of legal steps
//! can enter the steering window. Obstructions fall back to the usual search.
use super::*;

impl Sandbox {
    pub(super) fn axis_route(
        &self,
        start: Point,
        goal: Point,
        mode: LongRouteMode,
    ) -> Option<LongHorizonRoute> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        let tiles = region.road_axis_between(start, goal)?;
        let distance = tiles.len().checked_sub(1)?;
        // Do not follow a long switchback around a short local request.
        if distance > 2 * manhattan(start, goal) as usize {
            return None;
        }
        let take = match mode.vehicle_kind() {
            Some(kind) => self.open_road_approaches(&tiles, kind)?,
            None => {
                let n = worldgen::CHUNK_SIZE as usize;
                if !tiles
                    .get(..=n)?
                    .windows(2)
                    .all(|p| self.corridor_step_cost(p[0], p[1], mode).is_some())
                {
                    return None;
                }
                n
            }
        };
        let mut macro_waypoints: Vec<_> = tiles.iter().step_by(STATION_INTERVAL).copied().collect();
        if macro_waypoints.last() != Some(&goal) {
            macro_waypoints.push(goal);
        }
        let mode_on_road = match mode {
            LongRouteMode::Foot => TravelMode::Walk,
            LongRouteMode::Bicycle => TravelMode::Bicycle,
            LongRouteMode::Car => TravelMode::Car,
            LongRouteMode::Rv => TravelMode::Rv,
            LongRouteMode::Multimodal => return None,
        };
        Some(LongHorizonRoute {
            start,
            goal,
            mode,
            macro_waypoints,
            legs: vec![LongHorizonLeg {
                from: start,
                to: goal,
                mode: mode_on_road,
                portal_kind: PortalKind::HighwayJunction,
                distance_m: distance as u32,
            }],
            macro_cursor: 1 + take / STATION_INTERVAL,
            local_window: tiles[1..=take].iter().copied().collect(),
            total_distance_m: distance as u32,
            adjacent_goal: false,
            survey: None,
        })
    }

    /// Match the active guide against the road, including one station
    /// beyond this window so an obstruction at a waypoint is bypassable.
    /// A failed attempt leaves the caller's steering and cursor intact.
    pub(super) fn follow_axis(
        &self,
        route: &mut LongHorizonRoute,
        anchor: Point,
        room: usize,
    ) -> Option<()> {
        if room == 0 || route.adjacent_goal || route.mode == LongRouteMode::Multimodal {
            return None;
        }
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        let guides = route.macro_waypoints.get(route.macro_cursor..)?;
        let count = guides.len().min(room.div_ceil(STATION_INTERVAL) + 1);
        let end = *guides[..count].last()?;
        let tiles = region.road_axis_between(anchor, end)?;
        if tiles.len() < 2 || tiles.len() > 1 + room + 2 * STATION_INTERVAL {
            return None;
        }
        let mut stations = Vec::with_capacity(count);
        let mut cursor = 0;
        for &guide in &guides[..count] {
            cursor += tiles[cursor..].iter().position(|&p| p == guide)?;
            stations.push(cursor);
        }

        let mut steps = Vec::with_capacity(room);
        let cost = |a, b| self.corridor_step_cost(a, b, route.mode);
        let mut i = 0;
        let mut joined = 0;
        while i + 1 < tiles.len() && steps.len() < room {
            if cost(tiles[i], tiles[i + 1]).is_some() {
                i += 1;
                steps.push(tiles[i]);
                continue;
            }
            // Leave enough space to turn before a parked vehicle. Rejoin a
            // short distance beyond the obstruction, even when it covers a
            // guide. A closed road still falls back to the wider search.
            let turn = i.saturating_sub(6).max(joined);
            let rejoin = (i + worldgen::CHUNK_SIZE as usize).min(tiles.len() - 1);
            let (a, b) = (tiles[turn], tiles[rejoin]);
            let bounds = corridor_bounds(a, b, 12);
            let around = local_astar_weighted(a, b, false, Some(bounds), 1024, 2, None, cost)?;
            steps.truncate(steps.len() - (i - turn));
            if steps.len() + around.len() > room {
                if steps.is_empty() {
                    return None;
                }
                i = turn;
                break;
            }
            steps.extend(around);
            joined = rejoin;
            i = rejoin;
        }
        route.macro_cursor += stations.partition_point(|&station| station <= i);
        route.local_window.extend(steps);
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_parked_vehicle_on_a_guide_is_bypassed_in_both_directions() {
        let mut world = Sandbox::new_region_v2(573114).expect("region");
        let source = world.shared_worldgen();
        let WorldSource::Region(region) = source.as_ref() else {
            unreachable!()
        };
        // Start and finish partway along a broad road, away from town hubs.
        let path = region
            .atlas()
            .roads()
            .iter()
            .filter(|link| link.class.half_width_metres() >= 5)
            .filter_map(|link| region.road_link_route(link.from, link.to))
            .find(|road| road.len() > 4_096)
            .expect("through road");
        let origin = path.len() / 2 - 6 * STATION_INTERVAL;
        let (a, b) = (path[origin], path[origin + 12 * STATION_INTERVAL]);
        let mut leg = world
            .plan_long_horizon_route(a, b, LongRouteMode::Car)
            .expect("open road");
        let blocked = leg.macro_waypoints[2];
        let bay = world.parking.register_bay(blocked, 0, VehicleKind::Car);
        world
            .parking
            .spawn_vehicle(VehicleKind::Car, None, Some(bay), blocked);
        for (from, to) in [(a, b), (b, a)] {
            if from == b {
                leg = world
                    .plan_long_horizon_route(from, to, LongRouteMode::Car)
                    .expect("reverse");
            }
            assert_eq!((leg.start, leg.goal), (from, to));
            assert!(leg.macro_waypoints.contains(&blocked));
            let mut at = from;
            let mut travelled = 0;
            while at != to {
                let next = if from == a {
                    if leg.local_window.len() <= REFILL_LOW_WATERMARK {
                        assert!(world.refill_corridor_window(&mut leg, at));
                    }
                    leg.local_window.pop_front().expect("survey progress")
                } else {
                    world.player = at;
                    let before = leg.local_window.len();
                    let next = world.next_corridor_step(&mut leg).expect("live progress");
                    if travelled == 0 {
                        assert_eq!(leg.local_window.len() + 1, before);
                    }
                    next
                };
                assert!(leg.local_window.len() < CORRIDOR_WINDOW_METRES as usize);
                assert_ne!(next, blocked);
                assert!(world.can_drive_vehicle_kind_between(at, next, VehicleKind::Car));
                at = next;
                travelled += 1;
                assert!(travelled <= 13 * STATION_INTERVAL);
            }
        }
    }
}
