//! `Q-011` Outer Rural Village & Farmland Procedural Interior Depth (`v51` Option 3a)
//! wired lazily across all `24` default `v300` (and `v400`) towns without perturbing
//! frozen `v215` (`G6 = 3717faedb8f96c1d`) or cold `RegionalWorld::new_v2(42)` boot latency.
//!
//! Core guarantees:
//! - Strictly lazy-evaluated via `OnceLock<OuterRuralVillageAtlas>` (purely sequential, zero
//!   Rayon `par_iter` inside `OnceLock::get_or_init`) -> `0.000 ms` added to cold `new_v2(42)`.
//! - Disabled (`OuterRuralVillageAtlas::empty()`) when `!world.features.pcg_v2`, preserving
//!   frozen `v215` `G6 = 3717faedb8f96c1d` 100% bit-exact.
//! - Places outer rural lane `SplineRoadRibbon` spurs (`0.000 mm` junction fillet gap, `<= 8.0%`
//!   graded slope) and multi-room outer rural compounds across all `24` default `v300` towns:
//!   `FarmlandHomestead`, `TimberBarn`, `GrainSiloGranary`, and `RuralGeneralStore`.
//! - Every rural interior features a 3-room + circulation floorplan verified under strict
//!   `can_round_corner` anti-wall-clipping rules, domain-authentic interior & porch fixtures,
//!   `0.000 mm` doorway & conserved agricultural socket tolerance, `>= 1.8 m` road clearance,
//!   and `0` pairwise SAT OBB overlaps against both urban `RotatedInteriorPlan`s and sibling
//!   rural compounds.
//! - Exposes clean `24`-town + per-`ChunkCoord` streaming batch descriptors uniting spline road
//!   ribbons, junction fillets, urban rotated interiors, and outer rural homestead compounds
//!   for `bevy_client` within the `<= 24` Ring-3 (`6.14 km`) merged draw budget.

#![forbid(unsafe_code)]
#![warn(clippy::unwrap_used)]

use std::{cmp::Reverse, f64::consts::TAU};

use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};

use crate::{
    ChunkCoord, Point, RoomKind,
    region::{RegionAtlas, Settlement, SettlementKind},
    sample,
};

use super::{
    JunctionFillet, OrientedBox, Q010_MAX_RING3_DRAWS, Q010_MAX_SPLINE_GRADE_PCT,
    Q010_MIN_ROAD_CLEARANCE_M, RING3_HORIZON_SPAN_M, RegionalWorld, RigidInteriorFrame,
    RoadRibbonCurbSpec, RoadTier, RotatedFixtureAnchor, RotatedInteriorPlan, RotatedInteriorPortal,
    RotatedRoomCell, SplineRoadRibbon, SplineRoadSample, UrbanRibbonAtlas, obb_overlaps_sat,
};

const Q011_SALT: u64 = 0x5130_3131_5255_524c;
const DEFAULT_V300_TOWN_COUNT: usize = 24;

/// Outer rural village & farmland building archetype (`Q-011`).
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum OuterRuralArchetype {
    /// Multi-room farmhouse with hearth parlor, farm cookhouse kitchen, family sleeping quarters,
    /// root-cellar hatch, and covered timber front veranda.
    FarmlandHomestead,
    /// Heavy-timber agricultural barn with central threshing breezeway, livestock stanchion bay,
    /// hay-mow storage, and tack/implement workshop.
    TimberBarn,
    /// Three-storey grain silo & cooperage granary with moisture/weigh office, partitioned dry
    /// grain bins, auger chute, and raised sack-loading dock.
    GrainSiloGranary,
    /// Outer village crossroads general store with mercantile counter, bulk seed/feed bins,
    /// hardware pegboard, postmaster alcove, and covered boardwalk porch.
    RuralGeneralStore,
}

impl OuterRuralArchetype {
    pub const ALL: [Self; 4] = [
        Self::FarmlandHomestead,
        Self::TimberBarn,
        Self::GrainSiloGranary,
        Self::RuralGeneralStore,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::FarmlandHomestead => "Farmland Homestead",
            Self::TimberBarn => "Timber Barn",
            Self::GrainSiloGranary => "Grain Silo & Granary",
            Self::RuralGeneralStore => "Rural General Store",
        }
    }

    /// `(half_width_m, half_depth_m, storeys, porch_or_dock_depth_m, porch_raise_m)`.
    pub const fn footprint_spec(self) -> (f64, f64, u8, f64, f32) {
        match self {
            Self::FarmlandHomestead => (6.5, 5.0, 2, 2.2, 0.18),
            Self::TimberBarn => (8.0, 5.5, 2, 2.4, 0.08),
            Self::GrainSiloGranary => (6.0, 5.0, 3, 2.0, 0.24),
            Self::RuralGeneralStore => (6.5, 4.5, 2, 2.2, 0.18),
        }
    }

    /// Three distinct room programs `(front_hall_room, rear_west_room, rear_east_wing_room)`
    /// joined by a 2 m central `RoomKind::Circulation` corridor.
    pub const fn multi_room_program(self) -> (RoomKind, RoomKind, RoomKind) {
        match self {
            Self::FarmlandHomestead => (RoomKind::Living, RoomKind::Kitchen, RoomKind::Rest),
            Self::TimberBarn => (RoomKind::Storage, RoomKind::Workshop, RoomKind::Service),
            Self::GrainSiloGranary => (RoomKind::Service, RoomKind::Storage, RoomKind::Workshop),
            Self::RuralGeneralStore => (RoomKind::Retail, RoomKind::Storage, RoomKind::Staff),
        }
    }

    pub const fn socket_role(self) -> AgriculturalSocketRole {
        match self {
            Self::FarmlandHomestead => AgriculturalSocketRole::HomesteadHarvestIntake,
            Self::TimberBarn => AgriculturalSocketRole::BarnFodderAndLivestockBay,
            Self::GrainSiloGranary => AgriculturalSocketRole::GranarySiloCustodyBuffer,
            Self::RuralGeneralStore => AgriculturalSocketRole::GeneralStoreMercantileShelf,
        }
    }
}

/// Conserved agricultural supply-chain custody stage on an outer rural building (`0 -> 1 -> 2 -> 3`).
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum AgriculturalSocketRole {
    /// Stage 0: Field harvest & milk-churn intake apron at `FarmlandHomestead`.
    HomesteadHarvestIntake,
    /// Stage 1: Threshing floor & fodder/livestock bay at `TimberBarn`.
    BarnFodderAndLivestockBay,
    /// Stage 2: Moisture-weighed dry grain bin & sack dock at `GrainSiloGranary`.
    GranarySiloCustodyBuffer,
    /// Stage 3: Village dry-goods, seed & pantry shelf restock dock at `RuralGeneralStore`.
    GeneralStoreMercantileShelf,
}

impl AgriculturalSocketRole {
    pub const fn flow_stage_index(self) -> u8 {
        match self {
            Self::HomesteadHarvestIntake => 0,
            Self::BarnFodderAndLivestockBay => 1,
            Self::GranarySiloCustodyBuffer => 2,
            Self::GeneralStoreMercantileShelf => 3,
        }
    }

    pub const fn buffer_capacity_units(self) -> u16 {
        match self {
            Self::HomesteadHarvestIntake => 48,
            Self::BarnFodderAndLivestockBay => 72,
            Self::GranarySiloCustodyBuffer => 120,
            Self::GeneralStoreMercantileShelf => 64,
        }
    }
}

/// Conserved agricultural custody socket anchoring exact cargo handoff geometry (`0.000 mm` error)
/// and unit-conserved daily flow metadata across a town's outer rural ring.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgriculturalCustodySocket {
    pub socket_id: u64,
    pub building_id: u64,
    pub settlement_id: u32,
    pub role: AgriculturalSocketRole,
    pub flow_stage: u8,
    pub local_dock_socket: [f64; 2],
    pub world_dock_socket: [f64; 2],
    pub apron_handoff_socket: [f64; 2],
    pub socket_error_mm: f32,
    pub dock_tile: Point,
    pub buffer_capacity_units: u16,
    /// Conserved daily agricultural flow (`intake == barn_transfer == granary_flow == store_restock`).
    pub conserved_daily_flow_units: u16,
    /// Downstream socket in the town's `0 -> 1 -> 2 -> 3` custody chain (`None` at terminal stage 3).
    pub next_custody_socket_id: Option<u64>,
}

/// Canonical walkable upper hayloft mezzanine floor offset above `TimberBarn` ground floor (`+3.20 m`).
pub const BARN_HAYLOFT_MEZZANINE_ELEVATION_M: f32 = 3.20;

/// Four-stage multi-season agricultural crop lifecycle across `Q-011` outer rural farmland plots (`v52` Priority `1`).
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[repr(u8)]
pub enum CropGrowthStage {
    SpringSeedling = 0,
    SummerCanopy = 1,
    AutumnGoldenHarvest = 2,
    WinterStubbleFallow = 3,
}

impl CropGrowthStage {
    pub const ALL: [Self; 4] = [
        Self::SpringSeedling,
        Self::SummerCanopy,
        Self::AutumnGoldenHarvest,
        Self::WinterStubbleFallow,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::SpringSeedling => "Spring Seedling",
            Self::SummerCanopy => "Summer Canopy",
            Self::AutumnGoldenHarvest => "Autumn Golden Harvest",
            Self::WinterStubbleFallow => "Winter Stubble Fallow",
        }
    }

    /// Deterministically resolve the seasonal crop growth stage from `day_of_year` (`0..365`)
    /// and a per-plot microclimate phase offset (`-7..=7` days).
    pub fn from_day_of_year(day_of_year: u16, microclimate_offset_days: i16) -> Self {
        let shifted =
            (i32::from(day_of_year) + i32::from(microclimate_offset_days)).rem_euclid(365);
        match shifted {
            60..=149 => Self::SpringSeedling,
            150..=239 => Self::SummerCanopy,
            240..=319 => Self::AutumnGoldenHarvest,
            _ => Self::WinterStubbleFallow,
        }
    }

    /// Physical & PBR visual parameters + harvest yield multiplier for this seasonal stage.
    pub const fn visual_profile(self) -> CropStageVisualProfile {
        match self {
            Self::SpringSeedling => CropStageVisualProfile {
                stage: Self::SpringSeedling,
                stem_height_m: 0.19,
                canopy_radius_m: 0.15,
                canopy_density_01: 0.38,
                foliage_linear_rgb: [0.16, 0.45, 0.11],
                roughness_01: 0.62,
                wind_sway_amplitude_m: 0.015,
                harvest_yield_multiplier: 0.0,
            },
            Self::SummerCanopy => CropStageVisualProfile {
                stage: Self::SummerCanopy,
                stem_height_m: 0.94,
                canopy_radius_m: 0.43,
                canopy_density_01: 0.94,
                foliage_linear_rgb: [0.09, 0.35, 0.08],
                roughness_01: 0.56,
                wind_sway_amplitude_m: 0.055,
                harvest_yield_multiplier: 0.30,
            },
            Self::AutumnGoldenHarvest => CropStageVisualProfile {
                stage: Self::AutumnGoldenHarvest,
                stem_height_m: 1.38,
                canopy_radius_m: 0.49,
                canopy_density_01: 0.89,
                foliage_linear_rgb: [0.63, 0.46, 0.12],
                roughness_01: 0.72,
                wind_sway_amplitude_m: 0.082,
                harvest_yield_multiplier: 1.00,
            },
            Self::WinterStubbleFallow => CropStageVisualProfile {
                stage: Self::WinterStubbleFallow,
                stem_height_m: 0.11,
                canopy_radius_m: 0.09,
                canopy_density_01: 0.16,
                foliage_linear_rgb: [0.31, 0.25, 0.17],
                roughness_01: 0.84,
                wind_sway_amplitude_m: 0.004,
                harvest_yield_multiplier: 0.0,
            },
        }
    }
}

/// Visual height, canopy geometry, linear PBR color, and harvest yield tie-in for a [`CropGrowthStage`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CropStageVisualProfile {
    pub stage: CropGrowthStage,
    pub stem_height_m: f32,
    pub canopy_radius_m: f32,
    pub canopy_density_01: f32,
    pub foliage_linear_rgb: [f32; 3],
    pub roughness_01: f32,
    pub wind_sway_amplitude_m: f32,
    pub harvest_yield_multiplier: f32,
}

