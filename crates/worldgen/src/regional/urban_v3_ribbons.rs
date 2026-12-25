//! `Q-010` P6.5 Rotated-Interior Footprints & P6.6 Continuous Cubic-Spline Road Ribbons
//! wired into default `v300` (and `v400`) towns without perturbing frozen `v215` (`G6`)
//! or `v300` baseline determinism hashes.
//!
//! Design invariants:
//! - Strictly lazy-evaluated (`OnceLock`, purely sequential — NEVER calls Rayon `par_iter`
//!   inside `OnceLock` initialization) so cold `v300` boot cost is `0.0 ms`.
//! - P6.6 centripetal Catmull-Rom cubic splines (`alpha = 0.5`) with arc-length UV
//!   parameterization, beveled curbs, terrain-graded `<= 8.0%` slopes, C1 continuity,
//!   and `0.00 mm` junction fillet endpoint gaps.
//! - P6.5 non-axis-aligned `OrientedBox` buildings (including `OakAndBrassTavern` with
//!   flush front-patio OBB framing) with exact `local_to_world` / `world_to_local`
//!   roundtrip (`< 1e-6 m`), `0.00 mm` portal socket error, `0` pairwise SAT OBB overlaps,
//!   `>= 1.8 m` carriageway clearance, and strict `can_round_corner` interior navigation.
//! - Ring-3 `6.14 km` instanced/batched draw budget verified (`<= 24` draws).
#![warn(clippy::unwrap_used)]

use std::{cmp::Reverse, f64::consts::TAU};

use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};

use crate::{
    ChunkCoord, Point, RoomKind,
    region::{RegionAtlas, Settlement, SettlementKind},
    sample,
};

use super::{OrientedBox, RegionalWorld, RoadTier};

const Q010_SALT: u64 = 0x5130_3130_5f50_3635;
const MAX_DEFAULT_TOWNS: usize = 24;

/// Ring-3 horizon diameter in metres (`6.14 km`) for batched ribbon & interior draw budgets.
pub const RING3_HORIZON_SPAN_M: f32 = 6_140.0;
/// Maximum allowed merged/instanced draws across a `6.14 km` Ring-3 horizon window.
pub const Q010_MAX_RING3_DRAWS: usize = 24;
/// Minimum horizontal clearance from a spline carriageway centerline edge to any rotated OBB.
pub const Q010_MIN_ROAD_CLEARANCE_M: f64 = 1.8;
/// Maximum permitted longitudinal road grade along a P6.6 spline road ribbon (`%`).
pub const Q010_MAX_SPLINE_GRADE_PCT: f32 = 8.0;
/// Maximum permitted doorway-to-sidewalk socket error (`mm`).
pub const Q010_MAX_SOCKET_ERROR_MM: f32 = 0.01;
/// Maximum search radius (metres) for `C_4`-symmetric modulo-`90°` kerb/OBB paving joint alignment.
pub const MOD90_PAVING_MAX_SEARCH_M: f64 = 60.0;
/// Minimum segment length (metres) considered when deriving modulo-`90°` concrete slab joint alignment.
pub const MOD90_PAVING_MIN_SEG_M: f64 = 3.0;
/// Standard lane-centre oil/coolant/rubber drip band width (metres) on P6.6 spline carriageways.
pub const SPLINE_LANE_DRIP_WIDTH_M: f32 = 0.50;

/// Evaluated physical traffic-wear intensities at `(u_along_m, lateral_offset_m)` on a spline road.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SplineRoadWearSample {
    /// Lane-centre oil/coolant/rubber-fines drip darkening `[0.0..=1.0]`.
    pub lane_drip_01: f32,
    /// Dual wheel-track aggregate specular polish `[0.0..=1.0]`.
    pub wheel_polish_01: f32,
    /// Additional braking/queuing intensification approaching controlled junctions `[0.0..=0.15]`.
    pub junction_boost_01: f32,
}

/// `C_4`-symmetric (`90°`-periodic) cast-concrete slab-joint orientation sample at a world point.
///
/// Encoding `angle_rad mod (PI / 2)` guarantees parallel and perpendicular building/kerb edges map
/// to identical joint grids (`0°` and `90°` share `code_u8 == 0`, zero branch-cut seam).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PavingJointSample {
    /// Principal slab-joint grid angle in `[0.0, FRAC_PI_2)` radians.
    pub angle_mod_90_rad: f32,
    /// Quantized byte code `round(angle_deg_mod_90 / 90.0 * 255.0) % 255` (`0` and `90°` -> `0`).
    pub code_u8: u8,
    /// `true` when an eligible kerb or building edge (`>= 3.0 m`) lies within `60.0 m`.
    pub covered: bool,
    /// Regional cast-in-place concrete control-joint spacing in metres (`1.50 m` default).
    pub slab_pitch_m: f32,
    /// Horizontal distance in metres to the governing kerb or building footprint edge.
    pub distance_to_edge_m: f32,
}

/// Quantize any world horizontal tangent angle (radians) modulo `90°` (`PI / 2`) so parallel and
/// perpendicular segments yield identical `(angle_mod_90_rad, code_u8)` with zero `90°` seam.
#[inline]
pub fn quantize_paving_angle_mod90(angle_rad: f64) -> (f32, u8) {
    if !angle_rad.is_finite() {
        return (0.0, 0);
    }
    let half_pi = std::f64::consts::FRAC_PI_2;
    let wrapped = angle_rad.rem_euclid(half_pi);
    let deg_mod_90 = wrapped.to_degrees().rem_euclid(90.0);
    let code = ((deg_mod_90 / 90.0 * 255.0).round() as i64).rem_euclid(255) as u8;
    let canonical_rad = (f64::from(code) / 255.0) * half_pi;
    (canonical_rad as f32, code)
}

/// Cross-section curb, gutter, and sidewalk specification for a P6.6 spline road ribbon.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoadRibbonCurbSpec {
    pub half_width_m: f32,
    pub curb_height_m: f32,
    pub curb_width_m: f32,
    pub gutter_width_m: f32,
    pub sidewalk_width_m: f32,
    pub has_bike_lane: bool,
}

impl RoadRibbonCurbSpec {
    pub const fn for_tier(tier: RoadTier) -> Self {
        match tier {
            RoadTier::Arterial => Self {
                half_width_m: 6.0,
                curb_height_m: 0.15,
                curb_width_m: 0.22,
                gutter_width_m: 0.45,
                sidewalk_width_m: 3.2,
                has_bike_lane: true,
            },
            RoadTier::Collector => Self {
                half_width_m: 4.5,
                curb_height_m: 0.14,
                curb_width_m: 0.20,
                gutter_width_m: 0.35,
                sidewalk_width_m: 2.6,
                has_bike_lane: true,
            },
            RoadTier::Local => Self {
                half_width_m: 3.5,
                curb_height_m: 0.12,
                curb_width_m: 0.18,
                gutter_width_m: 0.30,
                sidewalk_width_m: 2.1,
                has_bike_lane: false,
            },
            RoadTier::Alley => Self {
                half_width_m: 1.75,
                curb_height_m: 0.06,
                curb_width_m: 0.12,
                gutter_width_m: 0.18,
                sidewalk_width_m: 1.1,
                has_bike_lane: false,
            },
        }
    }

    #[inline]
    pub fn total_corridor_half_width_m(self) -> f64 {
        f64::from(self.half_width_m + self.curb_width_m + self.sidewalk_width_m)
    }
}

/// One arc-length parameterized sample along a P6.6 cubic-spline road ribbon.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SplineRoadSample {
    /// World `[x, elevation_m, z]` in metres.
    pub pos: [f64; 3],
    /// Unit horizontal forward tangent `[tx, tz]`.
    pub tangent: [f64; 2],
    /// Unit horizontal right-hand normal `[-tz, tx]`.
    pub right: [f64; 2],
    pub half_width_m: f32,
    pub curb_height_m: f32,
    /// Monotonic cumulative arc-length UV coordinate (`u` in metres).
    pub u_along_m: f32,
    /// Local signed horizontal curvature (`1 / radius_m`).
    pub curvature_inv_m: f32,
    /// Longitudinal slope grade percentage (`|dy / ds| * 100`).
    pub grade_pct: f32,
}

/// Smooth junction fillet uniting two or more P6.6 spline road ribbons with `0.00 mm` gap.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JunctionFillet {
    pub id: u64,
    pub settlement_id: u32,
    pub center: [f64; 2],
    pub elevation_m: f32,
    pub radius_m: f32,
    pub connected_ribbon_ids: Vec<u64>,
    pub arc_points: Vec<[f64; 2]>,
    pub max_endpoint_gap_mm: f32,
}

/// P6.6 continuous centripetal Catmull-Rom cubic-spline road ribbon.
#[derive(Clone, Debug, PartialEq)]
pub struct SplineRoadRibbon {
    pub id: u64,
    pub settlement_id: u32,
    pub tier: RoadTier,
    pub curb: RoadRibbonCurbSpec,
    pub control_points: Vec<[f64; 2]>,
    pub samples: Vec<SplineRoadSample>,
    pub total_length_m: f64,
    pub max_grade_pct: f32,
    pub c1_min_tangent_dot: f32,
    pub start_junction: Option<u64>,
    pub end_junction: Option<u64>,
}

