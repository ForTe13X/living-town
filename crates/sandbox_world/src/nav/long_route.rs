//! Long-horizon (`2–200 km`) hierarchical macro routing + rolling `512 m` corridor-bounded
//! local A* supporting both `Foot` and `DrivingVehicle` (`Car`, `Rv`, `Bicycle`).

#![warn(clippy::unwrap_used)]

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};
use worldgen::{Feature, Point, Terrain, storeys::StoreyPosition};

use crate::{
    Sandbox, WorldSource,
    nav::{
        HpaGraph, PortalKind, TravelMode, VehicleKind, local_astar_toward_weighted,
        local_astar_weighted,
    },
};

/// Rolling local tile-by-tile A* window length (`512 m`).
pub const CORRIDOR_WINDOW_METRES: i32 = 512;
/// Default lateral padding around a macro leg (`±96 m`).
pub const CORRIDOR_HALF_WIDTH_METRES: i32 = 96;
/// Maximum sub-leg span solved by a single corridor-bounded local A* pass.
const MAX_CORRIDOR_SUBLEG_M: u32 = 256;
/// Refill trigger threshold on `LongHorizonRoute::local_window`.
const REFILL_LOW_WATERMARK: usize = 64;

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
    /// Rolling `~512 m` cardinal tile-by-tile path ready for `step` or `drive_vehicle_step`.
    pub local_window: VecDeque<Point>,
    /// Total estimated path length in metres.
    pub total_distance_m: u32,
    /// True when reaching cardinal adjacency (`manhattan <= 1`) satisfies `goal`.
    pub adjacent_goal: bool,
}

