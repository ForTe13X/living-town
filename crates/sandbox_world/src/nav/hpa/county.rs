//! Intercity and county roads use the same node at the same chainage.
//! Split both axes so a turn neither jumps a road nor pays twice for
//! reaching the next original vertex.
use super::*;
use worldgen::{region::CountyRoadSegment, regional::HighwayAlignment};

#[derive(Default)]
pub(super) struct CountyNetwork {
    cuts: FxHashMap<(Point, Point), SmallVec<[Point; 4]>>,
    bins: FxHashSet<(i32, i32)>,
}

fn junction(graph: &mut HpaGraph, point: Point) -> u32 {
    graph.add_portal(
        StoreyPosition { point, level: 0 },
        PortalKind::HighwayJunction,
    )
}

// Integer supercover cells can be up to one metre from the centreline.
fn on_axis(seg: CountyRoadSegment, p: Point) -> bool {
    let dx = i64::from(seg.to.x - seg.from.x);
    let dy = i64::from(seg.to.y - seg.from.y);
    let x = i64::from(p.x - seg.from.x);
    let y = i64::from(p.y - seg.from.y);
    let length = dx * dx + dy * dy;
    let cross = x * dy - y * dx;
    (0..=length).contains(&(x * dx + y * dy)) && cross * cross <= length
}

impl CountyNetwork {
    fn cut(&mut self, road: CountyRoadSegment, point: Point) {
        self.cuts
            .entry((road.from, road.to))
            .or_default()
            .push(point);
        self.bins.insert(county_anchor_bin(point));
    }

    pub(super) fn highway(
        &mut self,
        graph: &mut HpaGraph,
        road: HighwayAlignment,
        start: Option<u32>,
        end: Option<u32>,
        class: RoadClass,
    ) {
        let mut previous = start;
        let mut base = 0;
        for cut in road.junctions {
            let p = road.tiles[cut.station];
            self.cut(cut.road, p);
            let id = junction(graph, p);
            if previous != Some(id) {
                graph.connect_polyline_chain(
                    previous,
                    Some(id),
                    &road.tiles[base..=cut.station],
                    160,
                    PortalKind::HighwayJunction,
                    Some(class),
                );
            }
            previous = Some(id);
            base = cut.station;
        }
        graph.connect_polyline_chain(
            previous,
            end,
            &road.tiles[base..],
            160,
            PortalKind::HighwayJunction,
            Some(class),
        );
    }

    pub(super) fn close(mut self, graph: &mut HpaGraph, region: &RegionalWorld) {
        let atlas = region.atlas();
        for conn in region.county_connections() {
            // CountyConnection terminates on a district street. A town
            // which replaced that grid has its own surveyed approaches.
            if region.features().non_grid_towns
                && region.non_grid_town_for(conn.settlement).is_some()
            {
                continue;
            }
            let Some(path) = conn.route() else { continue };
            // Shifted approaches may leave the county alignment before
            // the boundary and end several blocks beyond it.
            let (Some(&outside), Some(&entry)) = (path.first(), path.last()) else {
                continue;
            };
            let out_node = junction(graph, outside);
            let ent_node = graph.add_portal(
                StoreyPosition {
                    point: entry,
                    level: 0,
                },
                PortalKind::StreetBoundary,
            );
            graph.connect_polyline_chain(
                Some(out_node),
                Some(ent_node),
                &path,
                96,
                PortalKind::HighwayJunction,
                Some(RoadClass::Local),
            );
            if let Some(s_node) = graph.settlement_portal(conn.settlement) {
                let s_pt = graph.nodes[s_node as usize].pos.point;
                graph.connect_road_leg(
                    ent_node,
                    s_node,
                    manhattan_pt(entry, s_pt),
                    RoadClass::Local,
                );
            }
            for road in atlas.county_segments_in_chunk(outside.chunk()) {
                if on_axis(road, outside) {
                    self.cut(road, outside);
                }
            }
        }
        const COLLECTOR_SPINE_M: i32 = 7_500;
        const SPINE_TOL_M: i32 = 420;
        let on_collector_spine = |p: Point| -> bool {
            let rx = (p.x - REGION_MIN_X).rem_euclid(COLLECTOR_SPINE_M);
            let ry = (p.y - REGION_MIN_Y).rem_euclid(COLLECTOR_SPINE_M);
            rx <= SPINE_TOL_M
                || rx >= COLLECTOR_SPINE_M - SPINE_TOL_M
                || ry <= SPINE_TOL_M
                || ry >= COLLECTOR_SPINE_M - SPINE_TOL_M
        };
        for seg in atlas.county_segments() {
            let key = (seg.from, seg.to);
            let near_join = self.bins.contains(&county_anchor_bin(seg.from))
                || self.bins.contains(&county_anchor_bin(seg.to))
                || self.cuts.contains_key(&key);
            if !near_join && !(on_collector_spine(seg.from) && on_collector_spine(seg.to)) {
                continue;
            }
            let mut points = self.cuts.remove(&key).unwrap_or_default();
            points.push(seg.from);
            points.push(seg.to);
            points.sort_unstable_by_key(|&p| (manhattan_pt(seg.from, p), p));
            points.dedup();
            for pair in points.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                if region.county_corridor_available(a, b) {
                    let left = junction(graph, a);
                    let right = junction(graph, b);
                    graph.connect_road_leg(left, right, manhattan_pt(a, b), RoadClass::Local);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Sandbox,
        nav::{LongRouteMode, VehicleKind},
    };

    #[test]
    fn a_through_driver_can_turn_onto_a_county_road_between_two_highways() {
        // The only other road-graph connection is through a settlement
        // nine kilometres beyond the destination.
        let mut world = Sandbox::new_region_version(42, 400).expect("road survey");
        let start = Point::new(-38677, -68255);
        let end = Point::new(-38619, -70968);
        for (a, b) in [(start, end), (end, start)] {
            let mut route = world
                .plan_long_horizon_route(a, b, LongRouteMode::Car)
                .expect("route");
            assert_eq!((route.start, route.goal), (a, b));
            let mut here = a;
            let mut steps = 0;
            while !route.is_finished(here) {
                if route.local_window.len() <= 64 {
                    assert!(
                        world.refill_corridor_window(&mut route, here),
                        "stopped at {here:?}"
                    );
                }
                let next = route.local_window.pop_front().expect("drive edge");
                assert!(world.can_drive_vehicle_kind_between(here, next, VehicleKind::Car));
                here = next;
                steps += 1;
                assert!(steps < 6500, "unnecessary detour at {here:?}");
            }
            eprintln!("highway to county to town {a:?} -> {b:?}: {steps}m");
            assert!(steps >= manhattan_pt(a, b));
        }
    }
}
