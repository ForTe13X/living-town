//! Hierarchical Pathfinding A* (HPA*) v2 continental multimodal portal graph across
//! all 420 settlements, stitched highways, gravity road links, county collector roads,
//! non-grid town intersections, cable-stayed bridges, Alpine Citadel switchbacks,
//! surface rail networks, ferry piers, bus/airport/subway transit, and doorways/lifts.

#![warn(clippy::unwrap_used)]

use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use worldgen::{
    Point, RoadTier,
    region::{REGION_MIN_X, REGION_MIN_Y, RoadClass},
    regional::{MegaKind, RegionalWorld},
    storeys::StoreyPosition,
};

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
struct HpaOpenState {
    f: u32,
    g: u32,
    node: u32,
}

impl Ord for HpaOpenState {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.f
            .cmp(&other.f)
            .then_with(|| self.g.cmp(&other.g))
            .then_with(|| self.node.cmp(&other.node))
    }
}

impl PartialOrd for HpaOpenState {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Reusable generation-stamped scratch buffers for zero-allocation [`HpaGraph::find_route_with_scratch`].
#[derive(Clone, Debug, Default)]
pub struct HpaScratch {
    g_score: Vec<u32>,
    came_from: Vec<Option<(u32, TravelMode)>>,
    seen_generation: Vec<u32>,
    generation: u32,
    open: BinaryHeap<Reverse<HpaOpenState>>,
}

impl HpaScratch {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_capacity(node_count: usize) -> Self {
        let mut s = Self::default();
        s.prepare(node_count);
        s
    }

    #[inline]
    fn prepare(&mut self, node_count: usize) {
        if self.g_score.len() < node_count {
            self.g_score.resize(node_count, u32::MAX);
            self.came_from.resize(node_count, None);
            self.seen_generation.resize(node_count, 0);
        }
        self.generation = self.generation.wrapping_add(1);
        if self.generation == 0 {
            self.seen_generation.fill(0);
            self.generation = 1;
        }
        self.open.clear();
    }

    /// Total retained heap capacity in bytes (zero growth once warmed up).
    pub fn heap_capacity_bytes(&self) -> usize {
        self.g_score.capacity() * std::mem::size_of::<u32>()
            + self.came_from.capacity() * std::mem::size_of::<Option<(u32, TravelMode)>>()
            + self.seen_generation.capacity() * std::mem::size_of::<u32>()
            + self.open.capacity() * std::mem::size_of::<Reverse<HpaOpenState>>()
    }
}

thread_local! {
    static DEFAULT_HPA_SCRATCH: RefCell<HpaScratch> = RefCell::new(HpaScratch::default());
}

const HPA_BIN_METRES: i32 = 512;
const COUNTY_ANCHOR_BIN_M: i32 = 2_048;

#[inline]
fn county_anchor_bin(pt: Point) -> (i32, i32) {
    (
        pt.x.div_euclid(COUNTY_ANCHOR_BIN_M),
        pt.y.div_euclid(COUNTY_ANCHOR_BIN_M),
    )
}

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
    SettlementHub,
    HighwayJunction,
    TownIntersection,
    BridgePortal,
    CitadelCourt,
    FerryPier,
    SurfaceRailStation,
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
    Ferry = 1 << 11,
    Rv = 1 << 12,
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
        | (Self::Escalator as u16)
        | (Self::Ferry as u16);

    pub const MOTOR_ROAD: u16 = (Self::Car as u16) | (Self::Rv as u16);

    pub const ACTIVE_BICYCLE: u16 = (Self::Bicycle as u16) | (Self::Walk as u16);

    pub const ALL_MULTIMODAL: u16 =
        Self::ALL_PEDESTRIAN | (Self::Bicycle as u16) | (Self::Car as u16) | (Self::Rv as u16);

    #[inline]
    pub const fn bit(self) -> u16 {
        self as u16
    }

    /// Strictly admissible speed divisor (metres per cost unit) for a bitmask of allowed travel modes.
    #[inline]
    pub const fn max_speed_divisor(allowed_modes_mask: u16) -> u32 {
        let fast_mask = (Self::Car as u16)
            | (Self::Rail as u16)
            | (Self::Subway as u16)
            | (Self::AirportLink as u16)
            | (Self::AirportCoach as u16);
        if (allowed_modes_mask & fast_mask) != 0 {
            12
        } else if (allowed_modes_mask & (Self::Rv as u16)) != 0 {
            10
        } else if (allowed_modes_mask & ((Self::Bus as u16) | (Self::Ferry as u16))) != 0 {
            8
        } else if (allowed_modes_mask & (Self::Bicycle as u16)) != 0 {
            3
        } else {
            1
        }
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

#[inline]
fn bin_key(pt: Point) -> (i32, i32) {
    (
        pt.x.div_euclid(HPA_BIN_METRES),
        pt.y.div_euclid(HPA_BIN_METRES),
    )
}

#[inline]
fn manhattan_pt(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x).saturating_add(a.y.abs_diff(b.y))
}

#[derive(Clone, Debug, Default)]
pub struct HpaGraph {
    nodes: Vec<PortalNode>,
    edges: Vec<SmallVec<[PortalEdge; 4]>>,
    by_pos: FxHashMap<(StoreyPosition, PortalKind), u32>,
    spatial_bins: FxHashMap<(i32, i32), SmallVec<[u32; 8]>>,
    settlement_portals: FxHashMap<u32, u32>,
    portal_settlement: FxHashMap<u32, u32>,
}

impl HpaGraph {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn edge_count(&self) -> usize {
        self.edges.iter().map(SmallVec::len).sum()
    }