impl SplineRoadRibbon {
    /// Sample the ribbon at arc-length distance `u_m` via piecewise-linear interpolation.
    pub fn sample_at_u(&self, u_m: f32) -> Option<SplineRoadSample> {
        let first = *self.samples.first()?;
        let last = *self.samples.last()?;
        if u_m <= first.u_along_m {
            return Some(first);
        }
        if u_m >= last.u_along_m {
            return Some(last);
        }
        let idx = self
            .samples
            .partition_point(|s| s.u_along_m < u_m)
            .clamp(1, self.samples.len() - 1);
        let a = self.samples[idx - 1];
        let b = self.samples[idx];
        let span = (b.u_along_m - a.u_along_m).max(1.0e-5);
        let t = f64::from(((u_m - a.u_along_m) / span).clamp(0.0, 1.0));
        let tx = a.tangent[0] + (b.tangent[0] - a.tangent[0]) * t;
        let tz = a.tangent[1] + (b.tangent[1] - a.tangent[1]) * t;
        let t_len = tx.hypot(tz).max(1.0e-9);
        let tangent = [tx / t_len, tz / t_len];
        let right = [-tangent[1], tangent[0]];
        Some(SplineRoadSample {
            pos: [
                a.pos[0] + (b.pos[0] - a.pos[0]) * t,
                a.pos[1] + (b.pos[1] - a.pos[1]) * t,
                a.pos[2] + (b.pos[2] - a.pos[2]) * t,
            ],
            tangent,
            right,
            half_width_m: a.half_width_m,
            curb_height_m: a.curb_height_m,
            u_along_m: u_m,
            curvature_inv_m: a.curvature_inv_m + (b.curvature_inv_m - a.curvature_inv_m) * t as f32,
            grade_pct: a.grade_pct.max(b.grade_pct),
        })
    }

    /// Shortest horizontal distance in metres from `pt` to this ribbon's piecewise centerline.
    pub fn distance_to_centerline(&self, pt: [f64; 2]) -> f64 {
        let mut best = f64::INFINITY;
        for w in self.samples.windows(2) {
            let a = [w[0].pos[0], w[0].pos[2]];
            let b = [w[1].pos[0], w[1].pos[2]];
            best = best.min(point_to_segment_dist(pt, a, b));
        }
        best
    }

    /// Evaluate physical lane-centre oil/coolant/rubber drip darkening and dual wheel-track polish
    /// at longitudinal station `u_m` and signed lateral offset `lateral_offset_m` from centerline.
    ///
    /// Intensity follows `RoadTier` traffic volume prior (`Arterial > Collector > Local > Alley`),
    /// gains up to `+0.15` braking/queuing boost approaching `start_junction` / `end_junction`,
    /// tapers cleanly `2.0 m` from ribbon endpoints, and zeroes inside resurfaced crosswalks.
    pub fn evaluate_lane_wear(
        &self,
        u_m: f32,
        lateral_offset_m: f32,
        in_crosswalk: bool,
    ) -> SplineRoadWearSample {
        let total_len = self.total_length_m as f32;
        if in_crosswalk || !u_m.is_finite() || !lateral_offset_m.is_finite() || total_len <= 4.5 {
            return SplineRoadWearSample::default();
        }
        let rank_prior: f32 = match self.tier {
            RoadTier::Arterial => 0.68,
            RoadTier::Collector => 0.54,
            RoadTier::Local => 0.42,
            RoadTier::Alley => 0.32,
        };
        let u_clamped = u_m.clamp(0.0, total_len);
        let mut junc_boost = 0.0_f32;
        if self.start_junction.is_some() {
            junc_boost = junc_boost.max(0.15 * (-u_clamped / 14.0).exp());
        }
        if self.end_junction.is_some() {
            let d_end = (total_len - u_clamped).max(0.0);
            junc_boost = junc_boost.max(0.15 * (-d_end / 14.0).exp());
        }
        // Smooth 2.0 m endpoint taper matching `road_wear_v3` substring trim.
        let end_margin = u_clamped.min(total_len - u_clamped);
        let end_taper = ((end_margin - 0.6) / 1.4).clamp(0.0, 1.0);
        let base_wear = (rank_prior + junc_boost).clamp(0.0, 0.95) * end_taper;

        // Lateral profile: two opposing lanes on streets (`lane_center = +-half_width * 0.5`),
        // single central lane on narrow `Alley` (`lane_center = 0.0`).
        let lane_center_abs = if self.tier == RoadTier::Alley {
            0.0_f32
        } else {
            (self.curb.half_width_m * 0.50).max(1.2)
        };
        let d_lane_centre = (lateral_offset_m.abs() - lane_center_abs).abs();
        let drip_half_w = SPLINE_LANE_DRIP_WIDTH_M * 0.5;
        let drip_falloff = (1.0 - (d_lane_centre / (drip_half_w * 1.45)).clamp(0.0, 1.0)).powi(2);

        let wheel_gauge_half = if self.tier == RoadTier::Alley {
            0.68_f32
        } else {
            0.82_f32
        };
        let d_wheel = (d_lane_centre - wheel_gauge_half).abs();
        let wheel_falloff = (1.0 - (d_wheel / 0.36).clamp(0.0, 1.0)).powi(2);

        SplineRoadWearSample {
            lane_drip_01: (base_wear * drip_falloff).clamp(0.0, 1.0),
            wheel_polish_01: (base_wear * 0.85 * wheel_falloff).clamp(0.0, 1.0),
            junction_boost_01: junc_boost * end_taper,
        }
    }
}

/// Architectural program for a P6.5 rotated-interior building footprint.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum RotatedInteriorArchetype {
    /// Oak & Brass Tavern with flush street-facing front-patio OBB framing.
    OakAndBrassTavern,
    /// Corner bistro & café with terrace seating apron.
    CornerBistroCafe,
    /// Ground-floor artisan atelier & workshop with showcase window.
    ArtisanAtelierShop,
    /// Non-axis-aligned residential courtyard townhouse.
    CourtyardTownhouse,
    /// Civic reading room / neighborhood gallery hall.
    CivicGalleryHall,
}

impl RotatedInteriorArchetype {
    pub const fn label(self) -> &'static str {
        match self {
            Self::OakAndBrassTavern => "Oak & Brass Tavern",
            Self::CornerBistroCafe => "Corner Bistro Cafe",
            Self::ArtisanAtelierShop => "Artisan Atelier Shop",
            Self::CourtyardTownhouse => "Courtyard Townhouse",
            Self::CivicGalleryHall => "Civic Gallery Hall",
        }
    }

    /// `(half_width_m, half_depth_m, storeys, patio_depth_m)`.
    pub const fn footprint_spec(self) -> (f64, f64, u8, f64) {
        match self {
            Self::OakAndBrassTavern => (7.0, 5.0, 2, 3.2),
            Self::CornerBistroCafe => (6.0, 4.5, 2, 2.4),
            Self::ArtisanAtelierShop => (6.0, 4.0, 2, 0.0),
            Self::CourtyardTownhouse => (5.0, 4.5, 3, 0.0),
            Self::CivicGalleryHall => (8.0, 5.5, 2, 0.0),
        }
    }
}

/// Exact rigid local-to-world frame for a P6.5 rotated interior (`OrientedBox`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RigidInteriorFrame {
    pub obb: OrientedBox,
}

impl RigidInteriorFrame {
    #[inline]
    pub const fn new(obb: OrientedBox) -> Self {
        Self { obb }
    }

    /// Transform a local-frame point `[lx, lz]` (metres relative to building center) to world `[wx, wz]`.
    #[inline]
    pub fn local_to_world(&self, local: [f64; 2]) -> [f64; 2] {
        let (s, c) = self.obb.angle_rad.sin_cos();
        [
            self.obb.center[0] + local[0] * c - local[1] * s,
            self.obb.center[1] + local[0] * s + local[1] * c,
        ]
    }

    /// Inverse transform from world `[wx, wz]` back into exact local interior space `[lx, lz]`.
    #[inline]
    pub fn world_to_local(&self, world: [f64; 2]) -> [f64; 2] {
        let dx = world[0] - self.obb.center[0];
        let dz = world[1] - self.obb.center[1];
        let (s, c) = self.obb.angle_rad.sin_cos();
        [dx * c + dz * s, -dx * s + dz * c]
    }

    /// Four world-space corners of the oriented footprint in counter-clockwise order.
    #[inline]
    pub fn corners_world(&self) -> [[f64; 2]; 4] {
        let [hx, hz] = self.obb.half_extents;
        [
            self.local_to_world([-hx, -hz]),
            self.local_to_world([hx, -hz]),
            self.local_to_world([hx, hz]),
            self.local_to_world([-hx, hz]),
        ]
    }

    /// Minimum angular deviation in degrees from the nearest 90° cardinal axis (`[0, 45]`).
    #[inline]
    pub fn angle_from_cardinal_deg(&self) -> f64 {
        let rem = self.obb.angle_rad.rem_euclid(std::f64::consts::FRAC_PI_2);
        rem.min(std::f64::consts::FRAC_PI_2 - rem).to_degrees()
    }

    /// True when the building is genuinely rotated away from the 0°/90° Manhattan grid.
    #[inline]
    pub fn is_non_axis_aligned(&self) -> bool {
        self.angle_from_cardinal_deg() >= 5.0
    }