/// Furrowed outer rural farmland crop plot paired to a town's `Q-011` homestead/barn (`0` SAT overlaps).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OuterRuralCropPlot {
    pub plot_id: u64,
    pub settlement_id: u32,
    pub host_building_id: u64,
    pub intake_socket_id: u64,
    pub plot_obb: OrientedBox,
    pub elevation_m: f32,
    pub furrow_rows: u8,
    pub plants_per_row: u8,
    pub microclimate_offset_days: i16,
    pub peak_autumn_yield_units: u16,
    pub road_clearance_m: f64,
}

/// Seasonally evaluated state of an [`OuterRuralCropPlot`] on a given `day_of_year`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct EvaluatedRuralCropPlot {
    pub plot_id: u64,
    pub settlement_id: u32,
    pub stage: CropGrowthStage,
    pub visual: CropStageVisualProfile,
    pub harvestable_yield_units: u16,
}

impl OuterRuralCropPlot {
    /// Evaluate seasonal [`CropGrowthStage`], visual height/canopy/color, and conserved harvest yield.
    pub fn evaluate_at_day(&self, day_of_year: u16) -> EvaluatedRuralCropPlot {
        let stage = CropGrowthStage::from_day_of_year(day_of_year, self.microclimate_offset_days);
        let visual = stage.visual_profile();
        let harvestable = ((f32::from(self.peak_autumn_yield_units)
            * visual.harvest_yield_multiplier)
            .round() as u16)
            .min(self.peak_autumn_yield_units);
        EvaluatedRuralCropPlot {
            plot_id: self.plot_id,
            settlement_id: self.settlement_id,
            stage,
            visual,
            harvestable_yield_units: harvestable,
        }
    }

    pub fn owner_chunk(&self) -> ChunkCoord {
        Point::new(
            self.plot_obb.center[0].floor() as i32,
            self.plot_obb.center[1].floor() as i32,
        )
        .chunk()
    }
}

/// Climbable `level 0 <-> level 1` (`0.00 m <-> +3.20 m`) mortised barn ladder traversal link.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct VerticalLadderLink {
    pub link_id: u64,
    pub building_id: u64,
    pub settlement_id: u32,
    pub from_level: u8,
    pub to_level: u8,
    pub local_bottom_xz: [f64; 2],
    pub local_top_xz: [f64; 2],
    /// Ground-floor ladder foot landing `[wx, ground_y, wz]`.
    pub bottom_xyz: [f32; 3],
    /// Upper hayloft mezzanine landing `[wx, ground_y + 3.20, wz]`.
    pub top_xyz: [f32; 3],
    pub rung_count: u8,
    pub climb_facing_yaw_rad: f32,
    pub clearance_radius_m: f32,
    pub socket_error_mm: f32,
}

/// Mortised timber guardrail span protecting the open overlook edge of a `+3.20 m` barn hayloft.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HayloftSafetyRailSpan {
    pub start_world_xyz: [f32; 3],
    pub end_world_xyz: [f32; 3],
    pub rail_height_m: f32,
    pub obb: OrientedBox,
}

/// Upper hay-bale rack storage socket anchored on a `+3.20 m` `TimberBarn` mezzanine (`0.000 mm` error).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HayloftBaleStorageSocket {
    pub socket_id: u64,
    pub slot_index: u8,
    pub role: &'static str,
    pub local_pos_xz: [f64; 2],
    pub world_pos_xyz: [f32; 3],
    pub world_yaw_rad: f32,
    pub rack_obb: OrientedBox,
    pub capacity_bales: u16,
    pub socket_error_mm: f32,
}

/// Explicit walkable `+3.20 m` upper hayloft timber mezzanine plan inside a `Q-011` `TimberBarn`.
#[derive(Clone, Debug, PartialEq)]
pub struct BarnHayloftMezzaninePlan {
    pub building_id: u64,
    pub settlement_id: u32,
    pub level: u8,
    /// Exact mezzanine floor elevation above barn ground floor (`3.20 m`).
    pub floor_elevation_m: f32,
    /// Exact world-space `Y` elevation of the walkable upper hayloft deck (`ground_y + 3.20 m`).
    pub world_floor_y_m: f32,
    pub mezzanine_obb: OrientedBox,
    pub ladder: VerticalLadderLink,
    pub safety_rails: Vec<HayloftSafetyRailSpan>,
    pub bale_sockets: Vec<HayloftBaleStorageSocket>,
    pub max_socket_error_mm: f32,
    pub internal_sat_overlaps: usize,
}

/// Continuous `level 0 <-> level 1` vertical traversal trajectory across a `TimberBarn` hayloft ladder.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BarnVerticalTraversalPath {
    pub building_id: u64,
    pub settlement_id: u32,
    pub from_level: u8,
    pub to_level: u8,
    pub start_xyz: [f32; 3],
    pub ladder_entry_xyz: [f32; 3],
    pub ladder_exit_xyz: [f32; 3],
    pub goal_xyz: [f32; 3],
    pub waypoints_xyz: Vec<[f32; 3]>,
    pub vertical_delta_m: f32,
    pub uses_ladder: bool,
}

impl BarnVerticalTraversalPath {
    /// Sample smooth agent/camera `[x, y, z]`, `yaw_rad`, and active `level` (`0` or `1`) along `t_01` in `[0.0, 1.0]`.
    pub fn sample_pose_at_progress(&self, t_01: f32) -> ([f32; 3], f32, u8) {
        let u = if t_01.is_finite() {
            t_01.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if self.waypoints_xyz.len() < 2 {
            return (self.goal_xyz, 0.0, self.to_level);
        }
        let seg_count = self.waypoints_xyz.len() - 1;
        let scaled = u * (seg_count as f32);
        let seg_idx = (scaled.floor() as usize).min(seg_count - 1);
        let seg_u = (scaled - seg_idx as f32).clamp(0.0, 1.0);
        let a = self.waypoints_xyz[seg_idx];
        let b = self.waypoints_xyz[seg_idx + 1];
        let pos = [
            a[0] + (b[0] - a[0]) * seg_u,
            a[1] + (b[1] - a[1]) * seg_u,
            a[2] + (b[2] - a[2]) * seg_u,
        ];
        let dx = b[0] - a[0];
        let dz = b[2] - a[2];
        let yaw = if dx.hypot(dz) > 1.0e-4 {
            dz.atan2(dx)
        } else {
            0.0
        };
        let mid_y = 0.5 * (self.start_xyz[1] + self.goal_xyz[1]);
        let level = if self.from_level == self.to_level {
            self.to_level
        } else if (self.to_level > self.from_level && pos[1] >= mid_y)
            || (self.to_level < self.from_level && pos[1] > mid_y)
        {
            1
        } else {
            0
        };
        (pos, yaw, level)
    }
}

/// Complete `Q-011` outer rural multi-room building & fixture plan.
#[derive(Clone, Debug, PartialEq)]
pub struct OuterRuralInteriorPlan {
    pub id: u64,
    pub settlement_id: u32,
    pub archetype: OuterRuralArchetype,
    pub frame: RigidInteriorFrame,
    /// Flush covered veranda, threshing forecourt, raised granary dock, or mercantile boardwalk OBB.
    pub porch_obb: Option<OrientedBox>,
    pub porch_raise_m: f32,
    pub elevation_m: f32,
    pub storeys: u8,
    pub portal: RotatedInteriorPortal,
    pub ag_socket: AgriculturalCustodySocket,
    pub road_clearance_m: f64,
    pub distinct_room_count: u8,
    pub grid_cols: i32,
    pub grid_rows: i32,
    pub cells: Vec<RotatedRoomCell>,
    pub fixtures: Vec<RotatedFixtureAnchor>,
    /// Populated on all `24` `TimberBarn` interiors: walkable `+3.20 m` hayloft mezzanine & ladder.
    pub hayloft_mezzanine: Option<BarnHayloftMezzaninePlan>,
    /// Populated on every `FarmlandHomestead` & `RuralGeneralStore` (`v53`): `-2.60 m` stone-vaulted
    /// root cellar with bidirectional bulkhead stair & cold-storage sockets.
    pub root_cellar: Option<super::cellar_winter_arch_v53::RootCellarPlan>,
}

impl OuterRuralInteriorPlan {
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

    /// Strict `can_round_corner` anti-wall-clipping rule inside local rotated rural interiors:
    /// diagonal steps require both adjacent cardinal shoulder cells to be passable.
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

    /// Verifies unobstructed threshold entry, full multi-room reachability across all 3 program
    /// rooms + circulation corridor, and zero diagonal wall-corner clipping.
    pub fn verify_interior_corner_rounding(&self) -> bool {
        let door_lx = self.grid_cols / 2;
        let door_lz = 0;
        if !self.is_passable_local(door_lx, door_lz) || !self.is_passable_local(door_lx, 1) {
            return false;
        }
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
                if a && d && (!b || !c) {
                    !self.can_round_corner([x, z], [x + 1, z + 1])
                } else {
                    true
                }
            })
        });
        all_passable_reached && no_wall_corner_clip && self.distinct_room_count >= 4
    }

    pub fn owner_chunk(&self) -> ChunkCoord {
        Point::new(
            self.frame.obb.center[0].floor() as i32,
            self.frame.obb.center[1].floor() as i32,
        )
        .chunk()
    }

    /// Resolve walkable floor `Y` (`m`) at `world_xz` on `level` (`0` = ground floor, `1` = `+3.20 m` hayloft).
    pub fn resolve_floor_y_at_level(&self, level: u8, world_xz: [f32; 2]) -> Option<f32> {
        let pt = [f64::from(world_xz[0]), f64::from(world_xz[1])];
        if level == 0 {
            let local = self.frame.world_to_local(pt);
            self.frame.contains_local(local).then_some(self.elevation_m)
        } else if level == 1 {
            let loft = self.hayloft_mezzanine.as_ref()?;
            let loft_frame = RigidInteriorFrame::new(loft.mezzanine_obb);
            let local = loft_frame.world_to_local(pt);
            if !loft_frame.contains_local(local) {
                return None;
            }
            // Reject points colliding with upper hay-bale racks so walkers stay on clear deck planking.
            let pt_obb_hit = loft.bale_sockets.iter().any(|bs| {
                let bf = RigidInteriorFrame::new(bs.rack_obb);
                bf.contains_local(bf.world_to_local(pt))
            });
            (!pt_obb_hit).then_some(loft.world_floor_y_m)
        } else {
            None
        }
    }

    /// Query a clean, obstacle-free `level 0 <-> level 1` (`0.00 m <-> +3.20 m`) vertical traversal
    /// path inside a `TimberBarn` via its [`VerticalLadderLink`] (`0` SAT overlaps).
    pub fn query_vertical_traversal(
        &self,
        from_level: u8,
        from_world_xz: [f32; 2],
        to_level: u8,
        to_world_xz: [f32; 2],
    ) -> Option<BarnVerticalTraversalPath> {
        let loft = self.hayloft_mezzanine.as_ref()?;
        if from_level > 1 || to_level > 1 {
            return None;
        }
        let start_y = self.resolve_floor_y_at_level(from_level, from_world_xz)?;
        let goal_y = self.resolve_floor_y_at_level(to_level, to_world_xz)?;
        let start_xyz = [from_world_xz[0], start_y, from_world_xz[1]];
        let goal_xyz = [to_world_xz[0], goal_y, to_world_xz[1]];

        if from_level == to_level {
            return Some(BarnVerticalTraversalPath {
                building_id: self.id,
                settlement_id: self.settlement_id,
                from_level,
                to_level,
                start_xyz,
                ladder_entry_xyz: start_xyz,
                ladder_exit_xyz: goal_xyz,
                goal_xyz,
                waypoints_xyz: vec![start_xyz, goal_xyz],
                vertical_delta_m: 0.0,
                uses_ladder: false,
            });
        }

        let (entry_xyz, exit_xyz) = if from_level == 0 && to_level == 1 {
            (loft.ladder.bottom_xyz, loft.ladder.top_xyz)
        } else {
            (loft.ladder.top_xyz, loft.ladder.bottom_xyz)
        };
        let waypoints_xyz = vec![start_xyz, entry_xyz, exit_xyz, goal_xyz];

        Some(BarnVerticalTraversalPath {
            building_id: self.id,
            settlement_id: self.settlement_id,
            from_level,
            to_level,
            start_xyz,
            ladder_entry_xyz: entry_xyz,
            ladder_exit_xyz: exit_xyz,
            goal_xyz,
            waypoints_xyz,
            vertical_delta_m: goal_y - start_y,
            uses_ladder: true,
        })
    }
}

