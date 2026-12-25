//! Unified 3-scale hierarchical router (`Macro HPA*` -> `Meso w=1.5 weighted A*` ->
//! `Micro DDA clearance funnel smoother`) shared identically by NPCs and Protagonist.

#![warn(clippy::unwrap_used)]

use super::clearance::ChunkClearanceCache;
use super::grid::{
    AStarBudget, SIDEWALK_BASE_STEP_COST, WeightedAStarScratch,
    local_astar_toward_weighted_with_scratch, local_astar_weighted_with_scratch,
};
use super::hpa::{HpaGraph, HpaScratch, PortalStep, TravelMode};
use smallvec::SmallVec;
use worldgen::{Point, regional::RegionalWorld, storeys::StoreyPosition};

/// Weighted A* inflation factor numerator (`w = 3 / 2 = 1.5`).
pub const WEIGHTED_ASTAR_W_NUM: u32 = 3;
/// Weighted A* inflation factor denominator (`w = 3 / 2 = 1.5`).
pub const WEIGHTED_ASTAR_W_DEN: u32 = 2;
/// Minimum SDF clearance (`0.45 m`) required along string-pulled funnel segments.
pub const FUNNEL_MIN_CLEARANCE_M: f32 = 0.45;
/// Maximum direct meso A* span before engaging macro HPA* portal guidance (`48 m`).
pub const ROUTER_DIRECT_MESO_RANGE: u32 = 48;
/// Default weighted A* expansion cap for direct meso plans.
pub const ROUTER_MESO_MAX_EXPANSIONS: usize = 1_024;
/// Default weighted A* expansion cap for partial frontier fallback plans.
pub const ROUTER_PARTIAL_MAX_EXPANSIONS: usize = 512;

/// Continuous smoothed 2D waypoint sequence (`SmallVec<[[f32; 2]; 16]>`) usable identically
/// by both NPCs (`TierSim` + `orca`) and Protagonist (`long_route` / click-to-move).
#[derive(Clone, Debug, PartialEq)]
pub struct SmoothPath2D {
    pub waypoints: SmallVec<[[f32; 2]; 16]>,
    pub cursor: u16,
    pub level: i8,
    pub nav_epoch: u64,
    pub goal: StoreyPosition,
    pub raw_tile_steps: u16,
}

impl Default for SmoothPath2D {
    fn default() -> Self {
        Self {
            waypoints: SmallVec::new(),
            cursor: 0,
            level: 0,
            nav_epoch: 0,
            goal: StoreyPosition {
                point: Point::new(0, 0),
                level: 0,
            },
            raw_tile_steps: 0,
        }
    }
}

impl SmoothPath2D {
    pub fn empty(goal: StoreyPosition, nav_epoch: u64) -> Self {
        Self {
            waypoints: SmallVec::new(),
            cursor: 0,
            level: goal.level,
            nav_epoch,
            goal,
            raw_tile_steps: 0,
        }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        usize::from(self.cursor) >= self.waypoints.len()
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.waypoints
            .len()
            .saturating_sub(usize::from(self.cursor))
    }

    #[inline]
    pub fn current_waypoint(&self) -> Option<[f32; 2]> {
        self.waypoints.get(usize::from(self.cursor)).copied()
    }

    /// Advance cursor past any waypoints within `accept_radius_m` of continuous `pos`.
    /// Returns `true` if the path is now complete.
    #[inline]
    pub fn advance_within(&mut self, pos: [f32; 2], accept_radius_m: f32) -> bool {
        let r2 = accept_radius_m.max(0.05) * accept_radius_m.max(0.05);
        while let Some(wp) = self.current_waypoint() {
            let dx = wp[0] - pos[0];
            let dz = wp[1] - pos[1];
            if dx * dx + dz * dz <= r2 {
                self.cursor = self.cursor.saturating_add(1);
            } else {
                break;
            }
        }
        self.is_empty()
    }

    #[inline]
    pub fn needs_repath(&self, current_epoch: u64, target: StoreyPosition) -> bool {
        self.goal != target || self.nav_epoch != current_epoch || self.is_empty()
    }

