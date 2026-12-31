//! Long-horizon (`2–200 km`) hierarchical macro routing + rolling `512 m` corridor-bounded
//! local A* supporting both `Foot` and `DrivingVehicle` (`Car`, `Rv`, `Bicycle`).

#![warn(clippy::unwrap_used)]

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};
use worldgen::{Point, Terrain, storeys::StoreyPosition};

use crate::{
    Sandbox, WorldSource,
    nav::{
        HpaGraph, PortalKind, TravelMode, VehicleKind, local_astar_toward_weighted,
        local_astar_weighted,
    },
};

mod axis;
mod survey;

/// Spacing of guidance points along a continuous road.
const STATION_INTERVAL: usize = 128;
/// Rolling local tile-by-tile window length (512 m).
pub const CORRIDOR_WINDOW_METRES: i32 = 512;
/// Default lateral padding around a macro leg (`±96 m`).
pub const CORRIDOR_HALF_WIDTH_METRES: i32 = 96;
/// Spacing of intermediate guides on long, unstructured regional legs.
const MAX_CORRIDOR_SUBLEG_M: u32 = 256;
/// Refill trigger threshold on `LongHorizonRoute::local_window`.
const REFILL_LOW_WATERMARK: usize = 64;
// A live driver needs enough lead to turn before a lane obstruction.
// Avoid surveying half a kilometre synchronously on the first input.
const STEERING_LEAD: usize = 2 * worldgen::CHUNK_SIZE as usize;
const STEERING_REFILL: usize = STEERING_LEAD / 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LongRouteMode {
    Foot,
    Bicycle,
    Car,
    Rv,
    Multimodal,
}

impl LongRouteMode {
    #[inline]
    pub const fn allowed_hpa_mask(self) -> u16 {
        match self {
            Self::Foot => TravelMode::Walk.bit(),
            Self::Bicycle => TravelMode::ACTIVE_BICYCLE,
            Self::Car => TravelMode::Car.bit(),
            Self::Rv => TravelMode::Rv.bit(),
            Self::Multimodal => TravelMode::ALL_MULTIMODAL,
        }
    }

    #[inline]
    pub const fn vehicle_kind(self) -> Option<VehicleKind> {
        match self {
            Self::Bicycle => Some(VehicleKind::Bicycle),
            Self::Car => Some(VehicleKind::Car),
            Self::Rv => Some(VehicleKind::Rv),
            Self::Foot | Self::Multimodal => None,
        }
    }