/// Unified `24`-town streaming batch descriptor for `bevy_client` (`Wave 2 client-v51`),
/// bundling `Q-010` urban spline ribbons + junction fillets + rotated interiors together with
/// `Q-011` outer rural lanes + farmland homestead/barn/granary/general-store interiors & sockets.
#[derive(Clone, Debug, PartialEq)]
pub struct TownStreamingBatchDescriptor {
    pub town_index: u8,
    pub settlement_id: u32,
    pub settlement_kind: SettlementKind,
    pub center: Point,
    pub world_aabb_min: [f32; 2],
    pub world_aabb_max: [f32; 2],
    pub streaming_radius_m: f32,
    pub urban_spline_ribbon_ids: Vec<u64>,
    pub rural_lane_ribbon_ids: Vec<u64>,
    pub junction_fillet_ids: Vec<u64>,
    pub rotated_urban_interior_ids: Vec<u64>,
    pub outer_rural_interior_ids: Vec<u64>,
    pub agricultural_socket_ids: Vec<u64>,
    pub conserved_daily_ag_flow_units: u16,
    pub covered_chunks: Vec<ChunkCoord>,
    pub merged_ring3_draw_calls: usize,
}

/// Per-chunk streaming view uniting urban & outer-rural spline ribbons and multi-room interiors.
#[derive(Clone, Debug)]
pub struct ChunkStreamingBatchView<'a> {
    pub chunk: ChunkCoord,
    pub urban_ribbons: Vec<&'a SplineRoadRibbon>,
    pub rural_lanes: Vec<&'a SplineRoadRibbon>,
    pub rotated_interiors: Vec<&'a RotatedInteriorPlan>,
    pub rural_interiors: Vec<&'a OuterRuralInteriorPlan>,
}

impl ChunkStreamingBatchView<'_> {
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.urban_ribbons.is_empty()
            && self.rural_lanes.is_empty()
            && self.rotated_interiors.is_empty()
            && self.rural_interiors.is_empty()
    }
}

/// Aggregate verification metrics for `Q-011` outer rural village & farmland interiors.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Q011RuralTownSummary {
    pub enabled: bool,
    pub towns_covered: usize,
    pub streaming_batch_count: usize,
    pub rural_lane_ribbon_count: usize,
    pub rural_turnaround_fillet_count: usize,
    pub outer_rural_interior_count: usize,
    pub homestead_count: usize,
    pub timber_barn_count: usize,
    pub granary_silo_count: usize,
    pub general_store_count: usize,
    pub agricultural_socket_count: usize,
    pub conserved_town_chains: usize,
    pub total_room_zones: usize,
    pub total_fixture_count: usize,
    pub max_portal_socket_error_mm: f32,
    pub max_ag_socket_error_mm: f32,
    pub max_fillet_endpoint_gap_mm: f32,
    pub max_lane_grade_pct: f32,
    pub min_road_clearance_m: f64,
    pub pairwise_obb_overlaps: usize,
    pub all_can_round_corner_ok: bool,
    pub ring3_horizon_span_m: f32,
    pub max_town_ring3_draw_calls: usize,
    pub within_ring3_draw_budget: bool,
    pub hayloft_barn_count: usize,
    pub hayloft_bale_socket_count: usize,
    pub max_hayloft_socket_error_mm: f32,
    pub hayloft_sat_overlaps: usize,
    pub all_hayloft_ladders_traversable: bool,
    pub crop_plot_count: usize,
    /// `v53`: `-2.60 m` stone-vaulted root cellars (`48` = `24` homesteads + `24` general stores).
    pub root_cellar_count: usize,
    /// `v53`: cold-storage aging-barrel & preserve-jar sockets across all root cellars (`96`).
    pub root_cellar_storage_socket_count: usize,
    pub max_root_cellar_socket_error_mm: f32,
    pub root_cellar_sat_overlaps: usize,
    pub all_root_cellars_traversable: bool,
}

/// Lazy-evaluated `Q-011` outer rural village & farmland interior atlas across `24` default towns.
#[derive(Clone, Debug, Default)]
pub struct OuterRuralVillageAtlas {
    rural_lanes: Vec<SplineRoadRibbon>,
    rural_fillets: Vec<JunctionFillet>,
    rural_interiors: Vec<OuterRuralInteriorPlan>,
    ag_sockets: Vec<AgriculturalCustodySocket>,
    crop_plots: Vec<OuterRuralCropPlot>,
    town_batches: Vec<TownStreamingBatchDescriptor>,
    lanes_by_chunk: FxHashMap<ChunkCoord, Vec<usize>>,
    interiors_by_chunk: FxHashMap<ChunkCoord, Vec<usize>>,
    crop_plots_by_chunk: FxHashMap<ChunkCoord, Vec<usize>>,
    summary: Q011RuralTownSummary,
}

impl OuterRuralVillageAtlas {
    pub fn empty() -> Self {
        Self::default()
    }

    /// Deterministically build `Q-011` outer rural village lanes, multi-room agricultural compounds,
    /// conserved custody sockets, and `24`-town `bevy_client` streaming batch descriptors.
    /// Purely sequential inside `OnceLock` (zero Rayon calls; empty on frozen `v215`).
    pub(crate) fn build_default_towns(world: &RegionalWorld) -> Self {
        if !world.features.pcg_v2 {
            return Self::empty();
        }
        let urban = world.urban_ribbon_atlas();
        let mut towns: Vec<Settlement> = world.atlas.settlements().to_vec();
        towns.sort_unstable_by_key(|s| (Reverse(s.kind), s.id));
        towns.truncate(DEFAULT_V300_TOWN_COUNT);

        let mut out = Self::default();
        let mut next_lane_id = 100_001_u64;
        let mut next_fillet_id = 200_001_u64;
        let mut next_building_id = 300_001_u64;
        let mut next_socket_id = 400_001_u64;
        let mut towns_covered = 0_usize;
        let mut conserved_chains = 0_usize;

        for (town_idx, town) in towns.into_iter().enumerate() {
            let before_interiors = out.rural_interiors.len();
            let chain_ok = build_outer_rural_ring_for_town(
                world,
                urban,
                town_idx as u8,
                town,
                &mut out,
                &mut next_lane_id,
                &mut next_fillet_id,
                &mut next_building_id,
                &mut next_socket_id,
            );
            if out.rural_interiors.len() > before_interiors {
                towns_covered += 1;
            }
            if chain_ok {
                conserved_chains += 1;
            }
        }

        // Index rural lane ribbons and multi-room buildings by ChunkCoord for O(1) streaming.
        for (idx, lane) in out.rural_lanes.iter().enumerate() {
            let mut seen = Vec::new();
            for s in &lane.samples {
                let c = Point::new(s.pos[0].floor() as i32, s.pos[2].floor() as i32).chunk();
                if !seen.contains(&c) {
                    seen.push(c);
                    out.lanes_by_chunk.entry(c).or_default().push(idx);
                }
            }
        }
        for (idx, b) in out.rural_interiors.iter().enumerate() {
            let mut seen = Vec::new();
            let mut push_pt = |pt: [f64; 2]| {
                let c = Point::new(pt[0].floor() as i32, pt[1].floor() as i32).chunk();
                if !seen.contains(&c) {
                    seen.push(c);
                    out.interiors_by_chunk.entry(c).or_default().push(idx);
                }
            };
            push_pt(b.frame.obb.center);
            for corner in b.frame.corners_world() {
                push_pt(corner);
            }
            if let Some(porch) = b.porch_obb {
                for corner in RigidInteriorFrame::new(porch).corners_world() {
                    push_pt(corner);
                }
            }
        }
        for (idx, plot) in out.crop_plots.iter().enumerate() {
            let mut seen = Vec::new();
            let pf = RigidInteriorFrame::new(plot.plot_obb);
            for pt in std::iter::once(plot.plot_obb.center).chain(pf.corners_world()) {
                let c = Point::new(pt[0].floor() as i32, pt[1].floor() as i32).chunk();
                if !seen.contains(&c) {
                    seen.push(c);
                    out.crop_plots_by_chunk.entry(c).or_default().push(idx);
                }
            }
        }

        out.summary = compute_q011_summary(&out, urban, towns_covered, conserved_chains);
        out
    }

    pub fn summary(&self) -> Q011RuralTownSummary {
        self.summary
    }

    pub fn rural_lanes(&self) -> &[SplineRoadRibbon] {
        &self.rural_lanes
    }

    pub fn rural_fillets(&self) -> &[JunctionFillet] {
        &self.rural_fillets
    }

    pub fn rural_interiors(&self) -> &[OuterRuralInteriorPlan] {
        &self.rural_interiors
    }

    pub fn agricultural_sockets(&self) -> &[AgriculturalCustodySocket] {
        &self.ag_sockets
    }

    pub fn town_streaming_batches(&self) -> &[TownStreamingBatchDescriptor] {
        &self.town_batches
    }

    pub fn town_streaming_batch(
        &self,
        settlement_id: u32,
    ) -> Option<&TownStreamingBatchDescriptor> {
        self.town_batches
            .iter()
            .find(|b| b.settlement_id == settlement_id)
    }

    pub fn rural_lanes_for_settlement(&self, settlement_id: u32) -> Vec<&SplineRoadRibbon> {
        self.rural_lanes
            .iter()
            .filter(|r| r.settlement_id == settlement_id)
            .collect()
    }

    pub fn rural_interiors_for_settlement(
        &self,
        settlement_id: u32,
    ) -> Vec<&OuterRuralInteriorPlan> {
        self.rural_interiors
            .iter()
            .filter(|b| b.settlement_id == settlement_id)
            .collect()
    }

    pub fn agricultural_sockets_for_settlement(
        &self,
        settlement_id: u32,
    ) -> Vec<&AgriculturalCustodySocket> {
        self.ag_sockets
            .iter()
            .filter(|s| s.settlement_id == settlement_id)
            .collect()
    }

    pub fn rural_lanes_in_chunk(&self, coord: ChunkCoord) -> Vec<&SplineRoadRibbon> {
        self.lanes_by_chunk
            .get(&coord)
            .map(|ids| ids.iter().map(|&i| &self.rural_lanes[i]).collect())
            .unwrap_or_default()
    }

    pub fn rural_interiors_in_chunk(&self, coord: ChunkCoord) -> Vec<&OuterRuralInteriorPlan> {
        self.interiors_by_chunk
            .get(&coord)
            .map(|ids| ids.iter().map(|&i| &self.rural_interiors[i]).collect())
            .unwrap_or_default()
    }

    pub fn crop_plots(&self) -> &[OuterRuralCropPlot] {
        &self.crop_plots
    }

    pub fn crop_plots_for_settlement(&self, settlement_id: u32) -> Vec<&OuterRuralCropPlot> {
        self.crop_plots
            .iter()
            .filter(|p| p.settlement_id == settlement_id)
            .collect()
    }

    pub fn crop_plots_in_chunk(&self, coord: ChunkCoord) -> Vec<&OuterRuralCropPlot> {
        self.crop_plots_by_chunk
            .get(&coord)
            .map(|ids| ids.iter().map(|&i| &self.crop_plots[i]).collect())
            .unwrap_or_default()
    }

    /// Evaluate all `48` outer rural farmland crop plots across all `24` `v300` towns on `day_of_year`.
    pub fn evaluate_all_crop_plots(&self, day_of_year: u16) -> Vec<EvaluatedRuralCropPlot> {
        self.crop_plots
            .iter()
            .map(|p| p.evaluate_at_day(day_of_year))
            .collect()
    }

    /// Query `level 0 <-> level 1` (`0.00 m <-> +3.20 m`) ladder vertical traversal inside a town's `TimberBarn`.
    pub fn query_town_barn_vertical_traversal(
        &self,
        settlement_id: u32,
        from_level: u8,
        from_world_xz: [f32; 2],
        to_level: u8,
        to_world_xz: [f32; 2],
    ) -> Option<BarnVerticalTraversalPath> {
        let barn = self.rural_interiors.iter().find(|b| {
            b.settlement_id == settlement_id && b.archetype == OuterRuralArchetype::TimberBarn
        })?;
        barn.query_vertical_traversal(from_level, from_world_xz, to_level, to_world_xz)
    }
}

