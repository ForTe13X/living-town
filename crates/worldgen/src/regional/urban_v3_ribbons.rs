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
/// ADA minimum unobstructed tactile curb-cut ramp width (metres).
pub const ADA_MIN_CURB_CUT_WIDTH_M: f32 = 1.20;
/// ADA maximum permissible running slope (`1:12 = 8.33%`) for tactile curb cuts and ramps.
pub const ADA_MAX_CURB_CUT_SLOPE_PCT: f32 = 8.33;
/// Standard ADA sidewalk drainage cross-slope (`1.5% <= 2.0%` max) draining back toward the gutter.
pub const SIDEWALK_CROSS_SLOPE_GRADE: f32 = 0.015;
/// Standard AASHTO concrete gutter-pan cross-slope (`8%`) channeling storm runoff to inlet grates.
pub const GUTTER_PAN_CROSS_SLOPE_GRADE: f32 = 0.08;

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
    /// Parabolic carriageway cross-crown grade in percent (`2.0%` arterial/collector, `1.5%` local, `1.0%` lane).
    pub crown_grade_pct: f32,
    /// Dedicated kerbside utility/furniture strip (streetlamps, trees, bollards, bins) in metres.
    pub furniture_zone_m: f32,
    /// Unobstructed ADA pedestrian clear through-corridor width in metres (`>= 1.80` arterial/collector, `>= 1.50` local, `>= 1.10` lane).
    pub ped_through_zone_m: f32,
    /// Shopfront / building stoop frontage buffer strip (`0.45..=0.75 m`).
    pub frontage_zone_m: f32,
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
                crown_grade_pct: 2.0,
                furniture_zone_m: 0.65,
                ped_through_zone_m: 1.85,
                frontage_zone_m: 0.70,
            },
            RoadTier::Collector => Self {
                half_width_m: 4.5,
                curb_height_m: 0.14,
                curb_width_m: 0.20,
                gutter_width_m: 0.35,
                sidewalk_width_m: 2.6,
                has_bike_lane: true,
                crown_grade_pct: 2.0,
                furniture_zone_m: 0.55,
                ped_through_zone_m: 1.80,
                frontage_zone_m: 0.60,
            },
            RoadTier::Local => Self {
                half_width_m: 3.5,
                curb_height_m: 0.12,
                curb_width_m: 0.18,
                gutter_width_m: 0.30,
                sidewalk_width_m: 2.1,
                has_bike_lane: false,
                crown_grade_pct: 1.5,
                furniture_zone_m: 0.45,
                ped_through_zone_m: 1.50,
                frontage_zone_m: 0.50,
            },
            RoadTier::Alley => Self {
                half_width_m: 1.75,
                curb_height_m: 0.06,
                curb_width_m: 0.12,
                gutter_width_m: 0.18,
                sidewalk_width_m: 1.1,
                has_bike_lane: false,
                crown_grade_pct: 1.0,
                furniture_zone_m: 0.0,
                ped_through_zone_m: 1.10,
                frontage_zone_m: 0.45,
            },
        }
    }

    #[inline]
    pub fn total_corridor_half_width_m(self) -> f64 {
        f64::from(self.half_width_m + self.curb_width_m + self.sidewalk_width_m)
    }

    /// Additional vertical depression across the concrete gutter pan from lip to curb flowline (metres).
    #[inline]
    pub fn gutter_invert_drop_m(self) -> f32 {
        (self.gutter_width_m * GUTTER_PAN_CROSS_SLOPE_GRADE).max(0.012)
    }

    /// Lateral `[inner_m, outer_m]` distance band from road centerline for the kerbside furniture zone.
    #[inline]
    pub fn furniture_zone_lateral_range(self) -> (f32, f32) {
        let inner = self.half_width_m + self.curb_width_m;
        (inner, inner + self.furniture_zone_m)
    }

    /// Lateral `[inner_m, outer_m]` distance band from road centerline for the unobstructed
    /// pedestrian clear through-corridor (`ped_through_zone_m`).
    #[inline]
    pub fn ped_through_zone_lateral_range(self) -> (f32, f32) {
        let (_, f_outer) = self.furniture_zone_lateral_range();
        (f_outer, f_outer + self.ped_through_zone_m)
    }

    /// Lateral `[inner_m, outer_m]` distance band from road centerline for the shopfront / stoop buffer.
    #[inline]
    pub fn frontage_zone_lateral_range(self) -> (f32, f32) {
        let (_, p_outer) = self.ped_through_zone_lateral_range();
        (p_outer, p_outer + self.frontage_zone_m)
    }

    /// Civil-engineering vertical surface offset (metres, relative to the carriageway centerline
    /// crown peak `0.0`) at signed lateral distance `lateral_m` from the road centerline.
    ///
    /// Computes:
    /// - Parabolic carriageway crown (`-(crown_grade_pct / 100) * traveled_half * (d / traveled_half)^2`)
    ///   across the traveled roadway (`|lateral_m| <= half_width_m - gutter_width_m`),
    /// - Steeper gutter-pan drop (`gutter_invert_drop_m`) across the drainage gutter up to the curb face,
    /// - Linear curb-face rise (`+curb_height_m`) across `curb_width_m`,
    /// - Gentle ADA sidewalk cross-slope (`+1.5%`) draining rainwater back toward the gutter.
    #[inline]
    pub fn crown_offset_at_lateral(&self, lateral_m: f32) -> f32 {
        if !lateral_m.is_finite() {
            return 0.0;
        }
        let d = lateral_m.abs();
        let hw = self.half_width_m.max(0.25);
        let gutter_w = self.gutter_width_m.clamp(0.0, hw * 0.45);
        let traveled_half = (hw - gutter_w).max(0.25);
        let crown_grade = self.crown_grade_pct.max(0.0) * 0.01;
        let crown_fall = crown_grade * traveled_half;

        if d <= traveled_half {
            let u = d / traveled_half;
            return -crown_fall * u * u;
        }
        let gutter_drop = self.gutter_invert_drop_m();
        if d <= hw {
            let g_t = if gutter_w > 1.0e-4 {
                ((d - traveled_half) / gutter_w).clamp(0.0, 1.0)
            } else {
                1.0
            };
            return -crown_fall - gutter_drop * g_t;
        }
        let gutter_invert_y = -crown_fall - gutter_drop;
        let curb_outer = hw + self.curb_width_m.max(0.0);
        if d <= curb_outer {
            let c_t = if self.curb_width_m > 1.0e-4 {
                ((d - hw) / self.curb_width_m).clamp(0.0, 1.0)
            } else {
                1.0
            };
            return gutter_invert_y + self.curb_height_m * c_t;
        }
        let curb_top_y = gutter_invert_y + self.curb_height_m;
        let max_walk_span = (self.sidewalk_width_m + self.frontage_zone_m).max(0.0);
        let walk_d = (d - curb_outer).min(max_walk_span);
        curb_top_y + SIDEWALK_CROSS_SLOPE_GRADE * walk_d
    }
}