    pub fn node(&self, id: u32) -> Option<PortalNode> {
        self.nodes.get(id as usize).copied()
    }

    pub fn edges_from(&self, id: u32) -> &[PortalEdge] {
        self.edges.get(id as usize).map_or(&[], SmallVec::as_slice)
    }

    pub fn settlement_portal(&self, settlement_id: u32) -> Option<u32> {
        self.settlement_portals.get(&settlement_id).copied()
    }

    pub fn settlement_for_portal(&self, node_id: u32) -> Option<u32> {
        self.portal_settlement.get(&node_id).copied()
    }

    pub fn add_portal(&mut self, pos: StoreyPosition, kind: PortalKind) -> u32 {
        if let Some(&id) = self.by_pos.get(&(pos, kind)) {
            return id;
        }
        let id = self.nodes.len() as u32;
        self.nodes.push(PortalNode { id, pos, kind });
        self.edges.push(SmallVec::new());
        self.by_pos.insert((pos, kind), id);
        self.spatial_bins
            .entry(bin_key(pos.point))
            .or_default()
            .push(id);
        id
    }

    pub fn connect_directed(&mut self, from: u32, to: u32, cost: u32, mode: TravelMode) {
        if from == to {
            return;
        }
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

    fn connect_road_leg(&mut self, a: u32, b: u32, dist_m: u32, class: RoadClass) {
        if a == b {
            return;
        }
        let d = dist_m.max(1);
        let (car_div, rv_div) = match class {
            RoadClass::Highway => (12, 10),
            RoadClass::Collector => (9, 8),
            RoadClass::Local => (7, 6),
        };
        self.connect_bidir(a, b, d, TravelMode::Walk);
        self.connect_bidir(a, b, (d / 3).max(1), TravelMode::Bicycle);
        self.connect_bidir(a, b, (d / car_div).max(1), TravelMode::Car);
        self.connect_bidir(a, b, (d / rv_div).max(1), TravelMode::Rv);
    }

    /// Connect two portals along a pedestrian/bicycle-only trail or off-road connector
    /// (never used by `Car`/`Rv` so motor routes stay strictly on painted drivable roadways).
    fn connect_non_motor_leg(&mut self, a: u32, b: u32, dist_m: u32) {
        let d = dist_m.max(1);
        self.connect_bidir(a, b, d, TravelMode::Walk);
        self.connect_bidir(a, b, (d / 3).max(1), TravelMode::Bicycle);
    }

    fn connect_polyline_chain(
        &mut self,
        start_node: Option<u32>,
        end_node: Option<u32>,
        points: &[Point],
        min_spacing_m: u32,
        portal_kind: PortalKind,
        class: Option<RoadClass>,
    ) {
        let connect = |g: &mut Self, a: u32, b: u32, d: u32| {
            if let Some(road_class) = class {
                g.connect_road_leg(a, b, d, road_class);
            } else {
                g.connect_non_motor_leg(a, b, d);
            }
        };
        if points.is_empty() {
            if let (Some(a), Some(b)) = (start_node, end_node) {
                let pa = self.nodes[a as usize].pos.point;
                let pb = self.nodes[b as usize].pos.point;
                connect(self, a, b, manhattan_pt(pa, pb));
            }
            return;
        }
        let mut prev_node = start_node.unwrap_or_else(|| {
            self.add_portal(
                StoreyPosition {
                    point: points[0],
                    level: 0,
                },
                portal_kind,
            )
        });
        let mut prev_pt = self.nodes[prev_node as usize].pos.point;
        let mut accum_dist = 0u32;

        for (idx, &pt) in points.iter().enumerate() {
            let step_d = manhattan_pt(prev_pt, pt);
            accum_dist = accum_dist.saturating_add(step_d);
            prev_pt = pt;
            let is_last = idx + 1 == points.len();
            if !is_last && accum_dist < min_spacing_m {
                continue;
            }
            let next_node = if is_last && let Some(end_id) = end_node {
                let end_pt = self.nodes[end_id as usize].pos.point;
                accum_dist = accum_dist.saturating_add(manhattan_pt(pt, end_pt));
                end_id
            } else {
                self.add_portal(
                    StoreyPosition {
                        point: pt,
                        level: 0,
                    },
                    portal_kind,
                )
            };
            if next_node != prev_node {
                connect(self, prev_node, next_node, accum_dist.max(1));
                prev_node = next_node;
                prev_pt = self.nodes[prev_node as usize].pos.point;
                accum_dist = 0;
            }
        }
        if let Some(end_id) = end_node
            && prev_node != end_id
        {
            let d = manhattan_pt(
                self.nodes[prev_node as usize].pos.point,
                self.nodes[end_id as usize].pos.point,
            );
            connect(self, prev_node, end_id, d);
        }
    }

    fn nearest_ground_portal_excluding(
        &self,
        pt: Point,
        max_dist_m: u32,
        exclude_a: Option<u32>,
        exclude_b: Option<u32>,
    ) -> Option<(u32, u32)> {
        let (bx, by) = bin_key(pt);
        let rad = (max_dist_m as i32 / HPA_BIN_METRES) + 1;
        let mut best: Option<(u32, u32)> = None;
        for dy in -rad..=rad {
            for dx in -rad..=rad {
                let Some(bucket) = self.spatial_bins.get(&(bx + dx, by + dy)) else {
                    continue;
                };
                for &id in bucket {
                    if Some(id) == exclude_a || Some(id) == exclude_b {
                        continue;
                    }
                    let node = self.nodes[id as usize];
                    if node.pos.level != 0 {
                        continue;
                    }
                    if !matches!(
                        node.kind,
                        PortalKind::SettlementHub
                            | PortalKind::HighwayJunction
                            | PortalKind::TownIntersection
                            | PortalKind::BridgePortal
                    ) {
                        continue;
                    }
                    let d = manhattan_pt(pt, node.pos.point);
                    if d <= max_dist_m && best.is_none_or(|(bd, bid)| (d, id) < (bd, bid)) {
                        best = Some((d, id));
                    }
                }
            }
        }
        best.map(|(d, id)| (id, d))
    }

    /// Build the full continental multimodal `HpaGraph` v2 from a `RegionalWorld`:
    /// - All 420 `Settlement` hubs
    /// - `StitchedRoads` / `RoadLink` polylines, `GravityRoadLink` chords, & collector `CountyRoadSegment`s
    /// - `NonGridTownPlan` arterial & collector street intersections
    /// - `CableStayedCrossing` & megaproject bridge/station portals
    /// - `CitadelPlan` motor court, viaduct bridge, and graded alpine switchback road
    /// - `SurfaceRailNetwork`, `FerryRouteCandidate`, `Bus` loops, `AirportLink`s, and `Subway` stations/lines
    pub fn build_from_region(region: &RegionalWorld) -> Self {
        let mut graph = Self::new();
        let atlas = region.atlas();

        // 1. All 420 settlement centers.
        for s in atlas.settlements() {
            let node = graph.add_portal(
                StoreyPosition {
                    point: s.center,
                    level: 0,
                },
                PortalKind::SettlementHub,
            );
            graph.settlement_portals.insert(s.id, node);
            graph.portal_settlement.insert(node, s.id);
        }

        // 2. Inter-settlement trunk / collector / local stitched road routes (falling back to `link.points`).
        //    Using the realized `StitchedRoads` centerline ensures every `HighwayJunction` sits directly on
        //    painted `Terrain::Road` / `Terrain::Bridge` tiles (including town approach `start->turn->gate->merge`).
        for link in atlas.roads() {
            let start_node = graph.settlement_portal(link.from);
            let end_node = graph.settlement_portal(link.to);
            if let Some(stitched_pts) = region.road_link_route(link.from, link.to)
                && !stitched_pts.is_empty()
            {
                graph.connect_polyline_chain(
                    start_node,
                    end_node,
                    &stitched_pts,
                    160,
                    PortalKind::HighwayJunction,
                    Some(link.class),
                );
            } else {
                graph.connect_polyline_chain(
                    start_node,
                    end_node,
                    &link.points,
                    180,
                    PortalKind::HighwayJunction,
                    Some(link.class),
                );
            }
        }

        // 3. `GravityRoadLink` lateral chords (`urban_planning_v1`): macro trail/bicycle corridors only
        //    (these chords are map-only and do not paint `Terrain::Road`, so `Car`/`Rv` stay on painted roads).
        for glink in region.gravity_road_links() {
            let start_node = graph.settlement_portal(glink.from_id);
            let end_node = graph.settlement_portal(glink.to_id);
            graph.connect_polyline_chain(
                start_node,
                end_node,
                glink.polyline(),
                320,
                PortalKind::HighwayJunction,
                None,
            );
        }

        // 4. Served `CountyConnection` approaches + collector county grid spines (`7.5 km` pitch).
        let mut county_anchor_bins: FxHashSet<(i32, i32)> = FxHashSet::default();
        for conn in region.county_connections() {
            if matches!(
                conn.status,
                worldgen::regional::CountyJoinStatus::Direct
                    | worldgen::regional::CountyJoinStatus::Shifted
            ) {
                let out_node = graph.add_portal(
                    StoreyPosition {
                        point: conn.outside,
                        level: 0,
                    },
                    PortalKind::HighwayJunction,
                );
                let ent_node = graph.add_portal(
                    StoreyPosition {
                        point: conn.entry,
                        level: 0,
                    },
                    PortalKind::StreetBoundary,
                );
                if let Some(conn_pts) = conn.route()
                    && !conn_pts.is_empty()
                {
                    graph.connect_polyline_chain(
                        Some(out_node),
                        Some(ent_node),
                        &conn_pts,
                        96,
                        PortalKind::HighwayJunction,
                        Some(RoadClass::Local),
                    );
                } else {
                    let d_approach = manhattan_pt(conn.outside, conn.entry);
                    graph.connect_road_leg(out_node, ent_node, d_approach, RoadClass::Local);
                }
                if let Some(s_node) = graph.settlement_portal(conn.settlement) {
                    let s_pt = graph.nodes[s_node as usize].pos.point;
                    graph.connect_road_leg(
                        ent_node,
                        s_node,
                        manhattan_pt(conn.entry, s_pt),
                        RoadClass::Local,
                    );
                }
                county_anchor_bins.insert(county_anchor_bin(conn.outside));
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
            let near_join = county_anchor_bins.contains(&county_anchor_bin(seg.from))
                || county_anchor_bins.contains(&county_anchor_bin(seg.to));
            if !near_join && !(on_collector_spine(seg.from) && on_collector_spine(seg.to)) {
                continue;
            }
            let a = graph.add_portal(
                StoreyPosition {
                    point: seg.from,
                    level: 0,
                },
                PortalKind::HighwayJunction,
            );
            let b = graph.add_portal(
                StoreyPosition {
                    point: seg.to,
                    level: 0,
                },
                PortalKind::HighwayJunction,
            );
            graph.connect_road_leg(a, b, manhattan_pt(seg.from, seg.to), RoadClass::Local);
        }

        // 5. `NonGridTownPlan` macro street corridors (`Arterial | Collector` ONLY at `128 m` spacing;
        //    `Local` & `Alley` streets are meso-level handled by `UnifiedPathRouter`/`local_astar_weighted`
        //    so continental `HpaGraph` stays lean at `~5k` nodes and `< 5 µs` portal lookups).
        for town in region.non_grid_towns() {
            let s_hub = graph.settlement_portal(town.settlement_id);
            let mut closest_town_node: Option<(u32, u32)> = None;
            let mut town_nodes: Vec<(u32, Point)> = Vec::new();
            for edge in &town.edges {
                if !matches!(edge.tier, RoadTier::Arterial | RoadTier::Collector) {
                    continue;
                }
                let Some(nf) = town.nodes.get(edge.from) else {
                    continue;
                };
                let Some(nt) = town.nodes.get(edge.to) else {
                    continue;
                };
                let pf = Point::new(nf.pos[0].round() as i32, nf.pos[1].round() as i32);
                let pt = Point::new(nt.pos[0].round() as i32, nt.pos[1].round() as i32);
                let af = graph.add_portal(
                    StoreyPosition {
                        point: pf,
                        level: 0,
                    },
                    PortalKind::TownIntersection,
                );
                let at = graph.add_portal(
                    StoreyPosition {
                        point: pt,
                        level: 0,
                    },
                    PortalKind::TownIntersection,
                );
                let class = if edge.tier == RoadTier::Arterial {
                    RoadClass::Collector
                } else {
                    RoadClass::Local
                };
                if edge.points.len() >= 3 {
                    let curve_pts: Vec<Point> = edge
                        .points
                        .iter()
                        .map(|p| Point::new(p[0].round() as i32, p[1].round() as i32))
                        .collect();
                    graph.connect_polyline_chain(
                        Some(af),
                        Some(at),
                        &curve_pts,
                        128,
                        PortalKind::TownIntersection,
                        Some(class),
                    );
                } else {
                    let len_m = (edge.length_m().round() as u32).max(manhattan_pt(pf, pt));
                    graph.connect_road_leg(af, at, len_m, class);
                }
                for (nid, npt) in [(af, pf), (at, pt)] {
                    town_nodes.push((nid, npt));
                    let d = manhattan_pt(npt, town.center);
                    if closest_town_node.is_none_or(|(bd, _)| d < bd) {
                        closest_town_node = Some((d, nid));
                    }
                }
            }
            if let (Some(hub), Some((d, nid))) = (s_hub, closest_town_node) {
                graph.connect_road_leg(hub, nid, d.max(1), RoadClass::Collector);
            }
            // Bridge non-grid arterial perimeter junctions directly onto nearby painted highways.
            town_nodes.sort_unstable_by_key(|&(id, _)| id);
            town_nodes.dedup_by_key(|(id, _)| *id);
            for (nid, npt) in town_nodes {
                let (bx, by) = bin_key(npt);
                let mut best_hwy: Option<(u32, u32)> = None;
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let Some(bucket) = graph.spatial_bins.get(&(bx + dx, by + dy)) else {
                            continue;
                        };
                        for &other in bucket {
                            let onode = graph.nodes[other as usize];
                            if onode.kind != PortalKind::HighwayJunction || onode.pos.level != 0 {
                                continue;
                            }
                            let d = manhattan_pt(npt, onode.pos.point);
                            if d <= 160 && best_hwy.is_none_or(|(bd, _)| d < bd) {
                                best_hwy = Some((d, other));
                            }
                        }
                    }
                }
                if let Some((d, hwy_id)) = best_hwy {
                    graph.connect_road_leg(nid, hwy_id, d.max(1), RoadClass::Collector);
                }
            }
        }

        // 6. Tier-L0 Megaprojects (`CableStayedCrossing`, `GrandCentralStation`, `CathedralCistern`).
        for plan in region.megaprojects() {
            let p0 = graph.add_portal(
                StoreyPosition {
                    point: plan.portals[0].point,
                    level: 0,
                },
                PortalKind::BridgePortal,
            );
            let p1 = graph.add_portal(
                StoreyPosition {
                    point: plan.portals[1].point,
                    level: 0,
                },
                PortalKind::BridgePortal,
            );
            let span_m = manhattan_pt(plan.portals[0].point, plan.portals[1].point)
                .max(plan.length_m.round() as u32);
            if plan.kind == MegaKind::CableStayedCrossing {
                let mid = graph.add_portal(
                    StoreyPosition {
                        point: plan.anchor,
                        level: 0,
                    },
                    PortalKind::BridgePortal,
                );
                graph.connect_road_leg(p0, mid, (span_m / 2).max(1), RoadClass::Highway);
                graph.connect_road_leg(mid, p1, (span_m / 2).max(1), RoadClass::Highway);
            } else {
                graph.connect_bidir(p0, p1, span_m.max(1), TravelMode::Walk);
            }
            for &pid in &[p0, p1] {
                let ppt = graph.nodes[pid as usize].pos.point;
                if let Some((near_id, dist_m)) =
                    graph.nearest_ground_portal_excluding(ppt, 4_500, Some(p0), Some(p1))
                {
                    if dist_m <= 160 {
                        graph.connect_road_leg(pid, near_id, dist_m, RoadClass::Collector);
                    } else {
                        graph.connect_non_motor_leg(pid, near_id, dist_m);
                    }
                }
            }
        }

        // 7. Alpine Peak Castle `CitadelPlan` & graded switchback approach road (`geology_v3`).
        if let Some(citadel) = region.citadel() {
            let motor_court = graph.add_portal(
                StoreyPosition {
                    point: citadel.motor_court_center,
                    level: 0,
                },
                PortalKind::CitadelCourt,
            );
            let viaduct = graph.add_portal(
                StoreyPosition {
                    point: citadel.approach_bridge_start,
                    level: 0,
                },
                PortalKind::CitadelCourt,
            );
            let bailey = graph.add_portal(
                StoreyPosition {
                    point: citadel.courtyard_center,
                    level: 0,
                },
                PortalKind::CitadelCourt,
            );
            graph.connect_road_leg(
                viaduct,
                motor_court,
                manhattan_pt(citadel.approach_bridge_start, citadel.motor_court_center),
                RoadClass::Local,
            );
            graph.connect_bidir(
                motor_court,
                bailey,
                manhattan_pt(citadel.motor_court_center, citadel.courtyard_center).max(1),
                TravelMode::Walk,
            );

            let approach = region.citadel_approach_road();
            if !approach.is_empty() {
                let first_pt = approach[0];
                let last_pt = approach[approach.len() - 1];
                let (valley_pt, court_first) = if manhattan_pt(first_pt, citadel.motor_court_center)
                    <= manhattan_pt(last_pt, citadel.motor_court_center)
                {
                    (last_pt, true)
                } else {
                    (first_pt, false)
                };
                let valley_portal = graph.add_portal(
                    StoreyPosition {
                        point: valley_pt,
                        level: 0,
                    },
                    PortalKind::HighwayJunction,
                );
                if court_first {
                    graph.connect_polyline_chain(
                        Some(motor_court),
                        Some(valley_portal),
                        approach,
                        140,
                        PortalKind::HighwayJunction,
                        Some(RoadClass::Collector),
                    );
                } else {
                    graph.connect_polyline_chain(
                        Some(valley_portal),
                        Some(motor_court),
                        approach,
                        140,
                        PortalKind::HighwayJunction,
                        Some(RoadClass::Collector),
                    );
                }
                if let Some((near_id, dist_m)) = graph.nearest_ground_portal_excluding(
                    valley_pt,
                    12_000,
                    Some(motor_court),
                    Some(valley_portal),
                ) {
                    if dist_m <= 160 {
                        graph.connect_road_leg(valley_portal, near_id, dist_m, RoadClass::Local);
                    } else {
                        graph.connect_non_motor_leg(valley_portal, near_id, dist_m);
                    }
                }
            } else if let Some((near_id, dist_m)) = graph.nearest_ground_portal_excluding(
                citadel.motor_court_center,
                12_000,
                Some(motor_court),
                Some(viaduct),
            ) {
                if dist_m <= 160 {
                    graph.connect_road_leg(motor_court, near_id, dist_m, RoadClass::Local);
                } else {
                    graph.connect_non_motor_leg(motor_court, near_id, dist_m);
                }
            }
        }

        // 8. `SurfaceRailNetwork` regional passenger/freight stations & mainline segments.
        let mut rail_by_pt: FxHashMap<Point, u32> = FxHashMap::default();
        let mut rail_station_nodes: Vec<(u32, Point)> = Vec::new();
        for st in region
            .rail_stations()
            .iter()
            .chain(region.surface_rail_stops().iter())
        {
            let node = graph.add_portal(
                StoreyPosition {
                    point: st.id,
                    level: 0,
                },
                PortalKind::SurfaceRailStation,
            );
            if rail_by_pt.insert(st.id, node).is_none() {
                rail_station_nodes.push((node, st.id));
            }
            if let Some(hub) = graph.settlement_portal(st.settlement_id) {
                let d = manhattan_pt(st.id, graph.nodes[hub as usize].pos.point);
                graph.connect_road_leg(node, hub, d, RoadClass::Local);
            }
        }
        // Connect all regional surface-rail stations along their minimum-spanning mainline.
        if rail_station_nodes.len() >= 2 {
            let mut connected = vec![rail_station_nodes[0]];
            let mut remaining = rail_station_nodes[1..].to_vec();
            while !remaining.is_empty() {
                let mut best: Option<(u32, usize, u32)> = None;
                for (r_idx, &(_, r_pt)) in remaining.iter().enumerate() {
                    for &(c_id, c_pt) in &connected {
                        let d = manhattan_pt(c_pt, r_pt);
                        if best.is_none_or(|(bd, _, _)| d < bd) {
                            best = Some((d, r_idx, c_id));
                        }
                    }
                }
                if let Some((d, r_idx, c_id)) = best {
                    let (r_id, r_pt) = remaining.swap_remove(r_idx);
                    graph.connect_bidir(c_id, r_id, (d / 12).max(6), TravelMode::Rail);
                    connected.push((r_id, r_pt));
                } else {
                    break;
                }
            }
        }
        for seg in region.surface_rail_showcase_segments() {
            let a = rail_by_pt.get(&seg.from).copied().unwrap_or_else(|| {
                graph.add_portal(
                    StoreyPosition {
                        point: seg.from,
                        level: 0,
                    },
                    PortalKind::SurfaceRailStation,
                )
            });
            let b = rail_by_pt.get(&seg.to).copied().unwrap_or_else(|| {
                graph.add_portal(
                    StoreyPosition {
                        point: seg.to,
                        level: 0,
                    },
                    PortalKind::SurfaceRailStation,
                )
            });
            let d = manhattan_pt(seg.from, seg.to);
            graph.connect_bidir(a, b, (d / 12).max(6), TravelMode::Rail);
        }

        // 9. `FerryRouteCandidate` piers & water channels.
        for ferry in region.ferry_routes() {
            let pa = graph.add_portal(
                StoreyPosition {
                    point: ferry.pier_a,
                    level: 0,
                },
                PortalKind::FerryPier,
            );
            let pb = graph.add_portal(
                StoreyPosition {
                    point: ferry.pier_b,
                    level: 0,
                },
                PortalKind::FerryPier,
            );
            let water_d = manhattan_pt(ferry.pier_a, ferry.pier_b);
            graph.connect_bidir(pa, pb, (water_d / 6).max(10), TravelMode::Ferry);
            for &(pier_id, pier_pt) in &[(pa, ferry.pier_a), (pb, ferry.pier_b)] {
                if let Some((near_id, dist_m)) =
                    graph.nearest_ground_portal_excluding(pier_pt, 4_500, Some(pa), Some(pb))
                {
                    if dist_m <= 160 {
                        graph.connect_road_leg(pier_id, near_id, dist_m, RoadClass::Local);
                    } else {
                        graph.connect_non_motor_leg(pier_id, near_id, dist_m);
                    }
                }
            }
        }

        // 10. Local urban transit: Bus loops, Airport links, Subway stations & Subway rail lines.
        let mut transit_ground_hubs: Vec<u32> = Vec::new();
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
            transit_ground_hubs.push(s0);
            transit_ground_hubs.push(s1);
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
            transit_ground_hubs.push(s0);
            transit_ground_hubs.push(s1);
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
            transit_ground_hubs.push(ground);
        }