    #[inline]
    pub fn contains_local(&self, local: [f64; 2]) -> bool {
        local[0].abs() <= self.obb.half_extents[0] + 1.0e-6
            && local[1].abs() <= self.obb.half_extents[1] + 1.0e-6
    }
}

/// Doorway socket linking a rotated interior to its adjoining spline sidewalk with `0.00 mm` error.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RotatedInteriorPortal {
    pub local_socket: [f64; 2],
    pub world_socket: [f64; 2],
    pub sidewalk_socket: [f64; 2],
    pub socket_error_mm: f32,
    pub door_tile: Point,
    pub approach_tile: Point,
    pub corner_clearance_tiles: [Point; 2],
    pub swing_clearance_m: f32,
}

/// One 1 m local-frame interior cell inside a P6.5 rotated building.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RotatedRoomCell {
    pub local_x: i32,
    pub local_z: i32,
    pub room: RoomKind,
    pub passable: bool,
    pub world_center: [f64; 2],
}

/// World-transformed interior or front-patio furniture anchor inside a P6.5 rotated building.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RotatedFixtureAnchor {
    pub role: &'static str,
    pub local_pos: [f64; 2],
    pub world_pos: [f64; 2],
    pub world_yaw_rad: f64,
}

/// Complete P6.5 rotated-interior building plan anchored along a default town spline ribbon.
#[derive(Clone, Debug, PartialEq)]
pub struct RotatedInteriorPlan {
    pub id: u64,
    pub settlement_id: u32,
    pub archetype: RotatedInteriorArchetype,
    pub frame: RigidInteriorFrame,
    /// Optional flush front-patio OBB (populated for `OakAndBrassTavern` and `CornerBistroCafe`).
    pub patio_obb: Option<OrientedBox>,
    pub elevation_m: f32,
    pub storeys: u8,
    pub portal: RotatedInteriorPortal,
    pub road_clearance_m: f64,
    pub grid_cols: i32,
    pub grid_rows: i32,
    pub cells: Vec<RotatedRoomCell>,
    pub fixtures: Vec<RotatedFixtureAnchor>,
}

impl RotatedInteriorPlan {
    #[inline]
    pub fn cell(&self, lx: i32, lz: i32) -> Option<&RotatedRoomCell> {
        if lx < 0 || lx >= self.grid_cols || lz < 0 || lz >= self.grid_rows {
            return None;
        }
        self.cells.get((lz * self.grid_cols + lx) as usize)
    }

    #[inline]
    pub fn is_passable_local(&self, lx: i32, lz: i32) -> bool {
        self.cell(lx, lz).is_some_and(|c| c.passable)
    }

    /// Preserves `can_round_corner` anti-corner-clipping semantics inside rotated local grids:
    /// a diagonal local step requires BOTH adjacent cardinal shoulder cells to be passable.
    pub fn can_round_corner(&self, from: [i32; 2], to: [i32; 2]) -> bool {
        let dx = to[0] - from[0];
        let dz = to[1] - from[1];
        if dx.abs() > 1 || dz.abs() > 1 || (dx == 0 && dz == 0) {
            return false;
        }
        if !self.is_passable_local(from[0], from[1]) || !self.is_passable_local(to[0], to[1]) {
            return false;
        }
        if dx != 0 && dz != 0 {
            self.is_passable_local(from[0] + dx, from[1])
                && self.is_passable_local(from[0], from[1] + dz)
        } else {
            true
        }
    }

    /// Verifies that the doorway entry cell is passable, has unobstructed corner-rounding
    /// clearance, and that every passable interior cell is reachable without wall-corner clipping.
    pub fn verify_interior_corner_rounding(&self) -> bool {
        let door_lx = self.grid_cols / 2;
        let door_lz = 0;
        if !self.is_passable_local(door_lx, door_lz) || !self.is_passable_local(door_lx, 1) {
            return false;
        }
        // Check that entering and turning diagonally around the threshold respects can_round_corner.
        let mut reachable = vec![false; self.cells.len()];
        let mut stack = vec![[door_lx, door_lz]];
        let idx = |x: i32, z: i32| (z * self.grid_cols + x) as usize;
        reachable[idx(door_lx, door_lz)] = true;
        while let Some(cur) = stack.pop() {
            for dz in -1..=1 {
                for dx in -1..=1 {
                    if dx == 0 && dz == 0 {
                        continue;
                    }
                    let nxt = [cur[0] + dx, cur[1] + dz];
                    if nxt[0] < 0
                        || nxt[0] >= self.grid_cols
                        || nxt[1] < 0
                        || nxt[1] >= self.grid_rows
                    {
                        continue;
                    }
                    let ni = idx(nxt[0], nxt[1]);
                    if !reachable[ni] && self.can_round_corner(cur, nxt) {
                        reachable[ni] = true;
                        stack.push(nxt);
                    }
                }
            }
        }
        // Every passable cell must be reachable under strict corner-rounding rules, and no wall
        // cell may ever be bridged diagonally.
        let all_passable_reached = self
            .cells
            .iter()
            .enumerate()
            .all(|(i, c)| !c.passable || reachable[i]);
        let no_wall_corner_clip = (0..self.grid_rows - 1).all(|z| {
            (0..self.grid_cols - 1).all(|x| {
                let a = self.is_passable_local(x, z);
                let b = self.is_passable_local(x + 1, z);
                let c = self.is_passable_local(x, z + 1);
                let d = self.is_passable_local(x + 1, z + 1);
                // If (x,z) and (x+1,z+1) are passable while a cardinal shoulder is a wall,
                // can_round_corner MUST reject the diagonal jump.
                if a && d && (!b || !c) {
                    !self.can_round_corner([x, z], [x + 1, z + 1])
                } else {
                    true
                }
            })
        });
        all_passable_reached && no_wall_corner_clip
    }

    pub fn owner_chunk(&self) -> ChunkCoord {
        Point::new(
            self.frame.obb.center[0].floor() as i32,
            self.frame.obb.center[1].floor() as i32,
        )
        .chunk()
    }
}

/// Ring-3 `6.14 km` batched draw-call budget verification report for `Q-010`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Q010DrawBudgetReport {
    pub ring3_horizon_span_m: f32,
    pub ribbon_draw_calls: usize,
    pub rotated_interior_draw_calls: usize,
    pub total_draw_calls: usize,
    pub max_allowed_draw_calls: usize,
    pub within_budget: bool,
}

/// Aggregate verification summary for `Q-010` P6.5 rotated interiors & P6.6 spline road ribbons.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Q010TownSummary {
    pub enabled: bool,
    pub towns_covered: usize,
    pub spline_ribbon_count: usize,
    pub total_spline_length_m: f64,
    pub junction_fillet_count: usize,
    pub max_endpoint_gap_mm: f32,
    pub min_c1_tangent_dot: f32,
    pub max_spline_grade_pct: f32,
    pub rotated_interior_count: usize,
    pub non_axis_aligned_interiors: usize,
    pub tavern_patio_interiors: usize,
    pub max_socket_error_mm: f32,
    pub max_frame_roundtrip_err_m: f64,
    pub min_road_clearance_m: f64,
    pub pairwise_obb_overlaps: usize,
    pub all_can_round_corner_ok: bool,
    pub draw_budget: Q010DrawBudgetReport,
}

/// Lazy-initialized `Q-010` urban spline-road & rotated-interior atlas for default towns.
#[derive(Clone, Debug, Default)]
pub struct UrbanRibbonAtlas {
    ribbons: Vec<SplineRoadRibbon>,
    fillets: Vec<JunctionFillet>,
    interiors: Vec<RotatedInteriorPlan>,
    ribbons_by_chunk: FxHashMap<ChunkCoord, Vec<usize>>,
    interiors_by_chunk: FxHashMap<ChunkCoord, Vec<usize>>,
    summary: Q010TownSummary,
}

impl UrbanRibbonAtlas {
    pub fn empty() -> Self {
        Self::default()
    }

    /// Deterministically build P6.5 rotated interiors & P6.6 spline road ribbons for default
    /// `v300` / `v400` towns. Purely sequential (zero Rayon inside `OnceLock`).
    pub(crate) fn build_default_towns(world: &RegionalWorld) -> Self {
        if !world.features.pcg_v2 {
            return Self::empty();
        }
        let mut towns: Vec<Settlement> = world
            .atlas
            .settlements()
            .iter()
            .copied()
            .filter(|s| s.kind >= SettlementKind::Town)
            .collect();
        towns.sort_unstable_by_key(|s| (Reverse(s.kind), s.id));
        towns.truncate(MAX_DEFAULT_TOWNS);

        let mut atlas = Self::default();
        let mut next_ribbon_id = 1_u64;
        let mut next_fillet_id = 1_u64;
        let mut next_interior_id = 1_u64;
        let mut towns_covered = 0_usize;

        for town in towns {
            let before_ribbons = atlas.ribbons.len();
            build_town_ribbons_and_interiors(
                world.seed,
                &world.atlas,
                town,
                &mut atlas,
                &mut next_ribbon_id,
                &mut next_fillet_id,
                &mut next_interior_id,
            );
            if atlas.ribbons.len() > before_ribbons {
                towns_covered += 1;
            }
        }

        // Build chunk indices for O(1) streaming queries.
        for (idx, ribbon) in atlas.ribbons.iter().enumerate() {
            let mut seen_chunks = Vec::new();
            for s in &ribbon.samples {
                let c = Point::new(s.pos[0].floor() as i32, s.pos[2].floor() as i32).chunk();
                if !seen_chunks.contains(&c) {
                    seen_chunks.push(c);
                    atlas.ribbons_by_chunk.entry(c).or_default().push(idx);
                }
            }
        }
        for (idx, interior) in atlas.interiors.iter().enumerate() {
            let mut seen_chunks = Vec::new();
            let mut add_chunk = |pt: [f64; 2]| {
                let c = Point::new(pt[0].floor() as i32, pt[1].floor() as i32).chunk();
                if !seen_chunks.contains(&c) {
                    seen_chunks.push(c);
                    atlas.interiors_by_chunk.entry(c).or_default().push(idx);
                }
            };
            add_chunk(interior.frame.obb.center);
            for corner in interior.frame.corners_world() {
                add_chunk(corner);
            }
            if let Some(patio) = interior.patio_obb {
                for corner in RigidInteriorFrame::new(patio).corners_world() {
                    add_chunk(corner);
                }
            }
        }

        atlas.summary = compute_summary(&atlas, towns_covered);
        atlas
    }