    /// Quantize remaining continuous waypoints into integer `Point` anchors.
    pub fn to_tile_points(&self) -> SmallVec<[Point; 16]> {
        let mut out = SmallVec::new();
        for &wp in self.waypoints.iter().skip(usize::from(self.cursor)) {
            let pt = Point::new(wp[0].round() as i32, wp[1].round() as i32);
            if out.last().copied() != Some(pt) {
                out.push(pt);
            }
        }
        out
    }
}

/// Zero-allocation hierarchical path router holding reusable `w = 1.5` A* and `HpaGraph` scratch buffers.
#[derive(Clone, Debug, Default)]
pub struct UnifiedPathRouter {
    astar_scratch: WeightedAStarScratch,
    hpa_scratch: HpaScratch,
    hpa_steps: Vec<PortalStep>,
}

impl UnifiedPathRouter {
    pub fn new() -> Self {
        Self {
            astar_scratch: WeightedAStarScratch::default(),
            hpa_scratch: HpaScratch::new(),
            hpa_steps: Vec::with_capacity(64),
        }
    }

    /// Total heap capacity retained across internal reusable scratch buffers (zero growth once warm).
    pub fn heap_capacity_bytes(&self) -> usize {
        self.astar_scratch.heap_capacity_bytes()
            + self.hpa_scratch.heap_capacity_bytes()
            + self.hpa_steps.capacity() * std::mem::size_of::<PortalStep>()
    }

    /// Zero-alloc generation-stamped **weighted A* (`w = 1.5`)** tile planner.
    #[allow(clippy::too_many_arguments)]
    pub fn plan_weighted_tiles(
        &mut self,
        start: Point,
        goal: Point,
        adjacent: bool,
        corridor_bounds: Option<[i32; 4]>,
        max_expansions: usize,
        min_step_cost: u32,
        budget: Option<&mut AStarBudget>,
        step_cost: impl FnMut(Point, Point) -> Option<u32>,
    ) -> Option<SmallVec<[Point; 16]>> {
        local_astar_weighted_with_scratch(
            start,
            goal,
            adjacent,
            corridor_bounds,
            max_expansions,
            min_step_cost,
            WEIGHTED_ASTAR_W_NUM,
            WEIGHTED_ASTAR_W_DEN,
            budget,
            &mut self.astar_scratch,
            step_cost,
        )
    }

    /// Zero-alloc generation-stamped **weighted A* (`w = 1.5`)** with frontier fallback toward `goal`.
    #[allow(clippy::too_many_arguments)]
    pub fn plan_weighted_tiles_toward(
        &mut self,
        start: Point,
        goal: Point,
        adjacent: bool,
        corridor_bounds: Option<[i32; 4]>,
        max_expansions: usize,
        min_step_cost: u32,
        budget: Option<&mut AStarBudget>,
        step_cost: impl FnMut(Point, Point) -> Option<u32>,
    ) -> Option<SmallVec<[Point; 16]>> {
        local_astar_toward_weighted_with_scratch(
            start,
            goal,
            adjacent,
            corridor_bounds,
            max_expansions,
            min_step_cost,
            WEIGHTED_ASTAR_W_NUM,
            WEIGHTED_ASTAR_W_DEN,
            budget,
            &mut self.astar_scratch,
            step_cost,
        )
    }

    /// Zero-alloc macro portal route query reusing internal [`HpaScratch`].
    pub fn plan_macro_polyline(
        &mut self,
        hpa: &HpaGraph,
        start: StoreyPosition,
        goal: StoreyPosition,
        allowed_modes_mask: u16,
        out: &mut Vec<PortalStep>,
    ) -> bool {
        hpa.find_route_with_scratch(start, goal, allowed_modes_mask, &mut self.hpa_scratch, out)
    }