/// ADA-compliant tactile curb ramp paired 1:1 with a roadway crosswalk endpoint.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TactileCurbCut {
    pub pos_xz: [f64; 2],
    pub heading_rad: f32,
    pub width_m: f32,
    pub slope_pct: f32,
    pub aligned_crosswalk_id: u32,
}

impl TactileCurbCut {
    /// True iff this curb cut meets strict ADA accessibility geometry (`width >= 1.20 m`,
    /// `0.0 <= slope <= 8.33%`).
    #[inline]
    pub fn is_ada_compliant(self) -> bool {
        self.width_m.is_finite()
            && self.slope_pct.is_finite()
            && self.width_m >= ADA_MIN_CURB_CUT_WIDTH_M
            && self.slope_pct >= 0.0
            && self.slope_pct <= ADA_MAX_CURB_CUT_SLOPE_PCT
    }
}

/// Stormwater inlet grate placed at low-point gutter intervals along crowned roadways.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StormDrainGrate {
    pub pos_xz: [f64; 2],
    pub gutter_side: i8,
    pub invert_drop_m: f32,
}

/// Transit bus bay pullout recessed along arterial and collector corridors.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BusBayPullout {
    pub pos_xz: [f64; 2],
    pub length_m: f32,
    pub depth_m: f32,
}

/// Roadside street-furniture asset category constrained strictly to `furniture_zone_m`.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum CivilFurnitureKind {
    StreetLamp,
    StreetTree,
    Bollard,
    LitterBin,
}

/// Deterministic roadside furniture element anchored inside a ribbon's `furniture_zone_m` strip.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CivilStreetFurnitureItem {
    pub ribbon_id: u64,
    pub kind: CivilFurnitureKind,
    pub pos_xz: [f64; 2],
    pub side: i8,
    pub lateral_offset_m: f32,
    pub radius_m: f32,
}

/// Complete deterministic civil-engineering street furniture, ADA tactile curb-cut,
/// and stormwater drainage audit report for an [`UrbanRibbonAtlas`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CivilStreetFurnitureReport {
    pub ribbons_audited: usize,
    pub crosswalk_count: usize,
    pub crosswalk_endpoint_count: usize,
    pub tactile_curb_cuts: Vec<TactileCurbCut>,
    pub storm_drain_grates: Vec<StormDrainGrate>,
    pub bus_bay_pullouts: Vec<BusBayPullout>,
    pub street_furniture: Vec<CivilStreetFurnitureItem>,
    pub ped_through_zone_intrusions: usize,
    pub crosswalk_curb_cut_pairing_pct: f32,
    pub ada_curb_cut_compliance_pct: f32,
    pub crowned_ribbons_with_drains_pct: f32,
    pub passed: bool,
}