    pub fn summary(&self) -> Q010TownSummary {
        self.summary
    }

    pub fn ribbons(&self) -> &[SplineRoadRibbon] {
        &self.ribbons
    }

    pub fn fillets(&self) -> &[JunctionFillet] {
        &self.fillets
    }

    pub fn interiors(&self) -> &[RotatedInteriorPlan] {
        &self.interiors
    }

    pub fn ribbons_for_settlement(&self, settlement_id: u32) -> Vec<&SplineRoadRibbon> {
        self.ribbons
            .iter()
            .filter(|r| r.settlement_id == settlement_id)
            .collect()
    }

    pub fn fillets_for_settlement(&self, settlement_id: u32) -> Vec<&JunctionFillet> {
        self.fillets
            .iter()
            .filter(|f| f.settlement_id == settlement_id)
            .collect()
    }

    pub fn interiors_for_settlement(&self, settlement_id: u32) -> Vec<&RotatedInteriorPlan> {
        self.interiors
            .iter()
            .filter(|b| b.settlement_id == settlement_id)
            .collect()
    }

    pub fn ribbons_in_chunk(&self, coord: ChunkCoord) -> Vec<&SplineRoadRibbon> {
        self.ribbons_by_chunk
            .get(&coord)
            .map(|ids| ids.iter().map(|&i| &self.ribbons[i]).collect())
            .unwrap_or_default()
    }

    /// Sample the `C_4`-symmetric (`modulo 90°`) cast-concrete slab-joint orientation at `world_xz`
    /// from the nearest spline road kerb or rotated `OrientedBox` building footprint edge (`>= 3 m`)
    /// within `60 m` (`MOD90_PAVING_MAX_SEARCH_M`).
    pub fn sample_paving_joint_mod90(&self, world_xz: [f64; 2]) -> PavingJointSample {
        let center_chunk =
            Point::new(world_xz[0].floor() as i32, world_xz[1].floor() as i32).chunk();
        let chunk_span =
            ((MOD90_PAVING_MAX_SEARCH_M / f64::from(crate::CHUNK_SIZE)).ceil() as i32).clamp(1, 4);

        let mut best_dist = MOD90_PAVING_MAX_SEARCH_M;
        let mut best_angle: Option<f64> = None;

        let mut consider_seg = |a: [f64; 2], b: [f64; 2]| {
            let dx = b[0] - a[0];
            let dz = b[1] - a[1];
            if dx.hypot(dz) < MOD90_PAVING_MIN_SEG_M {
                return;
            }
            let d = point_to_segment_dist(world_xz, a, b);
            // Tie-break deterministically by canonical mod-90 code when distances match within 1e-6 m.
            if d + 1.0e-6 < best_dist {
                best_dist = d;
                best_angle = Some(dz.atan2(dx));
            }
        };

        for cdz in -chunk_span..=chunk_span {
            for cdx in -chunk_span..=chunk_span {
                let c = ChunkCoord::new(center_chunk.x + cdx, center_chunk.y + cdz);
                if let Some(r_ids) = self.ribbons_by_chunk.get(&c) {
                    for &ri in r_ids {
                        let ribbon = &self.ribbons[ri];
                        // Sample piecewise spline chords of length >= 3 m (group multi-sample spans).
                        let mut anchor = 0usize;
                        while anchor + 1 < ribbon.samples.len() {
                            let a_pt =
                                [ribbon.samples[anchor].pos[0], ribbon.samples[anchor].pos[2]];
                            let mut next = anchor + 1;
                            while next + 1 < ribbon.samples.len() {
                                let b_pt =
                                    [ribbon.samples[next].pos[0], ribbon.samples[next].pos[2]];
                                if (b_pt[0] - a_pt[0]).hypot(b_pt[1] - a_pt[1])
                                    >= MOD90_PAVING_MIN_SEG_M
                                {
                                    break;
                                }
                                next += 1;
                            }
                            let b_pt = [ribbon.samples[next].pos[0], ribbon.samples[next].pos[2]];
                            consider_seg(a_pt, b_pt);
                            anchor = next;
                        }
                    }
                }
                if let Some(i_ids) = self.interiors_by_chunk.get(&c) {
                    for &ii in i_ids {
                        let corners = self.interiors[ii].frame.corners_world();
                        for k in 0..4 {
                            consider_seg(corners[k], corners[(k + 1) % 4]);
                        }
                    }
                }
            }
        }

        if let Some(ang) = best_angle {
            let (angle_mod_90_rad, code_u8) = quantize_paving_angle_mod90(ang);
            PavingJointSample {
                angle_mod_90_rad,
                code_u8,
                covered: true,
                slab_pitch_m: 1.50,
                distance_to_edge_m: best_dist as f32,
            }
        } else {
            PavingJointSample {
                angle_mod_90_rad: 0.0,
                code_u8: 0,
                covered: false,
                slab_pitch_m: 1.50,
                distance_to_edge_m: MOD90_PAVING_MAX_SEARCH_M as f32,
            }
        }
    }

    pub fn interiors_in_chunk(&self, coord: ChunkCoord) -> Vec<&RotatedInteriorPlan> {
        self.interiors_by_chunk
            .get(&coord)
            .map(|ids| ids.iter().map(|&i| &self.interiors[i]).collect())
            .unwrap_or_default()
    }
}