    /// DDA line-of-sight string-pulling / funnel smoother collapsing cardinal stair-steps
    /// into smooth continuous 2D waypoints while enforcing `clearance >= min_clearance_m` (`0.45 m`).
    pub fn smooth_tile_path_dda(
        start_2d: [f32; 2],
        tiles: &[Point],
        min_clearance_m: f32,
        mut sample_clearance: impl FnMut(f32, f32) -> f32,
    ) -> SmallVec<[[f32; 2]; 16]> {
        let mut out: SmallVec<[[f32; 2]; 16]> = SmallVec::new();
        if tiles.is_empty() {
            return out;
        }
        let min_clear = min_clearance_m.max(0.0);
        let los_clear =
            |a: [f32; 2], b: [f32; 2], sample: &mut dyn FnMut(f32, f32) -> f32| -> bool {
                let dx = b[0] - a[0];
                let dz = b[1] - a[1];
                let dist = dx.hypot(dz);
                if dist <= 1e-4 {
                    return true;
                }
                let steps = ((dist / 0.35).ceil() as usize).clamp(1, 128);
                let inv = 1.0 / steps as f32;
                for s in 1..=steps {
                    let t = s as f32 * inv;
                    let wx = a[0] + dx * t;
                    let wz = a[1] + dz * t;
                    if sample(wx, wz) < min_clear {
                        return false;
                    }
                }
                true
            };

        let mut anchor = start_2d;
        let mut idx = 0usize;
        let n = tiles.len();

        while idx < n {
            // Bounded lookahead (`<= 24` tiles) keeps smoothing strictly linear O(N) on long routes.
            let max_j = (idx + 24).min(n - 1);
            let mut furthest = idx;
            let mut j = max_j;
            while j > idx {
                let cand = [tiles[j].x as f32, tiles[j].y as f32];
                if los_clear(anchor, cand, &mut sample_clearance) {
                    furthest = j;
                    break;
                }
                j -= 1;
            }

            let wp = [tiles[furthest].x as f32, tiles[furthest].y as f32];
            // Collapse redundant collinear midpoint if we already have >= 2 emitted waypoints.
            if out.len() >= 2 {
                let prev2 = out[out.len() - 2];
                let prev1 = out[out.len() - 1];
                let v1 = [prev1[0] - prev2[0], prev1[1] - prev2[1]];
                let v2 = [wp[0] - prev1[0], wp[1] - prev1[1]];
                let cross = (v1[0] * v2[1] - v1[1] * v2[0]).abs();
                let dot = v1[0] * v2[0] + v1[1] * v2[1];
                if cross < 1e-3 && dot > 0.0 && los_clear(prev2, wp, &mut sample_clearance) {
                    out.pop();
                }
            }
            if out
                .last()
                .is_none_or(|&last| (last[0] - wp[0]).hypot(last[1] - wp[1]) > 1e-3)
            {
                out.push(wp);
            }
            anchor = wp;
            idx = furthest + 1;
        }
        out
    }