#[inline]
fn manhattan(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x).saturating_add(a.y.abs_diff(b.y))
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
        if self.macro_waypoints.len() <= 1 {
            return manhattan(from, self.goal);
        }
        let idx = self.macro_cursor.clamp(1, self.macro_waypoints.len() - 1);
        let Some(&target) = self.macro_waypoints.get(idx) else {
            return manhattan(from, self.goal);
        };
        let mut rem = manhattan(from, target);
        for w in self.macro_waypoints[idx..].windows(2) {
            rem = rem.saturating_add(manhattan(w[0], w[1]));
        }
        rem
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
                if matches!(kind, VehicleKind::Car | VehicleKind::Rv)
                    && !self.is_motor_drivable_surface_for_route(pt, kind)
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
                    .any(|(dx, dy)| {
                        self.can_drive_vehicle_between_kind_at_ground(
                            pt,
                            Point::new(pt.x + dx, pt.y + dy),
                            kind,
                        )
                        .is_ok()
                    })
            }
            None => self.ground_is_walkable_for_route(pt),
        }
    }

    fn snap_point_for_mode(&self, target: Point, mode: LongRouteMode, max_radius: i32) -> Point {
        if self.is_mode_valid_tile(target, mode) {
            return target;
        }
        let prefer_road = matches!(mode, LongRouteMode::Car | LongRouteMode::Rv);
        let max_r = max_radius.max(1);
        for pass in 0..=usize::from(prefer_road) {
            let mut r = 1i32;
            while r <= max_r {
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
                                return cand;
                            }
                        }
                        dx += step;
                    }
                    dy += step;
                }
                r += step;
            }
        }
        target
    }

    fn ground_is_walkable_for_route(&self, pt: Point) -> bool {
        if !pt.in_bounds()
            || self.airport_blocks_ground(pt)
            || self.subway_blocks_walk(StoreyPosition {
                point: pt,
                level: 0,
            })
            || self.is_blocked_by_non_grid_building(pt)
        {
            return false;
        }
        let tile = self.tile(pt);
        if tile.terrain != Terrain::Floor
            && self.is_raised_plaza_obstacle([pt.x as f32, pt.y as f32])
        {
            return false;
        }
        let bridged = self.is_bridge_tile(pt);
        if matches!(self.worldgen(), WorldSource::Region(region)
            if region.features().pcg_v2 && !bridged && region.water_table_depth_cm(pt) <= 0)
        {
            return false;
        }
        if bridged && tile.terrain == Terrain::Water {
            return !matches!(tile.feature, Some(Feature::Wall));
        }
        if tile.feature == Some(Feature::Door) {
            return self.door_open(pt);
        }
        tile.walkable() && !self.outdoor_fixture_blocks(pt)
    }

    pub(crate) fn static_foot_step_cost(&self, from: Point, to: Point) -> Option<u32> {
        if !crate::cardinal_neighbors(from, to) || !self.ground_is_walkable_for_route(to) {
            return None;
        }
        if !self.terrain_grade_allows_step(from, to) {
            return None;
        }
        let from_t = self.base_tile(from).terrain;
        let to_t = self.base_tile(to).terrain;
        if from_t != Terrain::Floor
            && to_t != Terrain::Floor
            && self.is_raised_plaza_obstacle([
                (from.x + to.x) as f32 * 0.5,
                (from.y + to.y) as f32 * 0.5,
            ])
        {
            return None;
        }
        if let Some(edge) = self.floor_edge(from, to, 0) {
            match edge.kind {
                worldgen::storeys::FloorEdgeKind::Door { anchor } => {
                    if !self.door_open_at(StoreyPosition {
                        point: anchor,
                        level: 0,
                    }) {
                        return None;
                    }
                }
                worldgen::storeys::FloorEdgeKind::Wall
                | worldgen::storeys::FloorEdgeKind::Window => return None,
            }
        }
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

    pub(crate) fn static_drive_step_cost(
        &self,
        from: Point,
        to: Point,
        kind: VehicleKind,
    ) -> Option<u32> {
        if self
            .can_drive_vehicle_between_kind_at_ground(from, to, kind)
            .is_err()
        {
            return None;
        }
        let to_tile = self.base_tile(to);
        let cost = if matches!(to_tile.terrain, Terrain::Road | Terrain::Bridge)
            || self.is_bridge_tile(to)
            || self.point_on_non_grid_road_surface(to)
        {
            2
        } else if to_tile.terrain == Terrain::Pavement {
            4
        } else {
            5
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
        let eff_start = if matches!(mode, LongRouteMode::Car | LongRouteMode::Rv)
            && !self.is_mode_valid_tile(from, mode)
        {
            self.snap_point_for_mode(from, mode, 48)
        } else {
            from
        };
        let goal = if matches!(mode, LongRouteMode::Car | LongRouteMode::Rv)
            && !self.is_mode_valid_tile(raw_goal, mode)
        {
            let snapped = self.snap_point_for_mode(raw_goal, mode, 64);
            if snapped == raw_goal {
                adjacent_goal = true;
            }
            snapped
        } else {
            if !self.is_mode_valid_tile(raw_goal, mode) {
                adjacent_goal = true;
            }
            raw_goal
        };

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
            });
        }

        let mut raw_chain: Vec<Point> = vec![eff_start];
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
                    // Skip first/last portal if it backtracks significantly away from goal/start.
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
                    let mut expanded_stitched = false;
                    if let (Some(sa), Some(sb), WorldSource::Region(region)) =
                        (prev_settlement, cur_settlement, self.worldgen())
                        && sa != sb
                        && let Some(stitched_tiles) = region.road_link_route(sa, sb)
                        && !stitched_tiles.is_empty()
                    {
                        for &tile_pt in stitched_tiles.iter().step_by(128) {
                            if raw_chain.last().copied() != Some(tile_pt) {
                                raw_chain.push(tile_pt);
                            }
                        }
                        expanded_stitched = true;
                    }

                    let portal_pt = step.pos.point;
                    if raw_chain.last().copied() != Some(portal_pt) {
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
                    let _ = expanded_stitched;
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
        for pair in raw_chain.windows(2) {
            Self::append_subdivided_waypoints(&mut macro_waypoints, pair[0], pair[1]);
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
        };

        let _ = self.refill_corridor_window_up_to(&mut route, eff_start, 160);
        if route.local_window.is_empty() && !route.is_finished(eff_start) {
            return None;
        }
        Some(route)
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
            let bounds = [
                cur.x.min(target.x).saturating_sub(pad),
                cur.x.max(target.x).saturating_add(pad),
                cur.y.min(target.y).saturating_sub(pad),
                cur.y.max(target.y).saturating_add(pad),
            ];
            let res = match mode.vehicle_kind() {
                Some(vkind) => {
                    if !allow_partial {
                        local_astar_weighted(
                            cur,
                            target,
                            adjacent,
                            Some(bounds),
                            max_exp,
                            2,
                            None,
                            |a, b| self.static_drive_step_cost(a, b, vkind),
                        )
                    } else {
                        local_astar_toward_weighted(
                            cur,
                            target,
                            adjacent,
                            Some(bounds),
                            max_exp,
                            2,
                            None,
                            |a, b| self.static_drive_step_cost(a, b, vkind),
                        )
                    }
                }
                None => {
                    if !allow_partial {
                        local_astar_weighted(
                            cur,
                            target,
                            adjacent,
                            Some(bounds),
                            max_exp,
                            2,
                            None,
                            |a, b| self.static_foot_step_cost(a, b),
                        )
                    } else {
                        local_astar_toward_weighted(
                            cur,
                            target,
                            adjacent,
                            Some(bounds),
                            max_exp,
                            2,
                            None,
                            |a, b| self.static_foot_step_cost(a, b),
                        )
                    }
                }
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
                let snapped = self.snap_point_for_mode(raw_target, route.mode, snap_rad);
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
                if is_final && manhattan(anchor, route.goal) <= 24 {
                    // Already at the closest reachable drivable curb to the destination landmark.
                    route.goal = anchor;
                    route.macro_cursor = route.macro_waypoints.len();
                    return true;
                }
                break;
            };
            let reached = steps.last().copied().unwrap_or(anchor);
            let step_count = steps.len();
            for pt in steps {
                route.local_window.push_back(pt);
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
                if manhattan(anchor, route.goal) <= 16 {
                    route.goal = anchor;
                    route.macro_cursor = route.macro_waypoints.len();
                }
                break;
            }
        }
        !route.local_window.is_empty()
    }

    /// Pop and return the next validated cardinal `Point` step along `route` from `self.player`,
    /// transparently refilling the rolling `512 m` corridor A* window as the player travels.
    pub fn next_corridor_step(&mut self, route: &mut LongHorizonRoute) -> Option<Point> {
        let here = self.player;
        if route.is_finished(here) {
            route.local_window.clear();
            return None;
        }
        if route.local_window.front().copied() == Some(here) {
            route.local_window.pop_front();
        }
        if route.local_window.len() <= REFILL_LOW_WATERMARK {
            let _ = self.refill_corridor_window(route, here);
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
        let _ = self.refill_corridor_window(route, here);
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