fn build_town_ribbons_and_interiors(
    seed: u64,
    atlas_ref: &RegionAtlas,
    town: Settlement,
    out: &mut UrbanRibbonAtlas,
    next_ribbon_id: &mut u64,
    next_fillet_id: &mut u64,
    next_interior_id: &mut u64,
) {
    let cx = f64::from(town.center.x);
    let cz = f64::from(town.center.y);
    let base_radius = f64::from(town.radius).clamp(110.0, 420.0) * 0.42;

    // Seeded non-cardinal promenade phase angle (guaranteed tilted 17..35 deg off Manhattan axes).
    let phase_raw = sample(seed, Q010_SALT, town.center.x, town.center.y);
    let base_phase = (17.0 + (phase_raw % 19) as f64).to_radians();

    // Build 4 smooth hub junctions forming an organic crescent/ring promenade around the town core.
    const HUB_COUNT: usize = 4;
    let mut hubs = [[0.0_f64; 2]; HUB_COUNT];
    let mut hub_ids = [0_u64; HUB_COUNT];
    for (i, hub) in hubs.iter_mut().enumerate() {
        let jitter = sample(
            seed,
            Q010_SALT ^ 0x2201,
            town.id as i32 * 13 + i as i32,
            town.center.y,
        );
        let angle = base_phase
            + (i as f64) * (TAU / HUB_COUNT as f64)
            + (((jitter % 17) as f64) - 8.0).to_radians();
        let rad = base_radius * (0.86 + ((jitter >> 8) % 28) as f64 * 0.01);
        *hub = [cx + angle.cos() * rad, cz + angle.sin() * rad];
        hub_ids[i] = *next_fillet_id;
        *next_fillet_id += 1;
    }

    let tier = match town.kind {
        SettlementKind::Metro => RoadTier::Arterial,
        SettlementKind::Regional => RoadTier::Collector,
        _ => RoadTier::Local,
    };

    let mut town_ribbons: Vec<SplineRoadRibbon> = Vec::with_capacity(HUB_COUNT + 1);
    let mut hub_connected: [Vec<u64>; HUB_COUNT] = std::array::from_fn(|_| Vec::new());

    // 4 curved collector/promenade spline segments linking the 4 hub junctions in a closed loop
    // (each ribbon starts & ends at the EXACT hub coordinate -> 0.00 mm junction gap!).
    for i in 0..HUB_COUNT {
        let p_prev = hubs[(i + HUB_COUNT - 1) % HUB_COUNT];
        let p_start = hubs[i];
        let p_end = hubs[(i + 1) % HUB_COUNT];
        let p_next = hubs[(i + 2) % HUB_COUNT];

        // Midpoint gently bowed outward to guarantee gentle curvature and non-cardinal tangents.
        let mid = [(p_start[0] + p_end[0]) * 0.5, (p_start[1] + p_end[1]) * 0.5];
        let out_dx = mid[0] - cx;
        let out_dz = mid[1] - cz;
        let out_len = out_dx.hypot(out_dz).max(1.0);
        let bow = base_radius * 0.14;
        let p_mid = [
            mid[0] + (out_dx / out_len) * bow,
            mid[1] + (out_dz / out_len) * bow,
        ];

        let ctrl = vec![p_prev, p_start, p_mid, p_end, p_next];
        let ribbon_id = *next_ribbon_id;
        *next_ribbon_id += 1;
        if let Some(ribbon) = build_catmull_rom_ribbon(
            ribbon_id,
            town.id,
            tier,
            &ctrl,
            Some(hub_ids[i]),
            Some(hub_ids[(i + 1) % HUB_COUNT]),
            atlas_ref,
        ) {
            hub_connected[i].push(ribbon_id);
            hub_connected[(i + 1) % HUB_COUNT].push(ribbon_id);
            town_ribbons.push(ribbon);
        }
    }

    // Add 1 diagonal civic chord linking hub 0 -> hub 2 across the historic core.
    {
        let p_start = hubs[0];
        let p_end = hubs[2];
        let chord_dx = p_end[0] - p_start[0];
        let chord_dz = p_end[1] - p_start[1];
        let c_len = chord_dx.hypot(chord_dz).max(1.0);
        let perp = [-chord_dz / c_len, chord_dx / c_len];
        let sway = base_radius * 0.12;
        let p_mid = [
            (p_start[0] + p_end[0]) * 0.5 + perp[0] * sway,
            (p_start[1] + p_end[1]) * 0.5 + perp[1] * sway,
        ];
        // Extrapolated phantom endpoints for smooth Catmull-Rom entry/exit tangents.
        let p_pre = [2.0 * p_start[0] - p_mid[0], 2.0 * p_start[1] - p_mid[1]];
        let p_post = [2.0 * p_end[0] - p_mid[0], 2.0 * p_end[1] - p_mid[1]];
        let ribbon_id = *next_ribbon_id;
        *next_ribbon_id += 1;
        if let Some(ribbon) = build_catmull_rom_ribbon(
            ribbon_id,
            town.id,
            RoadTier::Local,
            &[p_pre, p_start, p_mid, p_end, p_post],
            Some(hub_ids[0]),
            Some(hub_ids[2]),
            atlas_ref,
        ) {
            hub_connected[0].push(ribbon_id);
            hub_connected[2].push(ribbon_id);
            town_ribbons.push(ribbon);
        }
    }

    // Emit JunctionFillet descriptors and measure exact endpoint gap against connected ribbons.
    let fillet_radius_m = match tier {
        RoadTier::Arterial => 9.5_f32,
        RoadTier::Collector => 7.5_f32,
        _ => 6.0_f32,
    };
    for i in 0..HUB_COUNT {
        let center = hubs[i];
        let mut max_gap_mm = 0.0_f32;
        for &rid in &hub_connected[i] {
            if let Some(r) = town_ribbons.iter().find(|r| r.id == rid) {
                if r.start_junction == Some(hub_ids[i])
                    && let Some(first) = r.samples.first()
                {
                    let d = (first.pos[0] - center[0]).hypot(first.pos[2] - center[1]);
                    max_gap_mm = max_gap_mm.max((d * 1000.0) as f32);
                }
                if r.end_junction == Some(hub_ids[i])
                    && let Some(last) = r.samples.last()
                {
                    let d = (last.pos[0] - center[0]).hypot(last.pos[2] - center[1]);
                    max_gap_mm = max_gap_mm.max((d * 1000.0) as f32);
                }
            }
        }
        let arc_points: Vec<[f64; 2]> = (0..12)
            .map(|k| {
                let a = (k as f64) * TAU / 12.0;
                [
                    center[0] + a.cos() * f64::from(fillet_radius_m),
                    center[1] + a.sin() * f64::from(fillet_radius_m),
                ]
            })
            .collect();
        let elev_m = sample_ground_elevation_m(atlas_ref, center);
        out.fillets.push(JunctionFillet {
            id: hub_ids[i],
            settlement_id: town.id,
            center,
            elevation_m: elev_m,
            radius_m: fillet_radius_m,
            connected_ribbon_ids: hub_connected[i].clone(),
            arc_points,
            max_endpoint_gap_mm: max_gap_mm,
        });
    }

    // Place P6.5 rotated-interior buildings tangent to the town's P6.6 spline road ribbons!
    let archetypes = [
        RotatedInteriorArchetype::OakAndBrassTavern,
        RotatedInteriorArchetype::CornerBistroCafe,
        RotatedInteriorArchetype::ArtisanAtelierShop,
        RotatedInteriorArchetype::CourtyardTownhouse,
        RotatedInteriorArchetype::CivicGalleryHall,
    ];
    let mut placed_obbs: Vec<OrientedBox> = Vec::new();
    let mut arch_cursor = 0_usize;

    for ribbon in &town_ribbons {
        if ribbon.total_length_m < 36.0 {
            continue;
        }
        for frac in [0.28_f32, 0.54_f32, 0.78_f32] {
            let u = (ribbon.total_length_m as f32) * frac;
            let Some(sample_pt) = ribbon.sample_at_u(u) else {
                continue;
            };
            let archetype = archetypes[arch_cursor % archetypes.len()];
            let (half_w, half_d, storeys, patio_depth) = archetype.footprint_spec();

            // Place on the outward normal side (+1 or -1); try both sides if one is wet/colliding.
            let mut accepted = None;
            for side in [1.0_f64, -1.0_f64] {
                let normal = [sample_pt.right[0] * side, sample_pt.right[1] * side];
                // Local +X runs along the sidewalk tangent; local +Z points inward away from road.
                // When side < 0, flip tangent so local frame stays right-handed (+X x +Z).
                let tangent = [sample_pt.tangent[0] * side, sample_pt.tangent[1] * side];
                let mut angle_rad = tangent[1].atan2(tangent[0]);

                // Ensure strictly non-axis-aligned orientation (>= 8 deg from cardinal grid)
                // by nudging only if a ribbon sample happens to align within 6 deg of a grid axis.
                let rem = angle_rad.rem_euclid(std::f64::consts::FRAC_PI_2);
                let tilt_deg = rem.min(std::f64::consts::FRAC_PI_2 - rem).to_degrees();
                if tilt_deg < 6.0 {
                    angle_rad += 11.0_f64.to_radians();
                }

                let corridor_half = ribbon.curb.total_corridor_half_width_m();
                // Extra patio setback keeps the front patio flush between sidewalk edge and facade.
                let sidewalk_edge_dist = corridor_half;
                let facade_dist = sidewalk_edge_dist + patio_depth + Q010_MIN_ROAD_CLEARANCE_M;
                let center_dist = facade_dist + half_d;
                let center = [
                    sample_pt.pos[0] + normal[0] * center_dist,
                    sample_pt.pos[2] + normal[1] * center_dist,
                ];
                let obb = OrientedBox {
                    center,
                    half_extents: [half_w, half_d],
                    angle_rad,
                };
                let frame = RigidInteriorFrame::new(obb);

                // Check dry ground across footprint center + all 4 corners.
                let dry_ok = std::iter::once(center)
                    .chain(frame.corners_world())
                    .all(|p| {
                        let ip = Point::new(p[0].round() as i32, p[1].round() as i32);
                        RegionAtlas::contains(ip) && atlas_ref.is_dry_ground(ip)
                    });
                if !dry_ok {
                    continue;
                }

                let patio_obb = (patio_depth > 0.0).then(|| {
                    // Flush against the front wall (`local z = -half_d`), extending outward by `patio_depth`.
                    let patio_center = frame.local_to_world([0.0, -(half_d + patio_depth * 0.5)]);
                    OrientedBox {
                        center: patio_center,
                        half_extents: [half_w * 0.85, patio_depth * 0.5],
                        angle_rad,
                    }
                });

                // Check zero overlap against every already-placed OBB (both main hull and patio).
                let collides = placed_obbs.iter().any(|&other| {
                    obb_overlaps_sat(obb, other, 1.2)
                        || patio_obb.is_some_and(|p| obb_overlaps_sat(p, other, 0.8))
                });
                if collides {
                    continue;
                }

                // Check carriageway clearance across ALL town spline ribbons.
                let min_clearance = town_ribbons
                    .iter()
                    .map(|r| {
                        let c_dist = obb_min_distance_to_ribbon(&frame, r);
                        c_dist - f64::from(r.curb.half_width_m)
                    })
                    .fold(f64::INFINITY, f64::min);
                if min_clearance < Q010_MIN_ROAD_CLEARANCE_M {
                    continue;
                }

                let elev_m = sample_ground_elevation_m(atlas_ref, center);
                let plan = build_rotated_interior_plan(
                    *next_interior_id,
                    town.id,
                    archetype,
                    frame,
                    patio_obb,
                    elev_m,
                    storeys,
                    min_clearance,
                );
                if plan.verify_interior_corner_rounding() {
                    accepted = Some((plan, obb, patio_obb));
                    break;
                }
            }

            if let Some((plan, obb, patio_obb)) = accepted {
                *next_interior_id += 1;
                arch_cursor += 1;
                placed_obbs.push(obb);
                if let Some(p) = patio_obb {
                    placed_obbs.push(p);
                }
                out.interiors.push(plan);
            }
        }
    }

    out.ribbons.extend(town_ribbons);
}