    /// Plan a complete hierarchical smooth 2D route usable identically by NPCs and Protagonist:
    /// 1. Macro (`> 48 m`): zero-alloc `HpaGraph` portal guidance.
    /// 2. Meso (`<= 48 m`): zero-alloc `w = 1.5` weighted A* over canonical `step_cost`.
    /// 3. Micro: DDA line-of-sight string-pulling / funnel smoother (`clearance >= 0.45 m`),
    ///    verifying both `ChunkClearanceCache` SDF clearance AND tile passability along shortcuts.
    #[allow(clippy::too_many_arguments)]
    pub fn plan_smooth_2d(
        &mut self,
        start_2d: [f32; 2],
        goal: StoreyPosition,
        nav_epoch: u64,
        hpa: Option<&HpaGraph>,
        mut clearance: Option<(&mut ChunkClearanceCache, Option<&RegionalWorld>)>,
        mut budget: Option<&mut AStarBudget>,
        mut step_cost: impl FnMut(Point, Point) -> Option<u32>,
    ) -> SmoothPath2D {
        let start_pt = Point::new(start_2d[0].round() as i32, start_2d[1].round() as i32);
        let cur_pos = StoreyPosition {
            point: start_pt,
            level: goal.level,
        };
        if start_pt == goal.point {
            let mut wp = SmallVec::new();
            let goal_2d = [goal.point.x as f32, goal.point.y as f32];
            if (start_2d[0] - goal_2d[0]).hypot(start_2d[1] - goal_2d[1]) > 0.05 {
                wp.push(goal_2d);
            }
            return SmoothPath2D {
                waypoints: wp,
                cursor: 0,
                level: goal.level,
                nav_epoch,
                goal,
                raw_tile_steps: 0,
            };
        }

        let manhattan = start_pt
            .x
            .abs_diff(goal.point.x)
            .saturating_add(start_pt.y.abs_diff(goal.point.y));

        // 1. Macro HPA* portal pick when goal exceeds direct meso range.
        let mut plan_target = goal.point;
        if manhattan > ROUTER_DIRECT_MESO_RANGE
            && let Some(graph) = hpa
            && graph.find_route_with_scratch(
                cur_pos,
                goal,
                TravelMode::ALL_PEDESTRIAN,
                &mut self.hpa_scratch,
                &mut self.hpa_steps,
            )
            && let Some(next_portal) = self.hpa_steps.iter().find(|s| {
                s.pos.level == goal.level
                    && s.pos.point != start_pt
                    && s.pos
                        .point
                        .x
                        .abs_diff(goal.point.x)
                        .saturating_add(s.pos.point.y.abs_diff(goal.point.y))
                        < manhattan
            })
        {
            plan_target = next_portal.pos.point;
        }

        // 2. Meso weighted A* (`w = 1.5`).
        let plan_dist = start_pt
            .x
            .abs_diff(plan_target.x)
            .saturating_add(start_pt.y.abs_diff(plan_target.y));
        let tiles_opt = if plan_dist <= ROUTER_DIRECT_MESO_RANGE {
            let direct = self.plan_weighted_tiles(
                start_pt,
                plan_target,
                false,
                None,
                ROUTER_MESO_MAX_EXPANSIONS,
                SIDEWALK_BASE_STEP_COST,
                budget.as_deref_mut(),
                &mut step_cost,
            );
            if direct.is_some() {
                direct
            } else {
                self.plan_weighted_tiles_toward(
                    start_pt,
                    plan_target,
                    false,
                    None,
                    ROUTER_PARTIAL_MAX_EXPANSIONS,
                    SIDEWALK_BASE_STEP_COST,
                    budget,
                    &mut step_cost,
                )
            }
        } else {
            self.plan_weighted_tiles_toward(
                start_pt,
                plan_target,
                false,
                None,
                ROUTER_PARTIAL_MAX_EXPANSIONS,
                SIDEWALK_BASE_STEP_COST,
                budget,
                &mut step_cost,
            )
        };

        let Some(tiles) = tiles_opt else {
            return SmoothPath2D::empty(goal, nav_epoch);
        };
        let raw_tile_steps = tiles.len().min(usize::from(u16::MAX)) as u16;
        if tiles.is_empty() {
            return SmoothPath2D::empty(goal, nav_epoch);
        }

        // 3. Micro DDA line-of-sight string-pulling / funnel smoothing (`clearance >= 0.45 m`).
        let waypoints =
            Self::smooth_tile_path_dda(start_2d, &tiles, FUNNEL_MIN_CLEARANCE_M, |wx, wz| {
                // Verify static SDF clearance if ChunkClearanceCache is attached.
                let sdf_clear = if let Some((cache, reg)) = clearance.as_mut() {
                    cache.sample_clearance_m(*reg, wx, wz)
                } else {
                    10.0
                };
                if sdf_clear < FUNNEL_MIN_CLEARANCE_M {
                    return sdf_clear;
                }
                // Also verify the underlying discrete tile is passable (no cutting across walls/water).
                let pt = Point::new(wx.round() as i32, wz.round() as i32);
                let mut open_neighbors = 0u8;
                for (dx, dy, _) in super::grid::DIRS {
                    let nb = Point::new(pt.x + dx, pt.y + dy);
                    if nb.in_bounds() && step_cost(nb, pt).is_some() {
                        open_neighbors += 1;
                    }
                }
                if open_neighbors < 4 {
                    // Near a discrete wall/obstacle edge: stay strictly conservative so shortcuts never clip corners!
                    0.0
                } else {
                    sdf_clear
                }
            });

        SmoothPath2D {
            waypoints,
            cursor: 0,
            level: goal.level,
            nav_epoch,
            goal,
            raw_tile_steps,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nav::clearance::{ChunkClearanceCache, ChunkClearanceData};
    use worldgen::{
        ChunkCoord,
        regional::nav_topology::{StaticObstacle2D, StaticObstacleKind, StaticObstacleShape2D},
    };

    #[test]
    fn funnel_smoothing_collapses_open_staircase_and_respects_static_obstacle_clearance() {
        let mut router = UnifiedPathRouter::new();

        // 1. Open space: 14-step cardinal staircase (0,0) -> (7,7) collapses to a single smooth segment!
        let goal = StoreyPosition {
            point: Point::new(7, 7),
            level: 0,
        };
        let smooth_open = router.plan_smooth_2d([0.0, 0.0], goal, 1, None, None, None, |_a, _b| {
            Some(SIDEWALK_BASE_STEP_COST)
        });
        assert_eq!(smooth_open.raw_tile_steps, 14);
        assert_eq!(
            smooth_open.waypoints.len(),
            1,
            "open-space diagonal staircase must collapse into 1 direct segment, got {:?}",
            smooth_open.waypoints
        );
        assert_eq!(smooth_open.waypoints[0], [7.0, 7.0]);

        // 2. With a static OBB pillar at (4.0, 4.0) blocking the diagonal, funnel preserves detour clearance >= 0.45 m!
        let coord = ChunkCoord::new(0, 0);
        let pillar = StaticObstacle2D {
            id: 42,
            kind: StaticObstacleKind::BuildingObb,
            shape: StaticObstacleShape2D::Obb {
                center: [4.0, 4.0],
                half_extents: [1.5, 1.5],
                angle_rad: 0.0,
            },
            door_world: None,
            approach_world: None,
        };
        let mut obs = SmallVec::new();
        obs.push(pillar);
        let data =
            ChunkClearanceData::build_from_parts(coord, 1, obs, SmallVec::new(), SmallVec::new());
        let mut cache = ChunkClearanceCache::new();
        cache.insert_custom(coord, data);

        let smooth_around = router.plan_smooth_2d(
            [1.0, 1.0],
            StoreyPosition {
                point: Point::new(7, 7),
                level: 0,
            },
            1,
            None,
            Some((&mut cache, None)),
            None,
            |_a, b| {
                (!pillar.contains_padded(f64::from(b.x), f64::from(b.y), 0.35))
                    .then_some(SIDEWALK_BASE_STEP_COST)
            },
        );
        assert!(
            smooth_around.waypoints.len() >= 2,
            "path around OBB pillar must retain at least one corner turn waypoint"
        );
        // Verify every smoothed segment stays strictly outside the OBB!
        let mut prev = [1.0_f32, 1.0_f32];
        for &wp in &smooth_around.waypoints {
            for s in 1..=16 {
                let t = s as f32 / 16.0;
                let wx = prev[0] + (wp[0] - prev[0]) * t;
                let wz = prev[1] + (wp[1] - prev[1]) * t;
                let sdf = pillar.signed_distance(f64::from(wx), f64::from(wz));
                assert!(
                    sdf >= 0.30,
                    "smoothed funnel segment clipped OBB at ({wx:.2}, {wz:.2}), sdf={sdf:.3}"
                );
            }
            prev = wp;
        }
    }

    #[test]
    fn unified_path_router_is_zero_alloc_and_deterministic_after_warmup() {
        let mut router_a = UnifiedPathRouter::new();
        let mut router_b = UnifiedPathRouter::new();
        let is_wall = |p: Point| p.x == 6 && (1..=8).contains(&p.y);

        // Warmup query.
        let _ = router_a.plan_weighted_tiles(
            Point::new(2, 4),
            Point::new(10, 4),
            false,
            None,
            1_024,
            SIDEWALK_BASE_STEP_COST,
            None,
            |_from, to| (!is_wall(to)).then_some(SIDEWALK_BASE_STEP_COST),
        );
        let cap_after_warmup = router_a.heap_capacity_bytes();

        for i in 0..64 {
            let start = Point::new(2, 2 + (i % 5));
            let goal = Point::new(10, 2 + ((i + 3) % 5));
            let pa = router_a.plan_weighted_tiles(
                start,
                goal,
                false,
                None,
                1_024,
                SIDEWALK_BASE_STEP_COST,
                None,
                |_from, to| (!is_wall(to)).then_some(SIDEWALK_BASE_STEP_COST),
            );
            let pb = router_b.plan_weighted_tiles(
                start,
                goal,
                false,
                None,
                1_024,
                SIDEWALK_BASE_STEP_COST,
                None,
                |_from, to| (!is_wall(to)).then_some(SIDEWALK_BASE_STEP_COST),
            );
            assert_eq!(pa, pb, "weighted A* must be bit-exact deterministic");
            assert!(pa.is_some());
        }
        assert_eq!(
            router_a.heap_capacity_bytes(),
            cap_after_warmup,
            "UnifiedPathRouter must incur zero heap growth after warmup"
        );
    }
}