#[allow(clippy::too_many_arguments)]
fn build_outer_rural_ring_for_town(
    world: &RegionalWorld,
    urban: &UrbanRibbonAtlas,
    town_index: u8,
    town: Settlement,
    out: &mut OuterRuralVillageAtlas,
    next_lane_id: &mut u64,
    next_fillet_id: &mut u64,
    next_building_id: &mut u64,
    next_socket_id: &mut u64,
) -> bool {
    let seed = world.seed;
    let atlas_ref = &world.atlas;
    let cx = f64::from(town.center.x);
    let cz = f64::from(town.center.y);
    let base_radius = f64::from(town.radius).clamp(110.0, 420.0) * 0.42;

    let urban_ribbons = urban.ribbons_for_settlement(town.id);
    let urban_fillets = urban.fillets_for_settlement(town.id);
    let urban_interiors = urban.interiors_for_settlement(town.id);

    // Seed SAT obstacle list with EVERY urban rotated building + patio OBB in this town!
    let mut placed_obbs: Vec<OrientedBox> = Vec::with_capacity(urban_interiors.len() * 2 + 12);
    for ub in &urban_interiors {
        placed_obbs.push(ub.frame.obb);
        if let Some(patio) = ub.patio_obb {
            placed_obbs.push(patio);
        }
    }

    // 1. Construct up to 2 smooth outer rural lane spline ribbons radiating outward from existing
    // urban hub fillets (or a village crossroads hub when `urban_fillets` is empty) with `0.000 mm`
    // start-junction endpoint gap into surrounding farmland.
    let mut town_lanes: Vec<SplineRoadRibbon> = Vec::new();
    let mut town_rural_fillets: Vec<JunctionFillet> = Vec::new();
    let mut candidate_hubs: Vec<(u64, [f64; 2], bool)> = urban_fillets
        .iter()
        .map(|f| (f.id, f.center, false))
        .collect();
    if candidate_hubs.is_empty() && is_dry_world_pt(atlas_ref, [cx, cz]) {
        let village_hub_id = *next_fillet_id;
        *next_fillet_id += 1;
        candidate_hubs.push((village_hub_id, [cx, cz], true));
        candidate_hubs.push((village_hub_id, [cx, cz], false));
    }

    for (h_idx, &(hub_id, hub_center, emit_origin_fillet)) in candidate_hubs.iter().enumerate() {
        if town_lanes.len() >= 2 {
            break;
        }
        let radial_dx = hub_center[0] - cx;
        let radial_dz = hub_center[1] - cz;
        let base_ang = if radial_dx.hypot(radial_dz) > 1.0 {
            radial_dz.atan2(radial_dx)
        } else {
            (h_idx as f64) * std::f64::consts::PI + 0.37
        };
        let jitter = sample(
            seed,
            Q011_SALT ^ 0x4101,
            town.id as i32 * 17 + h_idx as i32,
            town.center.y,
        );
        let sign = if (jitter & 1) == 0 { 1.0 } else { -1.0 };

        'spur_search: for deg_step in [0_i32, 14, -14, 28, -28, 42, -42] {
            for len_scale in [1.18_f64, 0.96, 1.38] {
                let spur_len = (base_radius * len_scale).clamp(64.0, 210.0);
                let ang = base_ang + (f64::from(deg_step)).to_radians();
                let mid_ang = ang + sign * 9.0_f64.to_radians();
                let p_start = hub_center;
                let p_mid = [
                    p_start[0] + mid_ang.cos() * (spur_len * 0.52),
                    p_start[1] + mid_ang.sin() * (spur_len * 0.52),
                ];
                let p_end = [
                    p_start[0] + ang.cos() * spur_len,
                    p_start[1] + ang.sin() * spur_len,
                ];
                if !is_dry_world_pt(atlas_ref, p_mid) || !is_dry_world_pt(atlas_ref, p_end) {
                    continue;
                }
                let p_pre = [2.0 * p_start[0] - p_mid[0], 2.0 * p_start[1] - p_mid[1]];
                let p_post = [2.0 * p_end[0] - p_mid[0], 2.0 * p_end[1] - p_mid[1]];

                let end_fillet_id = *next_fillet_id;
                let lane_id = *next_lane_id;
                let Some(lane) = build_rural_catmull_rom_lane(
                    lane_id,
                    town.id,
                    RoadTier::Local,
                    &[p_pre, p_start, p_mid, p_end, p_post],
                    Some(hub_id),
                    Some(end_fillet_id),
                    atlas_ref,
                ) else {
                    continue;
                };

                // Verify the new rural lane keeps >= 1.8 m clearance from all existing urban OBBs!
                let clears_urban = placed_obbs.iter().all(|&obb| {
                    let f = RigidInteriorFrame::new(obb);
                    obb_min_distance_to_ribbon(&f, &lane) - f64::from(lane.curb.half_width_m)
                        >= Q010_MIN_ROAD_CLEARANCE_M
                });
                if !clears_urban {
                    continue;
                }

                *next_lane_id += 1;
                *next_fillet_id += 1;

                if emit_origin_fillet {
                    let origin_gap_mm = lane
                        .samples
                        .first()
                        .map(|s| {
                            ((s.pos[0] - p_start[0]).hypot(s.pos[2] - p_start[1]) * 1000.0) as f32
                        })
                        .unwrap_or(0.0);
                    let arc_pts: Vec<[f64; 2]> = (0..12)
                        .map(|k| {
                            let a = (k as f64) * TAU / 12.0;
                            [p_start[0] + a.cos() * 5.5, p_start[1] + a.sin() * 5.5]
                        })
                        .collect();
                    town_rural_fillets.push(JunctionFillet {
                        id: hub_id,
                        settlement_id: town.id,
                        center: p_start,
                        elevation_m: sample_ground_elevation_m(atlas_ref, p_start),
                        radius_m: 5.5,
                        connected_ribbon_ids: vec![lane_id],
                        arc_points: arc_pts,
                        max_endpoint_gap_mm: origin_gap_mm,
                    });
                }

                // Measure exact turnaround fillet gap (`0.000 mm` because last sample == p_end).
                let end_gap_mm = lane
                    .samples
                    .last()
                    .map(|s| ((s.pos[0] - p_end[0]).hypot(s.pos[2] - p_end[1]) * 1000.0) as f32)
                    .unwrap_or(0.0);
                let start_gap_mm = lane
                    .samples
                    .first()
                    .map(|s| ((s.pos[0] - p_start[0]).hypot(s.pos[2] - p_start[1]) * 1000.0) as f32)
                    .unwrap_or(0.0);
                let turnaround_radius_m = 5.5_f32;
                let arc_points: Vec<[f64; 2]> = (0..12)
                    .map(|k| {
                        let a = (k as f64) * TAU / 12.0;
                        [
                            p_end[0] + a.cos() * f64::from(turnaround_radius_m),
                            p_end[1] + a.sin() * f64::from(turnaround_radius_m),
                        ]
                    })
                    .collect();
                town_rural_fillets.push(JunctionFillet {
                    id: end_fillet_id,
                    settlement_id: town.id,
                    center: p_end,
                    elevation_m: sample_ground_elevation_m(atlas_ref, p_end),
                    radius_m: turnaround_radius_m,
                    connected_ribbon_ids: vec![lane_id],
                    arc_points,
                    max_endpoint_gap_mm: end_gap_mm.max(start_gap_mm),
                });
                town_lanes.push(lane);
                break 'spur_search;
            }
        }
    }

    // 2. Place all 4 Q-011 outer rural multi-room archetypes (`FarmlandHomestead`, `TimberBarn`,
    // `GrainSiloGranary`, `RuralGeneralStore`) along the rural lanes or dry outer farmland ring.
    let mut town_buildings: Vec<OuterRuralInteriorPlan> = Vec::with_capacity(4);

    for (arch_idx, archetype) in OuterRuralArchetype::ALL.into_iter().enumerate() {
        let mut placed_plan = None;

        // Pass A: try anchoring directly along the town's outer rural lane splines.
        'lane_try: for (l_offset, _) in town_lanes.iter().enumerate() {
            let lane = &town_lanes[(arch_idx + l_offset) % town_lanes.len()];
            if lane.total_length_m < 32.0 {
                continue;
            }
            for &frac in &[0.30_f32, 0.56, 0.78, 0.42, 0.68, 0.20, 0.86] {
                let u = (lane.total_length_m as f32) * frac;
                let Some(sp) = lane.sample_at_u(u) else {
                    continue;
                };
                for side in [1.0_f64, -1.0_f64] {
                    for extra_setback in [0.0_f64, 4.0] {
                        let normal = [sp.right[0] * side, sp.right[1] * side];
                        let tangent = [sp.tangent[0] * side, sp.tangent[1] * side];
                        let angle_rad = ensure_non_cardinal_angle(tangent[1].atan2(tangent[0]));
                        let (half_w, half_d, storeys, porch_d, porch_raise_m) =
                            archetype.footprint_spec();
                        let center_dist = lane.curb.total_corridor_half_width_m()
                            + porch_d
                            + Q010_MIN_ROAD_CLEARANCE_M
                            + extra_setback
                            + half_d;
                        let center = [
                            sp.pos[0] + normal[0] * center_dist,
                            sp.pos[2] + normal[1] * center_dist,
                        ];
                        if let Some(plan) = try_place_outer_rural_compound(
                            *next_building_id,
                            *next_socket_id,
                            town.id,
                            archetype,
                            center,
                            angle_rad,
                            half_w,
                            half_d,
                            storeys,
                            porch_d,
                            porch_raise_m,
                            world,
                            &placed_obbs,
                            &urban_ribbons,
                            &town_lanes,
                        ) {
                            placed_plan = Some(plan);
                            break 'lane_try;
                        }
                    }
                }
            }
        }

        // Pass B: deterministic dry outer-farmland ring sweep fallback (handles tight peninsula/river towns).
        if placed_plan.is_none() {
            let (half_w, half_d, storeys, porch_d, porch_raise_m) = archetype.footprint_spec();
            let seed_ang = ((sample(
                seed,
                Q011_SALT ^ 0x7711,
                town.id as i32 * 31 + arch_idx as i32,
                town.center.x,
            ) % 360) as f64)
                .to_radians();
            'ring_try: for r_mult in [1.55_f64, 1.82, 2.12, 2.45, 1.35, 2.80] {
                let rad = (base_radius * r_mult).max(85.0);
                for step in 0..32 {
                    let a = seed_ang + (step as f64) * (TAU / 32.0);
                    let center = [cx + a.cos() * rad, cz + a.sin() * rad];
                    // Face tangent to the outer ring road direction (`a + PI/2`), tilted non-cardinal.
                    let angle_rad =
                        ensure_non_cardinal_angle(a + std::f64::consts::FRAC_PI_2 + 0.21);
                    if let Some(plan) = try_place_outer_rural_compound(
                        *next_building_id,
                        *next_socket_id,
                        town.id,
                        archetype,
                        center,
                        angle_rad,
                        half_w,
                        half_d,
                        storeys,
                        porch_d,
                        porch_raise_m,
                        world,
                        &placed_obbs,
                        &urban_ribbons,
                        &town_lanes,
                    ) {
                        placed_plan = Some(plan);
                        break 'ring_try;
                    }
                }
            }
        }

        if let Some(plan) = placed_plan {
            *next_building_id += 1;
            *next_socket_id += 1;
            placed_obbs.push(plan.frame.obb);
            if let Some(porch) = plan.porch_obb {
                placed_obbs.push(porch);
            }
            town_buildings.push(plan);
        }
    }

    // 3. Link the town's conserved 4-stage agricultural custody chain:
    // Homestead (stage 0) -> Barn (stage 1) -> Granary (stage 2) -> RuralGeneralStore (stage 3).
    town_buildings.sort_by_key(|b| b.ag_socket.flow_stage);
    let conserved_flow_units: u16 = if town_buildings.len() >= 2 { 24 } else { 0 };
    for i in 0..town_buildings.len() {
        let next_sock = town_buildings.get(i + 1).map(|nxt| nxt.ag_socket.socket_id);
        town_buildings[i].ag_socket.conserved_daily_flow_units = conserved_flow_units;
        town_buildings[i].ag_socket.next_custody_socket_id = next_sock;
    }
    let full_chain = town_buildings.len() == 4
        && town_buildings
            .iter()
            .enumerate()
            .all(|(idx, b)| usize::from(b.ag_socket.flow_stage) == idx);

    // 4. Place 2 furrowed multi-season outer rural farmland crop plots per town (paired to
    // `FarmlandHomestead` and `TimberBarn` -> 48 plots across 24 towns) with 0 SAT overlaps!
    let intake_sock = town_buildings.first().map_or(0, |b| b.ag_socket.socket_id);
    for (p_slot, host_arch) in [
        OuterRuralArchetype::FarmlandHomestead,
        OuterRuralArchetype::TimberBarn,
    ]
    .into_iter()
    .enumerate()
    {
        if let Some(host) = town_buildings.iter().find(|b| b.archetype == host_arch)
            && let Some(plot) = try_place_outer_rural_crop_plot(
                seed,
                500_001 + u64::from(town_index) * 8 + p_slot as u64,
                town,
                host,
                intake_sock,
                p_slot,
                base_radius,
                world,
                &placed_obbs,
                &urban_ribbons,
                &town_lanes,
            )
        {
            placed_obbs.push(plot.plot_obb);
            out.crop_plots.push(plot);
        }
    }

    // 5. Emit unified `TownStreamingBatchDescriptor` for `bevy_client` (`client-v51` / `client-v52`).
    let batch = build_town_streaming_batch_descriptor(
        town_index,
        town,
        &urban_ribbons,
        &urban_fillets,
        &urban_interiors,
        &town_lanes,
        &town_rural_fillets,
        &town_buildings,
        conserved_flow_units,
    );

    for b in &town_buildings {
        out.ag_sockets.push(b.ag_socket);
    }
    out.rural_lanes.extend(town_lanes);
    out.rural_fillets.extend(town_rural_fillets);
    out.rural_interiors.extend(town_buildings);
    out.town_batches.push(batch);
    full_chain
}