        for line in region.subway_rail_lines() {
            let mut prev: Option<u32> = None;
            for stop in &line.stops {
                if let Some(contact) = region.subway_rail_stop(stop.station) {
                    let node = graph.add_portal(contact.boarding, PortalKind::RailStop);
                    if let Some(p) = prev {
                        let p_pos = graph.nodes[p as usize].pos.point;
                        let dist = manhattan_pt(p_pos, contact.boarding.point);
                        graph.connect_bidir(p, node, (dist / 12).max(5), TravelMode::Rail);
                    }
                    prev = Some(node);
                }
            }
        }

        // Link transit ground hubs into the local road/settlement graph in O(hubs) via spatial bins.
        transit_ground_hubs.sort_unstable();
        transit_ground_hubs.dedup();
        let transit_bin_rad = (1_500 / HPA_BIN_METRES) + 1;
        for &a in &transit_ground_hubs {
            let pa = graph.nodes[a as usize].pos.point;
            let (bx, by) = bin_key(pa);
            let mut neighbor_ids = SmallVec::<[u32; 24]>::new();
            for dy in -transit_bin_rad..=transit_bin_rad {
                for dx in -transit_bin_rad..=transit_bin_rad {
                    if let Some(bucket) = graph.spatial_bins.get(&(bx + dx, by + dy)) {
                        for &b in bucket {
                            if b != a && graph.nodes[b as usize].pos.level == 0 {
                                neighbor_ids.push(b);
                            }
                        }
                    }
                }
            }
            for b in neighbor_ids {
                let pb = graph.nodes[b as usize].pos.point;
                let dist = manhattan_pt(pa, pb);
                if dist <= 600 {
                    graph.connect_bidir(a, b, dist.max(1), TravelMode::Walk);
                }
                if dist <= 1_500 {
                    graph.connect_bidir(a, b, (dist / 3).max(1), TravelMode::Bicycle);
                }
                if dist <= 160 {
                    graph.connect_bidir(a, b, (dist / 10).max(1), TravelMode::Car);
                    graph.connect_bidir(a, b, (dist / 8).max(1), TravelMode::Rv);
                }
            }
        }