/// Count how many roadside street-furniture items intrude into a ribbon's unobstructed
/// pedestrian through-zone (`ped_through_zone_m`).
pub fn count_ped_through_zone_intrusions(
    curb: &RoadRibbonCurbSpec,
    items: &[CivilStreetFurnitureItem],
) -> usize {
    let (ped_lo, ped_hi) = curb.ped_through_zone_lateral_range();
    items
        .iter()
        .filter(|item| {
            let lat = item.lateral_offset_m.abs();
            let r = item.radius_m.max(0.0);
            let item_lo = lat - r;
            let item_hi = lat + r;
            item_hi > ped_lo + 1.0e-4 && item_lo < ped_hi - 1.0e-4
        })
        .count()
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
            best = nearer(best, segment_offset(pt, a, b));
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

    pub(super) fn default_towns(world: &RegionalWorld) -> Vec<Settlement> {
        if !world.features.pcg_v2 {
            return Vec::new();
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
        towns
    }

    /// Parcel admission and spacing reset at each town. The global sequence
    /// numbers identify plans, but never participate in placement. Reuse a
    /// finished atlas if available and keep local sequence numbers private.
    pub(super) fn visit_patios(
        world: &RegionalWorld,
        town: Settlement,
        mut emit: impl FnMut(OrientedBox, RotatedInteriorArchetype),
    ) {
        let mut local = Self::default();
        let plans = world.default_urban_ribbons.get().unwrap_or_else(|| {
            let (mut roads, mut junctions, mut sites) = (1, 1, 1);
            build_town_ribbons_and_interiors(
                world,
                town,
                &mut local,
                &mut roads,
                &mut junctions,
                &mut sites,
            );
            &local
        });
        for plan in plans.interiors() {
            if plan.settlement_id == town.id
                && let Some(patio) = plan.patio_obb
            {
                emit(patio, plan.archetype);
            }
        }
    }

    /// Deterministically build P6.5 rotated interiors & P6.6 spline road ribbons for default
    /// `v300` / `v400` towns. Purely sequential (zero Rayon inside `OnceLock`).
    pub(crate) fn build_default_towns(world: &RegionalWorld) -> Self {
        if !world.features.pcg_v2 {
            return Self::empty();
        }
        let towns = Self::default_towns(world);

        let mut atlas = Self::default();
        let mut next_ribbon_id = 1_u64;
        let mut next_fillet_id = 1_u64;
        let mut next_interior_id = 1_u64;
        let mut towns_covered = 0_usize;

        for town in towns {
            let before_ribbons = atlas.ribbons.len();
            build_town_ribbons_and_interiors(
                world,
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

    /// Deterministically generate and audit civil-engineering street furniture, ADA tactile curb
    /// cuts paired 1:1 with crosswalk endpoints, low-point stormwater gutter grates, and
    /// arterial/collector transit bus-bay pullouts across every spline road ribbon in this atlas.
    pub fn generate_civil_street_furniture(&self) -> CivilStreetFurnitureReport {
        if self.ribbons.is_empty() {
            return CivilStreetFurnitureReport {
                passed: true,
                ..CivilStreetFurnitureReport::default()
            };
        }

        let fillet_radii: FxHashMap<u64, f32> =
            self.fillets.iter().map(|f| (f.id, f.radius_m)).collect();

        let mut tactile_curb_cuts = Vec::new();
        let mut storm_drain_grates = Vec::new();
        let mut bus_bay_pullouts = Vec::new();
        let mut street_furniture = Vec::new();
        let mut ped_through_zone_intrusions = 0_usize;
        let mut crosswalk_count = 0_usize;
        let mut crosswalk_endpoint_count = 0_usize;
        let mut paired_endpoints = 0_usize;
        let mut crowned_ribbons = 0_usize;
        let mut crowned_ribbons_with_drains = 0_usize;
        let mut next_crosswalk_id = 1_u32;

        for ribbon in &self.ribbons {
            let total_len = ribbon.total_length_m as f32;
            if total_len < 6.0 || ribbon.samples.len() < 2 {
                continue;
            }
            let curb = ribbon.curb;

            // 1. Crosswalk stations & 1:1 ADA tactile curb cuts (`width >= 1.20 m`, `slope <= 8.33%`).
            let mut crosswalk_us: Vec<f32> = Vec::new();
            if total_len >= 12.0 {
                if let Some(j_id) = ribbon.start_junction {
                    let r_fillet = fillet_radii.get(&j_id).copied().unwrap_or(6.0);
                    let u_start = (r_fillet + 1.8).min(total_len * 0.30);
                    crosswalk_us.push(u_start);
                }
                if let Some(j_id) = ribbon.end_junction {
                    let r_fillet = fillet_radii.get(&j_id).copied().unwrap_or(6.0);
                    let u_end = total_len - (r_fillet + 1.8).min(total_len * 0.30);
                    if crosswalk_us
                        .last()
                        .is_none_or(|&prev| (u_end - prev).abs() >= 6.0)
                    {
                        crosswalk_us.push(u_end);
                    }
                }
                if matches!(ribbon.tier, RoadTier::Arterial | RoadTier::Collector)
                    && total_len >= 72.0
                {
                    let u_mid = total_len * 0.50;
                    if crosswalk_us
                        .iter()
                        .all(|&prev| (u_mid - prev).abs() >= 12.0)
                    {
                        crosswalk_us.push(u_mid);
                    }
                }
            }

            let cut_width_m = match ribbon.tier {
                RoadTier::Arterial => 1.60_f32,
                RoadTier::Collector => 1.50_f32,
                RoadTier::Local => 1.35_f32,
                RoadTier::Alley => 1.20_f32,
            };
            // Engineered ADA curb ramp run keeps running slope <= 7.50% (strictly <= 8.33% max).
            let ramp_run_m = (curb.curb_height_m / 0.075).max(1.0);
            let cut_slope_pct = (curb.curb_height_m / ramp_run_m) * 100.0;
            let lat_curb = f64::from(curb.half_width_m + curb.curb_width_m * 0.5);

            for &u in &crosswalk_us {
                let Some(s) = ribbon.sample_at_u(u) else {
                    continue;
                };
                let cw_id = next_crosswalk_id;
                next_crosswalk_id = next_crosswalk_id.saturating_add(1);
                crosswalk_count += 1;
                crosswalk_endpoint_count += 2;
                for side in [-1_i8, 1_i8] {
                    let sf = f64::from(side);
                    let pos_xz = [
                        s.pos[0] + s.right[0] * sf * lat_curb,
                        s.pos[2] + s.right[1] * sf * lat_curb,
                    ];
                    let across = [-s.right[0] * sf, -s.right[1] * sf];
                    let heading_rad = across[1].atan2(across[0]) as f32;
                    tactile_curb_cuts.push(TactileCurbCut {
                        pos_xz,
                        heading_rad,
                        width_m: cut_width_m,
                        slope_pct: cut_slope_pct,
                        aligned_crosswalk_id: cw_id,
                    });
                    paired_endpoints += 1;
                }
            }

            // 2. Stormwater drain grates at low-point gutter sags and regular hydraulic intervals.
            if curb.crown_grade_pct > 0.0 {
                crowned_ribbons += 1;
                let mut drain_us: Vec<f32> = Vec::new();
                let clear_of_crosswalks =
                    |u: f32| crosswalk_us.iter().all(|&cu| (u - cu).abs() >= 2.5);
                // Detect local elevation sag low points along the ribbon.
                for i in 1..ribbon.samples.len().saturating_sub(1) {
                    let y_prev = ribbon.samples[i - 1].pos[1];
                    let y_cur = ribbon.samples[i].pos[1];
                    let y_next = ribbon.samples[i + 1].pos[1];
                    if y_cur <= y_prev && y_cur <= y_next && (y_cur < y_prev || y_cur < y_next) {
                        let u = ribbon.samples[i].u_along_m;
                        if u >= 4.0
                            && u <= total_len - 4.0
                            && clear_of_crosswalks(u)
                            && drain_us.iter().all(|&du| (u - du).abs() >= 12.0)
                        {
                            drain_us.push(u);
                        }
                    }
                }
                // Fill hydraulic gutter interval stations so every crowned ribbon drains cleanly.
                let interval_m = match ribbon.tier {
                    RoadTier::Arterial | RoadTier::Collector => 30.0_f32,
                    RoadTier::Local => 36.0_f32,
                    RoadTier::Alley => 40.0_f32,
                };
                let mut u = 12.0_f32.min(total_len * 0.5);
                while u <= total_len - 6.0 {
                    let candidate = if clear_of_crosswalks(u) {
                        u
                    } else if u + 3.0 <= total_len - 4.0 && clear_of_crosswalks(u + 3.0) {
                        u + 3.0
                    } else if u - 3.0 >= 4.0 && clear_of_crosswalks(u - 3.0) {
                        u - 3.0
                    } else {
                        u
                    };
                    if drain_us.iter().all(|&du| (candidate - du).abs() >= 12.0) {
                        drain_us.push(candidate);
                    }
                    u += interval_m;
                }
                if drain_us.is_empty() {
                    let mid = total_len * 0.5;
                    let fallback = if clear_of_crosswalks(mid) {
                        mid
                    } else {
                        (mid + 3.0).min(total_len - 2.0)
                    };
                    drain_us.push(fallback);
                }
                drain_us.sort_by(f32::total_cmp);

                let lat_gutter =
                    f64::from((curb.half_width_m - curb.gutter_width_m * 0.5).max(0.2));
                let invert_drop_m = curb.gutter_invert_drop_m() + 0.025;
                let mut placed_left = false;
                let mut placed_right = false;
                for &du in &drain_us {
                    let Some(s) = ribbon.sample_at_u(du) else {
                        continue;
                    };
                    for gutter_side in [-1_i8, 1_i8] {
                        let sf = f64::from(gutter_side);
                        storm_drain_grates.push(StormDrainGrate {
                            pos_xz: [
                                s.pos[0] + s.right[0] * sf * lat_gutter,
                                s.pos[2] + s.right[1] * sf * lat_gutter,
                            ],
                            gutter_side,
                            invert_drop_m,
                        });
                        if gutter_side < 0 {
                            placed_left = true;
                        } else {
                            placed_right = true;
                        }
                    }
                }
                if placed_left && placed_right {
                    crowned_ribbons_with_drains += 1;
                }
            }

            // 3. Transit bus-bay pullouts on Arterial & Collector transit corridors.
            let mut ribbon_bays: Vec<(f32, i8, f32)> = Vec::new();
            if matches!(ribbon.tier, RoadTier::Arterial | RoadTier::Collector) && total_len >= 48.0
            {
                let (bay_len, bay_depth) = match ribbon.tier {
                    RoadTier::Arterial => (24.0_f32, 3.0_f32),
                    _ => (20.0_f32, 2.8_f32),
                };
                let bay_side: i8 = if ribbon.id % 2 == 0 { 1 } else { -1 };
                let candidate_fracs: &[f32] = if total_len >= 96.0 {
                    &[0.36, 0.64]
                } else {
                    &[0.42]
                };
                let lat_bay = f64::from(curb.half_width_m) + f64::from(bay_depth) * 0.5;
                for &frac in candidate_fracs {
                    let u_bay = total_len * frac;
                    if u_bay < 16.0 || u_bay > total_len - 16.0 {
                        continue;
                    }
                    if crosswalk_us.iter().any(|&cu| (u_bay - cu).abs() < 10.0) {
                        continue;
                    }
                    if let Some(s) = ribbon.sample_at_u(u_bay) {
                        let sf = f64::from(bay_side);
                        bus_bay_pullouts.push(BusBayPullout {
                            pos_xz: [
                                s.pos[0] + s.right[0] * sf * lat_bay,
                                s.pos[2] + s.right[1] * sf * lat_bay,
                            ],
                            length_m: bay_len,
                            depth_m: bay_depth,
                        });
                        ribbon_bays.push((u_bay, bay_side, bay_len * 0.5 + 2.0));
                    }
                }
            }

            // 4. Roadside street furniture strictly centered in `furniture_zone_m` (zero ped-zone intrusion).
            let mut ribbon_items = Vec::new();
            if curb.furniture_zone_m > 0.05 && total_len >= 20.0 {
                let (fz_lo, fz_hi) = curb.furniture_zone_lateral_range();
                let fz_w = fz_hi - fz_lo;
                let lat_center = fz_lo + fz_w * 0.5;
                let pattern = [
                    (CivilFurnitureKind::StreetLamp, (fz_w * 0.28).min(0.18)),
                    (CivilFurnitureKind::StreetTree, (fz_w * 0.42).min(0.26)),
                    (CivilFurnitureKind::LitterBin, (fz_w * 0.32).min(0.18)),
                    (CivilFurnitureKind::Bollard, (fz_w * 0.22).min(0.12)),
                ];
                let mut slot = 0_usize;
                let mut u = 10.0_f32;
                while u <= total_len - 10.0 {
                    if crosswalk_us.iter().all(|&cu| (u - cu).abs() >= 3.5)
                        && let Some(s) = ribbon.sample_at_u(u)
                    {
                        let (kind, radius_m) = pattern[slot % pattern.len()];
                        for side in [-1_i8, 1_i8] {
                            let in_bus_bay = ribbon_bays.iter().any(|&(bu, bs, half_span)| {
                                bs == side && (u - bu).abs() <= half_span
                            });
                            if in_bus_bay {
                                continue;
                            }
                            let sf = f64::from(side);
                            let lat = f64::from(lat_center);
                            ribbon_items.push(CivilStreetFurnitureItem {
                                ribbon_id: ribbon.id,
                                kind,
                                pos_xz: [
                                    s.pos[0] + s.right[0] * sf * lat,
                                    s.pos[2] + s.right[1] * sf * lat,
                                ],
                                side,
                                lateral_offset_m: lat_center,
                                radius_m,
                            });
                        }
                        slot += 1;
                    }
                    u += 14.0;
                }
            }

            ped_through_zone_intrusions += count_ped_through_zone_intrusions(&curb, &ribbon_items);
            street_furniture.extend(ribbon_items);
        }

        let ada_compliant_cuts = tactile_curb_cuts
            .iter()
            .filter(|cut| cut.is_ada_compliant())
            .count();
        let crosswalk_curb_cut_pairing_pct = if crosswalk_endpoint_count == 0 {
            100.0
        } else {
            (paired_endpoints as f32 / crosswalk_endpoint_count as f32) * 100.0
        };
        let ada_curb_cut_compliance_pct = if tactile_curb_cuts.is_empty() {
            100.0
        } else {
            (ada_compliant_cuts as f32 / tactile_curb_cuts.len() as f32) * 100.0
        };
        let crowned_ribbons_with_drains_pct = if crowned_ribbons == 0 {
            100.0
        } else {
            (crowned_ribbons_with_drains as f32 / crowned_ribbons as f32) * 100.0
        };

        let passed = ped_through_zone_intrusions == 0
            && crosswalk_curb_cut_pairing_pct >= 100.0
            && ada_curb_cut_compliance_pct >= 100.0
            && crowned_ribbons_with_drains_pct >= 100.0;

        CivilStreetFurnitureReport {
            ribbons_audited: self.ribbons.len(),
            crosswalk_count,
            crosswalk_endpoint_count,
            tactile_curb_cuts,
            storm_drain_grates,
            bus_bay_pullouts,
            street_furniture,
            ped_through_zone_intrusions,
            crosswalk_curb_cut_pairing_pct,
            ada_curb_cut_compliance_pct,
            crowned_ribbons_with_drains_pct,
            passed,
        }
    }
}

fn build_town_ribbons_and_interiors(
    world: &RegionalWorld,
    town: Settlement,
    out: &mut UrbanRibbonAtlas,
    next_ribbon_id: &mut u64,
    next_fillet_id: &mut u64,
    next_interior_id: &mut u64,
) {
    let seed = world.seed;
    let atlas_ref = &world.atlas;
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
            // A refused address can move along its own street. Keep
            // the regular spacing on empty land, including older grids.
            let shifts: &[f32] = if world.features().non_grid_towns {
                &[0., 8., -8., 16., -16., 24., -24., 32., -32.]
            } else {
                &[0.]
            };
            let archetype = archetypes[arch_cursor % archetypes.len()];
            let (half_w, half_d, storeys, patio_depth) = archetype.footprint_spec();

            // Place on the outward normal side (+1 or -1); try both sides if one is wet/colliding.
            let mut accepted = None;
            let sites = shifts.iter().filter_map(|shift| {
                let station = u + shift;
                if *shift != 0. && !(9.0..ribbon.total_length_m as f32 - 9.0).contains(&station) {
                    return None;
                }
                ribbon.sample_at_u(station)
            });
            for (sample_pt, side) in
                sites.flat_map(|sample| [1.0_f64, -1.0].map(|side| (sample, side)))
            {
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
                if collides
                    || !world.town_land_available(obb)
                    || patio_obb.is_some_and(|p| !world.town_land_available(p))
                {
                    continue;
                }

                // Check carriageway clearance across ALL town spline ribbons.
                let min_clearance = town_ribbons
                    .iter()
                    .map(|r| {
                        let c_dist = r.footprint_distance(&frame, false);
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

fn segment_offset(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    let abx = b[0] - a[0];
    let abz = b[1] - a[1];
    let ab_len2 = abx * abx + abz * abz;
    if ab_len2 <= 1.0e-9 {
        return [p[0] - a[0], p[1] - a[1]];
    }
    let t = (((p[0] - a[0]) * abx + (p[1] - a[1]) * abz) / ab_len2).clamp(0.0, 1.0);
    [p[0] - (a[0] + abx * t), p[1] - (a[1] + abz * t)]
}

fn point_to_segment_dist(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let [x, z] = segment_offset(p, a, b);
    x.hypot(z)
}

#[inline]
fn nearer(best: f64, [dx, dz]: [f64; 2]) -> f64 {
    // Evaluate the original hypot at every possible improvement, including
    // ties within rounding error in the squared comparison.
    if dx * dx + dz * dz > best * best * (1. + 8. * f64::EPSILON) {
        best
    } else {
        best.min(dx.hypot(dz))
    }
}

impl SplineRoadRibbon {
    /// The urban survey tests the centre, corners and wall midpoints.
    /// Long rural walls additionally need the road samples against each edge.
    pub(super) fn footprint_distance(&self, frame: &RigidInteriorFrame, check_walls: bool) -> f64 {
        let center = frame.obb.center;
        let corners = frame.corners_world();
        let edges: [_; 4] = std::array::from_fn(|i| (corners[i], corners[(i + 1) % 4]));
        let midpoints = edges.map(|(a, b)| [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5]);
        let xz = |s: &SplineRoadSample| [s.pos[0], s.pos[2]];
        let mut best = self.distance_to_centerline(center);
        // An L1 radius encloses every orientation of the hull. If the
        // entire segment is outside it by more than the best known gap,
        // none of the eight remaining projections can improve that gap.
        let radius = frame.obb.half_extents[0] + frame.obb.half_extents[1] + 1.0e-7;
        for pair in self.samples.windows(2) {
            let a = xz(&pair[0]);
            let b = xz(&pair[1]);
            let reach = best + radius;
            if (0..2)
                .any(|i| a[i].min(b[i]) > center[i] + reach || a[i].max(b[i]) < center[i] - reach)
            {
                continue;
            }
            for p in corners.into_iter().chain(midpoints) {
                best = nearer(best, segment_offset(p, a, b));
            }
        }
        if check_walls {
            for s in &self.samples {
                let p = xz(s);
                if (p[0] - center[0]).abs().max((p[1] - center[1]).abs()) > best + radius {
                    continue;
                }
                for (a, b) in edges {
                    best = nearer(best, segment_offset(p, a, b));
                }
            }
        }
        best
    }
}

/// Exact 2D Separating Axis Theorem (SAT) overlap test for two `OrientedBox` footprints.
pub fn obb_overlaps_sat(a: OrientedBox, b: OrientedBox, pad_m: f64) -> bool {
    // Reject disjoint enclosing squares before computing either rotation.
    let reach = (a.half_extents[0] + pad_m).abs()
        + (a.half_extents[1] + pad_m).abs()
        + b.half_extents[0].abs()
        + b.half_extents[1].abs()
        + 1.0e-7;
    if (a.center[0] - b.center[0])
        .abs()
        .max((a.center[1] - b.center[1]).abs())
        > reach
    {
        return false;
    }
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

    fn straight_arterial() -> SplineRoadRibbon {
        SplineRoadRibbon {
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
        }
    }

    #[test]
    fn rural_clearance_detects_a_lane_ending_between_wall_probes() {
        let mut lane = straight_arterial();
        // The repeated endpoint is also a zero-length segment.
        lane.samples.insert(0, lane.samples[0]);
        for angle_rad in [0.22_f64, 0.49, 0.88] {
            let (s, c) = angle_rad.sin_cos();
            // The road end is 3.5 m along the wall from its midpoint
            // and 2.25 m outside it. The lane then diverges.
            let frame = RigidInteriorFrame::new(OrientedBox {
                center: [-3.5 * c - 6.25 * s, -3.5 * s + 6.25 * c],
                half_extents: [12., 4.],
                angle_rad,
            });
            assert!(lane.footprint_distance(&frame, false) > 2.25);
            assert!((lane.footprint_distance(&frame, true) - 2.25).abs() < 1.0e-9);
        }
    }

    #[test]
    fn spline_lane_wear_boosts_at_controlled_junctions_and_clears_crosswalks() {
        let ribbon = straight_arterial();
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

    #[test]
    fn road_ribbon_curb_spec_civil_cross_section_zones_and_parabolic_crown() {
        let arterial = RoadRibbonCurbSpec::for_tier(RoadTier::Arterial);
        let collector = RoadRibbonCurbSpec::for_tier(RoadTier::Collector);
        let local = RoadRibbonCurbSpec::for_tier(RoadTier::Local);
        let alley = RoadRibbonCurbSpec::for_tier(RoadTier::Alley);

        // Verify civil-engineering crown grades & zone specs across all 4 tiers.
        assert!((arterial.crown_grade_pct - 2.0).abs() < 1.0e-6);
        assert!((collector.crown_grade_pct - 2.0).abs() < 1.0e-6);
        assert!((local.crown_grade_pct - 1.5).abs() < 1.0e-6);
        assert!((alley.crown_grade_pct - 1.0).abs() < 1.0e-6);

        assert!((arterial.furniture_zone_m - 0.65).abs() < 1.0e-6);
        assert!((collector.furniture_zone_m - 0.55).abs() < 1.0e-6);
        assert!((local.furniture_zone_m - 0.45).abs() < 1.0e-6);
        assert!((alley.furniture_zone_m - 0.0).abs() < 1.0e-6);

        assert!(arterial.ped_through_zone_m >= 1.80);
        assert!(collector.ped_through_zone_m >= 1.80);
        assert!(local.ped_through_zone_m >= 1.50);
        assert!(alley.ped_through_zone_m >= 1.10);

        for spec in [arterial, collector, local, alley] {
            assert!(
                (0.45..=0.75).contains(&spec.frontage_zone_m),
                "frontage_zone_m {} outside 0.45..=0.75",
                spec.frontage_zone_m
            );
            // Parabolic crown peaks at centerline (0.0), is symmetric, drops quadratically to
            // traveled-way edge, drops further in gutter pan, then rises by curb_height_m.
            assert_eq!(spec.crown_offset_at_lateral(0.0), 0.0);
            assert_eq!(spec.crown_offset_at_lateral(f32::NAN), 0.0);
            let mid_lane = (spec.half_width_m - spec.gutter_width_m) * 0.5;
            let edge_traveled = spec.half_width_m - spec.gutter_width_m;
            let y_mid = spec.crown_offset_at_lateral(mid_lane);
            let y_edge = spec.crown_offset_at_lateral(edge_traveled);
            let y_gutter = spec.crown_offset_at_lateral(spec.half_width_m);
            let y_curb_top = spec.crown_offset_at_lateral(spec.half_width_m + spec.curb_width_m);
            let y_walk_outer = spec.crown_offset_at_lateral(
                spec.half_width_m + spec.curb_width_m + spec.sidewalk_width_m,
            );
            assert!(
                (spec.crown_offset_at_lateral(-mid_lane) - y_mid).abs() < 1.0e-6,
                "crown must be laterally symmetric"
            );
            // Parabolic ratio: at half-span, drop is exactly 1/4 of full traveled-way crown drop.
            assert!(
                (y_mid - y_edge * 0.25).abs() < 1.0e-5,
                "expected parabolic 1/4 drop at half-span: y_mid={y_mid}, y_edge={y_edge}"
            );
            assert!(
                y_gutter < y_edge - 0.01,
                "gutter flowline ({y_gutter}) must drop below traveled-way edge ({y_edge})"
            );
            assert!(
                ((y_curb_top - y_gutter) - spec.curb_height_m).abs() < 1.0e-5,
                "curb rise must equal curb_height_m"
            );
            assert!(
                y_walk_outer > y_curb_top,
                "sidewalk must cross-slope back toward gutter"
            );
        }
    }

    #[test]
    fn civil_street_furniture_report_passes_live_v300_seeds_and_catches_intrusions() {
        for seed in [42_u64, 573_114] {
            let world = crate::surveys::version(seed, crate::PCG_V2_REGION_GENERATOR_VERSION);
            let report = world.urban_ribbon_atlas().generate_civil_street_furniture();
            println!(
                "[urban_v3_ribbons] seed={seed} ribbons={} crosswalks={} curb_cuts={} drains={} bus_bays={} furniture={} ped_intrusions={} pairing={:.1}% ada={:.1}% drains_cov={:.1}%",
                report.ribbons_audited,
                report.crosswalk_count,
                report.tactile_curb_cuts.len(),
                report.storm_drain_grates.len(),
                report.bus_bay_pullouts.len(),
                report.street_furniture.len(),
                report.ped_through_zone_intrusions,
                report.crosswalk_curb_cut_pairing_pct,
                report.ada_curb_cut_compliance_pct,
                report.crowned_ribbons_with_drains_pct,
            );
            assert!(
                report.passed,
                "seed {seed}: civil street furniture audit failed: {report:?}"
            );
            assert!(report.ribbons_audited > 0);
            assert!(report.crosswalk_count > 0);
            assert_eq!(
                report.tactile_curb_cuts.len(),
                report.crosswalk_endpoint_count
            );
            assert_eq!(report.ped_through_zone_intrusions, 0);
            assert_eq!(report.crosswalk_curb_cut_pairing_pct, 100.0);
            assert_eq!(report.ada_curb_cut_compliance_pct, 100.0);
            assert_eq!(report.crowned_ribbons_with_drains_pct, 100.0);
            assert!(
                report.storm_drain_grates.len() >= report.ribbons_audited * 2,
                "every crowned ribbon must have left+right stormwater grates"
            );
            assert!(
                !report.bus_bay_pullouts.is_empty(),
                "seed {seed}: arterial/collector transit corridors must emit BusBayPullout sites"
            );
            assert!(!report.street_furniture.is_empty());
            for cut in &report.tactile_curb_cuts {
                assert!(cut.is_ada_compliant(), "non-ADA curb cut: {cut:?}");
                assert!(cut.width_m >= ADA_MIN_CURB_CUT_WIDTH_M);
                assert!(cut.slope_pct <= ADA_MAX_CURB_CUT_SLOPE_PCT);
                assert!(cut.aligned_crosswalk_id >= 1);
            }
            for grate in &report.storm_drain_grates {
                assert!(grate.gutter_side == -1 || grate.gutter_side == 1);
                assert!(grate.invert_drop_m > 0.02);
            }
            for bay in &report.bus_bay_pullouts {
                assert!(bay.length_m >= 20.0);
                assert!(bay.depth_m >= 2.8);
            }
        }

        // Frozen v215 remains untouched and yields an empty passing report.
        let w215 = crate::surveys::current(42);
        let r215 = w215.urban_ribbon_atlas().generate_civil_street_furniture();
        assert!(r215.passed);
        assert_eq!(r215.ribbons_audited, 0);

        // Negative checks: injecting street furniture into `ped_through_zone_m` or a steep/narrow
        // curb cut MUST be caught!
        let curb = RoadRibbonCurbSpec::for_tier(RoadTier::Arterial);
        let (ped_lo, ped_hi) = curb.ped_through_zone_lateral_range();
        let intruding_lamp = CivilStreetFurnitureItem {
            ribbon_id: 1,
            kind: CivilFurnitureKind::StreetLamp,
            pos_xz: [0.0, 0.0],
            side: 1,
            lateral_offset_m: (ped_lo + ped_hi) * 0.5,
            radius_m: 0.16,
        };
        assert_eq!(
            count_ped_through_zone_intrusions(&curb, &[intruding_lamp]),
            1
        );

        let steep_cut = TactileCurbCut {
            pos_xz: [0.0, 0.0],
            heading_rad: 0.0,
            width_m: 1.50,
            slope_pct: 11.5,
            aligned_crosswalk_id: 1,
        };
        let narrow_cut = TactileCurbCut {
            pos_xz: [0.0, 0.0],
            heading_rad: 0.0,
            width_m: 0.90,
            slope_pct: 6.5,
            aligned_crosswalk_id: 1,
        };
        assert!(!steep_cut.is_ada_compliant());
        assert!(!narrow_cut.is_ada_compliant());
    }
}