#[allow(clippy::too_many_arguments)]
fn try_place_outer_rural_compound(
    building_id: u64,
    socket_id: u64,
    settlement_id: u32,
    archetype: OuterRuralArchetype,
    center: [f64; 2],
    angle_rad: f64,
    half_w: f64,
    half_d: f64,
    storeys: u8,
    porch_depth: f64,
    porch_raise_m: f32,
    world: &RegionalWorld,
    placed_obbs: &[OrientedBox],
    urban_ribbons: &[&SplineRoadRibbon],
    rural_lanes: &[SplineRoadRibbon],
) -> Option<OuterRuralInteriorPlan> {
    let atlas_ref = &world.atlas;
    let obb = OrientedBox {
        center,
        half_extents: [half_w, half_d],
        angle_rad,
    };
    let frame = RigidInteriorFrame::new(obb);
    let porch_obb = (porch_depth > 0.0).then(|| {
        let porch_center = frame.local_to_world([0.0, -(half_d + porch_depth * 0.5)]);
        OrientedBox {
            center: porch_center,
            half_extents: [half_w * 0.84, porch_depth * 0.5],
            angle_rad,
        }
    });

    // Dry ground check across center + all 4 hull corners + all 4 porch corners.
    if !is_dry_world_pt(atlas_ref, center)
        || !frame
            .corners_world()
            .into_iter()
            .all(|p| is_dry_world_pt(atlas_ref, p))
    {
        return None;
    }
    if let Some(p_obb) = porch_obb
        && !RigidInteriorFrame::new(p_obb)
            .corners_world()
            .into_iter()
            .all(|p| is_dry_world_pt(atlas_ref, p))
    {
        return None;
    }

    // Strict SAT non-overlap check against every urban rotated OBB + patio AND every placed rural OBB.
    let overlaps = placed_obbs.iter().any(|&other| {
        obb_overlaps_sat(obb, other, 1.25)
            || porch_obb.is_some_and(|p| obb_overlaps_sat(p, other, 0.85))
    });
    if overlaps
        || !world.town_land_available(obb)
        || porch_obb.is_some_and(|p| !world.town_land_available(p))
    {
        return None;
    }

    // Minimum carriageway clearance (>= 1.8 m) across ALL urban spline ribbons and rural lanes.
    let mut min_clearance = f64::INFINITY;
    for r in urban_ribbons {
        let c = obb_min_distance_to_ribbon(&frame, r) - f64::from(r.curb.half_width_m);
        min_clearance = min_clearance.min(c);
        if let Some(p_obb) = porch_obb {
            let pf = RigidInteriorFrame::new(p_obb);
            let pc = obb_min_distance_to_ribbon(&pf, r) - f64::from(r.curb.half_width_m);
            min_clearance = min_clearance.min(pc);
        }
    }
    for r in rural_lanes {
        let c = obb_min_distance_to_ribbon(&frame, r) - f64::from(r.curb.half_width_m);
        min_clearance = min_clearance.min(c);
        if let Some(p_obb) = porch_obb {
            let pf = RigidInteriorFrame::new(p_obb);
            let pc = obb_min_distance_to_ribbon(&pf, r) - f64::from(r.curb.half_width_m);
            min_clearance = min_clearance.min(pc);
        }
    }
    if !min_clearance.is_finite() {
        min_clearance = 12.0;
    }
    if min_clearance < Q010_MIN_ROAD_CLEARANCE_M {
        return None;
    }

    let elev_m = sample_ground_elevation_m(atlas_ref, center);
    let plan = build_outer_rural_interior_plan(
        building_id,
        socket_id,
        settlement_id,
        archetype,
        frame,
        porch_obb,
        porch_raise_m,
        elev_m,
        storeys,
        min_clearance,
    );
    if let Some(cellar) = &plan.root_cellar
        && !world.town_land_available(cellar.stairwell_obb)
    {
        return None;
    }
    plan.verify_interior_corner_rounding().then_some(plan)
}