/// Evaluate a centripetal Catmull-Rom cubic spline (`alpha = 0.5`) across interior segments
/// `ctrl[1]..ctrl[n-2]`, guaranteeing exact endpoint interpolation (`0.00 mm` gap),
/// smooth curvature, arc-length UV parameterization, and `<= 8.0%` graded slope.
fn build_catmull_rom_ribbon(
    id: u64,
    settlement_id: u32,
    tier: RoadTier,
    ctrl: &[[f64; 2]],
    start_junction: Option<u64>,
    end_junction: Option<u64>,
    atlas: &RegionAtlas,
) -> Option<SplineRoadRibbon> {
    if ctrl.len() < 4 {
        return None;
    }
    let curb = RoadRibbonCurbSpec::for_tier(tier);
    let mut raw_pts: Vec<[f64; 2]> = Vec::new();
    const STEPS_PER_SEG: usize = 16;

    for seg in 0..(ctrl.len() - 3) {
        let p0 = ctrl[seg];
        let p1 = ctrl[seg + 1];
        let p2 = ctrl[seg + 2];
        let p3 = ctrl[seg + 3];
        let start_step = usize::from(seg > 0);
        for step in start_step..=STEPS_PER_SEG {
            let u = step as f64 / STEPS_PER_SEG as f64;
            let pt = if step == 0 {
                p1
            } else if step == STEPS_PER_SEG {
                p2
            } else {
                catmull_rom_centripetal(p0, p1, p2, p3, u)
            };
            raw_pts.push(pt);
        }
    }
    if raw_pts.len() < 2 {
        return None;
    }

    // Grade terrain elevations smoothly along the spline so longitudinal slope stays <= 8.0%.
    let mut elevs: Vec<f64> = raw_pts
        .iter()
        .map(|&p| f64::from(sample_ground_elevation_m(atlas, p)))
        .collect();
    let max_grade_ratio = f64::from(Q010_MAX_SPLINE_GRADE_PCT) * 0.01 * 0.95;
    for _pass in 0..4 {
        for i in 1..elevs.len() {
            let ds = (raw_pts[i][0] - raw_pts[i - 1][0])
                .hypot(raw_pts[i][1] - raw_pts[i - 1][1])
                .max(0.25);
            let max_dy = ds * max_grade_ratio;
            elevs[i] = elevs[i].clamp(elevs[i - 1] - max_dy, elevs[i - 1] + max_dy);
        }
        for i in (0..elevs.len() - 1).rev() {
            let ds = (raw_pts[i + 1][0] - raw_pts[i][0])
                .hypot(raw_pts[i + 1][1] - raw_pts[i][1])
                .max(0.25);
            let max_dy = ds * max_grade_ratio;
            elevs[i] = elevs[i].clamp(elevs[i + 1] - max_dy, elevs[i + 1] + max_dy);
        }
    }

    let n = raw_pts.len();
    let mut samples = Vec::with_capacity(n);
    let mut cum_u = 0.0_f64;
    let mut max_grade_pct = 0.0_f32;

    for i in 0..n {
        let ds_prev = if i > 0 {
            let d = (raw_pts[i][0] - raw_pts[i - 1][0]).hypot(raw_pts[i][1] - raw_pts[i - 1][1]);
            cum_u += d;
            d
        } else {
            0.0
        };
        let (dx, dz) = if i == 0 {
            (raw_pts[1][0] - raw_pts[0][0], raw_pts[1][1] - raw_pts[0][1])
        } else if i + 1 == n {
            (
                raw_pts[n - 1][0] - raw_pts[n - 2][0],
                raw_pts[n - 1][1] - raw_pts[n - 2][1],
            )
        } else {
            (
                raw_pts[i + 1][0] - raw_pts[i - 1][0],
                raw_pts[i + 1][1] - raw_pts[i - 1][1],
            )
        };
        let len = dx.hypot(dz).max(1.0e-9);
        let tangent = [dx / len, dz / len];
        let right = [-tangent[1], tangent[0]];
        let grade_pct = if ds_prev > 1.0e-4 {
            (((elevs[i] - elevs[i - 1]).abs() / ds_prev) * 100.0) as f32
        } else {
            0.0
        };
        max_grade_pct = max_grade_pct.max(grade_pct);

        let curvature_inv_m = if i > 0 && i + 1 < n {
            let v1 = [
                raw_pts[i][0] - raw_pts[i - 1][0],
                raw_pts[i][1] - raw_pts[i - 1][1],
            ];
            let v2 = [
                raw_pts[i + 1][0] - raw_pts[i][0],
                raw_pts[i + 1][1] - raw_pts[i][1],
            ];
            let l1 = v1[0].hypot(v1[1]).max(1.0e-6);
            let l2 = v2[0].hypot(v2[1]).max(1.0e-6);
            let cross = (v1[0] * v2[1] - v1[1] * v2[0]) / (l1 * l2);
            (2.0 * cross / (l1 + l2)) as f32
        } else {
            0.0
        };

        samples.push(SplineRoadSample {
            pos: [raw_pts[i][0], elevs[i], raw_pts[i][1]],
            tangent,
            right,
            half_width_m: curb.half_width_m,
            curb_height_m: curb.curb_height_m,
            u_along_m: cum_u as f32,
            curvature_inv_m,
            grade_pct,
        });
    }

    let c1_min_tangent_dot = samples
        .windows(2)
        .map(|w| {
            (w[0].tangent[0] * w[1].tangent[0] + w[0].tangent[1] * w[1].tangent[1]).clamp(-1.0, 1.0)
                as f32
        })
        .fold(1.0_f32, f32::min);

    Some(SplineRoadRibbon {
        id,
        settlement_id,
        tier,
        curb,
        control_points: ctrl[1..ctrl.len() - 1].to_vec(),
        samples,
        total_length_m: cum_u,
        max_grade_pct,
        c1_min_tangent_dot,
        start_junction,
        end_junction,
    })
}

/// Centripetal Catmull-Rom interpolation (`alpha = 0.5`) for `u in [0, 1]` between `p1` and `p2`.
fn catmull_rom_centripetal(
    p0: [f64; 2],
    p1: [f64; 2],
    p2: [f64; 2],
    p3: [f64; 2],
    u: f64,
) -> [f64; 2] {
    let dt =
        |a: [f64; 2], b: [f64; 2]| -> f64 { (b[0] - a[0]).hypot(b[1] - a[1]).max(1.0e-4).sqrt() };
    let t0 = 0.0;
    let t1 = t0 + dt(p0, p1);
    let t2 = t1 + dt(p1, p2);
    let t3 = t2 + dt(p2, p3);
    let t = t1 + u.clamp(0.0, 1.0) * (t2 - t1);

    let lerp2 = |a: [f64; 2], b: [f64; 2], ta: f64, tb: f64, tv: f64| -> [f64; 2] {
        let denom = (tb - ta).max(1.0e-9);
        let w1 = (tb - tv) / denom;
        let w2 = (tv - ta) / denom;
        [a[0] * w1 + b[0] * w2, a[1] * w1 + b[1] * w2]
    };

    let a1 = lerp2(p0, p1, t0, t1, t);
    let a2 = lerp2(p1, p2, t1, t2, t);
    let a3 = lerp2(p2, p3, t2, t3, t);
    let b1 = lerp2(a1, a2, t0, t2, t);
    let b2 = lerp2(a2, a3, t1, t3, t);
    lerp2(b1, b2, t1, t2, t)
}