        graph
    }

    /// Locate the nearest portal on `pos.level` that has at least one edge allowed by `allowed_modes_mask`
    /// (falling back to any portal on `pos.level` when the graph is small/disconnected).
    pub fn nearest_portal_for_modes(
        &self,
        pos: StoreyPosition,
        allowed_modes_mask: u16,
    ) -> Option<PortalNode> {
        if self.nodes.is_empty() {
            return None;
        }
        let has_mode_edge = |id: u32| -> bool {
            self.edges.get(id as usize).is_some_and(|list| {
                list.iter()
                    .any(|e| (e.mode.bit() & allowed_modes_mask) != 0)
            })
        };

        let (bx, by) = bin_key(pos.point);
        let mut best: Option<(u32, PortalNode)> = None;
        let mut prev_ring: i32 = -1;
        for ring in [0i32, 1, 2, 4, 8, 16, 32, 64] {
            for dy in -ring..=ring {
                for dx in -ring..=ring {
                    if prev_ring >= 0 && dx.abs().max(dy.abs()) <= prev_ring {
                        continue;
                    }
                    let Some(bucket) = self.spatial_bins.get(&(bx + dx, by + dy)) else {
                        continue;
                    };
                    for &id in bucket {
                        let n = self.nodes[id as usize];
                        if n.pos.level != pos.level || !has_mode_edge(id) {
                            continue;
                        }
                        let d = manhattan_pt(pos.point, n.pos.point);
                        if best.is_none_or(|(bd, bn)| (d, n.id) < (bd, bn.id)) {
                            best = Some((d, n));
                        }
                    }
                }
            }
            prev_ring = ring;
            if let Some((best_d, best_node)) = best
                && best_d <= (ring * HPA_BIN_METRES) as u32
            {
                return Some(best_node);
            }
        }
        if let Some((_, best_node)) = best {
            return Some(best_node);
        }

        self.nodes
            .iter()
            .filter(|n| n.pos.level == pos.level && has_mode_edge(n.id))
            .min_by_key(|n| (manhattan_pt(pos.point, n.pos.point), n.id))
            .copied()
            .or_else(|| self.nearest_portal(pos))
    }