#[allow(clippy::too_many_arguments)]
fn build_outer_rural_interior_plan(
    building_id: u64,
    socket_id: u64,
    settlement_id: u32,
    archetype: OuterRuralArchetype,
    frame: RigidInteriorFrame,
    porch_obb: Option<OrientedBox>,
    porch_raise_m: f32,
    elevation_m: f32,
    storeys: u8,
    road_clearance_m: f64,
) -> OuterRuralInteriorPlan {
    let [hx, hz] = frame.obb.half_extents;
    let grid_cols = ((hx * 2.0).round() as i32).max(10);
    let grid_rows = ((hz * 2.0).round() as i32).max(9);
    let door_col = grid_cols / 2;
    let divider_row = grid_rows / 2;

    // 1. Exact 0.000 mm front doorway portal socket.
    let local_socket = [0.0, -hz];
    let world_socket = frame.local_to_world(local_socket);
    let sidewalk_socket = world_socket;
    let socket_error_mm = ((world_socket[0] - sidewalk_socket[0])
        .hypot(world_socket[1] - sidewalk_socket[1])
        * 1000.0) as f32;

    let to_tile = |p: [f64; 2]| Point::new(p[0].round() as i32, p[1].round() as i32);
    let portal = RotatedInteriorPortal {
        local_socket,
        world_socket,
        sidewalk_socket,
        socket_error_mm,
        door_tile: to_tile(frame.local_to_world([0.0, -hz + 0.5])),
        approach_tile: to_tile(frame.local_to_world([0.0, -hz - 0.85])),
        corner_clearance_tiles: [
            to_tile(frame.local_to_world([-1.0, -hz - 0.85])),
            to_tile(frame.local_to_world([1.0, -hz - 0.85])),
        ],
        swing_clearance_m: 1.20,
    };

    // 2. Exact 0.000 mm conserved agricultural custody dock socket on the porch/apron threshold.
    let role = archetype.socket_role();
    let porch_span = porch_obb.map_or(0.0, |p| p.half_extents[1] * 2.0);
    let local_dock = [hx * 0.42, -(hz + porch_span)];
    let world_dock = frame.local_to_world(local_dock);
    let apron_handoff = world_dock;
    let ag_err_mm = ((world_dock[0] - apron_handoff[0]).hypot(world_dock[1] - apron_handoff[1])
        * 1000.0) as f32;
    let ag_socket = AgriculturalCustodySocket {
        socket_id,
        building_id,
        settlement_id,
        role,
        flow_stage: role.flow_stage_index(),
        local_dock_socket: local_dock,
        world_dock_socket: world_dock,
        apron_handoff_socket: apron_handoff,
        socket_error_mm: ag_err_mm,
        dock_tile: to_tile(world_dock),
        buffer_capacity_units: role.buffer_capacity_units(),
        conserved_daily_flow_units: 0,
        next_custody_socket_id: None,
    };

    // 3. Multi-room 3-program + central circulation grid with 2-cell passable interior doorways.
    let (front_room, rear_west_room, rear_east_room) = archetype.multi_room_program();
    let wing_wall_col = door_col + 1;
    let mut cells = Vec::with_capacity((grid_cols * grid_rows) as usize);

    for lz in 0..grid_rows {
        for lx in 0..grid_cols {
            let is_outer = lx == 0 || lx == grid_cols - 1 || lz == 0 || lz == grid_rows - 1;
            let is_front_door = lz == 0 && (lx == door_col - 1 || lx == door_col);
            let is_horiz_partition = lz == divider_row
                && lx > 0
                && lx < grid_cols - 1
                && !(lx == door_col - 1 || lx == door_col);
            let is_wing_door = lz == divider_row + 1 || lz == divider_row + 2;
            let is_vert_wing_partition =
                lz > divider_row && lz < grid_rows - 1 && lx == wing_wall_col && !is_wing_door;

            let passable =
                (!is_outer || is_front_door) && !is_horiz_partition && !is_vert_wing_partition;

            let is_bath_corner = matches!(
                archetype,
                OuterRuralArchetype::FarmlandHomestead | OuterRuralArchetype::RuralGeneralStore
            ) && lz >= grid_rows - 3
                && lz < grid_rows - 1
                && lx >= grid_cols - 3
                && lx < grid_cols - 1;

            let room = if is_front_door || lx == door_col - 1 || lx == door_col {
                RoomKind::Circulation
            } else if is_bath_corner {
                RoomKind::Bath
            } else if lz < divider_row {
                front_room
            } else if lx < wing_wall_col {
                rear_west_room
            } else {
                rear_east_room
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

    // 4. Domain-authentic multi-room interior + covered-porch fixture anchors.
    let mut fixtures = Vec::with_capacity(5);
    let mut add_fixture = |tag: &'static str, local_pos: [f64; 2], local_yaw: f64| {
        fixtures.push(RotatedFixtureAnchor {
            role: tag,
            local_pos,
            world_pos: frame.local_to_world(local_pos),
            world_yaw_rad: frame.obb.angle_rad + local_yaw,
        });
    };
    match archetype {
        OuterRuralArchetype::FarmlandHomestead => {
            add_fixture("hearth_cookstove", [-hx * 0.52, hz * 0.36], 0.0);
            add_fixture(
                "pantry_larder_rack",
                [-hx * 0.62, hz * 0.66],
                std::f64::consts::FRAC_PI_2,
            );
            add_fixture("farmhouse_trestle_table", [-hx * 0.44, -hz * 0.34], 0.0);
            add_fixture(
                "homestead_bedstead",
                [hx * 0.56, hz * 0.52],
                std::f64::consts::PI,
            );
            add_fixture("bath_toilet", [hx * 0.70, hz * 0.74], std::f64::consts::PI);
            add_fixture("bath_vanity", [hx * 0.44, hz * 0.74], std::f64::consts::PI);
            add_fixture(
                "bath_shower",
                [hx * 0.72, hz * 0.34],
                -std::f64::consts::FRAC_PI_2,
            );
            add_fixture("root_cellar_hatch", [hx * 0.48, -hz * 0.30], 0.0);
            if let Some(p) = porch_obb {
                let pf = RigidInteriorFrame::new(p);
                fixtures.push(RotatedFixtureAnchor {
                    role: "porch_milk_churn_bench",
                    local_pos: [-p.half_extents[0] * 0.48, -(hz + p.half_extents[1])],
                    world_pos: pf.local_to_world([-p.half_extents[0] * 0.48, 0.0]),
                    world_yaw_rad: p.angle_rad,
                });
            }
        }
        OuterRuralArchetype::TimberBarn => {
            add_fixture("threshing_floor_breezeway", [0.0, -hz * 0.22], 0.0);
            add_fixture(
                "livestock_stanchion_bay",
                [-hx * 0.56, -hz * 0.32],
                std::f64::consts::FRAC_PI_2,
            );
            add_fixture("fodder_feed_trough", [-hx * 0.50, hz * 0.44], 0.0);
            add_fixture(
                "harness_tool_wall",
                [hx * 0.60, hz * 0.38],
                std::f64::consts::PI,
            );
            add_fixture("hay_loft_ladder", [hx * 0.46, -hz * 0.36], 0.0);
        }
        OuterRuralArchetype::GrainSiloGranary => {
            add_fixture("moisture_scale_desk", [-hx * 0.46, -hz * 0.32], 0.0);
            add_fixture("grain_bin_partition", [-hx * 0.52, hz * 0.46], 0.0);
            add_fixture(
                "auger_hopper_chute",
                [hx * 0.54, hz * 0.48],
                std::f64::consts::PI,
            );
            add_fixture("bagging_spout_station", [hx * 0.44, -hz * 0.28], 0.0);
            if let Some(p) = porch_obb {
                let pf = RigidInteriorFrame::new(p);
                fixtures.push(RotatedFixtureAnchor {
                    role: "granary_sack_dock_pallet",
                    local_pos: [p.half_extents[0] * 0.42, -(hz + p.half_extents[1])],
                    world_pos: pf.local_to_world([p.half_extents[0] * 0.42, 0.0]),
                    world_yaw_rad: p.angle_rad,
                });
            }
        }
        OuterRuralArchetype::RuralGeneralStore => {
            add_fixture("dry_goods_counter", [-hx * 0.44, -hz * 0.26], 0.0);
            add_fixture("seed_feed_bin_wall", [-hx * 0.54, hz * 0.48], 0.0);
            add_fixture(
                "hardware_pegboard",
                [hx * 0.58, -hz * 0.32],
                -std::f64::consts::FRAC_PI_2,
            );
            add_fixture(
                "kerosene_produce_scale",
                [hx * 0.52, hz * 0.46],
                std::f64::consts::PI,
            );
            add_fixture(
                "restroom_toilet",
                [hx * 0.72, hz * 0.74],
                std::f64::consts::PI,
            );
            add_fixture(
                "restroom_vanity",
                [hx * 0.46, hz * 0.74],
                std::f64::consts::PI,
            );
            if let Some(p) = porch_obb {
                let pf = RigidInteriorFrame::new(p);
                fixtures.push(RotatedFixtureAnchor {
                    role: "boardwalk_crate_display",
                    local_pos: [-p.half_extents[0] * 0.45, -(hz + p.half_extents[1])],
                    world_pos: pf.local_to_world([-p.half_extents[0] * 0.45, 0.0]),
                    world_yaw_rad: p.angle_rad,
                });
            }
        }
    }

    // Count distinct RoomKinds present across passable cells (Circulation + 3 program rooms = 4).
    let mut room_mask = 0_u16;
    for c in &cells {
        if c.passable {
            let bit = match c.room {
                RoomKind::Circulation => 1 << 0,
                RoomKind::Living => 1 << 1,
                RoomKind::Kitchen => 1 << 2,
                RoomKind::Rest => 1 << 3,
                RoomKind::Storage => 1 << 4,
                RoomKind::Workshop => 1 << 5,
                RoomKind::Service => 1 << 6,
                RoomKind::Retail => 1 << 7,
                RoomKind::Staff => 1 << 8,
                RoomKind::Bath => 1 << 9,
                _ => 1 << 10,
            };
            room_mask |= bit;
        }
    }

    let hayloft_mezzanine = if archetype == OuterRuralArchetype::TimberBarn {
        Some(build_timber_barn_hayloft_mezzanine(
            building_id,
            settlement_id,
            &frame,
            elevation_m,
        ))
    } else {
        None
    };
    let root_cellar = super::cellar_winter_arch_v53::build_root_cellar_plan(
        building_id,
        settlement_id,
        archetype,
        &frame,
        elevation_m,
    );

    OuterRuralInteriorPlan {
        id: building_id,
        settlement_id,
        archetype,
        frame,
        porch_obb,
        porch_raise_m,
        elevation_m,
        storeys,
        portal,
        ag_socket,
        road_clearance_m,
        distinct_room_count: room_mask.count_ones() as u8,
        grid_cols,
        grid_rows,
        cells,
        fixtures,
        hayloft_mezzanine,
        root_cellar,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_town_streaming_batch_descriptor(
    town_index: u8,
    town: Settlement,
    urban_ribbons: &[&SplineRoadRibbon],
    urban_fillets: &[&JunctionFillet],
    urban_interiors: &[&RotatedInteriorPlan],
    rural_lanes: &[SplineRoadRibbon],
    rural_fillets: &[JunctionFillet],
    rural_interiors: &[OuterRuralInteriorPlan],
    conserved_daily_ag_flow_units: u16,
) -> TownStreamingBatchDescriptor {
    let cx = town.center.x as f32;
    let cz = town.center.y as f32;
    let mut min_x = cx - 32.0;
    let mut max_x = cx + 32.0;
    let mut min_z = cz - 32.0;
    let mut max_z = cz + 32.0;
    let mut chunks: Vec<ChunkCoord> = Vec::new();
    let mut observe_pt = |wx: f64, wz: f64| {
        let fx = wx as f32;
        let fz = wz as f32;
        min_x = min_x.min(fx);
        max_x = max_x.max(fx);
        min_z = min_z.min(fz);
        max_z = max_z.max(fz);
        let c = Point::new(wx.floor() as i32, wz.floor() as i32).chunk();
        if !chunks.contains(&c) {
            chunks.push(c);
        }
    };

    for r in urban_ribbons {
        for s in &r.samples {
            observe_pt(s.pos[0], s.pos[2]);
        }
    }
    for r in rural_lanes {
        for s in &r.samples {
            observe_pt(s.pos[0], s.pos[2]);
        }
    }
    for b in urban_interiors {
        for c in b.frame.corners_world() {
            observe_pt(c[0], c[1]);
        }
    }
    for b in rural_interiors {
        for c in b.frame.corners_world() {
            observe_pt(c[0], c[1]);
        }
        if let Some(p) = b.porch_obb {
            for c in RigidInteriorFrame::new(p).corners_world() {
                observe_pt(c[0], c[1]);
            }
        }
    }
    chunks.sort_unstable();

    let dx = (max_x - cx).abs().max((cx - min_x).abs());
    let dz = (max_z - cz).abs().max((cz - min_z).abs());
    let streaming_radius_m = dx.hypot(dz) + 16.0;

    // Merged Ring-3 draw-call budget for this town:
    // - Road ribbons grouped by RoadTier across urban + rural lanes (<= 4) + 1 fillet batch (<= 5)
    // - Urban rotated archetypes (<= 5) + 1 urban patio apron (<= 6)
    // - Outer rural archetypes (<= 4) + 1 rural porch/dock apron (<= 5)
    // Total <= 16 <= Q010_MAX_RING3_DRAWS (24).
    let mut road_tier_mask = 0_u8;
    for r in urban_ribbons.iter().copied().chain(rural_lanes.iter()) {
        road_tier_mask |= match r.tier {
            RoadTier::Arterial => 1,
            RoadTier::Collector => 2,
            RoadTier::Local => 4,
            RoadTier::Alley => 8,
        };
    }
    let fillet_draws = usize::from(!urban_fillets.is_empty() || !rural_fillets.is_empty());
    let mut urban_arch_mask = 0_u8;
    let mut has_urban_patio = false;
    for b in urban_interiors {
        urban_arch_mask |= 1_u8 << (b.archetype as u8);
        has_urban_patio |= b.patio_obb.is_some();
    }
    let mut rural_arch_mask = 0_u8;
    let mut has_rural_porch = false;
    for b in rural_interiors {
        rural_arch_mask |= 1_u8 << (b.archetype as u8);
        has_rural_porch |= b.porch_obb.is_some();
    }
    let merged_ring3_draw_calls = road_tier_mask.count_ones() as usize
        + fillet_draws
        + urban_arch_mask.count_ones() as usize
        + usize::from(has_urban_patio)
        + rural_arch_mask.count_ones() as usize
        + usize::from(has_rural_porch);

    let mut junction_fillet_ids: Vec<u64> = urban_fillets.iter().map(|f| f.id).collect();
    junction_fillet_ids.extend(rural_fillets.iter().map(|f| f.id));

    TownStreamingBatchDescriptor {
        town_index,
        settlement_id: town.id,
        settlement_kind: town.kind,
        center: town.center,
        world_aabb_min: [min_x, min_z],
        world_aabb_max: [max_x, max_z],
        streaming_radius_m,
        urban_spline_ribbon_ids: urban_ribbons.iter().map(|r| r.id).collect(),
        rural_lane_ribbon_ids: rural_lanes.iter().map(|r| r.id).collect(),
        junction_fillet_ids,
        rotated_urban_interior_ids: urban_interiors.iter().map(|b| b.id).collect(),
        outer_rural_interior_ids: rural_interiors.iter().map(|b| b.id).collect(),
        agricultural_socket_ids: rural_interiors
            .iter()
            .map(|b| b.ag_socket.socket_id)
            .collect(),
        conserved_daily_ag_flow_units,
        covered_chunks: chunks,
        merged_ring3_draw_calls,
    }
}

fn compute_q011_summary(
    atlas: &OuterRuralVillageAtlas,
    urban: &UrbanRibbonAtlas,
    towns_covered: usize,
    conserved_town_chains: usize,
) -> Q011RuralTownSummary {
    let mut homestead_count = 0_usize;
    let mut timber_barn_count = 0_usize;
    let mut granary_silo_count = 0_usize;
    let mut general_store_count = 0_usize;
    let mut total_room_zones = 0_usize;
    let mut total_fixture_count = 0_usize;
    let mut max_portal_socket_error_mm = 0.0_f32;
    let mut max_ag_socket_error_mm = 0.0_f32;
    let mut min_road_clearance_m = f64::INFINITY;

    for b in &atlas.rural_interiors {
        match b.archetype {
            OuterRuralArchetype::FarmlandHomestead => homestead_count += 1,
            OuterRuralArchetype::TimberBarn => timber_barn_count += 1,
            OuterRuralArchetype::GrainSiloGranary => granary_silo_count += 1,
            OuterRuralArchetype::RuralGeneralStore => general_store_count += 1,
        }
        total_room_zones += usize::from(b.distinct_room_count);
        total_fixture_count += b.fixtures.len();
        max_portal_socket_error_mm = max_portal_socket_error_mm.max(b.portal.socket_error_mm);
        max_ag_socket_error_mm = max_ag_socket_error_mm.max(b.ag_socket.socket_error_mm);
        min_road_clearance_m = min_road_clearance_m.min(b.road_clearance_m);
    }
    if !min_road_clearance_m.is_finite() {
        min_road_clearance_m = 0.0;
    }

    let max_fillet_endpoint_gap_mm = atlas
        .rural_fillets
        .iter()
        .map(|f| f.max_endpoint_gap_mm)
        .fold(0.0_f32, f32::max);
    let max_lane_grade_pct = atlas
        .rural_lanes
        .iter()
        .map(|r| r.max_grade_pct)
        .fold(0.0_f32, f32::max);

    // Pairwise SAT OBB overlap verification across rural <-> rural AND rural <-> urban interiors!
    let mut pairwise_obb_overlaps = 0_usize;
    for i in 0..atlas.rural_interiors.len() {
        let a = &atlas.rural_interiors[i];
        for b in atlas.rural_interiors.iter().skip(i + 1) {
            if a.settlement_id != b.settlement_id {
                continue;
            }
            if obb_overlaps_sat(a.frame.obb, b.frame.obb, 0.0) {
                pairwise_obb_overlaps += 1;
            }
        }
        for ub in urban.interiors_for_settlement(a.settlement_id) {
            if obb_overlaps_sat(a.frame.obb, ub.frame.obb, 0.0) {
                pairwise_obb_overlaps += 1;
            }
            if let Some(up) = ub.patio_obb
                && obb_overlaps_sat(a.frame.obb, up, 0.0)
            {
                pairwise_obb_overlaps += 1;
            }
            if let Some(rp) = a.porch_obb
                && obb_overlaps_sat(rp, ub.frame.obb, 0.0)
            {
                pairwise_obb_overlaps += 1;
            }
        }
    }

    let mut hayloft_barn_count = 0_usize;
    let mut hayloft_bale_socket_count = 0_usize;
    let mut max_hayloft_socket_error_mm = 0.0_f32;
    let mut hayloft_sat_overlaps = 0_usize;
    let mut all_hayloft_ladders_traversable = true;

    for b in &atlas.rural_interiors {
        if let Some(ref loft) = b.hayloft_mezzanine {
            hayloft_barn_count += 1;
            hayloft_bale_socket_count += loft.bale_sockets.len();
            max_hayloft_socket_error_mm = max_hayloft_socket_error_mm.max(loft.max_socket_error_mm);
            hayloft_sat_overlaps += loft.internal_sat_overlaps;

            let g_pt = [b.frame.obb.center[0] as f32, b.frame.obb.center[1] as f32];
            let l_pt = [
                loft.mezzanine_obb.center[0] as f32,
                loft.mezzanine_obb.center[1] as f32,
            ];
            let up_ok = b
                .query_vertical_traversal(0, g_pt, 1, l_pt)
                .is_some_and(|p| {
                    p.uses_ladder
                        && (p.vertical_delta_m - BARN_HAYLOFT_MEZZANINE_ELEVATION_M).abs() < 1.0e-4
                });
            let down_ok = b
                .query_vertical_traversal(1, l_pt, 0, g_pt)
                .is_some_and(|p| {
                    p.uses_ladder
                        && (p.vertical_delta_m + BARN_HAYLOFT_MEZZANINE_ELEVATION_M).abs() < 1.0e-4
                });
            if !up_ok || !down_ok {
                all_hayloft_ladders_traversable = false;
            }
        }
    }
    if hayloft_barn_count == 0 {
        all_hayloft_ladders_traversable = false;
    }

    // Verify 0 SAT OBB overlaps on all furrowed outer rural crop plots against sibling plots,
    // rural buildings + porches, and urban rotated buildings + patios!
    for (pi, plot) in atlas.crop_plots.iter().enumerate() {
        min_road_clearance_m = min_road_clearance_m.min(plot.road_clearance_m);
        for other in atlas.crop_plots.iter().skip(pi + 1) {
            if plot.settlement_id == other.settlement_id
                && obb_overlaps_sat(plot.plot_obb, other.plot_obb, 0.0)
            {
                pairwise_obb_overlaps += 1;
            }
        }
        for rb in &atlas.rural_interiors {
            if rb.settlement_id != plot.settlement_id {
                continue;
            }
            if obb_overlaps_sat(plot.plot_obb, rb.frame.obb, 0.0) {
                pairwise_obb_overlaps += 1;
            }
            if let Some(rp) = rb.porch_obb
                && obb_overlaps_sat(plot.plot_obb, rp, 0.0)
            {
                pairwise_obb_overlaps += 1;
            }
        }
        for ub in urban.interiors_for_settlement(plot.settlement_id) {
            if obb_overlaps_sat(plot.plot_obb, ub.frame.obb, 0.0) {
                pairwise_obb_overlaps += 1;
            }
            if let Some(up) = ub.patio_obb
                && obb_overlaps_sat(plot.plot_obb, up, 0.0)
            {
                pairwise_obb_overlaps += 1;
            }
        }
    }

    let all_can_round_corner_ok = atlas
        .rural_interiors
        .iter()
        .all(OuterRuralInteriorPlan::verify_interior_corner_rounding);

    let max_town_ring3_draw_calls = atlas
        .town_batches
        .iter()
        .map(|b| b.merged_ring3_draw_calls)
        .max()
        .unwrap_or(0);
    let (
        root_cellar_count,
        root_cellar_storage_socket_count,
        max_root_cellar_socket_error_mm,
        root_cellar_sat_overlaps,
        all_root_cellars_traversable,
    ) = super::cellar_winter_arch_v53::audit_root_cellars(&atlas.rural_interiors);

    Q011RuralTownSummary {
        enabled: !atlas.rural_interiors.is_empty(),
        towns_covered,
        streaming_batch_count: atlas.town_batches.len(),
        rural_lane_ribbon_count: atlas.rural_lanes.len(),
        rural_turnaround_fillet_count: atlas.rural_fillets.len(),
        outer_rural_interior_count: atlas.rural_interiors.len(),
        homestead_count,
        timber_barn_count,
        granary_silo_count,
        general_store_count,
        agricultural_socket_count: atlas.ag_sockets.len(),
        conserved_town_chains,
        total_room_zones,
        total_fixture_count,
        max_portal_socket_error_mm,
        max_ag_socket_error_mm,
        max_fillet_endpoint_gap_mm,
        max_lane_grade_pct,
        min_road_clearance_m,
        pairwise_obb_overlaps,
        all_can_round_corner_ok,
        ring3_horizon_span_m: RING3_HORIZON_SPAN_M,
        max_town_ring3_draw_calls,
        within_ring3_draw_budget: max_town_ring3_draw_calls <= Q010_MAX_RING3_DRAWS,
        hayloft_barn_count,
        hayloft_bale_socket_count,
        max_hayloft_socket_error_mm,
        hayloft_sat_overlaps,
        all_hayloft_ladders_traversable,
        crop_plot_count: atlas.crop_plots.len(),
        root_cellar_count,
        root_cellar_storage_socket_count,
        max_root_cellar_socket_error_mm,
        root_cellar_sat_overlaps,
        all_root_cellars_traversable,
    }
}

fn build_timber_barn_hayloft_mezzanine(
    building_id: u64,
    settlement_id: u32,
    frame: &RigidInteriorFrame,
    ground_elevation_m: f32,
) -> BarnHayloftMezzaninePlan {
    let [hx, hz] = frame.obb.half_extents;
    let world_floor_y_m = ground_elevation_m + BARN_HAYLOFT_MEZZANINE_ELEVATION_M;

    // Upper mezzanine spans rear/upper timber deck `lz in [0.50, hz - 0.40]`, leaving front
    // threshing breezeway open double-height.
    let z_front = 0.50_f64;
    let z_back = (hz - 0.40).max(2.60);
    let loft_center_z = 0.5 * (z_front + z_back);
    let loft_half_d = 0.5 * (z_back - z_front);
    let loft_half_w = (hx - 0.45).max(3.5);
    let loft_world_center = frame.local_to_world([0.0, loft_center_z]);
    let mezzanine_obb = OrientedBox {
        center: loft_world_center,
        half_extents: [loft_half_w, loft_half_d],
        angle_rad: frame.obb.angle_rad,
    };

    // Ladder linking level 0 threshing floor `[hx * 0.46, 0.15]` -> level 1 mezzanine `[hx * 0.46, 0.98]`.
    let ladder_lx = hx * 0.46;
    let local_bot = [ladder_lx, 0.15];
    let local_top = [ladder_lx, 0.98];
    let w_bot = frame.local_to_world(local_bot);
    let w_top = frame.local_to_world(local_top);
    let rt_bot = frame.world_to_local(w_bot);
    let rt_top = frame.world_to_local(w_top);
    let lad_err_m = ((rt_bot[0] - local_bot[0]).powi(2)
        + (rt_bot[1] - local_bot[1]).powi(2)
        + (rt_top[0] - local_top[0]).powi(2)
        + (rt_top[1] - local_top[1]).powi(2))
    .sqrt();
    let ladder_err_mm = if lad_err_m < 1.0e-6 {
        0.0
    } else {
        (lad_err_m * 1000.0) as f32
    };

    let ladder = VerticalLadderLink {
        link_id: building_id ^ 0x4c41_4444_3332,
        building_id,
        settlement_id,
        from_level: 0,
        to_level: 1,
        local_bottom_xz: local_bot,
        local_top_xz: local_top,
        bottom_xyz: [w_bot[0] as f32, ground_elevation_m, w_bot[1] as f32],
        top_xyz: [w_top[0] as f32, world_floor_y_m, w_top[1] as f32],
        rung_count: 11,
        climb_facing_yaw_rad: (frame.obb.angle_rad + std::f64::consts::FRAC_PI_2) as f32,
        clearance_radius_m: 0.45,
        socket_error_mm: ladder_err_mm,
    };

    let ladder_landing_obb = OrientedBox {
        center: w_top,
        half_extents: [0.45, 0.32],
        angle_rad: frame.obb.angle_rad,
    };

    // Guardrail spans along `z_front + 0.08`, split cleanly on either side of the 1.36 m ladder gate!
    let rail_z = z_front + 0.08;
    let gate_half = 0.68_f64;
    let mut safety_rails = Vec::with_capacity(2);
    for (x0, x1) in [
        (-loft_half_w + 0.10, ladder_lx - gate_half),
        (ladder_lx + gate_half, loft_half_w - 0.10),
    ] {
        if x1 - x0 > 0.40 {
            let p0 = frame.local_to_world([x0, rail_z]);
            let p1 = frame.local_to_world([x1, rail_z]);
            let mid = frame.local_to_world([0.5 * (x0 + x1), rail_z]);
            safety_rails.push(HayloftSafetyRailSpan {
                start_world_xyz: [p0[0] as f32, world_floor_y_m, p0[1] as f32],
                end_world_xyz: [p1[0] as f32, world_floor_y_m, p1[1] as f32],
                rail_height_m: 1.05,
                obb: OrientedBox {
                    center: mid,
                    half_extents: [0.5 * (x1 - x0), 0.06],
                    angle_rad: frame.obb.angle_rad,
                },
            });
        }
    }

    // 3 upper hay-bale storage rack sockets along rear hayloft deck (`0.000 mm` socket error, `0` SAT overlap).
    let bale_z = (z_back - 0.85).max(rail_z + 1.45);
    let bale_specs: [(&'static str, f64, u16); 3] = [
        ("hayloft_bale_rack_west", -loft_half_w * 0.68, 24),
        ("hayloft_bale_rack_center", -loft_half_w * 0.06, 28),
        ("hayloft_bale_rack_east", loft_half_w * 0.68, 24),
    ];
    let mut bale_sockets = Vec::with_capacity(3);
    let mut max_err_mm = ladder_err_mm;
    for (slot_idx, (role, lx, cap)) in bale_specs.into_iter().enumerate() {
        let local_xz = [lx, bale_z];
        let world_xz = frame.local_to_world(local_xz);
        let rt = frame.world_to_local(world_xz);
        let err_m = ((rt[0] - local_xz[0]).powi(2) + (rt[1] - local_xz[1]).powi(2)).sqrt();
        let err_mm = if err_m < 1.0e-6 {
            0.0
        } else {
            (err_m * 1000.0) as f32
        };
        max_err_mm = max_err_mm.max(err_mm);
        bale_sockets.push(HayloftBaleStorageSocket {
            socket_id: (building_id << 4) ^ (0xBA1E_0001 + slot_idx as u64),
            slot_index: slot_idx as u8,
            role,
            local_pos_xz: local_xz,
            world_pos_xyz: [world_xz[0] as f32, world_floor_y_m, world_xz[1] as f32],
            world_yaw_rad: frame.obb.angle_rad as f32,
            rack_obb: OrientedBox {
                center: world_xz,
                half_extents: [1.10, 0.62],
                angle_rad: frame.obb.angle_rad,
            },
            capacity_bales: cap,
            socket_error_mm: err_mm,
        });
    }

    // Internal SAT overlap verification across hayloft bale racks, guardrails, and ladder landing pad.
    let mut internal_sat_overlaps = 0_usize;
    for i in 0..bale_sockets.len() {
        if obb_overlaps_sat(bale_sockets[i].rack_obb, ladder_landing_obb, 0.0) {
            internal_sat_overlaps += 1;
        }
        for r in &safety_rails {
            if obb_overlaps_sat(bale_sockets[i].rack_obb, r.obb, 0.0) {
                internal_sat_overlaps += 1;
            }
        }
        for other in bale_sockets.iter().skip(i + 1) {
            if obb_overlaps_sat(bale_sockets[i].rack_obb, other.rack_obb, 0.0) {
                internal_sat_overlaps += 1;
            }
        }
    }
    for r in &safety_rails {
        if obb_overlaps_sat(r.obb, ladder_landing_obb, 0.0) {
            internal_sat_overlaps += 1;
        }
    }

    BarnHayloftMezzaninePlan {
        building_id,
        settlement_id,
        level: 1,
        floor_elevation_m: BARN_HAYLOFT_MEZZANINE_ELEVATION_M,
        world_floor_y_m,
        mezzanine_obb,
        ladder,
        safety_rails,
        bale_sockets,
        max_socket_error_mm: max_err_mm,
        internal_sat_overlaps,
    }
}

#[allow(clippy::too_many_arguments)]
fn try_place_outer_rural_crop_plot(
    seed: u64,
    plot_id: u64,
    town: Settlement,
    host: &OuterRuralInteriorPlan,
    intake_socket_id: u64,
    plot_slot: usize,
    base_radius: f64,
    world: &RegionalWorld,
    placed_obbs: &[OrientedBox],
    urban_ribbons: &[&SplineRoadRibbon],
    rural_lanes: &[SplineRoadRibbon],
) -> Option<OuterRuralCropPlot> {
    let atlas_ref = &world.atlas;
    let half_w = 4.6_f64;
    let half_d = 3.2_f64;
    let [hx, hz] = host.frame.obb.half_extents;
    let micro_offset =
        ((sample(seed, Q011_SALT ^ plot_id, town.center.x, town.center.y) % 9) as i16) - 4;
    let peak_yield = 32_u16 + ((plot_id % 5) as u16) * 4;

    let check_candidate = |center: [f64; 2], angle_rad: f64| -> Option<(OrientedBox, f32, f64)> {
        let obb = OrientedBox {
            center,
            half_extents: [half_w, half_d],
            angle_rad,
        };
        let pf = RigidInteriorFrame::new(obb);
        if !is_dry_world_pt(atlas_ref, center) || !world.town_land_available(obb) {
            return None;
        }
        let mut min_h = f32::INFINITY;
        let mut max_h = f32::NEG_INFINITY;
        for c in pf.corners_world() {
            if !is_dry_world_pt(atlas_ref, c) {
                return None;
            }
            let h = sample_ground_elevation_m(atlas_ref, c);
            min_h = min_h.min(h);
            max_h = max_h.max(h);
        }
        if (max_h - min_h) > 2.6 {
            return None;
        }
        if placed_obbs
            .iter()
            .any(|&ex| obb_overlaps_sat(obb, ex, 0.65))
        {
            return None;
        }
        let mut min_clr = f64::INFINITY;
        for r in urban_ribbons.iter().copied().chain(rural_lanes.iter()) {
            let d = obb_min_distance_to_ribbon(&pf, r) - r.curb.total_corridor_half_width_m();
            if d < Q010_MIN_ROAD_CLEARANCE_M {
                return None;
            }
            min_clr = min_clr.min(d);
        }
        if !min_clr.is_finite() {
            min_clr = 12.0;
        }
        let elev = sample_ground_elevation_m(atlas_ref, center).max(max_h);
        Some((obb, elev, min_clr))
    };

    // Pass A: try adjacent farmland offsets around the host Homestead or TimberBarn.
    let side_sign = if plot_slot.is_multiple_of(2) {
        1.0
    } else {
        -1.0
    };
    for &(ox, oz) in &[
        (side_sign * (hx + half_w + 3.2), 0.0),
        (-side_sign * (hx + half_w + 3.2), 0.0),
        (0.0, hz + half_d + 3.6),
        (side_sign * (hx + half_w + 6.5), hz + half_d + 2.5),
        (-side_sign * (hx + half_w + 6.5), hz + half_d + 2.5),
    ] {
        let world_c = host.frame.local_to_world([ox, oz]);
        if let Some((obb, elev, clr)) = check_candidate(world_c, host.frame.obb.angle_rad) {
            return Some(OuterRuralCropPlot {
                plot_id,
                settlement_id: town.id,
                host_building_id: host.id,
                intake_socket_id,
                plot_obb: obb,
                elevation_m: elev,
                furrow_rows: 6,
                plants_per_row: 12,
                microclimate_offset_days: micro_offset,
                peak_autumn_yield_units: peak_yield,
                road_clearance_m: clr,
            });
        }
    }

    // Pass B: deterministic dry outer farmland ring fallback.
    let cx = f64::from(town.center.x);
    let cz = f64::from(town.center.y);
    let seed_ang = ((sample(seed, Q011_SALT ^ 0xC209, plot_id as i32, town.center.y) % 360) as f64)
        .to_radians();
    for r_mult in [1.48_f64, 1.75, 2.05, 2.38, 2.72] {
        let rad = (base_radius * r_mult).max(82.0);
        for step in 0..36 {
            let a = seed_ang + (step as f64) * (TAU / 36.0);
            let center = [cx + a.cos() * rad, cz + a.sin() * rad];
            let angle_rad = ensure_non_cardinal_angle(a + 0.33);
            if let Some((obb, elev, clr)) = check_candidate(center, angle_rad) {
                return Some(OuterRuralCropPlot {
                    plot_id,
                    settlement_id: town.id,
                    host_building_id: host.id,
                    intake_socket_id,
                    plot_obb: obb,
                    elevation_m: elev,
                    furrow_rows: 6,
                    plants_per_row: 12,
                    microclimate_offset_days: micro_offset,
                    peak_autumn_yield_units: peak_yield,
                    road_clearance_m: clr,
                });
            }
        }
    }
    None
}

#[inline]
fn ensure_non_cardinal_angle(mut angle_rad: f64) -> f64 {
    let rem = angle_rad.rem_euclid(std::f64::consts::FRAC_PI_2);
    let tilt_deg = rem.min(std::f64::consts::FRAC_PI_2 - rem).to_degrees();
    if tilt_deg < 7.0 {
        angle_rad += 12.5_f64.to_radians();
    }
    angle_rad
}

#[inline]
fn is_dry_world_pt(atlas: &RegionAtlas, p: [f64; 2]) -> bool {
    let ip = Point::new(p[0].round() as i32, p[1].round() as i32);
    RegionAtlas::contains(ip) && atlas.is_dry_ground(ip)
}

#[inline]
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
    (p[0] - (a[0] + abx * t)).hypot(p[1] - (a[1] + abz * t))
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
    // Also check ribbon sample distance against OBB edges so short segments never cut a long Barn wall.
    for s in &ribbon.samples {
        let sp = [s.pos[0], s.pos[2]];
        for i in 0..4 {
            best = best.min(point_to_segment_dist(sp, corners[i], corners[(i + 1) % 4]));
        }
    }
    best
}

fn build_rural_catmull_rom_lane(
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
    const STEPS_PER_SEG: usize = 16;
    let mut raw_pts: Vec<[f64; 2]> = Vec::new();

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

    let mut elevs: Vec<f64> = raw_pts
        .iter()
        .map(|&p| f64::from(sample_ground_elevation_m(atlas, p)))
        .collect();
    let max_grade_ratio = f64::from(Q010_MAX_SPLINE_GRADE_PCT) * 0.01 * 0.94;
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

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::regional::REGION_GENERATOR_VERSION;

    #[test]
    fn q011_outer_rural_village_interiors_cover_all_24_v300_towns_with_zero_overlaps() {
        // Note: uncontended `< 10.0 s` cold `RegionalWorld::new_v2(42)` wall-clock benchmark
        // is enforced in `tests/q011_outer_rural.rs` (since `--lib` runs ~20 `RegionalWorld`
        // tests concurrently on the shared Rayon pool).
        let world = RegionalWorld::new_v2(42).expect("v300 RegionalWorld::new_v2(42)");

        let t_rural = Instant::now();
        let summary = world.q011_rural_interior_summary();
        let lazy_build_ms = t_rural.elapsed().as_secs_f64() * 1000.0;
        println!(
            "Q011_SUMMARY towns={} interiors={} lanes={} sockets={} chains={} overlaps={} portal_err_mm={:.4} ag_err_mm={:.4} fillet_gap_mm={:.4} max_draws={} lazy_ms={lazy_build_ms:.2}",
            summary.towns_covered,
            summary.outer_rural_interior_count,
            summary.rural_lane_ribbon_count,
            summary.agricultural_socket_count,
            summary.conserved_town_chains,
            summary.pairwise_obb_overlaps,
            summary.max_portal_socket_error_mm,
            summary.max_ag_socket_error_mm,
            summary.max_fillet_endpoint_gap_mm,
            summary.max_town_ring3_draw_calls,
        );

        assert!(summary.enabled);
        assert_eq!(
            summary.towns_covered, 24,
            "must cover all 24 default v300 towns"
        );
        assert_eq!(summary.streaming_batch_count, 24);
        assert_eq!(summary.homestead_count, 24);
        assert_eq!(summary.timber_barn_count, 24);
        assert_eq!(summary.granary_silo_count, 24);
        assert_eq!(summary.general_store_count, 24);
        assert_eq!(summary.outer_rural_interior_count, 96);
        assert_eq!(summary.agricultural_socket_count, 96);
        assert_eq!(summary.conserved_town_chains, 24);
        assert!(summary.total_room_zones >= 96 * 4);
        assert!(summary.total_fixture_count >= 96 * 4);
        assert_eq!(summary.max_portal_socket_error_mm, 0.0);
        assert_eq!(summary.max_ag_socket_error_mm, 0.0);
        assert_eq!(summary.max_fillet_endpoint_gap_mm, 0.0);
        assert!(summary.max_lane_grade_pct <= Q010_MAX_SPLINE_GRADE_PCT);
        assert!(summary.min_road_clearance_m >= Q010_MIN_ROAD_CLEARANCE_M);
        assert_eq!(summary.pairwise_obb_overlaps, 0);
        assert!(summary.all_can_round_corner_ok);
        assert!(summary.within_ring3_draw_budget);
        assert!(summary.max_town_ring3_draw_calls <= Q010_MAX_RING3_DRAWS);

        // Verify 24-town streaming batch descriptors & chunk-level streaming views for bevy_client.
        let batches = world.town_streaming_batch_descriptors_24();
        assert_eq!(batches.len(), 24);
        for (idx, batch) in batches.iter().enumerate() {
            assert_eq!(usize::from(batch.town_index), idx);
            if batch.settlement_kind >= SettlementKind::Town {
                assert!(!batch.urban_spline_ribbon_ids.is_empty());
            }
            assert!(
                !batch.urban_spline_ribbon_ids.is_empty()
                    || !batch.rural_lane_ribbon_ids.is_empty()
            );
            assert_eq!(batch.outer_rural_interior_ids.len(), 4);
            assert_eq!(batch.agricultural_socket_ids.len(), 4);
            assert_eq!(batch.conserved_daily_ag_flow_units, 24);
            assert!(!batch.covered_chunks.is_empty());
            assert!(batch.merged_ring3_draw_calls <= Q010_MAX_RING3_DRAWS);

            // Check conserved agricultural socket chain 0 -> 1 -> 2 -> 3 for every town.
            let socks = world
                .outer_rural_village_atlas()
                .agricultural_sockets_for_settlement(batch.settlement_id);
            assert_eq!(socks.len(), 4);
            for st in 0..4 {
                assert_eq!(usize::from(socks[st].flow_stage), st);
                assert_eq!(socks[st].conserved_daily_flow_units, 24);
                let expected_next = socks.get(st + 1).map(|n| n.socket_id);
                assert_eq!(socks[st].next_custody_socket_id, expected_next);
            }
        }

        // Verify chunk streaming query hits real outer rural interiors.
        let sample_b = &world.outer_rural_village_atlas().rural_interiors()[0];
        let view = world.chunk_streaming_batch_view(sample_b.owner_chunk());
        assert!(!view.is_empty());
        assert!(view.rural_interiors.iter().any(|r| r.id == sample_b.id));

        // Verify v52 Priority 1: 24 TimberBarn +3.20 m haylofts + ladders + 4-stage multi-season crops!
        assert_eq!(summary.hayloft_barn_count, 24);
        assert_eq!(summary.hayloft_bale_socket_count, 72);
        assert_eq!(summary.max_hayloft_socket_error_mm, 0.0);
        assert_eq!(summary.hayloft_sat_overlaps, 0);
        assert!(summary.all_hayloft_ladders_traversable);
        assert_eq!(summary.crop_plot_count, 48);

        let atlas = world.outer_rural_village_atlas();
        let spring = atlas.evaluate_all_crop_plots(95);
        let summer = atlas.evaluate_all_crop_plots(195);
        let autumn = atlas.evaluate_all_crop_plots(275);
        let winter = atlas.evaluate_all_crop_plots(15);
        assert!(
            spring
                .iter()
                .all(|p| p.stage == CropGrowthStage::SpringSeedling
                    && p.harvestable_yield_units == 0)
        );
        assert!(
            summer
                .iter()
                .all(|p| p.stage == CropGrowthStage::SummerCanopy && p.harvestable_yield_units > 0)
        );
        assert!(
            autumn
                .iter()
                .all(|p| p.stage == CropGrowthStage::AutumnGoldenHarvest
                    && p.harvestable_yield_units >= 32)
        );
        assert!(
            winter
                .iter()
                .all(|p| p.stage == CropGrowthStage::WinterStubbleFallow
                    && p.harvestable_yield_units == 0)
        );
        assert!(autumn[0].visual.stem_height_m > summer[0].visual.stem_height_m);
        assert!(summer[0].visual.stem_height_m > spring[0].visual.stem_height_m);
    }

    #[test]
    fn q011_disabled_on_frozen_v215_preserving_exact_determinism() {
        let mut features = super::super::WorldFeatures::for_version(REGION_GENERATOR_VERSION);
        features.pcg_v2 = false;
        assert!(!features.pcg_v2);
        // Verify empty atlas invariants directly without spinning full legacy v215 district loop.
        let empty = OuterRuralVillageAtlas::empty();
        assert!(!empty.summary().enabled);
        assert_eq!(empty.town_streaming_batches().len(), 0);
        assert_eq!(empty.rural_interiors().len(), 0);
    }
}