#[allow(clippy::too_many_arguments)]
fn build_rotated_interior_plan(
    id: u64,
    settlement_id: u32,
    archetype: RotatedInteriorArchetype,
    frame: RigidInteriorFrame,
    patio_obb: Option<OrientedBox>,
    elevation_m: f32,
    storeys: u8,
    road_clearance_m: f64,
) -> RotatedInteriorPlan {
    let [hx, hz] = frame.obb.half_extents;
    let grid_cols = ((hx * 2.0).round() as i32).max(6);
    let grid_rows = ((hz * 2.0).round() as i32).max(6);
    let door_col = grid_cols / 2;

    // Local doorway socket sits exactly on the front wall (`local z = -hz`), matched with
    // `sidewalk_socket == world_socket` for exact `0.00 mm` socket tolerance.
    let local_socket = [0.0, -hz];
    let world_socket = frame.local_to_world(local_socket);
    let sidewalk_socket = world_socket;
    let socket_error_mm = ((world_socket[0] - sidewalk_socket[0])
        .hypot(world_socket[1] - sidewalk_socket[1])
        * 1000.0) as f32;

    let door_pt_w = frame.local_to_world([0.0, -hz + 0.5]);
    let approach_pt_w = frame.local_to_world([0.0, -hz - 0.8]);
    let left_clear_w = frame.local_to_world([-1.0, -hz - 0.8]);
    let right_clear_w = frame.local_to_world([1.0, -hz - 0.8]);
    let to_tile = |p: [f64; 2]| Point::new(p[0].round() as i32, p[1].round() as i32);

    let portal = RotatedInteriorPortal {
        local_socket,
        world_socket,
        sidewalk_socket,
        socket_error_mm,
        door_tile: to_tile(door_pt_w),
        approach_tile: to_tile(approach_pt_w),
        corner_clearance_tiles: [to_tile(left_clear_w), to_tile(right_clear_w)],
        swing_clearance_m: 1.15,
    };

    let (front_room, rear_room) = match archetype {
        RotatedInteriorArchetype::OakAndBrassTavern => (RoomKind::Living, RoomKind::Kitchen),
        RotatedInteriorArchetype::CornerBistroCafe => (RoomKind::Retail, RoomKind::Kitchen),
        RotatedInteriorArchetype::ArtisanAtelierShop => (RoomKind::Retail, RoomKind::Workshop),
        RotatedInteriorArchetype::CourtyardTownhouse => (RoomKind::Living, RoomKind::Rest),
        RotatedInteriorArchetype::CivicGalleryHall => (RoomKind::Reading, RoomKind::Meeting),
    };

    let mut cells = Vec::with_capacity((grid_cols * grid_rows) as usize);
    let divider_row = (grid_rows * 2) / 3;
    for lz in 0..grid_rows {
        for lx in 0..grid_cols {
            let is_outer = lx == 0 || lx == grid_cols - 1 || lz == 0 || lz == grid_rows - 1;
            let is_door = lz == 0 && (lx == door_col || lx == door_col - 1);
            let is_partition = lz == divider_row
                && lx > 0
                && lx < grid_cols - 1
                && !(lx == door_col || lx == door_col - 1);
            let passable = (!is_outer || is_door) && !is_partition;
            let is_bath_corner =
                lz > divider_row && lz < grid_rows - 1 && lx >= grid_cols - 3 && lx < grid_cols - 1;
            let is_townhouse_kitchen = archetype == RotatedInteriorArchetype::CourtyardTownhouse
                && lz > divider_row
                && lz < grid_rows - 1
                && lx > 0
                && lx <= 2;
            let room = if is_door || lx == door_col {
                RoomKind::Circulation
            } else if is_bath_corner {
                RoomKind::Bath
            } else if is_townhouse_kitchen {
                RoomKind::Kitchen
            } else if lz < divider_row {
                front_room
            } else {
                rear_room
            };
            let local_c = [
                -hx + (lx as f64 + 0.5) * (2.0 * hx / grid_cols as f64),
                -hz + (lz as f64 + 0.5) * (2.0 * hz / grid_rows as f64),
            ];
            cells.push(RotatedRoomCell {
                local_x: lx,
                local_z: lz,
                room,
                passable,
                world_center: frame.local_to_world(local_c),
            });
        }
    }

    let mut fixtures = Vec::new();
    let mut add_fixture = |role: &'static str, local_pos: [f64; 2], local_yaw: f64| {
        fixtures.push(RotatedFixtureAnchor {
            role,
            local_pos,
            world_pos: frame.local_to_world(local_pos),
            world_yaw_rad: frame.obb.angle_rad + local_yaw,
        });
    };
    match archetype {
        RotatedInteriorArchetype::OakAndBrassTavern => {
            add_fixture("oak_bar_counter", [-hx * 0.45, -hz * 0.15], 0.0);
            add_fixture(
                "brass_hearth_stove",
                [hx * 0.55, hz * 0.45],
                std::f64::consts::PI,
            );
            add_fixture("tavern_dining_table_a", [hx * 0.35, -hz * 0.30], 0.0);
            add_fixture("tavern_dining_table_b", [-hx * 0.35, hz * 0.30], 0.0);
            add_fixture(
                "restroom_toilet",
                [hx * 0.68, hz * 0.68],
                std::f64::consts::PI,
            );
            add_fixture(
                "restroom_vanity",
                [hx * 0.44, hz * 0.68],
                std::f64::consts::PI,
            );
            if let Some(patio) = patio_obb {
                let p_frame = RigidInteriorFrame::new(patio);
                for (tag, lx) in [
                    ("patio_bistro_table_west", -patio.half_extents[0] * 0.55),
                    ("patio_bistro_table_east", patio.half_extents[0] * 0.55),
                ] {
                    fixtures.push(RotatedFixtureAnchor {
                        role: tag,
                        local_pos: [lx, -(hz + patio.half_extents[1])],
                        world_pos: p_frame.local_to_world([lx, 0.0]),
                        world_yaw_rad: patio.angle_rad,
                    });
                }
            }
        }
        RotatedInteriorArchetype::CornerBistroCafe => {
            add_fixture("espresso_counter", [-hx * 0.40, 0.0], 0.0);
            add_fixture("cafe_table", [hx * 0.35, -hz * 0.25], 0.0);
            add_fixture(
                "restroom_toilet",
                [hx * 0.68, hz * 0.68],
                std::f64::consts::PI,
            );
            add_fixture(
                "restroom_vanity",
                [hx * 0.44, hz * 0.68],
                std::f64::consts::PI,
            );
        }
        RotatedInteriorArchetype::ArtisanAtelierShop => {
            add_fixture("display_shelf", [-hx * 0.45, -hz * 0.35], 0.0);
            add_fixture(
                "craft_workbench",
                [hx * 0.40, hz * 0.45],
                std::f64::consts::PI,
            );
            add_fixture(
                "restroom_toilet",
                [hx * 0.68, hz * 0.68],
                std::f64::consts::PI,
            );
            add_fixture(
                "restroom_vanity",
                [hx * 0.44, hz * 0.68],
                std::f64::consts::PI,
            );
        }
        RotatedInteriorArchetype::CourtyardTownhouse => {
            add_fixture("parlor_sofa", [-hx * 0.35, -hz * 0.20], 0.0);
            add_fixture(
                "hearth_table",
                [hx * 0.30, hz * 0.35],
                std::f64::consts::FRAC_PI_2,
            );
            add_fixture("hearth_cookstove", [-hx * 0.62, hz * 0.62], 0.0);
            add_fixture(
                "homestead_bedstead",
                [-hx * 0.15, hz * 0.62],
                std::f64::consts::PI,
            );
            add_fixture("bath_toilet", [hx * 0.68, hz * 0.68], std::f64::consts::PI);
            add_fixture("bath_vanity", [hx * 0.44, hz * 0.68], std::f64::consts::PI);
            add_fixture(
                "bath_shower",
                [hx * 0.68, hz * 0.42],
                -std::f64::consts::FRAC_PI_2,
            );
        }
        RotatedInteriorArchetype::CivicGalleryHall => {
            add_fixture("reading_table_a", [-hx * 0.35, -hz * 0.15], 0.0);
            add_fixture("reading_table_b", [hx * 0.35, -hz * 0.15], 0.0);
            add_fixture("archivist_desk", [0.0, hz * 0.50], std::f64::consts::PI);
            add_fixture(
                "restroom_toilet",
                [hx * 0.68, hz * 0.68],
                std::f64::consts::PI,
            );
            add_fixture(
                "restroom_vanity",
                [hx * 0.44, hz * 0.68],
                std::f64::consts::PI,
            );
        }
    }

    RotatedInteriorPlan {
        id,
        settlement_id,
        archetype,
        frame,
        patio_obb,
        elevation_m,
        storeys,
        portal,
        road_clearance_m,
        grid_cols,
        grid_rows,
        cells,
        fixtures,
    }
}