    /// Zero-allocation multimodal portal path query reusing generation-stamped [`HpaScratch`].
    /// Writes route steps into `out` and returns `true` if a route was found.
    pub fn find_route_with_scratch(
        &self,
        start: StoreyPosition,
        goal: StoreyPosition,
        allowed_modes_mask: u16,
        scratch: &mut HpaScratch,
        out: &mut Vec<PortalStep>,
    ) -> bool {
        out.clear();
        if self.nodes.is_empty() || allowed_modes_mask == 0 {
            return false;
        }
        let speed_div = TravelMode::max_speed_divisor(allowed_modes_mask);
        let dist = |a: StoreyPosition, b: StoreyPosition| -> u32 {
            manhattan_pt(a.point, b.point).saturating_add(u32::from(a.level.abs_diff(b.level)) * 12)
        };

        let Some(start_node) = self.nearest_portal_for_modes(start, allowed_modes_mask) else {
            return false;
        };
        let Some(goal_node) = self.nearest_portal_for_modes(goal, allowed_modes_mask) else {
            return false;
        };

        if start_node.id == goal_node.id {
            let entry_mode = if (allowed_modes_mask & TravelMode::Car.bit()) != 0 {
                TravelMode::Car
            } else if (allowed_modes_mask & TravelMode::Rv.bit()) != 0 {
                TravelMode::Rv
            } else if (allowed_modes_mask & TravelMode::Bicycle.bit()) != 0 {
                TravelMode::Bicycle
            } else {
                TravelMode::Walk
            };
            out.push(PortalStep {
                node: start_node.id,
                pos: start_node.pos,
                kind: start_node.kind,
                mode: entry_mode,
                cumulative_cost: (dist(start, start_node.pos) / speed_div).max(1),
            });
            return true;
        }

        let n = self.nodes.len();
        scratch.prepare(n);
        let cur_gen = scratch.generation;

        let entry_cost = dist(start, start_node.pos) / speed_div;
        let s_idx = start_node.id as usize;
        scratch.seen_generation[s_idx] = cur_gen;
        scratch.g_score[s_idx] = entry_cost;
        scratch.came_from[s_idx] = None;
        scratch.open.push(Reverse(HpaOpenState {
            f: entry_cost.saturating_add(dist(start_node.pos, goal_node.pos) / speed_div),
            g: entry_cost,
            node: start_node.id,
        }));

        while let Some(Reverse(HpaOpenState { g, node, .. })) = scratch.open.pop() {
            let u = node as usize;
            if node == goal_node.id {
                let mut cur = node;
                loop {
                    let ci = cur as usize;
                    let p = self.nodes[ci];
                    let prev_entry = if scratch.seen_generation[ci] == cur_gen {
                        scratch.came_from[ci]
                    } else {
                        None
                    };
                    let mode = prev_entry.map_or(TravelMode::Walk, |(_, m)| m);
                    let cum_cost = if scratch.seen_generation[ci] == cur_gen {
                        scratch.g_score[ci]
                    } else {
                        0
                    };
                    out.push(PortalStep {
                        node: cur,
                        pos: p.pos,
                        kind: p.kind,
                        mode,
                        cumulative_cost: cum_cost,
                    });
                    if let Some((prev, _)) = prev_entry {
                        cur = prev;
                    } else {
                        break;
                    }
                }
                out.reverse();
                return true;
            }
            if scratch.seen_generation[u] != cur_gen || g > scratch.g_score[u] {
                continue;
            }
            for edge in &self.edges[u] {
                if (edge.mode.bit() & allowed_modes_mask) == 0 {
                    continue;
                }
                let v = edge.to as usize;
                let next_g = g.saturating_add(edge.cost);
                let prev_g = if scratch.seen_generation[v] == cur_gen {
                    scratch.g_score[v]
                } else {
                    u32::MAX
                };
                if next_g < prev_g {
                    scratch.seen_generation[v] = cur_gen;
                    scratch.g_score[v] = next_g;
                    scratch.came_from[v] = Some((node, edge.mode));
                    let h = dist(self.nodes[v].pos, goal_node.pos) / speed_div;
                    scratch.open.push(Reverse(HpaOpenState {
                        f: next_g.saturating_add(h),
                        g: next_g,
                        node: edge.to,
                    }));
                }
            }
        }
        false
    }

