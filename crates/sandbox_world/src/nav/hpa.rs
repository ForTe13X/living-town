//! Hierarchical Pathfinding A* (HPA*) multimodal portal graph across
//! doorways, stairs, lifts, streets, bus/rail/subway stops, and parking bays.

#![warn(clippy::unwrap_used)]

use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use worldgen::{Point, regional::RegionalWorld, storeys::StoreyPosition};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PortalKind {
    Doorway,
    Stair,
    Lift,
    Escalator,
    StreetBoundary,
    BusStop,
    RailStop,
    SubwayStop,
    ParkingBay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u16)]
pub enum TravelMode {
    Walk = 1 << 0,
    Bicycle = 1 << 1,
    Car = 1 << 2,
    Bus = 1 << 3,
    Rail = 1 << 4,
    Subway = 1 << 5,
    AirportLink = 1 << 6,
    AirportCoach = 1 << 7,
    Stair = 1 << 8,
    Lift = 1 << 9,
    Escalator = 1 << 10,
}

impl TravelMode {
    pub const ALL_PEDESTRIAN: u16 = (Self::Walk as u16)
        | (Self::Bus as u16)
        | (Self::Rail as u16)
        | (Self::Subway as u16)
        | (Self::AirportLink as u16)
        | (Self::AirportCoach as u16)
        | (Self::Stair as u16)
        | (Self::Lift as u16)
        | (Self::Escalator as u16);

    pub const ALL_MULTIMODAL: u16 =
        Self::ALL_PEDESTRIAN | (Self::Bicycle as u16) | (Self::Car as u16);