    #[inline]
    pub const fn from_vehicle_kind(kind: VehicleKind) -> Self {
        match kind {
            VehicleKind::Bicycle => Self::Bicycle,
            VehicleKind::Car => Self::Car,
            VehicleKind::Rv => Self::Rv,
            VehicleKind::Ferry => Self::Multimodal,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LongHorizonLeg {
    pub from: Point,
    pub to: Point,
    pub mode: TravelMode,
    pub portal_kind: PortalKind,
    pub distance_m: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LongHorizonRoute {
    pub start: Point,
    pub goal: Point,
    pub mode: LongRouteMode,
    /// Coarse macro waypoints from `start` through HPA/highway polylines to `goal`.
    pub macro_waypoints: Vec<Point>,
    /// High-level portal/transport legs across the macro route.
    pub legs: Vec<LongHorizonLeg>,
    /// Index of the next macro waypoint not yet expanded into `local_window`.
    pub macro_cursor: usize,
    /// Cardinal steps ready for movement, up to the full 512 m survey window.
    pub local_window: VecDeque<Point>,
    /// Total estimated path length in metres.
    pub total_distance_m: u32,
    /// True when reaching cardinal adjacency (`manhattan <= 1`) satisfies `goal`.
    pub adjacent_goal: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    survey: Option<survey::Survey>,
}

#[inline]
fn manhattan(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x).saturating_add(a.y.abs_diff(b.y))
}

pub(crate) fn corridor_bounds(a: Point, b: Point, pad: i32) -> [i32; 4] {
    [
        a.x.min(b.x).saturating_sub(pad),
        a.x.max(b.x).saturating_add(pad),
        a.y.min(b.y).saturating_sub(pad),
        a.y.max(b.y).saturating_add(pad),
    ]
}

impl LongHorizonRoute {
    /// Macro polyline suitable for `[M]` Regional Atlas live route overlay.
    #[inline]
    pub fn macro_polyline(&self) -> &[Point] {
        &self.macro_waypoints
    }

    /// True if `at` has arrived at `self.goal` (or cardinal adjacency when `adjacent_goal` is set).
    #[inline]
    pub fn is_finished(&self, at: Point) -> bool {
        at == self.goal || (self.adjacent_goal && manhattan(at, self.goal) <= 1)
    }

    /// Remaining route distance in metres from `from` along remaining macro waypoints to `goal`.
    pub fn remaining_distance_m(&self, from: Point) -> u32 {
        if self.is_finished(from) {
            return 0;
        }
        let mut rem = 0u32;
        let mut at = from;
        if let (Some(&first), Some(&last)) = (self.local_window.front(), self.local_window.back()) {
            rem = manhattan(from, first).saturating_add((self.local_window.len() - 1) as u32);
            at = last;
        }
        if let Some(survey) = &self.survey {
            return rem.saturating_add(survey.remaining());
        }
        for &next in self.macro_waypoints.iter().skip(self.macro_cursor) {
            rem = rem.saturating_add(manhattan(at, next));
            at = next;
        }
        if self.is_finished(at) {
            rem
        } else {
            rem.saturating_add(manhattan(at, self.goal))
        }
    }
    /// Lookahead point `lookahead_m` (`40–120 m`) ahead along the route for `update_stream_ahead`.
    pub fn current_corridor_ahead(&self, from: Point, lookahead_m: i32) -> Point {
        let want = lookahead_m.max(8) as usize;
        if let Some(&pt) = self
            .local_window
            .get(want.min(self.local_window.len().saturating_sub(1)))
            && !self.local_window.is_empty()
        {
            return pt;
        }
        let want_m = lookahead_m.max(8) as u32;
        for &wp in self.macro_waypoints.iter().skip(self.macro_cursor.max(1)) {
            if manhattan(from, wp) >= want_m {
                return wp;
            }
        }
        self.goal
    }

    /// Smooth the front of `self.local_window` into continuous 2D waypoints using the same
    /// DDA clearance funnel smoother (`>= 0.45 m`) shared with NPCs (`nav::router::UnifiedPathRouter`).
    pub fn smooth_window_2d(
        &self,
        start_2d: [f32; 2],
        max_tiles: usize,
        sample_clearance: impl FnMut(f32, f32) -> f32,
    ) -> smallvec::SmallVec<[[f32; 2]; 16]> {
        let take_n = self.local_window.len().min(max_tiles.max(1));
        if take_n == 0 {
            return smallvec::SmallVec::new();
        }
        let mut slice: smallvec::SmallVec<[Point; 64]> = smallvec::SmallVec::with_capacity(take_n);
        for &pt in self.local_window.iter().take(take_n) {
            slice.push(pt);
        }
        crate::nav::router::UnifiedPathRouter::smooth_tile_path_dda(
            start_2d,
            &slice,
            crate::nav::router::FUNNEL_MIN_CLEARANCE_M,
            sample_clearance,
        )
    }
}

impl Sandbox {
    /// Auto-detects `LongRouteMode` from the player's currently driven vehicle (or `Foot` when on foot).
    pub fn active_long_route_mode(&self) -> LongRouteMode {
        self.active_vehicle_kind()
            .map_or(LongRouteMode::Foot, LongRouteMode::from_vehicle_kind)
    }

    /// Build or return the cached regional `HpaGraph` v2.
    pub fn hpa_graph(&mut self) -> &HpaGraph {
        let gen_ref = &self.generator;
        self.tiers
            .hpa_graph
            .get_or_insert_with(|| match gen_ref.as_ref() {
                WorldSource::Region(region) => HpaGraph::build_from_region(region),
                WorldSource::Expedition(_) => HpaGraph::new(),
            })
    }

    fn is_mode_valid_tile(&self, pt: Point, mode: LongRouteMode) -> bool {
        if !pt.in_bounds() {
            return false;
        }
        match mode.vehicle_kind() {
            Some(kind) => {
                let t = self.base_tile(pt);
                if t.terrain == Terrain::Floor
                    || (t.terrain == Terrain::Water && !self.is_bridge_tile(pt))
                {
                    return false;
                }
                if (kind == VehicleKind::Bicycle && self.is_restricted_vehicle_zone(pt))
                    || (matches!(kind, VehicleKind::Car | VehicleKind::Rv)
                        && !self.is_motor_drivable_surface_for_route(pt, kind))
                {
                    return false;
                }
                if !self.ground_is_walkable_without_stretcher(pt)
                    || self.is_blocked_by_non_grid_building(pt)
                    || self.outdoor_fixture_blocks(pt)
                {
                    return false;
                }
                // Require at least one drivable cardinal exit so we never snap onto a boxed-in cell.
                [(0, -1), (1, 0), (0, 1), (-1, 0)]
                    .into_iter()
                    .any(|(dx, dy)| self.road_link_open(pt, Point::new(pt.x + dx, pt.y + dy), kind))
            }
            None => self.ground_is_walkable_for_route(pt),
        }
    }

    /// Try the requested tile once, then the preferred nearby surface.
    /// A radius of zero requires the exact requested tile.
    fn snap_point_for_mode(
        &self,
        target: Point,
        mode: LongRouteMode,
        max_radius: i32,
    ) -> Option<Point> {
        if self.is_mode_valid_tile(target, mode) {
            return Some(target);
        }
        let prefer_road = matches!(mode, LongRouteMode::Car | LongRouteMode::Rv);
        for pass in 0..=usize::from(prefer_road) {
            let mut r = 1i32;
            while r <= max_radius {
                let step = if r > 16 { 2 } else { 1 };
                let mut dy = -r;
                while dy <= r {
                    let mut dx = -r;
                    while dx <= r {
                        if dx.abs().max(dy.abs()) != r {
                            dx += step;
                            continue;
                        }
                        let cand = Point::new(target.x + dx, target.y + dy);
                        if cand.in_bounds() {
                            if prefer_road && pass == 0 {
                                let bt = self.base_tile(cand).terrain;
                                if !matches!(bt, Terrain::Road | Terrain::Bridge)
                                    && !self.is_bridge_tile(cand)
                                    && !self.point_on_non_grid_road_surface(cand)
                                {
                                    dx += step;
                                    continue;
                                }
                            }
                            if self.is_mode_valid_tile(cand, mode) {
                                return Some(cand);
                            }
                        }
                        dx += step;
                    }
                    dy += step;
                }
                r += step;
            }
        }
        None
    }

    fn ground_is_walkable_for_route(&self, pt: Point) -> bool {
        self.ground_is_walkable_without_stretcher(pt)
    }

    pub(crate) fn static_foot_step_cost(&self, from: Point, to: Point) -> Option<u32> {
        // Use the same structural edge, raised surface and door test as a
        // player on the ground. The router prices legal edges separately.
        if !self.terrain_step_on_level(from, to, 0) {
            return None;
        }
        let to_t = self.base_tile(to).terrain;
        let cost = match to_t {
            Terrain::Pavement | Terrain::Bridge | Terrain::Floor => 2,
            Terrain::Road => {
                if self.is_bridge_tile(to) {
                    2
                } else {
                    4
                }
            }
            Terrain::Grass | Terrain::Field | Terrain::Sand => 3,
            Terrain::Forest => 5,
            Terrain::Water | Terrain::Rock => {
                if self.is_bridge_tile(to) {
                    2
                } else {
                    return None;
                }
            }
        };
        Some(cost)
    }

    fn append_subdivided_waypoints(waypoints: &mut Vec<Point>, from: Point, to: Point) {
        let dist = manhattan(from, to);
        if dist == 0 {
            return;
        }
        let chunks = dist.div_ceil(MAX_CORRIDOR_SUBLEG_M).max(1);
        for step in 1..=chunks {
            let pt = if step == chunks {
                to
            } else {
                let t = f64::from(step) / f64::from(chunks);
                Point::new(
                    (f64::from(from.x) + f64::from(to.x - from.x) * t).round() as i32,
                    (f64::from(from.y) + f64::from(to.y - from.y) * t).round() as i32,
                )
            };
            if waypoints.last().copied() != Some(pt) {
                waypoints.push(pt);
            }
        }
    }

    /// Plan a `2–200 km` macro route (`< 0.5 ms` via `HpaGraph` v2) and prime the initial
    /// rolling `512 m` corridor-bounded local A* window for `Foot`, `Car`, `Rv`, `Bicycle`, or `Multimodal`.
    pub fn plan_long_horizon_route(
        &mut self,
        from: Point,
        goal: Point,
        mode: LongRouteMode,
    ) -> Option<LongHorizonRoute> {
        self.plan_long_horizon_route_inner(from, goal, mode, false)
    }

    /// Plan a long-horizon route from `self.player` to `goal` using `self.active_long_route_mode()`.
    pub fn plan_long_horizon_to(
        &mut self,
        goal: Point,
        adjacent: bool,
    ) -> Option<LongHorizonRoute> {
        let from = self.player;
        let mode = self.active_long_route_mode();
        self.plan_long_horizon_route_inner(from, goal, mode, adjacent)
    }

    fn plan_long_horizon_route_inner(
        &mut self,
        from: Point,
        raw_goal: Point,
        mode: LongRouteMode,
        mut adjacent_goal: bool,
    ) -> Option<LongHorizonRoute> {
        if !from.in_bounds() || !raw_goal.in_bounds() {
            return None;
        }
        let motor = matches!(mode, LongRouteMode::Car | LongRouteMode::Rv);
        let eff_start = if motor {
            self.snap_point_for_mode(from, mode, 48).unwrap_or(from)
        } else {
            from
        };
        let goal = self
            .snap_point_for_mode(raw_goal, mode, if motor { 64 } else { 0 })
            .unwrap_or_else(|| {
                adjacent_goal = true;
                raw_goal
            });

        let direct_dist = manhattan(eff_start, goal);
        if direct_dist == 0 || (adjacent_goal && direct_dist <= 1) {
            return Some(LongHorizonRoute {
                start: eff_start,
                goal,
                mode,
                macro_waypoints: vec![eff_start, goal],
                legs: Vec::new(),
                macro_cursor: 1,
                local_window: VecDeque::new(),
                total_distance_m: 0,
                adjacent_goal,
                survey: None,
            });
        }

        // Keep local destination searches and mixed transport choices with
        // the network planner. An exact through road can guide a longer trip.
        if !adjacent_goal
            && mode != LongRouteMode::Multimodal
            && direct_dist > 2 * CORRIDOR_WINDOW_METRES as u32
            && let Some(route) = self.axis_route(eff_start, goal, mode)
        {
            return Some(route);
        }

        // A straight-line subdivision can place successive targets on
        // opposite carriageways. For a bounded journey, take waypoints
        // from a proven contiguous path before using the regional graph.
        if direct_dist > MAX_CORRIDOR_SUBLEG_M
            && !adjacent_goal
            && let Some(kind) = mode.vehicle_kind()
            && !self.road_endpoints_open(eff_start, goal, kind)
        {
            return None;
        }
        if direct_dist > MAX_CORRIDOR_SUBLEG_M
            && direct_dist <= 2 * CORRIDOR_WINDOW_METRES as u32
            && let Some(kind) = mode.vehicle_kind()
            && let Some(steps) = local_astar_weighted(
                eff_start,
                goal,
                adjacent_goal,
                Some(corridor_bounds(eff_start, goal, CORRIDOR_HALF_WIDTH_METRES)),
                16000,
                2,
                None,
                |a, b| self.drive_step_cost_at_ground(a, b, kind).ok(),
            )
        {
            let total_distance_m = steps.len() as u32;
            let mut macro_waypoints = vec![eff_start];
            let stride = MAX_CORRIDOR_SUBLEG_M as usize;
            for i in (stride..steps.len()).step_by(stride) {
                macro_waypoints.push(steps[i - 1]);
            }
            macro_waypoints.push(goal);
            let take = steps.len().min(CORRIDOR_WINDOW_METRES as usize);
            let macro_cursor = if take == steps.len() {
                macro_waypoints.len()
            } else {
                1 + take / stride
            };
            let local_window = steps.into_iter().take(take).collect();
            return Some(LongHorizonRoute {
                start: eff_start,
                goal,
                mode,
                macro_waypoints,
                legs: vec![],
                macro_cursor,
                local_window,
                total_distance_m,
                adjacent_goal,
                survey: None,
            });
        }

        let mut raw_chain: Vec<Point> = vec![eff_start];
        let mut bank_links = Vec::new();
        let mut legs: Vec<LongHorizonLeg> = Vec::new();

        if direct_dist > CORRIDOR_WINDOW_METRES as u32 {
            let portal_steps = {
                let graph = self.hpa_graph();
                graph.find_route(
                    StoreyPosition {
                        point: eff_start,
                        level: 0,
                    },
                    StoreyPosition {
                        point: goal,
                        level: 0,
                    },
                    mode.allowed_hpa_mask(),
                )
            };

            if let Some(steps) = portal_steps
                && !steps.is_empty()
            {
                let mut prev_pt = eff_start;
                let mut prev_settlement: Option<u32> = None;
                for (idx, step) in steps.iter().enumerate() {
                    let cur_settlement = self
                        .tiers
                        .hpa_graph
                        .as_ref()
                        .and_then(|g| g.settlement_for_portal(step.node));
                    // Skip the first portal if it backtracks significantly.
                    if idx == 0 && steps.len() >= 2 {
                        let next_pt = steps[1].pos.point;
                        if manhattan(eff_start, next_pt) + 120
                            < manhattan(eff_start, step.pos.point)
                                + manhattan(step.pos.point, next_pt)
                        {
                            prev_settlement = cur_settlement;
                            continue;
                        }
                    }

                    // Expand exact stitched highway centerline if crossing directly between two linked settlements.
                    if let (Some(sa), Some(sb), WorldSource::Region(region)) =
                        (prev_settlement, cur_settlement, self.worldgen())
                        && sa != sb
                        && let Some(stitched_tiles) = region.road_link_route(sa, sb)
                        && !stitched_tiles.is_empty()
                    {
                        for &tile_pt in stitched_tiles.iter().step_by(STATION_INTERVAL) {
                            if raw_chain.last().copied() != Some(tile_pt) {
                                raw_chain.push(tile_pt);
                            }
                        }
                    }

                    let portal_pt = step.pos.point;
                    if raw_chain.last().copied() != Some(portal_pt) {
                        if idx > 0
                            && step.kind == PortalKind::BridgePortal
                            && steps[idx - 1].kind == PortalKind::BridgePortal
                            && raw_chain.last().copied() == Some(steps[idx - 1].pos.point)
                        {
                            bank_links.push(raw_chain.len() - 1);
                        }
                        raw_chain.push(portal_pt);
                    }
                    let d = manhattan(prev_pt, portal_pt);
                    if d > 0 {
                        legs.push(LongHorizonLeg {
                            from: prev_pt,
                            to: portal_pt,
                            mode: step.mode,
                            portal_kind: step.kind,
                            distance_m: d,
                        });
                        prev_pt = portal_pt;
                    }
                    prev_settlement = cur_settlement;
                }
                if prev_pt != goal {
                    legs.push(LongHorizonLeg {
                        from: prev_pt,
                        to: goal,
                        mode: if matches!(mode, LongRouteMode::Car) {
                            TravelMode::Car
                        } else if matches!(mode, LongRouteMode::Rv) {
                            TravelMode::Rv
                        } else if matches!(mode, LongRouteMode::Bicycle) {
                            TravelMode::Bicycle
                        } else {
                            TravelMode::Walk
                        },
                        portal_kind: PortalKind::StreetBoundary,
                        distance_m: manhattan(prev_pt, goal),
                    });
                }
            }
        }
        if raw_chain.last().copied() != Some(goal) {
            raw_chain.push(goal);
        }

        // Subdivide macro legs to <= 256 m guide intervals in O(macro_len) with zero up-front tile snapping;
        // each rolling 512 m corridor window snaps its active sub-target lazily on demand!
        let mut macro_waypoints = Vec::with_capacity(raw_chain.len() * 2);
        macro_waypoints.push(eff_start);
        for (i, pair) in raw_chain.windows(2).enumerate() {
            if bank_links.binary_search(&i).is_ok() {
                // Resolve a divided crossing as a single lane choice.
                macro_waypoints.push(pair[1]);
            } else {
                Self::append_subdivided_waypoints(&mut macro_waypoints, pair[0], pair[1]);
            }
        }

        let total_distance_m: u32 = macro_waypoints
            .windows(2)
            .map(|w| manhattan(w[0], w[1]))
            .sum();

        let mut route = LongHorizonRoute {
            start: eff_start,
            goal,
            mode,
            macro_waypoints,
            legs,
            macro_cursor: 1,
            local_window: VecDeque::with_capacity(CORRIDOR_WINDOW_METRES as usize),
            total_distance_m,
            adjacent_goal,
            survey: None,
        };

        let _ = self.refill_corridor_window_up_to(&mut route, eff_start, 160);
        if route.local_window.is_empty() && !route.is_finished(eff_start) {
            return None;
        }
        Some(route)
    }

    fn corridor_step_cost(&self, a: Point, b: Point, mode: LongRouteMode) -> Option<u32> {
        match mode.vehicle_kind() {
            Some(kind) => self.drive_step_cost_at_ground(a, b, kind).ok(),
            None => self.static_foot_step_cost(a, b),
        }
    }

    fn solve_corridor_subleg(
        &self,
        cur: Point,
        target: Point,
        mode: LongRouteMode,
        adjacent: bool,
    ) -> Option<smallvec::SmallVec<[Point; 16]>> {
        let dist = manhattan(cur, target);
        if dist == 0 || (adjacent && dist <= 1) {
            return Some(smallvec::SmallVec::new());
        }
        for &(pad, max_exp, allow_partial) in &[
            (CORRIDOR_HALF_WIDTH_METRES, 12_000usize, false),
            (CORRIDOR_HALF_WIDTH_METRES * 2, 24_000usize, true),
            (CORRIDOR_HALF_WIDTH_METRES * 3, 48_000usize, true),
        ] {
            let bounds = corridor_bounds(cur, target, pad);
            let price = |a, b| self.corridor_step_cost(a, b, mode);
            let res = if allow_partial {
                local_astar_toward_weighted(
                    cur,
                    target,
                    adjacent,
                    Some(bounds),
                    max_exp,
                    2,
                    None,
                    price,
                )
            } else {
                local_astar_weighted(cur, target, adjacent, Some(bounds), max_exp, 2, None, price)
            };
            if let Some(steps) = res
                && !steps.is_empty()
            {
                return Some(steps);
            }
        }
        None
    }

    /// Refill `route.local_window` up to `CORRIDOR_WINDOW_METRES` (`512 m`) ahead of `from`
    /// using corridor-bounded local A*.
    pub fn refill_corridor_window(&mut self, route: &mut LongHorizonRoute, from: Point) -> bool {
        self.refill_corridor_window_up_to(route, from, CORRIDOR_WINDOW_METRES as usize)
    }

    fn refill_corridor_window_up_to(
        &mut self,
        route: &mut LongHorizonRoute,
        from: Point,
        target_window_len: usize,
    ) -> bool {
        // Trim any already-passed prefix if `from` matches an element inside `local_window`.
        let existing_pos = route.local_window.iter().position(|&p| p == from);
        if let Some(pos) = existing_pos {
            for _ in 0..=pos {
                route.local_window.pop_front();
            }
        } else if !route.local_window.is_empty()
            && route
                .local_window
                .front()
                .is_some_and(|&front| !crate::cardinal_neighbors(from, front))
        {
            route.local_window.clear();
        }

        if route.is_finished(from) {
            route.local_window.clear();
            return true;
        }

        let mut anchor = route.local_window.back().copied().unwrap_or(from);
        if let Some(survey) = route.survey.as_mut() {
            if survey.extend(anchor, &mut route.local_window, target_window_len) {
                route.macro_cursor =
                    survey.next_station(route.total_distance_m, route.macro_waypoints.len());
                return !route.local_window.is_empty();
            }
            // An unexpected move or newly occupied lane invalidates the
            // remaining survey. Rejoin using the ordinary streamed planner.
            route.survey = None;
            let Some(replacement) = self
                .plan_long_horizon_route(from, route.goal, route.mode)
                .filter(|r| r.start == from && r.goal == route.goal)
            else {
                return false;
            };
            *route = replacement;
            return !route.local_window.is_empty();
        }
        let room = target_window_len.saturating_sub(route.local_window.len());
        if self.follow_axis(route, anchor, room).is_some() {
            return !route.local_window.is_empty();
        }
        let mut skipped_waypoints = 0usize;
        while route.local_window.len() < target_window_len
            && route.macro_cursor < route.macro_waypoints.len()
        {
            let is_final = route.macro_cursor + 1 == route.macro_waypoints.len();
            let raw_target = route.macro_waypoints[route.macro_cursor];
            let target = if is_final {
                raw_target
            } else {
                let snap_rad = if matches!(route.mode, LongRouteMode::Car | LongRouteMode::Rv) {
                    64
                } else {
                    24
                };
                let snapped = self
                    .snap_point_for_mode(raw_target, route.mode, snap_rad)
                    .unwrap_or(raw_target);
                route.macro_waypoints[route.macro_cursor] = snapped;
                snapped
            };
            if anchor == target
                || (is_final && route.adjacent_goal && manhattan(anchor, target) <= 1)
                || (!is_final && manhattan(anchor, target) <= 28)
            {
                route.macro_cursor += 1;
                continue;
            }
            let Some(steps) = self.solve_corridor_subleg(
                anchor,
                target,
                route.mode,
                is_final && route.adjacent_goal,
            ) else {
                if !is_final && skipped_waypoints < 16 {
                    // Never deadlock on an off-road or locally disconnected intermediate guide waypoint:
                    // skip ahead to the next waypoint along the macro highway polyline.
                    route.macro_cursor += 1;
                    skipped_waypoints += 1;
                    continue;
                }
                // A stalled search cannot turn an approximate curb into
                // the requested destination. Let the caller recover or stop.
                break;
            };
            let reached = steps.last().copied().unwrap_or(anchor);
            let step_count = steps.len();
            // Keep the cursor on a partially consumed target. Otherwise a
            // long detour can overrun the window or skip the destination.
            let capacity =
                (CORRIDOR_WINDOW_METRES as usize).saturating_sub(route.local_window.len());
            route.local_window.extend(steps.into_iter().take(capacity));
            if step_count > capacity {
                break;
            }
            anchor = reached;
            if anchor == target
                || (is_final && route.adjacent_goal && manhattan(anchor, target) <= 1)
            {
                route.macro_cursor += 1;
                skipped_waypoints = 0;
            } else if !is_final {
                let next_wp = route
                    .macro_waypoints
                    .get(route.macro_cursor + 1)
                    .copied()
                    .unwrap_or(route.goal);
                if manhattan(anchor, target) <= 40
                    || step_count < 8
                    || manhattan(anchor, next_wp) < manhattan(target, next_wp)
                {
                    route.macro_cursor += 1;
                } else {
                    break;
                }
            } else {
                break;
            }
        }
        !route.local_window.is_empty()
    }

    /// Pop the next validated cardinal step, extending the live steering
    /// window only as the player approaches its end.
    pub fn next_corridor_step(&mut self, route: &mut LongHorizonRoute) -> Option<Point> {
        let here = self.player;
        if route.is_finished(here) {
            route.local_window.clear();
            return None;
        }
        if route.local_window.front().copied() == Some(here) {
            route.local_window.pop_front();
        }
        if route.local_window.len() <= STEERING_REFILL {
            let _ = self.refill_corridor_window_up_to(route, here, STEERING_LEAD);
        }
        if route.is_finished(here) {
            route.local_window.clear();
            return None;
        }
        let check_step = |world: &Self, a: Point, b: Point, mode: LongRouteMode| -> bool {
            match mode.vehicle_kind() {
                Some(kind) => world.can_drive_vehicle_kind_between(a, b, kind),
                None => world.can_step_between(a, b),
            }
        };
        if let Some(next) = route.local_window.front().copied()
            && check_step(self, here, next, route.mode)
        {
            return route.local_window.pop_front();
        }
        // Re-solve local detour around a live obstacle/door or stale corridor window.
        route.local_window.clear();
        let _ = self.refill_corridor_window_up_to(route, here, STEERING_LEAD);
        if route.is_finished(here) {
            route.local_window.clear();
            return None;
        }
        if let Some(retry) = route.local_window.front().copied()
            && check_step(self, here, retry, route.mode)
        {
            return route.local_window.pop_front();
        }
        // Full macro replan from `here` when a local road network transition or obstacle blocked the old chain.
        if let Some(replanned) =
            self.plan_long_horizon_route_inner(here, route.goal, route.mode, route.adjacent_goal)
            && replanned.start == here
            && replanned.goal == route.goal
            && replanned.adjacent_goal == route.adjacent_goal
        {
            *route = replanned;
            if let Some(step) = route.local_window.front().copied()
                && check_step(self, here, step, route.mode)
            {
                return route.local_window.pop_front();
            }
        }
        None
    }
}