    /// Find a multimodal portal path between `start` and `goal` using allowed `TravelMode` bits.
    /// Reuses thread-local [`HpaScratch`] to eliminate per-query `g_score`/`came_from`/`BinaryHeap` allocations.
    pub fn find_route(
        &self,
        start: StoreyPosition,
        goal: StoreyPosition,
        allowed_modes_mask: u16,
    ) -> Option<Vec<PortalStep>> {
        let mut out = Vec::new();
        let found = DEFAULT_HPA_SCRATCH.with(|cell| {
            if let Ok(mut scratch) = cell.try_borrow_mut() {
                self.find_route_with_scratch(
                    start,
                    goal,
                    allowed_modes_mask,
                    &mut scratch,
                    &mut out,
                )
            } else {
                let mut fallback = HpaScratch::new();
                self.find_route_with_scratch(
                    start,
                    goal,
                    allowed_modes_mask,
                    &mut fallback,
                    &mut out,
                )
            }
        });
        found.then_some(out)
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
                let d = manhattan_pt(a.pos.point, b.pos.point);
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
            .min_by_key(|n| (manhattan_pt(n.pos.point, pos.point), n.id))
            .copied()
    }

    pub fn add_parking_bay_portal(&mut self, point: Point) -> u32 {
        self.add_portal(StoreyPosition { point, level: 0 }, PortalKind::ParkingBay)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hpa_scratch_find_route_is_zero_alloc_and_deterministic_after_warmup() {
        let mut graph = HpaGraph::new();
        let mut ids = Vec::new();
        for i in 0..32i32 {
            ids.push(graph.add_portal(
                StoreyPosition {
                    point: Point::new(i * 40, (i & 1) * 20),
                    level: 0,
                },
                PortalKind::TownIntersection,
            ));
        }
        for w in ids.windows(2) {
            graph.connect_bidir(w[0], w[1], 45, TravelMode::Walk);
            graph.connect_bidir(w[0], w[1], 15, TravelMode::Bicycle);
        }

        let mut scratch = HpaScratch::with_capacity(graph.node_count());
        let mut out_a = Vec::with_capacity(64);
        let mut out_b = Vec::with_capacity(64);
        let start = StoreyPosition {
            point: Point::new(0, 0),
            level: 0,
        };
        let goal = StoreyPosition {
            point: Point::new(31 * 40, 20),
            level: 0,
        };

        assert!(graph.find_route_with_scratch(
            start,
            goal,
            TravelMode::ALL_PEDESTRIAN,
            &mut scratch,
            &mut out_a
        ));
        let cap_after_warmup = scratch.heap_capacity_bytes();

        for i in 0..32 {
            let s = StoreyPosition {
                point: Point::new((i % 8) * 40, 0),
                level: 0,
            };
            assert!(graph.find_route_with_scratch(
                s,
                goal,
                TravelMode::ALL_PEDESTRIAN,
                &mut scratch,
                &mut out_a
            ));
            let via_tl = graph
                .find_route(s, goal, TravelMode::ALL_PEDESTRIAN)
                .expect("route");
            out_b.clear();
            out_b.extend_from_slice(&via_tl);
            assert_eq!(out_a, out_b);
        }
        assert_eq!(
            scratch.heap_capacity_bytes(),
            cap_after_warmup,
            "HpaScratch must incur zero heap growth after warmup"
        );
    }
}