    #[inline]
    pub const fn bit(self) -> u16 {
        self as u16
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortalNode {
    pub id: u32,
    pub pos: StoreyPosition,
    pub kind: PortalKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortalEdge {
    pub to: u32,
    pub cost: u32,
    pub mode: TravelMode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PortalStep {
    pub node: u32,
    pub pos: StoreyPosition,
    pub kind: PortalKind,
    pub mode: TravelMode,
    pub cumulative_cost: u32,
}

#[derive(Clone, Debug, Default)]
pub struct HpaGraph {
    nodes: Vec<PortalNode>,
    edges: Vec<SmallVec<[PortalEdge; 4]>>,
    by_pos: FxHashMap<(StoreyPosition, PortalKind), u32>,
}

impl HpaGraph {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn node(&self, id: u32) -> Option<PortalNode> {
        self.nodes.get(id as usize).copied()
    }

    pub fn edges_from(&self, id: u32) -> &[PortalEdge] {
        self.edges.get(id as usize).map_or(&[], SmallVec::as_slice)
    }

    pub fn add_portal(&mut self, pos: StoreyPosition, kind: PortalKind) -> u32 {
        if let Some(&id) = self.by_pos.get(&(pos, kind)) {
            return id;
        }
        let id = self.nodes.len() as u32;
        self.nodes.push(PortalNode { id, pos, kind });
        self.edges.push(SmallVec::new());
        self.by_pos.insert((pos, kind), id);
        id
    }

    pub fn connect_directed(&mut self, from: u32, to: u32, cost: u32, mode: TravelMode) {
        let Some(list) = self.edges.get_mut(from as usize) else {
            return;
        };
        if let Some(existing) = list.iter_mut().find(|e| e.to == to && e.mode == mode) {
            existing.cost = existing.cost.min(cost.max(1));
        } else {
            list.push(PortalEdge {
                to,
                cost: cost.max(1),
                mode,
            });
        }
    }

    pub fn connect_bidir(&mut self, a: u32, b: u32, cost: u32, mode: TravelMode) {
        self.connect_directed(a, b, cost, mode);
        self.connect_directed(b, a, cost, mode);
    }

    /// Populate multimodal portals from a `RegionalWorld` (bus loops, rail lines,
    /// subway stations, airport links, and street boundaries between adjacent stops).
    pub fn build_from_region(region: &RegionalWorld) -> Self {
        let mut graph = Self::new();
        let mut ground_hubs: Vec<u32> = Vec::new();

        for line in region.bus_loops() {
            let s0 = graph.add_portal(
                StoreyPosition {
                    point: line.stops[0].boarding,
                    level: 0,
                },
                PortalKind::BusStop,
            );
            let s1 = graph.add_portal(
                StoreyPosition {
                    point: line.stops[1].boarding,
                    level: 0,
                },
                PortalKind::BusStop,
            );
            let leg_cost = (line.lane.len() as u32 / 5).max(8);
            graph.connect_bidir(s0, s1, leg_cost, TravelMode::Bus);
            ground_hubs.push(s0);
            ground_hubs.push(s1);
        }

        for link in region.airport_links() {
            let s0 = graph.add_portal(
                StoreyPosition {
                    point: link.stops[0].boarding,
                    level: 0,
                },
                PortalKind::BusStop,
            );
            let s1 = graph.add_portal(
                StoreyPosition {
                    point: link.stops[1].boarding,
                    level: 0,
                },
                PortalKind::BusStop,
            );
            let leg_cost = (link.lane.len() as u32 / 8).max(8);
            graph.connect_bidir(s0, s1, leg_cost, TravelMode::AirportLink);
            ground_hubs.push(s0);
            ground_hubs.push(s1);
        }

        for station in region.subway_stations() {
            let ground = graph.add_portal(
                StoreyPosition {
                    point: station.lift.stop(0).map_or(station.id, |s| s.landing.point),
                    level: 0,
                },
                PortalKind::Lift,
            );
            let lower = graph.add_portal(
                StoreyPosition {
                    point: station
                        .lift
                        .stop(-1)
                        .map_or(station.id, |s| s.landing.point),
                    level: -1,
                },
                PortalKind::SubwayStop,
            );
            graph.connect_bidir(ground, lower, 6, TravelMode::Lift);
            ground_hubs.push(ground);
        }

        for line in region.subway_rail_lines() {
            let mut prev: Option<u32> = None;
            for stop in &line.stops {
                if let Some(contact) = region.subway_rail_stop(stop.station) {
                    let node = graph.add_portal(contact.boarding, PortalKind::RailStop);
                    if let Some(p) = prev {
                        let p_pos = graph.nodes[p as usize].pos.point;
                        let dist = p_pos.x.abs_diff(contact.boarding.point.x)
                            + p_pos.y.abs_diff(contact.boarding.point.y);
                        graph.connect_bidir(p, node, (dist / 12).max(5), TravelMode::Rail);
                    }
                    prev = Some(node);
                }
            }
        }

        // Link nearby ground hubs with street walk / bike / car transfer edges.
        ground_hubs.sort_unstable();
        ground_hubs.dedup();
        for i in 0..ground_hubs.len() {
            let a = ground_hubs[i];
            let pa = graph.nodes[a as usize].pos.point;
            for &b in &ground_hubs[i + 1..] {
                let pb = graph.nodes[b as usize].pos.point;
                let dist = pa.x.abs_diff(pb.x).saturating_add(pa.y.abs_diff(pb.y));
                if dist <= 600 {
                    graph.connect_bidir(a, b, dist.max(1), TravelMode::Walk);
                }
                if dist <= 4_000 {
                    graph.connect_bidir(a, b, (dist / 3).max(1), TravelMode::Bicycle);
                    graph.connect_bidir(a, b, (dist / 10).max(1), TravelMode::Car);
                }
            }
        }

        graph
    }

    /// Find a multimodal portal path between `start` and `goal` using allowed `TravelMode` bits.
    pub fn find_route(
        &self,
        start: StoreyPosition,
        goal: StoreyPosition,
        allowed_modes_mask: u16,
    ) -> Option<Vec<PortalStep>> {
        if self.nodes.is_empty() {
            return None;
        }
        let dist = |a: StoreyPosition, b: StoreyPosition| -> u32 {
            a.point
                .x
                .abs_diff(b.point.x)
                .saturating_add(a.point.y.abs_diff(b.point.y))
                .saturating_add(u32::from(a.level.abs_diff(b.level)) * 12)
        };

        // Pick closest entry portal on start level (or nearest within 256m) and goal portal.
        let start_node = self
            .nodes
            .iter()
            .filter(|n| n.pos.level == start.level)
            .min_by_key(|n| (dist(start, n.pos), n.id))?;
        let goal_node = self
            .nodes
            .iter()
            .filter(|n| n.pos.level == goal.level)
            .min_by_key(|n| (dist(goal, n.pos), n.id))?;

        if start_node.id == goal_node.id {
            return Some(vec![PortalStep {
                node: start_node.id,
                pos: start_node.pos,
                kind: start_node.kind,
                mode: TravelMode::Walk,
                cumulative_cost: dist(start, start_node.pos),
            }]);
        }

        #[derive(Copy, Clone, Eq, PartialEq)]
        struct State {
            f: u32,
            g: u32,
            node: u32,
        }
        impl Ord for State {
            fn cmp(&self, other: &Self) -> std::cmp::Ordering {
                self.f
                    .cmp(&other.f)
                    .then_with(|| self.g.cmp(&other.g))
                    .then_with(|| self.node.cmp(&other.node))
            }
        }
        impl PartialOrd for State {
            fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
                Some(self.cmp(other))
            }
        }

        let n = self.nodes.len();
        let mut g_score = vec![u32::MAX; n];
        let mut came_from: Vec<Option<(u32, TravelMode)>> = vec![None; n];
        let mut open = BinaryHeap::new();

        let entry_cost = dist(start, start_node.pos);
        g_score[start_node.id as usize] = entry_cost;
        open.push(Reverse(State {
            f: entry_cost.saturating_add(dist(start_node.pos, goal_node.pos) / 12),
            g: entry_cost,
            node: start_node.id,
        }));

        while let Some(Reverse(State { g, node, .. })) = open.pop() {
            if node == goal_node.id {
                let mut steps = Vec::new();
                let mut cur = node;
                loop {
                    let p = self.nodes[cur as usize];
                    let mode = came_from[cur as usize].map_or(TravelMode::Walk, |(_, m)| m);
                    steps.push(PortalStep {
                        node: cur,
                        pos: p.pos,
                        kind: p.kind,
                        mode,
                        cumulative_cost: g_score[cur as usize],
                    });
                    if let Some((prev, _)) = came_from[cur as usize] {
                        cur = prev;
                    } else {
                        break;
                    }
                }
                steps.reverse();
                return Some(steps);
            }
            if g > g_score[node as usize] {
                continue;
            }
            for edge in &self.edges[node as usize] {
                if (edge.mode.bit() & allowed_modes_mask) == 0 {
                    continue;
                }
                let next_g = g.saturating_add(edge.cost);
                if next_g < g_score[edge.to as usize] {
                    g_score[edge.to as usize] = next_g;
                    came_from[edge.to as usize] = Some((node, edge.mode));
                    let h = dist(self.nodes[edge.to as usize].pos, goal_node.pos) / 12;
                    open.push(Reverse(State {
                        f: next_g.saturating_add(h),
                        g: next_g,
                        node: edge.to,
                    }));
                }
            }
        }
        None
    }

    pub fn connect_nearby_portals(&mut self, max_walk_dist: u32, mode: TravelMode) {
        let len = self.nodes.len();
        for i in 0..len {
            let a = self.nodes[i];
            for j in (i + 1)..len {
                let b = self.nodes[j];
                if a.pos.level != b.pos.level {
                    continue;
                }
                let d =
                    a.pos.point.x.abs_diff(b.pos.point.x) + a.pos.point.y.abs_diff(b.pos.point.y);
                if d <= max_walk_dist {
                    self.connect_bidir(a.id, b.id, d.max(1), mode);
                }
            }
        }
    }

    pub fn nearest_portal(&self, pos: StoreyPosition) -> Option<PortalNode> {
        self.nodes
            .iter()
            .filter(|n| n.pos.level == pos.level)
            .min_by_key(|n| {
                (
                    n.pos.point.x.abs_diff(pos.point.x) + n.pos.point.y.abs_diff(pos.point.y),
                    n.id,
                )
            })
            .copied()
    }

    pub fn add_parking_bay_portal(&mut self, point: Point) -> u32 {
        self.add_portal(StoreyPosition { point, level: 0 }, PortalKind::ParkingBay)
    }
}