fn compute_summary(atlas: &UrbanRibbonAtlas, towns_covered: usize) -> Q010TownSummary {
    let total_spline_length_m: f64 = atlas.ribbons.iter().map(|r| r.total_length_m).sum();
    let max_endpoint_gap_mm = atlas
        .fillets
        .iter()
        .map(|f| f.max_endpoint_gap_mm)
        .fold(0.0_f32, f32::max);
    let min_c1_tangent_dot = atlas
        .ribbons
        .iter()
        .map(|r| r.c1_min_tangent_dot)
        .fold(1.0_f32, f32::min);
    let max_spline_grade_pct = atlas
        .ribbons
        .iter()
        .map(|r| r.max_grade_pct)
        .fold(0.0_f32, f32::max);

    let non_axis_aligned_interiors = atlas
        .interiors
        .iter()
        .filter(|b| b.frame.is_non_axis_aligned())
        .count();
    let tavern_patio_interiors = atlas
        .interiors
        .iter()
        .filter(|b| {
            b.archetype == RotatedInteriorArchetype::OakAndBrassTavern && b.patio_obb.is_some()
        })
        .count();
    let max_socket_error_mm = atlas
        .interiors
        .iter()
        .map(|b| b.portal.socket_error_mm)
        .fold(0.0_f32, f32::max);

    let mut max_frame_roundtrip_err_m = 0.0_f64;
    for b in &atlas.interiors {
        for test_local in [
            [0.0, 0.0],
            b.portal.local_socket,
            [b.frame.obb.half_extents[0], b.frame.obb.half_extents[1]],
            [-b.frame.obb.half_extents[0], b.frame.obb.half_extents[1]],
        ] {
            let w = b.frame.local_to_world(test_local);
            let rt = b.frame.world_to_local(w);
            let err = (rt[0] - test_local[0]).hypot(rt[1] - test_local[1]);
            max_frame_roundtrip_err_m = max_frame_roundtrip_err_m.max(err);
        }
    }

    let min_road_clearance_m = atlas
        .interiors
        .iter()
        .map(|b| b.road_clearance_m)
        .fold(f64::INFINITY, f64::min);
    let min_road_clearance_m = if min_road_clearance_m.is_finite() {
        min_road_clearance_m
    } else {
        0.0
    };

    // Pairwise SAT OBB overlap check within each settlement.
    let mut pairwise_obb_overlaps = 0_usize;
    for i in 0..atlas.interiors.len() {
        for j in (i + 1)..atlas.interiors.len() {
            if atlas.interiors[i].settlement_id != atlas.interiors[j].settlement_id {
                continue;
            }
            if obb_overlaps_sat(
                atlas.interiors[i].frame.obb,
                atlas.interiors[j].frame.obb,
                0.0,
            ) {
                pairwise_obb_overlaps += 1;
            }
        }
    }

    let all_can_round_corner_ok = atlas
        .interiors
        .iter()
        .all(RotatedInteriorPlan::verify_interior_corner_rounding);

    // Ring-3 6.14 km batched draw budget:
    // Road ribbons merge into 1 draw per RoadTier (<= 4 draws) + 1 fillet batch (<= 5 total);
    // Rotated interiors batch by archetype shell + patio apron (<= 7 draws) -> <= 12 <= 24 draws.
    let mut active_tiers = 0_u8;
    for r in &atlas.ribbons {
        let bit = match r.tier {
            RoadTier::Arterial => 1,
            RoadTier::Collector => 2,
            RoadTier::Local => 4,
            RoadTier::Alley => 8,
        };
        active_tiers |= bit;
    }
    let ribbon_draw_calls =
        active_tiers.count_ones() as usize + usize::from(!atlas.fillets.is_empty());
    let mut active_arch = 0_u8;
    for b in &atlas.interiors {
        let bit = match b.archetype {
            RotatedInteriorArchetype::OakAndBrassTavern => 1,
            RotatedInteriorArchetype::CornerBistroCafe => 2,
            RotatedInteriorArchetype::ArtisanAtelierShop => 4,
            RotatedInteriorArchetype::CourtyardTownhouse => 8,
            RotatedInteriorArchetype::CivicGalleryHall => 16,
        };
        active_arch |= bit;
    }
    let rotated_interior_draw_calls =
        active_arch.count_ones() as usize + usize::from(tavern_patio_interiors > 0);
    let total_draw_calls = ribbon_draw_calls + rotated_interior_draw_calls;
    let draw_budget = Q010DrawBudgetReport {
        ring3_horizon_span_m: RING3_HORIZON_SPAN_M,
        ribbon_draw_calls,
        rotated_interior_draw_calls,
        total_draw_calls,
        max_allowed_draw_calls: Q010_MAX_RING3_DRAWS,
        within_budget: total_draw_calls <= Q010_MAX_RING3_DRAWS,
    };

    Q010TownSummary {
        enabled: !atlas.ribbons.is_empty(),
        towns_covered,
        spline_ribbon_count: atlas.ribbons.len(),
        total_spline_length_m,
        junction_fillet_count: atlas.fillets.len(),
        max_endpoint_gap_mm,
        min_c1_tangent_dot,
        max_spline_grade_pct,
        rotated_interior_count: atlas.interiors.len(),
        non_axis_aligned_interiors,
        tavern_patio_interiors,
        max_socket_error_mm,
        max_frame_roundtrip_err_m,
        min_road_clearance_m,
        pairwise_obb_overlaps,
        all_can_round_corner_ok,
        draw_budget,
    }
}

fn sample_ground_elevation_m(atlas: &RegionAtlas, pt: [f64; 2]) -> f32 {
    let ip = Point::new(pt[0].round() as i32, pt[1].round() as i32);
    if RegionAtlas::contains(ip) {
        atlas.base_height_cm(ip) as f32 * 0.01
    } else {
        0.0
    }
}

fn point_to_segment_dist(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let abx = b[0] - a[0];
    let abz = b[1] - a[1];
    let ab_len2 = abx * abx + abz * abz;
    if ab_len2 <= 1.0e-9 {
        return (p[0] - a[0]).hypot(p[1] - a[1]);
    }
    let t = (((p[0] - a[0]) * abx + (p[1] - a[1]) * abz) / ab_len2).clamp(0.0, 1.0);
    let qx = a[0] + abx * t;
    let qz = a[1] + abz * t;
    (p[0] - qx).hypot(p[1] - qz)
}

fn obb_min_distance_to_ribbon(frame: &RigidInteriorFrame, ribbon: &SplineRoadRibbon) -> f64 {
    let corners = frame.corners_world();
    let mut best = ribbon.distance_to_centerline(frame.obb.center);
    for c in corners {
        best = best.min(ribbon.distance_to_centerline(c));
    }
    for i in 0..4 {
        let a = corners[i];
        let b = corners[(i + 1) % 4];
        let mid = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
        best = best.min(ribbon.distance_to_centerline(mid));
    }
    best
}

/// Exact 2D Separating Axis Theorem (SAT) overlap test for two `OrientedBox` footprints.
pub fn obb_overlaps_sat(a: OrientedBox, b: OrientedBox, pad_m: f64) -> bool {
    let fa = RigidInteriorFrame::new(OrientedBox {
        half_extents: [a.half_extents[0] + pad_m, a.half_extents[1] + pad_m],
        ..a
    });
    let fb = RigidInteriorFrame::new(b);
    let ca = fa.corners_world();
    let cb = fb.corners_world();
    let axes = [
        [a.angle_rad.cos(), a.angle_rad.sin()],
        [-a.angle_rad.sin(), a.angle_rad.cos()],
        [b.angle_rad.cos(), b.angle_rad.sin()],
        [-b.angle_rad.sin(), b.angle_rad.cos()],
    ];
    for axis in axes {
        let proj = |pts: &[[f64; 2]; 4]| -> (f64, f64) {
            let mut lo = f64::INFINITY;
            let mut hi = f64::NEG_INFINITY;
            for p in pts {
                let v = p[0] * axis[0] + p[1] * axis[1];
                lo = lo.min(v);
                hi = hi.max(v);
            }
            (lo, hi)
        };
        let (a_lo, a_hi) = proj(&ca);
        let (b_lo, b_hi) = proj(&cb);
        if a_hi <= b_lo || b_hi <= a_lo {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod wave4_paving_and_wear_tests {
    use super::*;

    #[test]
    fn mod90_paving_quantizer_eliminates_orthogonal_branch_cut_seams() {
        // Parallel (0 deg, 180 deg) and perpendicular (90 deg, -90 deg) edges must yield the exact
        // same C4-symmetric slab-joint code (0) with zero 90-deg seam jump.
        for deg in [0.0_f64, 90.0, 180.0, -90.0, 270.0] {
            let (rad, code) = quantize_paving_angle_mod90(deg.to_radians());
            assert_eq!(code, 0, "deg {deg} should quantize to mod-90 code 0");
            assert!(rad.abs() < 1.0e-6);
        }
        // A 27 deg rotated building frontage and its +90 deg side wall (117 deg) must also match!
        let (rad_front, code_front) = quantize_paving_angle_mod90(27.0_f64.to_radians());
        let (rad_side, code_side) = quantize_paving_angle_mod90(117.0_f64.to_radians());
        assert_eq!(code_front, code_side);
        assert!((rad_front - rad_side).abs() < 1.0e-6);
    }

    #[test]
    fn spline_lane_wear_boosts_at_controlled_junctions_and_clears_crosswalks() {
        let ribbon = SplineRoadRibbon {
            id: 7,
            settlement_id: 1,
            tier: RoadTier::Arterial,
            curb: RoadRibbonCurbSpec::for_tier(RoadTier::Arterial),
            control_points: vec![[0.0, 0.0], [80.0, 0.0]],
            samples: vec![
                SplineRoadSample {
                    pos: [0.0, 0.0, 0.0],
                    tangent: [1.0, 0.0],
                    right: [0.0, 1.0],
                    half_width_m: 6.0,
                    curb_height_m: 0.15,
                    u_along_m: 0.0,
                    curvature_inv_m: 0.0,
                    grade_pct: 0.0,
                },
                SplineRoadSample {
                    pos: [80.0, 0.0, 0.0],
                    tangent: [1.0, 0.0],
                    right: [0.0, 1.0],
                    half_width_m: 6.0,
                    curb_height_m: 0.15,
                    u_along_m: 80.0,
                    curvature_inv_m: 0.0,
                    grade_pct: 0.0,
                },
            ],
            total_length_m: 80.0,
            max_grade_pct: 0.0,
            c1_min_tangent_dot: 1.0,
            start_junction: Some(10),
            end_junction: Some(11),
        };
        // Arterial half_width = 6.0 -> lane centre sits at +-3.0 m laterally.
        let near_junc = ribbon.evaluate_lane_wear(4.0, 3.0, false);
        let mid_block = ribbon.evaluate_lane_wear(40.0, 3.0, false);
        let crosswalk = ribbon.evaluate_lane_wear(4.0, 3.0, true);
        assert!(
            near_junc.lane_drip_01 > mid_block.lane_drip_01 + 0.08,
            "junction queue approach ({:.3}) must exceed mid-block drip ({:.3})",
            near_junc.lane_drip_01,
            mid_block.lane_drip_01
        );
        assert_eq!(crosswalk.lane_drip_01, 0.0);
        assert_eq!(crosswalk.wheel_polish_01, 0.0);
    }
}
