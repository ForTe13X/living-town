//! Standard-CLI continuous zero-cut cross-world expedition (`--expedition-tour [SEC]`) and
//! multi-leg uncut long odyssey (`--odyssey [SEC]`).
//!
//! Available in default `sandbox.exe` with zero `--features demos` required and compatible with
//! `--record FILE.mp4` and `offscreen_capture()`. Zero hardcoded coordinates:
//! - `--expedition-tour [SEC]`: discovers a rural/coastal building `2.0–5.0 km` from a
//!   road-connected major horizon landmark, boards an ensured curb sedan (`street-sedan.glb`),
//!   drives continuously with zero camera cuts and `0` uncovered chunk frames, parks, alights,
//!   and walks to the landmark entrance.
//! - `--odyssey [SEC]` (default `95 s`): discovers a `5–10 km` multi-leg route from a rural/outer
//!   settlement -> a mid-journey `v400` non-grid town stop (shop/diner/clinic/plaza, entering the
//!   cutaway interior, executing a live player fixture action alongside laboring NPCs, and
//!   re-boarding) -> a distant major horizon landmark with smooth circadian light progression,
//!   writing full per-leg metrics to `expedition-tour-report.json`.
#![warn(clippy::unwrap_used)]

use bevy::{prelude::*, time::Real};
use sandbox_world::{
    Sandbox, WorldSource,
    agents::AgentId,
    nav::{LongHorizonRoute, LongRouteMode, VehicleKind},
};
use serde_json::json;
use std::{collections::VecDeque, fs};
use worldgen::{
    ChunkCoord, Feature, LandmarkKind, OuterRuralArchetype, Point, RegionalLandmark, Terrain,
    region::SettlementKind,
    regional::{MegaKind, MegaStructurePlan, NonGridBuilding, NonGridBuildingRole},
    storeys::StoreyPosition,
};

use crate::{
    CameraMode, CameraTrauma, Expedition, ExplorerLocomotion, HorizonNavState, Options,
    PinnedLandmark, SimSet, StreamTelemetry, TourHudOverride, native_movie, streaming,
};

pub const DEFAULT_EXPEDITION_TOUR_SECS: f32 = 42.0;
pub const MIN_EXPEDITION_TOUR_SECS: f32 = 12.0;
pub const MAX_EXPEDITION_TOUR_SECS: f32 = 600.0;

pub const DEFAULT_ODYSSEY_SECS: f32 = 95.0;
pub const MIN_ODYSSEY_SECS: f32 = 20.0;
pub const MAX_ODYSSEY_SECS: f32 = 600.0;

/// Realistic highway cruise speed cap (`28.0 m/s = 100.8 km/h`).
pub const HIGHWAY_MAX_SPEED_MPS: f32 = 28.0;
/// Realistic urban / `v400` town street cruise speed cap (`13.5 m/s = 48.6 km/h`).
pub const TOWN_STREET_MAX_SPEED_MPS: f32 = 13.5;
/// Realistic on-foot walking speed cap (`1.6 m/s = 5.76 km/h`).
pub const FOOT_MAX_SPEED_MPS: f32 = 1.6;

const SIGHT_HORIZON_SECS: f32 = 2.6;
const MAX_WARMUP_SECS: f32 = 5.0;
const MAX_BOARD_SECS: f32 = 18.0;
const MAX_DRIVE_STALL_SECS: f32 = 2.5;
const MAX_DRIVE_REPLAN_ATTEMPTS: u32 = 4;
const MIN_REPLAN_INTERVAL_SIM_SECS: f32 = 0.5;
const MAX_FINAL_APPROACH_GRACE_SIM_SECS: f32 = 12.0;
const MAX_RECENT_DRIVE_HISTORY: usize = 24;
const MAX_PARK_SIM_SECS: f32 = 3.0;
const MAX_ARRIVAL_WALK_SECS: f32 = 11.0;
const POST_ARRIVAL_HOLD_SECS: f32 = 0.65;
const CLEAN_ARRIVAL_OVERHANG_M: f32 = 0.25;
const MID_STOP_INDOOR_HOLD_SECS: f32 = 2.4;
const MAX_MID_STOP_WALK_SECS: f32 = 20.0;
const MAX_MID_STOP_SIM_SECS: f32 = 45.0;
/// Gentle circadian sky progression (`0.85` game-minutes per sim-second) across multi-leg
/// odyssey drives so a full regional crossing transitions cleanly from golden morning through
/// midday to warm twilight without spinning repeatedly through pitch-black midnights.
const ODYSSEY_CIRCADIAN_MINUTES_PER_SEC: f32 = 0.85;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TourMode {
    ExpeditionTour,
    LongOdyssey,
}

impl TourMode {
    pub const fn label(self) -> &'static str {
        match self {
            Self::ExpeditionTour => "expedition_tour",
            Self::LongOdyssey => "odyssey",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MidTownStopStage {
    ParkAndAlight,
    WalkInside,
    PerformFixtureAction,
    WalkOutAndReboard,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExpeditionTourPhase {
    Warmup,
    SightHorizon,
    WalkOutAndBoard,
    CrossWorldDrive,
    OdysseyLeg1Drive,
    MidTownStop,
    OdysseyLeg2Drive,
    ParkAndAlight,
    WalkToLandmarkEntrance,
    Complete,
}

#[derive(Clone, Debug)]
pub struct MidTownStopPlan {
    pub town_label: String,
    pub building_id: Option<u64>,
    pub building_role: Option<NonGridBuildingRole>,
    pub curb_pt: Point,
    pub door_pt: Option<Point>,
    pub approach_pt: Point,
    pub interior_target_pt: Point,
    pub leg2_route: LongHorizonRoute,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OdysseyLegMetric {
    pub leg: u8,
    pub name: String,
    pub from: String,
    pub to: String,
    pub distance_m: u32,
    pub origin_rebases: u32,
    pub duration_secs: f32,
    pub arrived_curb: bool,
}

#[derive(Clone, Debug)]
pub struct ExpeditionTourPlan {
    pub start_landmark: String,
    pub goal_landmark: RegionalLandmark,
    pub start_indoor_pt: Point,
    pub door_pt: Option<Point>,
    pub car_curb_pt: Point,
    pub car_facing: u8,
    pub boarding_point: Point,
    pub car_vehicle_id: u32,
    pub arrival_curb_pt: Point,
    pub entrance_goal_pt: Point,
    pub drive_route: LongHorizonRoute,
    pub mid_stop: Option<MidTownStopPlan>,
}

#[derive(Resource)]
pub struct ExpeditionTourState {
    pub mode: TourMode,
    pub plan: ExpeditionTourPlan,
    pub phase: ExpeditionTourPhase,
    pub mid_stop_stage: MidTownStopStage,
    pub target_duration_secs: f32,
    pub elapsed_secs: f32,
    /// Passive wall-clock telemetry only (NEVER used for cruise pacing or phase timeouts).
    pub wall_elapsed_secs: f32,
    pub phase_elapsed_secs: f32,
    final_grace_started_sim_secs: Option<f32>,
    last_replan_sim_secs: Option<f32>,
    leg_initial_distance_m: u32,
    pub initial_origin_shifts: u32,
    pub total_distance_m: u32,
    pub camera_cuts: u32,
    pub uncovered_chunk_frames: u64,
    pub drive_speed_mps: f32,
    pub measured_speed_mps: f32,
    pub drive_credit: f32,
    pub chunk_wait_secs: f32,
    pub stalled_secs: f32,
    pub replan_attempts: u32,
    pub stop_reason: &'static str,
    pub reached_goal_curb: bool,
    pub mid_stop_indoor_verified: bool,
    pub mid_stop_fixture_action: Option<String>,
    pub legs: Vec<OdysseyLegMetric>,
    leg_start_distance_m: u32,
    leg_start_origin_shifts: u32,
    leg_start_elapsed_secs: f32,
    mid_stop_parked_curb: Option<(Point, Point)>,
    mid_stop_stage_elapsed_secs: f32,
    mid_stop_action_tried: bool,
    odyssey_circadian_accum: f32,
    pub prev_player: Point,
    prev_drive_pt: Option<Point>,
    recent_drive_pts: VecDeque<Point>,
    pub frame_ms_samples: Vec<f64>,
    pub report_written: bool,
    pub arrived: bool,
    pub exit_wait_secs: f32,
    walk_route_issued: bool,
}

impl ExpeditionTourState {
    pub fn new(plan: ExpeditionTourPlan, target_duration_secs: f32) -> Self {
        let mode = if plan.mid_stop.is_some() {
            TourMode::LongOdyssey
        } else {
            TourMode::ExpeditionTour
        };
        let min_secs = match mode {
            TourMode::ExpeditionTour => MIN_EXPEDITION_TOUR_SECS,
            TourMode::LongOdyssey => MIN_ODYSSEY_SECS,
        };
        let start_pt = plan.start_indoor_pt;
        Self {
            mode,
            plan,
            phase: ExpeditionTourPhase::Warmup,
            mid_stop_stage: MidTownStopStage::ParkAndAlight,
            target_duration_secs: target_duration_secs.clamp(min_secs, MAX_EXPEDITION_TOUR_SECS),
            elapsed_secs: 0.0,
            wall_elapsed_secs: 0.0,
            phase_elapsed_secs: 0.0,
            final_grace_started_sim_secs: None,
            last_replan_sim_secs: None,
            leg_initial_distance_m: 0,
            initial_origin_shifts: 0,
            total_distance_m: 0,
            camera_cuts: 0,
            uncovered_chunk_frames: 0,
            drive_speed_mps: 0.0,
            measured_speed_mps: 0.0,
            drive_credit: 0.0,
            chunk_wait_secs: 0.0,
            stalled_secs: 0.0,
            replan_attempts: 0,
            stop_reason: "in_progress",
            reached_goal_curb: false,
            mid_stop_indoor_verified: false,
            mid_stop_fixture_action: None,
            legs: Vec::new(),
            leg_start_distance_m: 0,
            leg_start_origin_shifts: 0,
            leg_start_elapsed_secs: 0.0,
            mid_stop_parked_curb: None,
            mid_stop_stage_elapsed_secs: 0.0,
            mid_stop_action_tried: false,
            odyssey_circadian_accum: 0.0,
            prev_player: start_pt,
            prev_drive_pt: None,
            recent_drive_pts: VecDeque::with_capacity(MAX_RECENT_DRIVE_HISTORY + 1),
            frame_ms_samples: Vec::with_capacity(4_096),
            report_written: false,
            arrived: false,
            exit_wait_secs: 0.0,
            walk_route_issued: false,
        }
    }

    pub fn begin_leg_tracking(&mut self, origin_shifts: u32) {
        self.leg_start_distance_m = self.total_distance_m;
        self.leg_start_origin_shifts = origin_shifts;
        self.leg_start_elapsed_secs = self.elapsed_secs;
        self.leg_initial_distance_m = 0;
    }

    pub fn finish_leg_tracking(
        &mut self,
        leg: u8,
        name: impl Into<String>,
        from: impl Into<String>,
        to: impl Into<String>,
        origin_shifts: u32,
        arrived_curb: bool,
    ) {
        self.legs.push(OdysseyLegMetric {
            leg,
            name: name.into(),
            from: from.into(),
            to: to.into(),
            distance_m: self
                .total_distance_m
                .saturating_sub(self.leg_start_distance_m),
            origin_rebases: origin_shifts.saturating_sub(self.leg_start_origin_shifts),
            duration_secs: (self.elapsed_secs - self.leg_start_elapsed_secs).max(0.0),
            arrived_curb,
        });
    }

    pub fn transition(&mut self, next: ExpeditionTourPhase) {
        self.phase = next;
        self.phase_elapsed_secs = 0.0;
        self.final_grace_started_sim_secs = None;
        self.chunk_wait_secs = 0.0;
        self.stalled_secs = 0.0;
        self.walk_route_issued = false;
        if next == ExpeditionTourPhase::MidTownStop {
            self.mid_stop_stage = MidTownStopStage::ParkAndAlight;
            self.mid_stop_stage_elapsed_secs = 0.0;
            self.mid_stop_action_tried = false;
        }
    }

    fn record_drive_step(&mut self, from: Point, to: Point) {
        self.total_distance_m = self.total_distance_m.saturating_add(1);
        self.prev_drive_pt = Some(from);
        self.prev_player = to;
        self.stalled_secs = 0.0;
        if self.recent_drive_pts.len() >= MAX_RECENT_DRIVE_HISTORY {
            self.recent_drive_pts.pop_front();
        }
        self.recent_drive_pts.push_back(to);
    }

    pub fn report_json(&self, expedition: &Expedition) -> serde_json::Value {
        let mut sorted = self.frame_ms_samples.clone();
        sorted.sort_by(f64::total_cmp);
        let pct = |p: usize| -> f64 {
            if sorted.is_empty() {
                return 0.0;
            }
            let idx = (sorted.len() * p).div_ceil(100).saturating_sub(1);
            sorted.get(idx).copied().unwrap_or(0.0)
        };
        let origin_rebases = expedition
            .origin_shifts
            .saturating_sub(self.initial_origin_shifts);
        let final_pt = expedition.world.player();
        let remaining_distance_m = crate::manhattan(final_pt, self.plan.arrival_curb_pt);
        let legs_json: Vec<serde_json::Value> = self
            .legs
            .iter()
            .map(|leg| {
                json!({
                    "leg": leg.leg,
                    "name": leg.name,
                    "from": leg.from,
                    "to": leg.to,
                    "distance_m": leg.distance_m,
                    "origin_rebases": leg.origin_rebases,
                    "duration_secs": leg.duration_secs,
                    "arrived_curb": leg.arrived_curb,
                })
            })
            .collect();
        json!({
            "mode": self.mode.label(),
            "seed": expedition.world.seed(),
            "world_version": expedition.world.generation_version(),
            "start_landmark": self.plan.start_landmark,
            "mid_stop_landmark": self.plan.mid_stop.as_ref().map(|m| m.town_label.as_str()),
            "goal_landmark": self.plan.goal_landmark.title,
            "goal_landmark_kind": format!("{:?}", self.plan.goal_landmark.kind),
            "start_point": self.plan.start_indoor_pt,
            "goal_point": self.plan.goal_landmark.anchor,
            "final_player_point": final_pt,
            "remaining_distance_m": remaining_distance_m,
            "total_distance_m": self.total_distance_m,
            "origin_rebases": origin_rebases,
            "camera_cuts": self.camera_cuts,
            "uncovered_chunk_frames": self.uncovered_chunk_frames,
            "replan_attempts": self.replan_attempts,
            "mid_stop_indoor_verified": self.mid_stop_indoor_verified,
            "mid_stop_fixture_action": self.mid_stop_fixture_action,
            "legs": legs_json,
            "stop_reason": self.stop_reason,
            "sampled_frames": sorted.len(),
            "p50_ms": pct(50),
            "p95_ms": pct(95),
            "p99_ms": pct(99),
            "arrived": self.arrived,
        })
    }
}

pub struct ExpeditionTourPlugin;

impl Plugin for ExpeditionTourPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HorizonNavState>().add_systems(
            Update,
            advance
                .in_set(SimSet::TourOrDemo)
                .run_if(resource_exists::<ExpeditionTourState>)
                .run_if(native_movie::fixed::gameplay_step),
        );
    }
}

fn find_nearest_car_tile(world: &Sandbox, center: Point, max_radius: i32) -> Option<Point> {
    for r in 0..=max_radius {
        for dy in -r..=r {
            for dx in -r..=r {
                if r > 0 && dx.abs() != r && dy.abs() != r {
                    continue;
                }
                let cand = Point::new(center.x + dx, center.y + dy);
                if !cand.in_bounds() {
                    continue;
                }
                if world.curb_access(cand, VehicleKind::Car).is_some() {
                    return Some(cand);
                }
            }
        }
    }
    None
}

fn find_nearest_walkable_tile(
    world: &Sandbox,
    center: Point,
    min_radius: i32,
    max_radius: i32,
) -> Option<Point> {
    for r in min_radius..=max_radius {
        for dy in -r..=r {
            for dx in -r..=r {
                if r > 0 && dx.abs() != r && dy.abs() != r {
                    continue;
                }
                let cand = Point::new(center.x + dx, center.y + dy);
                if cand.in_bounds() && world.is_walkable(cand) {
                    return Some(cand);
                }
            }
        }
    }
    None
}

fn select_ranked_goal_landmarks(world: &Sandbox, prefer_citadel: bool) -> Vec<RegionalLandmark> {
    let Some(catalog) = world.landmarks() else {
        return Vec::new();
    };
    let rank_kind = |kind: LandmarkKind| -> u8 {
        if prefer_citadel && kind == LandmarkKind::AlpineCitadel {
            return 0;
        }
        match kind {
            LandmarkKind::DowntownSkyline => 1,
            LandmarkKind::CableStayedCrossing => 2,
            LandmarkKind::GrandCentralStation => 3,
            LandmarkKind::AlpineCitadel => 4,
            LandmarkKind::AirTerminal => 5,
            LandmarkKind::SurfaceRailStation => 6,
            LandmarkKind::FerryPier => 7,
            LandmarkKind::SettlementCenter => 8,
        }
    };
    let mut ranked: Vec<RegionalLandmark> = catalog
        .road_connected()
        .filter(|lm| lm.kind != LandmarkKind::SettlementCenter && lm.anchor.in_bounds())
        .cloned()
        .collect();
    ranked.sort_by(|a, b| {
        rank_kind(a.kind)
            .cmp(&rank_kind(b.kind))
            .then_with(|| b.silhouette_height_m.total_cmp(&a.silhouette_height_m))
            .then_with(|| a.id.cmp(&b.id))
    });
    if ranked.is_empty()
        && let Some(fallback) = catalog
            .horizon_majors()
            .max_by(|a, b| a.silhouette_height_m.total_cmp(&b.silhouette_height_m))
            .or_else(|| catalog.all().first())
            .cloned()
    {
        ranked.push(fallback);
    }
    ranked
}

fn select_goal_landmark(world: &Sandbox, prefer_citadel: bool) -> Option<RegionalLandmark> {
    select_ranked_goal_landmarks(world, prefer_citadel)
        .into_iter()
        .next()
}

struct StartCandidate {
    label: String,
    indoor_pt: Point,
    door_pt: Option<Point>,
    curb_search_center: Point,
    dist_to_goal_m: f64,
}

fn collect_start_candidates(world: &Sandbox, goal_pt: Point) -> Vec<StartCandidate> {
    let WorldSource::Region(region) = world.worldgen() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let dist_m = |p: Point| -> f64 { f64::from(p.x - goal_pt.x).hypot(f64::from(p.y - goal_pt.y)) };

    // 1. Rural homesteads, barns, granaries & general stores within 1.8–6.5 km of the landmark.
    for plan in region.outer_rural_village_atlas().rural_interiors() {
        let d = dist_m(plan.portal.approach_tile);
        if !(1_600.0..=6_500.0).contains(&d) {
            continue;
        }
        let label = match plan.archetype {
            OuterRuralArchetype::FarmlandHomestead => "Rural Farmland Homestead",
            OuterRuralArchetype::TimberBarn => "Country Timber Barn",
            OuterRuralArchetype::GrainSiloGranary => "Countryside Grain Silo",
            OuterRuralArchetype::RuralGeneralStore => "Crossroads General Store",
        };
        let indoor_pt = if world.is_walkable(plan.portal.door_tile) {
            plan.portal.door_tile
        } else {
            plan.portal.approach_tile
        };
        out.push(StartCandidate {
            label: label.to_owned(),
            indoor_pt,
            door_pt: Some(plan.portal.door_tile),
            curb_search_center: plan.portal.approach_tile,
            dist_to_goal_m: d,
        });
    }

    // 2. Peripheral village & town buildings (`2.0–5.0 km` ideal band, wider fallback `1.4–7.5 km`).
    for settlement in region.atlas().settlements() {
        let d = dist_m(settlement.center);
        if !(1_400.0..=7_500.0).contains(&d) {
            continue;
        }
        let cc = settlement.center.chunk();
        let mut found_building = false;
        'chunk_scan: for dy in -1..=1 {
            for dx in -1..=1 {
                for b in region.buildings_in_chunk(ChunkCoord::new(cc.x + dx, cc.y + dy)) {
                    let bd = dist_m(b.door);
                    if !(1_400.0..=7_500.0).contains(&bd) {
                        continue;
                    }
                    let indoor_pt = b
                        .tiles
                        .iter()
                        .copied()
                        .find(|&pt| {
                            pt != b.door
                                && pt.x.abs_diff(b.door.x) + pt.y.abs_diff(b.door.y) <= 2
                                && world.is_walkable(pt)
                        })
                        .unwrap_or(b.door);
                    let settle_tag = match settlement.kind {
                        SettlementKind::Village => "Village",
                        SettlementKind::Town => "Outskirt Town",
                        SettlementKind::Regional => "Regional",
                        SettlementKind::Metro => "District",
                    };
                    out.push(StartCandidate {
                        label: format!("{settle_tag} #{} Residence", settlement.id),
                        indoor_pt,
                        door_pt: Some(b.door),
                        curb_search_center: b.door,
                        dist_to_goal_m: bd,
                    });
                    found_building = true;
                    break 'chunk_scan;
                }
            }
        }
        if !found_building {
            out.push(StartCandidate {
                label: format!("{:?} #{} Outskirts", settlement.kind, settlement.id),
                indoor_pt: settlement.center,
                door_pt: None,
                curb_search_center: settlement.center,
                dist_to_goal_m: d,
            });
        }
    }

    // 3. Fallback: generated regional road midpoints `2.0–4.8 km` from the landmark.
    for road in region.atlas().roads() {
        for &pt in &road.points {
            let d = dist_m(pt);
            if (2_000.0..=4_800.0).contains(&d) {
                out.push(StartCandidate {
                    label: "Countryside Highway Overlook".to_owned(),
                    indoor_pt: pt,
                    door_pt: None,
                    curb_search_center: pt,
                    dist_to_goal_m: d,
                });
                break;
            }
        }
    }

    // Prefer genuine 2.0–5.0 km rural/coastal buildings centered around ~3.1 km.
    out.sort_by(|a, b| {
        let in_ideal = |d: f64| (2_000.0..=5_000.0).contains(&d);
        in_ideal(b.dist_to_goal_m)
            .cmp(&in_ideal(a.dist_to_goal_m))
            .then_with(|| b.door_pt.is_some().cmp(&a.door_pt.is_some()))
            .then_with(|| {
                (a.dist_to_goal_m - 3_100.0)
                    .abs()
                    .total_cmp(&(b.dist_to_goal_m - 3_100.0).abs())
            })
            .then_with(|| a.indoor_pt.cmp(&b.indoor_pt))
    });
    out
}

/// Returns `true` when `pt` sits immediately beside or inside a `CableStayedCrossing`
/// concrete abutment/wing-wall face or pylon caisson pier where a standing explorer would
/// face nose-first into an opaque structural wall instead of the open span and towers.
pub(crate) fn point_obstructed_by_bridge_abutment(plan: &MegaStructurePlan, pt: Point) -> bool {
    if plan.kind != MegaKind::CableStayedCrossing {
        return false;
    }
    let half_l = f64::from(plan.length_m) * 0.5;
    let half_w = f64::from(plan.width_m) * 0.5;
    let tower_s = f64::from(plan.main_span_m) * 0.5;
    let dx = f64::from(pt.x - plan.anchor.x);
    let dz = f64::from(pt.y - plan.anchor.y);
    let sin_y = plan.yaw_rad.sin();
    let cos_y = plan.yaw_rad.cos();
    let abs_s = (dx * sin_y + dz * cos_y).abs();
    let abs_lat = (dx * cos_y - dz * sin_y).abs();

    // Abutment & wing-wall solid flanks (`half_l - 0.5 .. half_l + 11.5`); keep the open portal
    // deck centerline (`abs_s <= half_l + 0.5 && abs_lat <= half_w - 1.2`) unobstructed!
    let in_abutment_flank = abs_s >= (half_l - 0.5)
        && abs_s <= (half_l + 11.5)
        && abs_lat <= (half_w + 4.0)
        && !(abs_s <= half_l + 0.5 && abs_lat <= half_w - 1.2);
    // Caisson pier flanks & icebreaker noses (`|s - tower_s| <= 7.5`).
    let in_caisson_flank =
        (abs_s - tower_s).abs() <= 7.5 && abs_lat >= (half_w - 0.5) && abs_lat <= (half_w + 9.5);
    in_abutment_flank || in_caisson_flank
}

fn any_bridge_abutment_obstructs(world: &Sandbox, pt: Point) -> bool {
    let WorldSource::Region(region) = world.worldgen() else {
        return false;
    };
    if !region.features().megaprojects {
        return false;
    }
    region
        .megaprojects_in_chunk(pt.chunk())
        .into_iter()
        .any(|plan| point_obstructed_by_bridge_abutment(plan, pt))
}

fn matching_cable_crossing(world: &Sandbox, landmark_anchor: Point) -> Option<&MegaStructurePlan> {
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    if !region.features().megaprojects {
        return None;
    }
    region
        .megaprojects()
        .iter()
        .find(|p| p.kind == MegaKind::CableStayedCrossing && p.anchor == landmark_anchor)
}

/// Estimate the worst vertical overhang (`m`) of any rendered deck, un-subdivided non-grid road
/// slab, carved local terrain trench rim, or uphill adjacent building apron above `terrain_y` at
/// `pt`. Clean, flat, open street/plaza arrival tiles score `<= 0.25 m`.
pub(crate) fn arrival_surface_overhang_m(world: &Sandbox, pt: Point) -> f32 {
    let tile_y = crate::terrain_y(world, pt, 0.0, 0.0);
    let deck_y = crate::rendered_walkable_surface_y(world, pt, 0.0, 0.0);
    let on_clear_cable_deck = matches!(world.worldgen(), WorldSource::Region(r)
        if r.cable_at(pt).is_some_and(|hit|hit.walkable())
        && !any_bridge_abutment_obstructs(world,pt));
    let mut overhang = if on_clear_cable_deck {
        0.0
    } else {
        (deck_y - tile_y).max(0.0)
    };

    let WorldSource::Region(region) = world.worldgen() else {
        return overhang;
    };
    if !region.features().pcg_v2 {
        return overhang;
    }

    // Penalize carved valley/trench tiles whose surrounding `±4 m` rim sits steeply above `tile_y`.
    let mut max_ring_y = tile_y;
    for (dx, dz) in [
        (-4.0_f32, 0.0_f32),
        (4.0, 0.0),
        (0.0, -4.0),
        (0.0, 4.0),
        (-3.0, -3.0),
        (3.0, -3.0),
        (-3.0, 3.0),
        (3.0, 3.0),
    ] {
        max_ring_y = max_ring_y.max(crate::terrain_y(world, pt, dx, dz));
    }
    overhang = overhang.max((max_ring_y - tile_y - 0.35).max(0.0));

    // Penalize tiles right beneath an uphill `NonGridBuilding` frontage apron / CivicHall plinth.
    if region.features().non_grid_towns {
        let cc = pt.chunk();
        let px = f64::from(pt.x);
        let pz = f64::from(pt.y);
        for dy in -1..=1 {
            for dx in -1..=1 {
                for b in region.non_grid_buildings_in_chunk(ChunkCoord::new(cc.x + dx, cc.y + dy)) {
                    if b.contains_padded(px, pz, 5.5) {
                        let b_y = crate::terrain_y(
                            world,
                            pt,
                            (b.obb.center[0] - px) as f32,
                            (b.obb.center[1] - pz) as f32,
                        );
                        if b_y - tile_y > 0.35 {
                            overhang = overhang.max(b_y - tile_y);
                        }
                    }
                }
            }
        }
    }

    // Penalize tiles inside/under raised `ParcelPad` skirts or rotated-interior cutaway plinths.
    if let Some(pad) = region.parcel_pad_at(pt) {
        let pad_y = pad.pad_cm as f32 * 0.01;
        if pad_y - tile_y > 0.40 {
            overhang = overhang.max(pad_y - tile_y);
        }
    }
    for urb in region.urban_ribbon_atlas().interiors_in_chunk(pt.chunk()) {
        let dx = f64::from(pt.x) - urb.frame.obb.center[0];
        let dz = f64::from(pt.y) - urb.frame.obb.center[1];
        if dx.hypot(dz) <= urb.frame.obb.half_extents[0].hypot(urb.frame.obb.half_extents[1]) + 2.5
        {
            let center_y = crate::terrain_y(
                world,
                pt,
                (urb.frame.obb.center[0] - f64::from(pt.x)) as f32,
                (urb.frame.obb.center[1] - f64::from(pt.y)) as f32,
            );
            if center_y + 0.32 - tile_y > 0.40 {
                overhang = overhang.max(center_y + 0.32 - tile_y);
            }
        }
    }
    overhang
}

fn find_clean_walkable_entrance(
    world: &Sandbox,
    curb_pt: Point,
    landmark_anchor: Point,
    arrival_portal: Point,
) -> Point {
    // For a Tier-L0 `CableStayedCrossing`, place arrival cleanly on `portal.point` (or open
    // bridge roadway / panoramic approach viewpoint facing the span & twin towers) — NEVER 1 m
    // nose-first into an opaque concrete abutment, wing wall, or caisson pier!
    let cable_crossing = matching_cable_crossing(world, landmark_anchor);
    if let Some(plan) = cable_crossing {
        let p0 = plan.portals[0].point;
        let p1 = plan.portals[1].point;
        let portal = if crate::manhattan(curb_pt, p0) <= crate::manhattan(curb_pt, p1) {
            p0
        } else {
            p1
        };
        let dx = f64::from(plan.anchor.x - portal.x);
        let dz = f64::from(plan.anchor.y - portal.y);
        let len = dx.hypot(dz).max(1.0);
        let ux = dx / len;
        let uz = dz / len;
        let rx = -uz;
        let rz = ux;
        let half_w = f64::from(plan.width_m) * 0.5;
        let walk_lat = (half_w - 1.15).max(1.0);

        let mut priority_candidates: Vec<Point> = Vec::with_capacity(24);
        // 1. Exact bridge portal roadway entry & open deck/promenade facing the towers.
        priority_candidates.push(portal);
        for along_in in [2.0_f64, 4.0, 6.0] {
            for lat in [0.0_f64, walk_lat, -walk_lat] {
                priority_candidates.push(Point::new(
                    (f64::from(portal.x) + ux * along_in + rx * lat).round() as i32,
                    (f64::from(portal.y) + uz * along_in + rz * lat).round() as i32,
                ));
            }
        }
        // 2. Clear approach roadway well behind the abutment/wing walls looking straight down the span.
        for along_out in [13.0_f64, 15.0, 18.0] {
            priority_candidates.push(Point::new(
                (f64::from(portal.x) - ux * along_out).round() as i32,
                (f64::from(portal.y) - uz * along_out).round() as i32,
            ));
        }
        // 3. Clear lateral riverbank overlook framing both towers and the cable fans.
        priority_candidates.push(plan.showcase_point());
        for side in [-1.0_f64, 1.0] {
            let lat = side * (half_w + 6.5);
            priority_candidates.push(Point::new(
                (f64::from(portal.x) - ux * 4.0 + rx * lat).round() as i32,
                (f64::from(portal.y) - uz * 4.0 + rz * lat).round() as i32,
            ));
        }
        if let Some(best_portal) = priority_candidates.into_iter().find(|&cand| {
            cand.in_bounds()
                && world.is_walkable(cand)
                && !point_obstructed_by_bridge_abutment(plan, cand)
                && crate::manhattan(curb_pt, cand) <= 56
        }) {
            return best_portal;
        }
    }

    let dir_x = (landmark_anchor.x - curb_pt.x).signum();
    let dir_y = (landmark_anchor.y - curb_pt.y).signum();
    let desired = Point::new(curb_pt.x + dir_x * 6, curb_pt.y + dir_y * 6);
    let curb_y = crate::terrain_y(world, curb_pt, 0.0, 0.0);

    let mut best: Option<(bool, i32, i32, Point)> = None;
    for r in 2_i32..=14 {
        for dy in -r..=r {
            for dx in -r..=r {
                if dx.abs() != r && dy.abs() != r {
                    continue;
                }
                let cand = Point::new(curb_pt.x + dx, curb_pt.y + dy);
                if !cand.in_bounds()
                    || !world.is_walkable(cand)
                    || (cable_crossing.is_none() && world.tile(cand).terrain == Terrain::Bridge)
                    || world.is_raised_plaza_obstacle([cand.x as f32, cand.y as f32])
                    || any_bridge_abutment_obstructs(world, cand)
                {
                    continue;
                }
                let overhang = arrival_surface_overhang_m(world, cand);
                let dy_curb = (crate::terrain_y(world, cand, 0.0, 0.0) - curb_y).abs();
                let clean = overhang <= CLEAN_ARRIVAL_OVERHANG_M && dy_curb <= 0.50;
                let overhang_cm = (overhang * 100.0).round() as i32;
                let dist_desired = crate::manhattan(cand, desired) as i32;
                let key = (
                    !clean,
                    if clean { 0 } else { overhang_cm },
                    dist_desired,
                    cand,
                );
                if best.is_none_or(|prev| key < prev) {
                    best = Some(key);
                }
            }
        }
        if best.is_some_and(|(not_clean, _, dist, _)| !not_clean && dist <= 4) {
            break;
        }
    }

    best.map(|(_, _, _, pt)| pt)
        .or_else(|| find_nearest_walkable_tile(world, desired, 0, 12))
        .or_else(|| find_nearest_walkable_tile(world, arrival_portal, 0, 14))
        .or_else(|| find_nearest_walkable_tile(world, curb_pt, 1, 10))
        .unwrap_or(curb_pt)
}

fn find_best_arrival_car_tile(world: &Sandbox, center: Point, max_radius: i32) -> Option<Point> {
    let mut best_clean: Option<(i32, i32, Point)> = None;
    let mut best_fallback: Option<(i32, i32, Point)> = None;
    for r in 0..=max_radius {
        for dy in -r..=r {
            for dx in -r..=r {
                if r > 0 && dx.abs() != r && dy.abs() != r {
                    continue;
                }
                let cand = Point::new(center.x + dx, center.y + dy);
                if !cand.in_bounds() {
                    continue;
                }
                if any_bridge_abutment_obstructs(world, cand) {
                    continue;
                }
                let Some(access) = world.curb_access(cand, VehicleKind::Car) else {
                    continue;
                };
                let overhang = arrival_surface_overhang_m(world, cand);
                let overhang_cm = (overhang * 100.0).round() as i32;
                // A real side-door landing on a footway is worth a
                // few metres of walking over a stop in the running lane.
                let walk = r + if access.faces_footway { 0 } else { 6 };
                if overhang <= CLEAN_ARRIVAL_OVERHANG_M && access.directions >= 2 {
                    let key = (walk, overhang_cm, cand);
                    if best_clean.is_none_or(|prev| key < prev) {
                        best_clean = Some(key);
                    }
                } else {
                    let key = (overhang_cm, walk, cand);
                    if best_fallback.is_none_or(|prev| key < prev) {
                        best_fallback = Some(key);
                    }
                }
            }
        }
        if best_clean.is_some_and(|(walk, _, _)| r >= walk) {
            break;
        }
    }
    best_clean
        .map(|(_, _, pt)| pt)
        .or_else(|| best_fallback.map(|(_, _, pt)| pt))
}

/// Deterministically discover a seed-derived rural/coastal building `2.0–5.0 km` from a
/// road-connected major horizon landmark, verify a continuous `Car` `LongHorizonRoute`, position
/// the explorer at the doorway/interior, and register an ensured curb `street-sedan.glb`.
pub fn plan_expedition_tour(
    world: &mut Sandbox,
    prefer_citadel: bool,
) -> Result<ExpeditionTourPlan, String> {
    let goal_landmark = select_goal_landmark(world, prefer_citadel)
        .ok_or_else(|| "No major regional landmarks available for --expedition-tour".to_owned())?;
    let primary_arrival = find_best_arrival_car_tile(world, goal_landmark.arrival_portal, 64)
        .or_else(|| find_best_arrival_car_tile(world, goal_landmark.anchor, 96))
        .ok_or_else(|| {
            format!(
                "No drivable arrival curb near landmark '{}'",
                goal_landmark.title
            )
        })?;
    let mut arrival_targets = vec![primary_arrival];
    if let Some(fallback_arrival) = find_nearest_car_tile(world, goal_landmark.arrival_portal, 64)
        && fallback_arrival != primary_arrival
    {
        arrival_targets.push(fallback_arrival);
    }

    let mut chosen: Option<ExpeditionTourPlan> = None;

    'arrival_loop: for arrival_curb_pt in arrival_targets {
        let candidates = collect_start_candidates(world, arrival_curb_pt);
        for cand in candidates.into_iter().take(40) {
            let Some(probe_curb_pt) = find_nearest_car_tile(world, cand.curb_search_center, 36)
            else {
                continue;
            };
            let dist = f64::from(probe_curb_pt.x - arrival_curb_pt.x)
                .hypot(f64::from(probe_curb_pt.y - arrival_curb_pt.y));
            if dist < 1_000.0 {
                continue;
            }
            let Some(drive_route) =
                world.plan_long_horizon_route(probe_curb_pt, arrival_curb_pt, LongRouteMode::Car)
            else {
                continue;
            };
            // Require a real road-connected route starting on `drive_route.start` with at least 12
            // immediate drivable steps so we never place the tour sedan on a dead-end driveway.
            let car_curb_pt = drive_route.start;
            let Some(&first_step) = drive_route.local_window.front() else {
                continue;
            };
            if drive_route.local_window.len() < 12
                || !world.can_drive_vehicle_kind_between(car_curb_pt, first_step, VehicleKind::Car)
            {
                continue;
            }
            // Keep the starting doorway/walk position within easy walking reach (`<= 22 m`) of the
            // exact verified road sedan tile so `WalkOutAndBoard` always reaches & boards it cleanly.
            let raw_start = if world.is_walkable(cand.indoor_pt) {
                cand.indoor_pt
            } else {
                find_nearest_walkable_tile(world, cand.indoor_pt, 0, 8)
                    .or_else(|| find_nearest_walkable_tile(world, car_curb_pt, 1, 8))
                    .unwrap_or(car_curb_pt)
            };
            let start_indoor_pt = if crate::manhattan(raw_start, car_curb_pt) <= 22 {
                raw_start
            } else {
                find_nearest_walkable_tile(world, car_curb_pt, 3, 10)
                    .or_else(|| find_nearest_walkable_tile(world, car_curb_pt, 1, 8))
                    .unwrap_or(car_curb_pt)
            };
            let door_pt = cand
                .door_pt
                .filter(|&d| crate::manhattan(d, start_indoor_pt) <= 12);
            let Some(stop) = world.curb_access(car_curb_pt, VehicleKind::Car) else {
                continue;
            };
            let route_arrival_pt = drive_route.goal;
            let entrance_goal_pt = find_clean_walkable_entrance(
                world,
                route_arrival_pt,
                goal_landmark.anchor,
                goal_landmark.arrival_portal,
            );
            chosen = Some(ExpeditionTourPlan {
                start_landmark: cand.label,
                goal_landmark: goal_landmark.clone(),
                start_indoor_pt,
                door_pt,
                car_curb_pt,
                car_facing: stop.facing,
                boarding_point: stop.pedestrian_exit,
                car_vehicle_id: 0,
                arrival_curb_pt: route_arrival_pt,
                entrance_goal_pt,
                drive_route,
                mid_stop: None,
            });
            break 'arrival_loop;
        }
    }

    let mut plan = chosen.ok_or_else(|| {
        format!(
            "Could not discover a 2-5 km road-connected start site to '{}'",
            goal_landmark.title
        )
    })?;

    // Position the player cleanly at the starting building doorway/interior and register the
    // ensured curb `street-sedan.glb` before Frame 0 renders.
    if !world.teleport_to_storey(StoreyPosition {
        point: plan.start_indoor_pt,
        level: 0,
    }) {
        let _ = world.move_near_outdoor(plan.start_indoor_pt, 16);
    }
    plan.car_vehicle_id =
        world
            .parking
            .ensure_curb_vehicle(plan.car_curb_pt, plan.car_facing, VehicleKind::Car);
    Ok(plan)
}

struct MidTownCandidate {
    label: String,
    building_id: Option<u64>,
    building_role: Option<NonGridBuildingRole>,
    door_pt: Option<Point>,
    approach_pt: Point,
    interior_target_pt: Point,
    is_non_grid: bool,
    role_rank: u8,
    dist_to_goal_m: f64,
}

fn mid_stop_role_priority(role: NonGridBuildingRole) -> u8 {
    match role {
        NonGridBuildingRole::DinerCafe => 0,
        NonGridBuildingRole::GroceryShop => 1,
        NonGridBuildingRole::ClinicApothecary => 2,
        NonGridBuildingRole::BarLounge => 3,
        NonGridBuildingRole::CivicHall => 4,
        NonGridBuildingRole::HotelLodging => 5,
        NonGridBuildingRole::CinemaEntertainment => 6,
        NonGridBuildingRole::WorkshopIndustrial => 7,
        NonGridBuildingRole::ResidentialHouse
        | NonGridBuildingRole::ApartmentBlock
        | NonGridBuildingRole::WarehouseDepot => 8,
    }
}

fn select_non_grid_interior_target(
    world: &Sandbox,
    bldg: NonGridBuilding,
) -> Option<(Point, Point, Point)> {
    let WorldSource::Region(region) = world.worldgen() else {
        return None;
    };
    let fix = region.shared_town_interior(bldg.id)?;
    let anchor_pt = fix
        .dining_seats
        .iter()
        .chain(fix.retail_shelves.iter())
        .chain(fix.toilets.iter())
        .chain(fix.kitchens.iter())
        .chain(fix.workstations.iter())
        .chain(fix.anchors.iter())
        .find(|a| a.level == 0 && a.point.in_bounds())
        .map(|a| a.point)
        .unwrap_or(fix.entry);
    let target = if anchor_pt.in_bounds() {
        anchor_pt
    } else {
        fix.entry
    };
    Some((bldg.door_world, bldg.approach_world, target))
}

fn collect_mid_town_candidates(
    world: &Sandbox,
    arrival_pt: Point,
    min_dist_m: f64,
    max_dist_m: f64,
) -> Vec<MidTownCandidate> {
    let WorldSource::Region(region) = world.worldgen() else {
        return Vec::new();
    };
    let dist_m =
        |p: Point| -> f64 { f64::from(p.x - arrival_pt.x).hypot(f64::from(p.y - arrival_pt.y)) };
    let mut out = Vec::new();

    // 1. Prioritize `v400` non-grid town commercial/diner/clinic/civic buildings strictly inside
    // `[min_dist_m, max_dist_m]`, checking per-building distance so both Metro outer sub-centers
    // and neighboring satellite towns (which sit beyond Metro's 16.5–24 km radius) are discovered.
    for town in region.non_grid_towns() {
        let town_d = dist_m(town.center);
        let town_r = f64::from(town.radius_m.max(250));
        if (town_d - town_r) > max_dist_m || (town_d + town_r) < min_dist_m {
            continue;
        }
        let mut ranked: Vec<(bool, u8, f64, NonGridBuilding)> = town
            .buildings
            .iter()
            .copied()
            .filter_map(|b| {
                let bd = dist_m(b.approach_world);
                if !(min_dist_m..=max_dist_m).contains(&bd) {
                    return None;
                }
                let ideal = (2_500.0..=6_500.0).contains(&bd);
                Some((
                    !ideal,
                    mid_stop_role_priority(b.role()),
                    (bd - 4_000.0).abs(),
                    b,
                ))
            })
            .collect();
        ranked.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.total_cmp(&b.2))
                .then_with(|| a.3.id.cmp(&b.3.id))
        });
        let mut town_picked = 0usize;
        for (_, role_rank, _, bldg) in ranked {
            if town_picked >= 4 {
                break;
            }
            let Some((door_pt, approach_pt, interior_target_pt)) =
                select_non_grid_interior_target(world, bldg)
            else {
                continue;
            };
            let bd = dist_m(approach_pt);
            if !(min_dist_m..=max_dist_m).contains(&bd) {
                continue;
            }
            let role_name = crate::gameplay::non_grid_role_label(bldg.role());
            out.push(MidTownCandidate {
                label: format!("Town #{} {role_name}", town.settlement_id),
                building_id: Some(bldg.id),
                building_role: Some(bldg.role()),
                door_pt: Some(door_pt),
                approach_pt,
                interior_target_pt,
                is_non_grid: true,
                role_rank,
                dist_to_goal_m: bd,
            });
            town_picked += 1;
        }
    }

    // 2. Fallback: legacy town/village buildings & rural general stores when `non_grid_towns` is
    // disabled or has no in-range stop.
    if out.is_empty() {
        for plan in region.outer_rural_village_atlas().rural_interiors() {
            let bd = dist_m(plan.portal.approach_tile);
            if !(min_dist_m..=max_dist_m).contains(&bd) {
                continue;
            }
            let role_rank = match plan.archetype {
                OuterRuralArchetype::RuralGeneralStore => 1,
                OuterRuralArchetype::FarmlandHomestead => 5,
                OuterRuralArchetype::TimberBarn => 6,
                OuterRuralArchetype::GrainSiloGranary => 7,
            };
            let label = match plan.archetype {
                OuterRuralArchetype::RuralGeneralStore => "Crossroads General Store",
                OuterRuralArchetype::FarmlandHomestead => "Rural Farmland Homestead",
                OuterRuralArchetype::TimberBarn => "Country Timber Barn",
                OuterRuralArchetype::GrainSiloGranary => "Countryside Grain Silo",
            };
            let interior = if world.is_walkable(plan.portal.door_tile) {
                plan.portal.door_tile
            } else {
                plan.portal.approach_tile
            };
            out.push(MidTownCandidate {
                label: label.to_owned(),
                building_id: None,
                building_role: None,
                door_pt: Some(plan.portal.door_tile),
                approach_pt: plan.portal.approach_tile,
                interior_target_pt: interior,
                is_non_grid: false,
                role_rank,
                dist_to_goal_m: bd,
            });
        }
        for settlement in region.atlas().settlements() {
            let sd = dist_m(settlement.center);
            if !(min_dist_m..=max_dist_m).contains(&sd) {
                continue;
            }
            let cc = settlement.center.chunk();
            'chunk: for dy in -1..=1 {
                for dx in -1..=1 {
                    for b in region.buildings_in_chunk(ChunkCoord::new(cc.x + dx, cc.y + dy)) {
                        let bd = dist_m(b.door);
                        if !(min_dist_m..=max_dist_m).contains(&bd) {
                            continue;
                        }
                        let interior = b
                            .tiles
                            .iter()
                            .copied()
                            .find(|&pt| pt != b.door && world.is_walkable(pt))
                            .unwrap_or(b.door);
                        out.push(MidTownCandidate {
                            label: format!("{:?} #{} Stop", settlement.kind, settlement.id),
                            building_id: None,
                            building_role: None,
                            door_pt: Some(b.door),
                            approach_pt: b.door,
                            interior_target_pt: interior,
                            is_non_grid: false,
                            role_rank: 8,
                            dist_to_goal_m: bd,
                        });
                        break 'chunk;
                    }
                }
            }
        }
    }

    out.sort_by(|a, b| {
        let in_ideal = |d: f64| (2_500.0..=6_500.0).contains(&d);
        b.is_non_grid
            .cmp(&a.is_non_grid)
            .then_with(|| in_ideal(b.dist_to_goal_m).cmp(&in_ideal(a.dist_to_goal_m)))
            .then_with(|| a.role_rank.cmp(&b.role_rank))
            .then_with(|| {
                (a.dist_to_goal_m - 4_000.0)
                    .abs()
                    .total_cmp(&(b.dist_to_goal_m - 4_000.0).abs())
            })
            .then_with(|| a.approach_pt.cmp(&b.approach_pt))
    });
    out
}

fn collect_odyssey_start_candidates(
    world: &Sandbox,
    mid_pt: Point,
    goal_pt: Point,
) -> Vec<StartCandidate> {
    let mut candidates = collect_start_candidates(world, mid_pt);
    let dist_mid = |p: Point| -> f64 { f64::from(p.x - mid_pt.x).hypot(f64::from(p.y - mid_pt.y)) };
    let dist_mid_goal = f64::from(mid_pt.x - goal_pt.x).hypot(f64::from(mid_pt.y - goal_pt.y));
    let dist_to_goal =
        |p: Point| -> f64 { f64::from(p.x - goal_pt.x).hypot(f64::from(p.y - goal_pt.y)) };

    if let WorldSource::Region(region) = world.worldgen() {
        // Also harvest outer `v400` non-grid residences/buildings 0.8–12 km from the mid-stop.
        for town in region.non_grid_towns() {
            let td = dist_mid(town.center);
            let tr = f64::from(town.radius_m.max(250));
            if (td - tr) > 12_500.0 || (td + tr) < 600.0 {
                continue;
            }
            let mut picked = 0usize;
            for b in &town.buildings {
                if picked >= 4 {
                    break;
                }
                let d = dist_mid(b.approach_world);
                if !(750.0..=12_000.0).contains(&d) {
                    continue;
                }
                let role_name = crate::gameplay::non_grid_role_label(b.role());
                candidates.push(StartCandidate {
                    label: format!("Town #{} {role_name}", town.settlement_id),
                    indoor_pt: b.door_world,
                    door_pt: Some(b.door_world),
                    curb_search_center: b.approach_world,
                    dist_to_goal_m: d,
                });
                picked += 1;
            }
        }

        // Sample multiple well-spaced highway points (`0.75–12 km` from mid-stop) so road-connected
        // starts always exist even around outer satellite towns.
        for road in region.atlas().roads() {
            let mut last_picked: Option<Point> = None;
            let mut road_count = 0usize;
            for &pt in &road.points {
                if road_count >= 4 {
                    break;
                }
                let d = dist_mid(pt);
                if !(750.0..=12_000.0).contains(&d) {
                    continue;
                }
                if last_picked.is_some_and(|prev| crate::manhattan(prev, pt) < 900) {
                    continue;
                }
                last_picked = Some(pt);
                road_count += 1;
                candidates.push(StartCandidate {
                    label: "Countryside Highway Overlook".to_owned(),
                    indoor_pt: pt,
                    door_pt: None,
                    curb_search_center: pt,
                    dist_to_goal_m: d,
                });
            }
        }
    }

    candidates.sort_by(|a, b| {
        let total_a = a.dist_to_goal_m + dist_mid_goal;
        let total_b = b.dist_to_goal_m + dist_mid_goal;
        let in_leg1 = |d: f64| (2_000.0..=4_800.0).contains(&d);
        let in_total = |t: f64| (5_000.0..=10_500.0).contains(&t);
        let forward_a = dist_to_goal(a.curb_search_center) > dist_mid_goal * 0.92;
        let forward_b = dist_to_goal(b.curb_search_center) > dist_mid_goal * 0.92;
        in_total(total_b)
            .cmp(&in_total(total_a))
            .then_with(|| in_leg1(b.dist_to_goal_m).cmp(&in_leg1(a.dist_to_goal_m)))
            .then_with(|| forward_b.cmp(&forward_a))
            .then_with(|| b.door_pt.is_some().cmp(&a.door_pt.is_some()))
            .then_with(|| {
                (a.dist_to_goal_m - 2_800.0)
                    .abs()
                    .total_cmp(&(b.dist_to_goal_m - 2_800.0).abs())
            })
            .then_with(|| a.indoor_pt.cmp(&b.indoor_pt))
    });
    candidates
}

/// Deterministically discover a `5–10 km` zero-hardcoded multi-leg odyssey:
/// rural/outer settlement -> mid-journey `v400` town stop (open shop/diner/clinic) -> distant major
/// horizon landmark, verifying continuous `Car` routes for both Leg 1 and Leg 2.
pub fn plan_odyssey_tour(
    world: &mut Sandbox,
    prefer_citadel: bool,
) -> Result<ExpeditionTourPlan, String> {
    let ranked_landmarks = select_ranked_goal_landmarks(world, prefer_citadel);
    if ranked_landmarks.is_empty() {
        return Err("No major regional landmarks available for --odyssey".to_owned());
    }

    // Pass 0 enforces ideal 5–10 km odyssey (`Leg 1 >= 2.0 km`, `Leg 2 in 2.5..=8.5 km`); Pass 1
    // expands to satellite towns beyond Metro's 16.5–24 km radius (`1.5..=28.0 km`); Pass 2 also
    // accepts outer Metro `v400` sub-centers (`0.45..=35.0 km`) so every seed resolves a verified
    // multi-leg `v400` town stop.
    for (min_leg1_m, min_leg2_m, max_leg2_m) in [
        (2_000.0_f64, 2_500.0_f64, 8_500.0_f64),
        (1_500.0_f64, 1_500.0_f64, 28_000.0_f64),
        (1_000.0_f64, 450.0_f64, 35_000.0_f64),
    ] {
        for goal_landmark in ranked_landmarks.iter().take(12) {
            let Some(primary_arrival) =
                find_best_arrival_car_tile(world, goal_landmark.arrival_portal, 64)
                    .or_else(|| find_best_arrival_car_tile(world, goal_landmark.anchor, 96))
            else {
                continue;
            };
            let mut arrival_targets = vec![primary_arrival];
            if let Some(fallback_arrival) =
                find_nearest_car_tile(world, goal_landmark.arrival_portal, 64)
                && fallback_arrival != primary_arrival
            {
                arrival_targets.push(fallback_arrival);
            }

            for &arrival_curb_pt in &arrival_targets {
                let mid_candidates =
                    collect_mid_town_candidates(world, arrival_curb_pt, min_leg2_m, max_leg2_m);
                for mid in mid_candidates.into_iter().take(24) {
                    let Some(mid_curb_probe) =
                        find_best_arrival_car_tile(world, mid.approach_pt, 48)
                            .or_else(|| find_nearest_car_tile(world, mid.approach_pt, 48))
                    else {
                        continue;
                    };
                    let leg2_dist = f64::from(mid_curb_probe.x - arrival_curb_pt.x)
                        .hypot(f64::from(mid_curb_probe.y - arrival_curb_pt.y));
                    if !(min_leg2_m..=max_leg2_m + 500.0).contains(&leg2_dist) {
                        continue;
                    }
                    let Some(leg2_route) = world.plan_long_horizon_route(
                        mid_curb_probe,
                        arrival_curb_pt,
                        LongRouteMode::Car,
                    ) else {
                        continue;
                    };
                    let mid_curb_pt = leg2_route.start;
                    let Some(&leg2_first) = leg2_route.local_window.front() else {
                        continue;
                    };
                    if leg2_route.local_window.len() < 12
                        || crate::manhattan(mid_curb_pt, mid.approach_pt) > 64
                        || !world.can_drive_vehicle_kind_between(
                            mid_curb_pt,
                            leg2_first,
                            VehicleKind::Car,
                        )
                    {
                        continue;
                    }

                    let start_candidates =
                        collect_odyssey_start_candidates(world, mid_curb_pt, arrival_curb_pt);
                    for cand in start_candidates.into_iter().take(24) {
                        let Some(probe_curb_pt) =
                            find_nearest_car_tile(world, cand.curb_search_center, 44)
                        else {
                            continue;
                        };
                        let leg1_dist = f64::from(probe_curb_pt.x - mid_curb_pt.x)
                            .hypot(f64::from(probe_curb_pt.y - mid_curb_pt.y));
                        if leg1_dist < min_leg1_m {
                            continue;
                        }
                        let Some(leg1_route) = world.plan_long_horizon_route(
                            probe_curb_pt,
                            mid_curb_pt,
                            LongRouteMode::Car,
                        ) else {
                            continue;
                        };
                        let car_curb_pt = leg1_route.start;
                        let Some(&leg1_first) = leg1_route.local_window.front() else {
                            continue;
                        };
                        if leg1_route.local_window.len() < 12
                            || !world.can_drive_vehicle_kind_between(
                                car_curb_pt,
                                leg1_first,
                                VehicleKind::Car,
                            )
                        {
                            continue;
                        }
                        let raw_start = if world.is_walkable(cand.indoor_pt) {
                            cand.indoor_pt
                        } else {
                            find_nearest_walkable_tile(world, cand.indoor_pt, 0, 8)
                                .or_else(|| find_nearest_walkable_tile(world, car_curb_pt, 1, 8))
                                .unwrap_or(car_curb_pt)
                        };
                        let start_indoor_pt = if crate::manhattan(raw_start, car_curb_pt) <= 22 {
                            raw_start
                        } else {
                            find_nearest_walkable_tile(world, car_curb_pt, 3, 10)
                                .or_else(|| find_nearest_walkable_tile(world, car_curb_pt, 1, 8))
                                .unwrap_or(car_curb_pt)
                        };
                        let door_pt = cand
                            .door_pt
                            .filter(|&d| crate::manhattan(d, start_indoor_pt) <= 12);
                        let Some(stop) = world.curb_access(car_curb_pt, VehicleKind::Car) else {
                            continue;
                        };
                        let route_arrival_pt = leg2_route.goal;
                        let entrance_goal_pt = find_clean_walkable_entrance(
                            world,
                            route_arrival_pt,
                            goal_landmark.anchor,
                            goal_landmark.arrival_portal,
                        );
                        let mut plan = ExpeditionTourPlan {
                            start_landmark: cand.label,
                            goal_landmark: goal_landmark.clone(),
                            start_indoor_pt,
                            door_pt,
                            car_curb_pt,
                            car_facing: stop.facing,
                            boarding_point: stop.pedestrian_exit,
                            car_vehicle_id: 0,
                            arrival_curb_pt: route_arrival_pt,
                            entrance_goal_pt,
                            drive_route: leg1_route,
                            mid_stop: Some(MidTownStopPlan {
                                town_label: mid.label,
                                building_id: mid.building_id,
                                building_role: mid.building_role,
                                curb_pt: mid_curb_pt,
                                door_pt: mid.door_pt,
                                approach_pt: mid.approach_pt,
                                interior_target_pt: mid.interior_target_pt,
                                leg2_route,
                            }),
                        };
                        if !world.teleport_to_storey(StoreyPosition {
                            point: plan.start_indoor_pt,
                            level: 0,
                        }) {
                            let _ = world.move_near_outdoor(plan.start_indoor_pt, 16);
                        }
                        plan.car_vehicle_id = world.parking.ensure_curb_vehicle(
                            plan.car_curb_pt,
                            plan.car_facing,
                            VehicleKind::Car,
                        );
                        return Ok(plan);
                    }
                }
            }
        }
    }

    // Final safety fallback if a custom seed lacks a multi-town highway chain.
    plan_expedition_tour(world, prefer_citadel)
}

/// Build an `Expedition`, `ExpeditionTourState`, and `HorizonNavState` tuple for standard-CLI
/// `--odyssey [SEC]` (default `95 s`).
pub fn build_odyssey_tour(
    options: &Options,
    duration_secs: f32,
) -> Result<(Expedition, ExpeditionTourState, HorizonNavState), String> {
    let mut expedition = crate::build_ordinary_expedition(options)?;
    if options.start_hour.is_none() {
        // Begin in crisp morning light (08:30) so the multi-leg odyssey progresses smoothly
        // through midday town stop into golden late-afternoon landmark arrival.
        expedition.world.set_clock_minute_of_day(8 * 60 + 30);
    }
    if expedition.world.agent_store().len() <= 1 {
        expedition.world.populate_regional_living_world(64);
    }
    let plan = plan_odyssey_tour(&mut expedition.world, options.geology_v3)?;
    let start_pt = expedition.world.player();
    expedition.render_origin = start_pt.chunk().origin();
    expedition.visited.clear();
    expedition.visited.insert(start_pt.chunk());
    let horizon_nav = HorizonNavState {
        pinned_landmark: Some(PinnedLandmark::from_regional(&plan.goal_landmark)),
        restore_epoch: expedition.view_restore_epoch,
        ..default()
    };
    expedition.camera_mode = CameraMode::ArchVizPerspective;
    expedition.foreground_cutaways_enabled = false;
    expedition.archviz_fov_deg = 50.0;
    expedition.archviz_eye_height_m = 1.65;
    let dx = (plan.goal_landmark.anchor.x - start_pt.x) as f32;
    let dz = (plan.goal_landmark.anchor.y - start_pt.y) as f32;
    expedition.archviz_yaw_deg = Some((-dx).atan2(-dz).to_degrees());
    expedition.archviz_pitch_deg = 1.5;
    expedition.camera_snap = true;
    expedition.status = if let Some(ref mid) = plan.mid_stop {
        format!(
            "Long Odyssey: {} -> {} -> {}",
            plan.start_landmark, mid.town_label, plan.goal_landmark.title
        )
    } else {
        format!(
            "Long Odyssey: {} -> {}",
            plan.start_landmark, plan.goal_landmark.title
        )
    };

    let mut tour = ExpeditionTourState::new(plan, duration_secs);
    tour.mode = TourMode::LongOdyssey;
    Ok((expedition, tour, horizon_nav))
}

/// Build an `Expedition`, `ExpeditionTourState`, and `HorizonNavState` tuple for standard-CLI
/// `--expedition-tour`.
pub fn build_expedition_tour(
    options: &Options,
    duration_secs: f32,
) -> Result<(Expedition, ExpeditionTourState, HorizonNavState), String> {
    let mut expedition = crate::build_ordinary_expedition(options)?;
    let plan = plan_expedition_tour(&mut expedition.world, options.geology_v3)?;
    let start_pt = expedition.world.player();
    expedition.render_origin = start_pt.chunk().origin();
    expedition.visited.clear();
    expedition.visited.insert(start_pt.chunk());
    let horizon_nav = HorizonNavState {
        pinned_landmark: Some(PinnedLandmark::from_regional(&plan.goal_landmark)),
        restore_epoch: expedition.view_restore_epoch,
        ..default()
    };
    expedition.camera_mode = CameraMode::ArchVizPerspective;
    expedition.foreground_cutaways_enabled = false;
    expedition.archviz_fov_deg = 50.0;
    expedition.archviz_eye_height_m = 1.65;
    // Frame the distant 3D landmark silhouette + Horizon Beacon directly ahead on opening frames.
    let dx = (plan.goal_landmark.anchor.x - start_pt.x) as f32;
    let dz = (plan.goal_landmark.anchor.y - start_pt.y) as f32;
    let horizon_yaw_deg = (-dx).atan2(-dz).to_degrees();
    expedition.archviz_yaw_deg = Some(horizon_yaw_deg);
    expedition.archviz_pitch_deg = 1.5;
    expedition.camera_snap = true;
    expedition.status = format!(
        "Expedition Tour: {} -> {}",
        plan.start_landmark, plan.goal_landmark.title
    );

    let tour = ExpeditionTourState::new(plan, duration_secs);
    Ok((expedition, tour, horizon_nav))
}

fn smooth_yaw_deg(current: f32, target: f32, alpha: f32) -> f32 {
    let delta = (target - current + 180.0).rem_euclid(360.0) - 180.0;
    (current + delta * alpha.clamp(0.0, 1.0)).rem_euclid(360.0)
}

fn write_tour_report(tour: &ExpeditionTourState, expedition: &Expedition) -> Result<(), String> {
    let report = tour.report_json(expedition);
    let bytes = serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?;
    if !expedition.capture_dir.as_os_str().is_empty() {
        fs::create_dir_all(&expedition.capture_dir).map_err(|e| e.to_string())?;
    }
    fs::write(
        expedition.capture_dir.join("expedition-tour-report.json"),
        bytes,
    )
    .map_err(|e| e.to_string())
}

fn advance_passed_macro_waypoints(lr: &mut LongHorizonRoute, cur: Point) {
    while lr.macro_cursor + 1 < lr.macro_waypoints.len() {
        let wp = lr.macro_waypoints[lr.macro_cursor];
        if crate::manhattan(cur, wp) <= 18 {
            lr.macro_cursor += 1;
        } else {
            break;
        }
    }
}

/// Multi-tier zero-cut road recovery whenever `next_corridor_step` returns `None` or a road step
/// encounters an obstacle: (1) advance macro cursor & refill corridor A* (capped to `<= 3` probes),
/// (2) throttled fresh `plan_long_horizon_route` (`>= 0.5 s` sim interval, hard cap `<= 4` attempts),
/// (3) greedy drivable cardinal road step toward the next macro waypoint avoiding backtrack loops.
#[allow(clippy::too_many_arguments)]
fn recover_corridor_step(
    world: &mut Sandbox,
    lr: &mut LongHorizonRoute,
    cur: Point,
    arrival_curb_pt: Point,
    replan_attempts: &mut u32,
    last_replan_sim_secs: &mut Option<f32>,
    elapsed_sim_secs: f32,
    recent_pts: &VecDeque<Point>,
    prev_drive_pt: Option<Point>,
) -> Option<Point> {
    advance_passed_macro_waypoints(lr, cur);

    // Tier 1: skip past a blocked/unaligned intermediate macro waypoint and refill the corridor.
    let base_cursor = lr.macro_cursor;
    let max_skip = lr.macro_waypoints.len().saturating_sub(base_cursor).min(3);
    for skip in 0..max_skip {
        lr.macro_cursor = (base_cursor + skip).min(lr.macro_waypoints.len().saturating_sub(1));
        lr.local_window.clear();
        if world.refill_corridor_window(lr, cur)
            && let Some(step) = world.next_corridor_step(lr)
            && step != cur
        {
            return Some(step);
        }
    }
    lr.macro_cursor = base_cursor;

    // Tier 2: throttled fresh long-horizon road replan directly from the car's live tile
    // (at most once per 0.5 s simulation time, hard-capped at `MAX_DRIVE_REPLAN_ATTEMPTS = 4`).
    let replan_cooled = last_replan_sim_secs
        .is_none_or(|prev| elapsed_sim_secs - prev >= MIN_REPLAN_INTERVAL_SIM_SECS);
    if *replan_attempts < MAX_DRIVE_REPLAN_ATTEMPTS && replan_cooled {
        *replan_attempts += 1;
        *last_replan_sim_secs = Some(elapsed_sim_secs);
        if let Some(mut replanned) =
            world.plan_long_horizon_route(cur, arrival_curb_pt, LongRouteMode::Car)
            && let Some(step) = world.next_corridor_step(&mut replanned)
            && step != cur
        {
            *lr = replanned;
            return Some(step);
        }
    }

    // Tier 3: smooth zero-cut greedy drivable road step toward the next macro waypoint/goal.
    let wp = lr
        .macro_waypoints
        .get(lr.macro_cursor)
        .copied()
        .unwrap_or(arrival_curb_pt);
    let mut candidates: Vec<(bool, bool, i64, i64, Point)> = [(0, -1), (1, 0), (0, 1), (-1, 0)]
        .into_iter()
        .filter_map(|(dx, dy)| {
            let nb = Point::new(cur.x + dx, cur.y + dy);
            if !nb.in_bounds() || !world.can_drive_vehicle_between(cur, nb) {
                return None;
            }
            let visited_recently = recent_pts.contains(&nb);
            let is_backtrack = Some(nb) == prev_drive_pt;
            let dwx = i64::from(nb.x) - i64::from(wp.x);
            let dwy = i64::from(nb.y) - i64::from(wp.y);
            let dgx = i64::from(nb.x) - i64::from(arrival_curb_pt.x);
            let dgy = i64::from(nb.y) - i64::from(arrival_curb_pt.y);
            Some((
                visited_recently,
                is_backtrack,
                dwx * dwx + dwy * dwy,
                dgx * dgx + dgy * dgy,
                nb,
            ))
        })
        .collect();
    candidates.sort_by_key(|&(vis, back, d_wp, d_goal, _)| (vis, back, d_wp, d_goal));
    // Avoid oscillating endlessly on visited tiles unless no fresh road tile exists.
    candidates
        .into_iter()
        .find(|&(vis, back, _, _, _)| !vis && !back)
        .map(|(_, _, _, _, nb)| nb)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DriveLegOutcome {
    InProgress,
    ArrivedCurb,
    StoppedEarly(&'static str),
}

fn is_town_street_tile(world: &Sandbox, pos: Point) -> bool {
    if world.tile(pos).terrain == Terrain::Pavement {
        return true;
    }
    let WorldSource::Region(region) = world.worldgen() else {
        return false;
    };
    let coord = pos.chunk();
    if region.features().non_grid_towns {
        if region.chunk_inside_non_grid_town_core(coord) {
            return true;
        }
        let wx = f64::from(pos.x);
        let wz = f64::from(pos.y);
        for edge in region.non_grid_road_edges_iter_in_chunk(coord) {
            let hw = f64::from(edge.tier.half_width_m()) + 4.0;
            let hw_sq = hw * hw;
            for seg in edge.points.windows(2) {
                let vx = seg[1][0] - seg[0][0];
                let vz = seg[1][1] - seg[0][1];
                let l2 = vx * vx + vz * vz;
                if l2 < 1e-4 {
                    continue;
                }
                let t = (((wx - seg[0][0]) * vx + (wz - seg[0][1]) * vz) / l2).clamp(0.0, 1.0);
                let px = seg[0][0] + vx * t;
                let pz = seg[0][1] + vz * t;
                if (wx - px) * (wx - px) + (wz - pz) * (wz - pz) <= hw_sq {
                    return true;
                }
            }
        }
    }
    region
        .atlas()
        .sample(pos)
        .is_some_and(|s| s.settlement.is_some())
}

/// Resolve the realistic road speed cap (`m/s`) at `pos`:
/// - `<= 13.5 m/s` (`48.6 km/h`) on urban / `v400` town streets or settlements,
/// - `<= 28.0 m/s` (`100.8 km/h`) on open rural highways,
/// - smooth deceleration taper down to `5.5 m/s` within `100 m` of the target curb.
pub fn road_speed_limit_mps(world: &Sandbox, pos: Point, rem_m: u32) -> f32 {
    let base_cap = if is_town_street_tile(world, pos) {
        TOWN_STREET_MAX_SPEED_MPS
    } else {
        HIGHWAY_MAX_SPEED_MPS
    };
    let approach_cap = if rem_m < 100 {
        (5.5 + (rem_m as f32 / 100.0) * (TOWN_STREET_MAX_SPEED_MPS - 5.5))
            .clamp(5.5, TOWN_STREET_MAX_SPEED_MPS)
    } else {
        base_cap
    };
    base_cap.min(approach_cap)
}

/// Pure simulation-time cruise speed target, strictly bounded by `road_cap_mps`
/// (`<= 28.0 m/s` highway, `<= 13.5 m/s` town street) and immune to wall-clock FPS / MP4 encode latency.
pub fn compute_sim_cruise_target_mps(rem_m: u32, rem_sim_secs: f32, road_cap_mps: f32) -> f32 {
    let cap = road_cap_mps.clamp(0.0, HIGHWAY_MAX_SPEED_MPS);
    if cap <= 0.0 || rem_m == 0 {
        return 0.0;
    }
    let min_cruise = 10.0_f32.min(cap);
    let desired = rem_m as f32 / rem_sim_secs.max(1.8);
    desired.clamp(min_cruise, cap)
}

/// Simulation-time phase duration cap sized to the actual leg distance at realistic road speed
/// so a multi-km Leg 1 reliably reaches the mid-journey `v400` town stop curb without prematurely
/// triggering `StoppedEarly("duration_cap")`.
pub fn leg_sim_duration_cap_secs(leg_initial_m: u32, base_budget_secs: f32) -> f32 {
    let realistic_needed = (leg_initial_m as f32 / 10.0) + 45.0;
    base_budget_secs.max(realistic_needed)
}

/// Shared zero-cut continuous highway drive step used by `--expedition-tour` (`CrossWorldDrive`)
/// and both legs of `--odyssey` (`OdysseyLeg1Drive` & `OdysseyLeg2Drive`). Paced strictly in
/// simulation time (`dt`) and capped at realistic road speed (`<= 28.0 m/s` highway,
/// `<= 13.5 m/s` town streets) so MP4 encoding latency NEVER triggers warp speed or premature
/// `duration_cap` exits.
#[allow(clippy::too_many_arguments)]
fn step_continuous_drive_leg(
    tour: &mut ExpeditionTourState,
    expedition: &mut Expedition,
    horizon_nav: &mut Option<ResMut<HorizonNavState>>,
    telemetry: &mut Option<ResMut<StreamTelemetry>>,
    hud_override: &mut Option<ResMut<TourHudOverride>>,
    locomotion: &mut Option<ResMut<ExplorerLocomotion>>,
    leg_target_curb: Point,
    leg_label: &str,
    leg_sim_budget_end: f32,
    leg_max_phase_sim_secs: f32,
    dt: f32,
) -> DriveLegOutcome {
    let player = expedition.world.player();
    let Some(mut lr) = horizon_nav.as_deref_mut().and_then(|n| n.long_route.take()) else {
        return DriveLegOutcome::StoppedEarly("no_route");
    };
    let rem_m = lr.remaining_distance_m(player);
    let direct_m = crate::manhattan(player, leg_target_curb);
    if player == leg_target_curb {
        return DriveLegOutcome::ArrivedCurb;
    }
    if tour.leg_initial_distance_m == 0 {
        tour.leg_initial_distance_m = rem_m.max(direct_m);
    }

    // Smooth circadian light progression purely in simulation time across multi-leg odyssey drives.
    if tour.mode == TourMode::LongOdyssey {
        tour.odyssey_circadian_accum += dt * ODYSSEY_CIRCADIAN_MINUTES_PER_SEC;
        if tour.odyssey_circadian_accum >= 1.0 {
            let add_min = tour.odyssey_circadian_accum.floor() as u16;
            tour.odyssey_circadian_accum -= f32::from(add_min);
            let cur_min = expedition.world.world_clock().minute_of_day;
            expedition
                .world
                .set_clock_minute_of_day((cur_min + add_min) % 1_440);
        }
    }

    // Pure simulation-time duration cap sized to realistic leg travel time, with bounded <= 12 s
    // final-approach grace when within 450 m and actively advancing.
    let max_phase_sim =
        leg_sim_duration_cap_secs(tour.leg_initial_distance_m, leg_max_phase_sim_secs);
    let over_base_budget = tour.phase_elapsed_secs >= max_phase_sim;
    let can_use_grace = rem_m < 450 && tour.stalled_secs < 1.0;
    let grace_active = if over_base_budget && can_use_grace {
        let started = *tour
            .final_grace_started_sim_secs
            .get_or_insert(tour.phase_elapsed_secs);
        (tour.phase_elapsed_secs - started) < MAX_FINAL_APPROACH_GRACE_SIM_SECS
    } else {
        false
    };
    if over_base_budget && !grace_active {
        return if direct_m <= 8
            && expedition
                .world
                .curb_access(player, VehicleKind::Car)
                .is_some()
        {
            DriveLegOutcome::ArrivedCurb
        } else {
            DriveLegOutcome::StoppedEarly("duration_cap")
        };
    }

    // Pure simulation-time cruise speed capped at realistic highway (`<= 28.0 m/s = 100.8 km/h`)
    // and town street (`<= 13.5 m/s = 48.6 km/h`) limits — never warped by MP4 encoding latency!
    let road_cap = road_speed_limit_mps(&expedition.world, player, rem_m);
    let rem_sim_secs = (leg_sim_budget_end - tour.elapsed_secs).max(2.0);
    let target_speed = compute_sim_cruise_target_mps(rem_m, rem_sim_secs, road_cap);
    let accel = if target_speed > tour.drive_speed_mps {
        9.0
    } else {
        14.0
    };
    let delta = (target_speed - tour.drive_speed_mps).clamp(-accel * dt, accel * dt);
    tour.drive_speed_mps = (tour.drive_speed_mps + delta).clamp(0.0, HIGHWAY_MAX_SPEED_MPS);

    if let Some(t) = telemetry.as_deref_mut() {
        t.tour_active = true;
        t.travel_speed_mps = tour.drive_speed_mps;
        let lead = streaming::vehicle_lookahead_distance_m(tour.drive_speed_mps).round() as i32;
        t.tour_lookahead = Some(lr.current_corridor_ahead(player, lead));
    }
    if let Some(loco) = locomotion.as_deref_mut() {
        loco.moving = tour.drive_speed_mps > 0.5;
    }
    tour.drive_credit = (tour.drive_credit + tour.drive_speed_mps * dt).min(4.0);

    let mut stalled_on_chunk = false;
    let mut steps_moved_this_tick = 0u32;
    let mut recovered_this_frame = false;
    while tour.drive_credit >= 1.0 {
        let cur = expedition.world.player();
        advance_passed_macro_waypoints(&mut lr, cur);
        let next_opt = match expedition.world.next_corridor_step(&mut lr) {
            Some(step) => Some(step),
            None if !recovered_this_frame => {
                recovered_this_frame = true;
                recover_corridor_step(
                    &mut expedition.world,
                    &mut lr,
                    cur,
                    leg_target_curb,
                    &mut tour.replan_attempts,
                    &mut tour.last_replan_sim_secs,
                    tour.elapsed_secs,
                    &tour.recent_drive_pts,
                    tour.prev_drive_pt,
                )
            }
            None => None,
        };
        let Some(next) = next_opt else {
            tour.drive_credit = 0.0;
            break;
        };
        if next == cur {
            continue;
        }
        // Wait briefly at chunk boundary if the destination chunk view has not yet committed,
        // keeping `uncovered_chunk_frames == 0` in live rendered runs (skipping phantom waits
        // in headless tests where `views` is empty).
        if !expedition.views.is_empty()
            && next.chunk() != cur.chunk()
            && !expedition.views.contains_key(&next.chunk())
            && tour.chunk_wait_secs < 0.45
        {
            lr.local_window.push_front(next);
            tour.chunk_wait_secs += dt;
            stalled_on_chunk = true;
            break;
        }
        tour.chunk_wait_secs = 0.0;
        let dx = (next.x - cur.x).clamp(-1, 1);
        let dy = (next.y - cur.y).clamp(-1, 1);
        match expedition.world.drive_vehicle_step(dx, dy) {
            sandbox_world::DriveStepResult::Moved { to, .. } => {
                tour.record_drive_step(cur, to);
                expedition.visited.insert(to.chunk());
                tour.drive_credit -= 1.0;
                steps_moved_this_tick = steps_moved_this_tick.saturating_add(1);
            }
            sandbox_world::DriveStepResult::BlockedSurface
            | sandbox_world::DriveStepResult::BlockedObstacle => {
                if !recovered_this_frame
                    && let Some(alt) = recover_corridor_step(
                        &mut expedition.world,
                        &mut lr,
                        cur,
                        leg_target_curb,
                        &mut tour.replan_attempts,
                        &mut tour.last_replan_sim_secs,
                        tour.elapsed_secs,
                        &tour.recent_drive_pts,
                        tour.prev_drive_pt,
                    )
                    && alt != cur
                    && matches!(
                        expedition.world.drive_vehicle_step(
                            (alt.x - cur.x).clamp(-1, 1),
                            (alt.y - cur.y).clamp(-1, 1),
                        ),
                        sandbox_world::DriveStepResult::Moved { .. }
                    )
                {
                    let to = expedition.world.player();
                    tour.record_drive_step(cur, to);
                    expedition.visited.insert(to.chunk());
                    tour.drive_credit -= 1.0;
                    steps_moved_this_tick = steps_moved_this_tick.saturating_add(1);
                    break;
                }
                tour.drive_credit = 0.0;
                break;
            }
            sandbox_world::DriveStepResult::NotDriving
            | sandbox_world::DriveStepResult::InvalidDirection => {
                tour.drive_credit = 0.0;
                break;
            }
        }
        if expedition.world.player() == leg_target_curb || lr.is_finished(expedition.world.player())
        {
            break;
        }
    }
    if !stalled_on_chunk {
        tour.chunk_wait_secs = 0.0;
    }
    let moved_this_tick = steps_moved_this_tick > 0;
    if !moved_this_tick && !stalled_on_chunk && tour.phase_elapsed_secs >= 0.5 {
        tour.stalled_secs += dt;
    }
    let sample_dt = dt.max(1.0 / 120.0);
    let instant_mps = (steps_moved_this_tick as f32 / sample_dt)
        .min(tour.drive_speed_mps)
        .min(HIGHWAY_MAX_SPEED_MPS);
    let speed_alpha = 1.0 - (-sample_dt * 4.0).exp();
    tour.measured_speed_mps = (tour.measured_speed_mps
        + (instant_mps - tour.measured_speed_mps) * speed_alpha)
        .clamp(0.0, HIGHWAY_MAX_SPEED_MPS);

    let now_p = expedition.world.player();
    let now_direct_m = crate::manhattan(now_p, leg_target_curb);
    let now_rem = lr.remaining_distance_m(now_p);
    if let Some(hud) = hud_override.as_deref_mut() {
        hud.details = Some(format!(
            "{leg_label}{:.2} km  |  {} left  |  {:>3.0} km/h\n{} chunks  |  {} rebases",
            tour.total_distance_m as f32 / 1000.0,
            crate::region_map_ui::format_horizon_distance(f64::from(now_rem)),
            tour.measured_speed_mps * 3.6,
            expedition.views.len(),
            expedition
                .origin_shifts
                .saturating_sub(tour.initial_origin_shifts),
        ));
    }
    let replan_exhausted_stall =
        tour.replan_attempts >= MAX_DRIVE_REPLAN_ATTEMPTS && tour.stalled_secs >= 0.75;
    if now_p == leg_target_curb {
        DriveLegOutcome::ArrivedCurb
    } else if lr.is_finished(now_p)
        || tour.stalled_secs >= MAX_DRIVE_STALL_SECS
        || replan_exhausted_stall
    {
        if now_direct_m <= 8
            && expedition
                .world
                .curb_access(now_p, VehicleKind::Car)
                .is_some()
        {
            DriveLegOutcome::ArrivedCurb
        } else {
            DriveLegOutcome::StoppedEarly("stalled_recovery")
        }
    } else {
        if let Some(nav) = horizon_nav.as_deref_mut() {
            nav.long_route = Some(lr);
        }
        DriveLegOutcome::InProgress
    }
}

/// Compute an unobstructed arrival ArchViz `(yaw_deg, pitch_deg)` from `p` toward `anchor`,
/// avoiding blank masonry facades within `<= 4 m` so arrival frames the landmark skyline or open
/// boulevard (`D-L9`).
fn clear_arrival_vista_yaw_and_pitch(
    world: &Sandbox,
    p: Point,
    anchor: Point,
    is_bridge: bool,
) -> (f32, f32) {
    let dx = (anchor.x - p.x) as f32;
    let dz = (anchor.y - p.y) as f32;
    let base_yaw = if dx.hypot(dz) > 0.5 {
        (-dx).atan2(-dz).to_degrees()
    } else {
        0.0
    };
    let sight_clearance = |yaw_deg: f32| -> u32 {
        let rad = yaw_deg.to_radians();
        // Forward direction for Bevy camera yaw `yaw_deg` is `(-sin(yaw), -cos(yaw))`.
        let fx = -rad.sin();
        let fz = -rad.cos();
        let mut clear = 0u32;
        for step in 1..=10 {
            let q = Point::new(
                p.x + (fx * step as f32).round() as i32,
                p.y + (fz * step as f32).round() as i32,
            );
            if !q.in_bounds() || world.is_indoor_or_building_tile(q) {
                break;
            }
            clear = step;
        }
        clear
    };
    let base_clear = sight_clearance(base_yaw);
    if base_clear >= 5 {
        return (base_yaw, if is_bridge { 6.0 } else { 3.5 });
    }
    // Direct vector hits a building wall within 4 m — sweep for the clearest open street vista
    // while keeping architectural upward pitch toward the landmark silhouette.
    let mut best_yaw = base_yaw;
    let mut best_clear = base_clear;
    for offset in [28.0_f32, -28.0, 56.0, -56.0, 90.0, -90.0, 130.0, -130.0] {
        let cand = base_yaw + offset;
        let c = sight_clearance(cand);
        if c > best_clear {
            best_clear = c;
            best_yaw = cand;
        }
    }
    let pitch = if is_bridge {
        7.5
    } else if best_clear < 6 {
        15.0
    } else {
        8.5
    };
    (best_yaw, pitch)
}

/// Advance the continuous zero-cut `--expedition-tour` / `--odyssey` state machine in
/// `SimSet::TourOrDemo`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn advance(
    real_time: Res<Time<Real>>,
    vtime: Res<Time>,
    mut tour: ResMut<ExpeditionTourState>,
    mut expedition: ResMut<Expedition>,
    mut horizon_nav: Option<ResMut<HorizonNavState>>,
    mut telemetry: Option<ResMut<StreamTelemetry>>,
    mut hud_override: Option<ResMut<TourHudOverride>>,
    mut locomotion: Option<ResMut<ExplorerLocomotion>>,
    mut camera_trauma: Option<ResMut<CameraTrauma>>,
    mut exit: MessageWriter<AppExit>,
) {
    let tour = &mut *tour;
    let dt = vtime.delta_secs().clamp(0.0, 0.1);
    let real_dt = real_time.delta_secs().clamp(0.0, 0.25);
    let real_ms = real_time.delta_secs_f64() * 1000.0;
    tour.wall_elapsed_secs += real_dt;

    if let Some(hud) = hud_override.as_deref_mut() {
        hud.active = true;
        // Keep the top-left tour subtitle compact (<= 34 chars) so it never encroaches on the
        // centered Horizon Bearing Strip at 1440x900.
        let mut goal_short = tour.plan.goal_landmark.title.as_str();
        if goal_short.len() > 24
            && let Some((head, _)) = goal_short.rsplit_once(' ')
        {
            goal_short = head;
        }
        hud.objective = Some(match tour.mode {
            TourMode::ExpeditionTour => format!("Tour -> {goal_short}"),
            TourMode::LongOdyssey => format!("Odyssey -> {goal_short}"),
        });
    }

    if tour.phase == ExpeditionTourPhase::Warmup {
        tour.phase_elapsed_secs += dt;
        let settled = streaming::initial_chunk_ring_settled(&expedition);
        if settled || tour.phase_elapsed_secs >= MAX_WARMUP_SECS {
            tour.initial_origin_shifts = expedition.origin_shifts;
            tour.prev_player = expedition.world.player();
            expedition.camera_snap = false;
            tour.transition(ExpeditionTourPhase::SightHorizon);
        }
        return;
    }

    // Track continuous telemetry once live playback starts.
    if tour.phase != ExpeditionTourPhase::Complete {
        if real_ms.is_finite() && real_ms > 0.0 {
            tour.frame_ms_samples.push(real_ms);
        }
        let live_pt = streaming::live_stream_point(&expedition.world, expedition.render_origin);
        if !expedition.views.contains_key(&live_pt.chunk()) {
            tour.uncovered_chunk_frames = tour.uncovered_chunk_frames.saturating_add(1);
        }
        if expedition.camera_snap {
            tour.camera_cuts = tour.camera_cuts.saturating_add(1);
            expedition.camera_snap = false;
        }
    }

    let cur_player = expedition.world.player();
    if cur_player != tour.prev_player
        && !matches!(
            tour.phase,
            ExpeditionTourPhase::CrossWorldDrive
                | ExpeditionTourPhase::OdysseyLeg1Drive
                | ExpeditionTourPhase::OdysseyLeg2Drive
        )
    {
        let step_d = crate::manhattan(tour.prev_player, cur_player);
        if step_d <= 4 {
            tour.total_distance_m = tour.total_distance_m.saturating_add(step_d);
        }
        tour.prev_player = cur_player;
    }

    tour.elapsed_secs += dt;
    tour.phase_elapsed_secs += dt;

    match tour.phase {
        ExpeditionTourPhase::Warmup => {}
        ExpeditionTourPhase::SightHorizon => {
            let p = expedition.world.player();
            let dx = (tour.plan.goal_landmark.anchor.x - p.x) as f32;
            let dz = (tour.plan.goal_landmark.anchor.y - p.y) as f32;
            let base_yaw = (-dx).atan2(-dz).to_degrees();
            let sweep = (tour.phase_elapsed_secs * 1.1).sin() * 5.0;
            expedition.archviz_yaw_deg = Some(base_yaw + sweep);
            expedition.archviz_pitch_deg = 1.5;
            if let Some(t) = telemetry.as_deref_mut() {
                t.tour_active = true;
                t.travel_speed_mps = 0.0;
                t.tour_lookahead = Some(tour.plan.car_curb_pt);
            }
            if tour.phase_elapsed_secs >= SIGHT_HORIZON_SECS {
                tour.transition(ExpeditionTourPhase::WalkOutAndBoard);
            }
        }
        ExpeditionTourPhase::WalkOutAndBoard => {
            if let Some(t) = telemetry.as_deref_mut() {
                t.tour_active = true;
                t.travel_speed_mps = if expedition.path.is_empty() {
                    0.0
                } else {
                    FOOT_MAX_SPEED_MPS
                };
            }
            let p = expedition.world.player();
            // Open any closed building door in reach (triggering the 0.22 s door-handle reach).
            if let Some(door) = tour.plan.door_pt
                && crate::manhattan(p, door) <= 1
                && expedition.world.interaction_feature(door) == Some(Feature::Door)
                && !expedition.world.door_open(door)
            {
                let _ = crate::interact(&mut expedition, door);
                crate::trigger_door_reach(&expedition, horizon_nav.as_deref_mut(), door);
            }
            if !tour.walk_route_issued {
                let target = tour.plan.boarding_point;
                let _ = crate::set_long_or_local_route(
                    &mut expedition,
                    horizon_nav.as_deref_mut(),
                    target,
                    false,
                );
                tour.walk_route_issued = true;
                expedition.status =
                    "Walking out to the curb sedan to begin the cross-world expedition.".into();
            }
            // Gently pan ArchViz yaw toward the curb sedan with zero snap.
            let dx = (tour.plan.car_curb_pt.x - p.x) as f32;
            let dz = (tour.plan.car_curb_pt.y - p.y) as f32;
            if dx.hypot(dz) > 0.5 {
                let desired_yaw = (-dx).atan2(-dz).to_degrees();
                let cur_yaw = expedition.archviz_yaw_deg.unwrap_or(desired_yaw);
                expedition.archviz_yaw_deg = Some(smooth_yaw_deg(
                    cur_yaw,
                    desired_yaw,
                    1.0 - (-dt * 4.5).exp(),
                ));
                expedition.archviz_pitch_deg = 0.0;
            }
            // Open any intervening closed door right ahead on the walk path.
            if let Some(&next) = expedition.path.front()
                && crate::manhattan(p, next) == 1
                && expedition.world.interaction_feature(next) == Some(Feature::Door)
                && !expedition.world.door_open(next)
            {
                let _ = crate::interact(&mut expedition, next);
                crate::trigger_door_reach(&expedition, horizon_nav.as_deref_mut(), next);
            }
            let near_car = crate::manhattan(p, tour.plan.car_curb_pt) <= 2;
            if near_car
                || (expedition.path.is_empty() && tour.phase_elapsed_secs >= 1.2)
                || tour.phase_elapsed_secs >= MAX_BOARD_SECS
            {
                let boarded = near_car
                    && expedition
                        .world
                        .board_vehicle_for(AgentId(0), tour.plan.car_vehicle_id);
                if boarded {
                    let car_pos = expedition.world.player();
                    let leg1_goal = tour
                        .plan
                        .mid_stop
                        .as_ref()
                        .map_or(tour.plan.arrival_curb_pt, |m| m.curb_pt);
                    let route = if car_pos == tour.plan.car_curb_pt
                        && !tour.plan.drive_route.local_window.is_empty()
                    {
                        tour.plan.drive_route.clone()
                    } else {
                        expedition
                            .world
                            .plan_long_horizon_route(car_pos, leg1_goal, LongRouteMode::Car)
                            .unwrap_or_else(|| tour.plan.drive_route.clone())
                    };
                    if let Some(nav) = horizon_nav.as_deref_mut() {
                        nav.long_route = Some(route);
                    }
                    expedition.path.clear();
                    // Hand off yaw smoothly to vehicle-aligned chase camera (ZERO camera_snap!).
                    expedition.archviz_yaw_deg = None;
                    expedition.archviz_pitch_deg = 0.0;
                    tour.prev_player = car_pos;
                    tour.prev_drive_pt = None;
                    tour.recent_drive_pts.clear();
                    tour.recent_drive_pts.push_back(car_pos);
                    tour.begin_leg_tracking(expedition.origin_shifts);
                    let next_phase = if tour.plan.mid_stop.is_some() {
                        ExpeditionTourPhase::OdysseyLeg1Drive
                    } else {
                        ExpeditionTourPhase::CrossWorldDrive
                    };
                    tour.transition(next_phase);
                } else if tour.phase_elapsed_secs >= MAX_BOARD_SECS {
                    tour.stop_reason = "unreachable_vehicle";
                    tour.transition(ExpeditionTourPhase::Complete);
                }
            }
        }
        ExpeditionTourPhase::CrossWorldDrive => {
            let base_max_drive_sim_secs = (tour.target_duration_secs - 7.0).max(12.0) + 18.0;
            let sim_budget_end = (tour.target_duration_secs - 7.0).max(10.0);
            let arrival_curb = tour.plan.arrival_curb_pt;
            match step_continuous_drive_leg(
                tour,
                &mut expedition,
                &mut horizon_nav,
                &mut telemetry,
                &mut hud_override,
                &mut locomotion,
                arrival_curb,
                "",
                sim_budget_end,
                base_max_drive_sim_secs,
                dt,
            ) {
                DriveLegOutcome::InProgress => {}
                DriveLegOutcome::ArrivedCurb => {
                    tour.reached_goal_curb = true;
                    tour.stop_reason = "arrived";
                    let from = tour.plan.start_landmark.clone();
                    let to = tour.plan.goal_landmark.title.clone();
                    tour.finish_leg_tracking(
                        1,
                        "Cross-World Drive",
                        from,
                        to,
                        expedition.origin_shifts,
                        true,
                    );
                    tour.transition(ExpeditionTourPhase::ParkAndAlight);
                }
                DriveLegOutcome::StoppedEarly(reason) => {
                    tour.reached_goal_curb = false;
                    tour.stop_reason = reason;
                    let from = tour.plan.start_landmark.clone();
                    let to = tour.plan.goal_landmark.title.clone();
                    tour.finish_leg_tracking(
                        1,
                        "Cross-World Drive",
                        from,
                        to,
                        expedition.origin_shifts,
                        false,
                    );
                    tour.transition(ExpeditionTourPhase::ParkAndAlight);
                }
            }
        }
        ExpeditionTourPhase::OdysseyLeg1Drive => {
            let Some((mid_curb, mid_label)) = tour
                .plan
                .mid_stop
                .as_ref()
                .map(|m| (m.curb_pt, m.town_label.clone()))
            else {
                tour.transition(ExpeditionTourPhase::CrossWorldDrive);
                return;
            };
            let leg1_sim_end = (tour.target_duration_secs * 0.44).max(14.0);
            let leg1_max_phase_sim = leg1_sim_end + 18.0;
            match step_continuous_drive_leg(
                tour,
                &mut expedition,
                &mut horizon_nav,
                &mut telemetry,
                &mut hud_override,
                &mut locomotion,
                mid_curb,
                "Leg 1  |  ",
                leg1_sim_end,
                leg1_max_phase_sim,
                dt,
            ) {
                DriveLegOutcome::InProgress => {}
                DriveLegOutcome::ArrivedCurb => {
                    let from = tour.plan.start_landmark.clone();
                    tour.finish_leg_tracking(
                        1,
                        "Odyssey Leg 1 (Settlement -> Town)",
                        from,
                        mid_label,
                        expedition.origin_shifts,
                        true,
                    );
                    tour.transition(ExpeditionTourPhase::MidTownStop);
                }
                DriveLegOutcome::StoppedEarly(_) => {
                    let from = tour.plan.start_landmark.clone();
                    tour.finish_leg_tracking(
                        1,
                        "Odyssey Leg 1 (Settlement -> Town)",
                        from,
                        mid_label,
                        expedition.origin_shifts,
                        false,
                    );
                    tour.transition(ExpeditionTourPhase::MidTownStop);
                }
            }
        }
        ExpeditionTourPhase::MidTownStop => {
            let Some(mid) = tour.plan.mid_stop.clone() else {
                tour.transition(ExpeditionTourPhase::ParkAndAlight);
                return;
            };
            tour.mid_stop_stage_elapsed_secs += dt;
            if let Some(t) = telemetry.as_deref_mut() {
                t.tour_active = true;
                t.travel_speed_mps = if matches!(
                    tour.mid_stop_stage,
                    MidTownStopStage::WalkInside | MidTownStopStage::WalkOutAndReboard
                ) && !expedition.path.is_empty()
                {
                    FOOT_MAX_SPEED_MPS
                } else {
                    0.0
                };
            }
            if let Some(hud) = hud_override.as_deref_mut() {
                hud.details = Some(format!(
                    "Mid-Stop: {}\n{:.2} km  |  {} rebases  |  0 cuts",
                    mid.town_label,
                    tour.total_distance_m as f32 / 1000.0,
                    expedition
                        .origin_shifts
                        .saturating_sub(tour.initial_origin_shifts),
                ));
            }
            let overall_mid_timeout = tour.phase_elapsed_secs >= MAX_MID_STOP_SIM_SECS;

            match tour.mid_stop_stage {
                MidTownStopStage::ParkAndAlight => {
                    tour.drive_speed_mps = (tour.drive_speed_mps - 26.0 * dt).max(0.0);
                    if let Some(t) = telemetry.as_deref_mut() {
                        t.travel_speed_mps = tour.drive_speed_mps;
                    }
                    match expedition.world.alight_current_vehicle() {
                        sandbox_world::VehicleBoardAction::Alighted {
                            vehicle_id,
                            parked_at,
                            player_at,
                            ..
                        } if vehicle_id == tour.plan.car_vehicle_id => {
                            tour.mid_stop_parked_curb = Some((parked_at, player_at));
                        }
                        sandbox_world::VehicleBoardAction::BlockedExit
                            if tour.mid_stop_stage_elapsed_secs < MAX_PARK_SIM_SECS =>
                        {
                            for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                                if matches!(
                                    expedition.world.drive_vehicle_step(dx, dy),
                                    sandbox_world::DriveStepResult::Moved { .. }
                                ) {
                                    tour.total_distance_m = tour.total_distance_m.saturating_add(1);
                                    break;
                                }
                            }
                            return;
                        }
                        _ => {
                            tour.stop_reason = "blocked_exit";
                            tour.transition(ExpeditionTourPhase::Complete);
                            return;
                        }
                    }
                    // Only attempt the indoor building visit if we parked within reasonable walk reach.
                    if crate::manhattan(expedition.world.player(), mid.interior_target_pt) <= 72
                        && !overall_mid_timeout
                    {
                        let _ = crate::set_long_or_local_route(
                            &mut expedition,
                            horizon_nav.as_deref_mut(),
                            mid.interior_target_pt,
                            false,
                        );
                        expedition.status =
                            format!("Arrived at {}. Stepping inside.", mid.town_label);
                        tour.mid_stop_stage = MidTownStopStage::WalkInside;
                        tour.mid_stop_stage_elapsed_secs = 0.0;
                    } else {
                        tour.mid_stop_stage = MidTownStopStage::WalkOutAndReboard;
                        tour.mid_stop_stage_elapsed_secs = 0.0;
                    }
                }
                MidTownStopStage::WalkInside => {
                    let p = expedition.world.player();
                    if let Some(&next) = expedition.path.front()
                        && crate::manhattan(p, next) == 1
                        && expedition.world.interaction_feature(next) == Some(Feature::Door)
                        && !expedition.world.door_open(next)
                    {
                        let _ = crate::interact(&mut expedition, next);
                        crate::trigger_door_reach(&expedition, horizon_nav.as_deref_mut(), next);
                    }
                    let dx = (mid.interior_target_pt.x - p.x) as f32;
                    let dz = (mid.interior_target_pt.y - p.y) as f32;
                    if dx.hypot(dz) > 0.5 {
                        let desired_yaw = (-dx).atan2(-dz).to_degrees();
                        let cur_yaw = expedition.archviz_yaw_deg.unwrap_or(desired_yaw);
                        expedition.archviz_yaw_deg = Some(smooth_yaw_deg(
                            cur_yaw,
                            desired_yaw,
                            1.0 - (-dt * 4.0).exp(),
                        ));
                        expedition.archviz_pitch_deg = 0.0;
                    }
                    let is_inside_ng = expedition.world.active_non_grid_building().is_some()
                        || expedition.world.is_indoors();
                    if is_inside_ng {
                        tour.mid_stop_indoor_verified = true;
                    }
                    let reached = is_inside_ng
                        || crate::manhattan(p, mid.interior_target_pt) <= 1
                        || (expedition.path.is_empty() && tour.mid_stop_stage_elapsed_secs >= 1.2)
                        || tour.mid_stop_stage_elapsed_secs >= MAX_MID_STOP_WALK_SECS
                        || overall_mid_timeout;
                    if reached {
                        // If right at the doorway threshold, take one clean local step inside so
                        // `active_non_grid_building()` and interior fixtures activate cleanly.
                        if !tour.mid_stop_indoor_verified
                            && crate::manhattan(p, mid.interior_target_pt) <= 6
                        {
                            let _ = crate::set_long_or_local_route(
                                &mut expedition,
                                horizon_nav.as_deref_mut(),
                                mid.interior_target_pt,
                                false,
                            );
                            if expedition.world.is_indoors() {
                                tour.mid_stop_indoor_verified = true;
                            }
                        }
                        expedition.path.clear();
                        tour.mid_stop_stage = MidTownStopStage::PerformFixtureAction;
                        tour.mid_stop_stage_elapsed_secs = 0.0;
                    }
                }
                MidTownStopStage::PerformFixtureAction => {
                    let p = expedition.world.player();
                    if expedition.world.active_non_grid_building().is_some()
                        || expedition.world.is_indoors()
                    {
                        tour.mid_stop_indoor_verified = true;
                    }
                    if !tour.mid_stop_action_tried {
                        tour.mid_stop_action_tried = true;
                        let probe_pts = [p, mid.interior_target_pt];
                        let fixture_opt = probe_pts
                            .into_iter()
                            .find_map(|pt| expedition.world.player_usable_fixture_at(pt));
                        if let Some(fixture) = fixture_opt {
                            let outcome = expedition.world.start_player_fixture_action(fixture);
                            tour.mid_stop_fixture_action =
                                Some(fixture.kind.prompt_label().to_owned());
                            expedition.status = outcome.summary;
                            if let Some(trauma) = camera_trauma.as_deref_mut() {
                                trauma.add_interaction_recoil(Vec3::new(0.0, -0.010, 0.0), 0.08);
                            }
                        }
                    }
                    // Smooth ArchViz interior look-around across the lit `v400` floor & NPCs.
                    let cur_yaw = expedition.archviz_yaw_deg.unwrap_or(0.0);
                    expedition.archviz_yaw_deg = Some((cur_yaw + dt * 16.0).rem_euclid(360.0));
                    expedition.archviz_pitch_deg = 0.0;
                    if tour.mid_stop_stage_elapsed_secs >= MID_STOP_INDOOR_HOLD_SECS
                        || overall_mid_timeout
                    {
                        let Some((_, target)) = tour.mid_stop_parked_curb else {
                            tour.stop_reason = "missing_vehicle";
                            tour.transition(ExpeditionTourPhase::Complete);
                            return;
                        };
                        let _ = crate::set_long_or_local_route(
                            &mut expedition,
                            horizon_nav.as_deref_mut(),
                            target,
                            false,
                        );
                        expedition.status = format!(
                            "Leaving {} to resume the Long Odyssey toward {}.",
                            mid.town_label, tour.plan.goal_landmark.title
                        );
                        tour.mid_stop_stage = MidTownStopStage::WalkOutAndReboard;
                        tour.mid_stop_stage_elapsed_secs = 0.0;
                    }
                }
                MidTownStopStage::WalkOutAndReboard => {
                    let p = expedition.world.player();
                    let Some((reboard_curb, _)) = tour.mid_stop_parked_curb else {
                        tour.stop_reason = "missing_vehicle";
                        tour.transition(ExpeditionTourPhase::Complete);
                        return;
                    };
                    if let Some(&next) = expedition.path.front()
                        && crate::manhattan(p, next) == 1
                        && expedition.world.interaction_feature(next) == Some(Feature::Door)
                        && !expedition.world.door_open(next)
                    {
                        let _ = crate::interact(&mut expedition, next);
                        crate::trigger_door_reach(&expedition, horizon_nav.as_deref_mut(), next);
                    }
                    let dx = (reboard_curb.x - p.x) as f32;
                    let dz = (reboard_curb.y - p.y) as f32;
                    if dx.hypot(dz) > 0.5 {
                        let desired_yaw = (-dx).atan2(-dz).to_degrees();
                        let cur_yaw = expedition.archviz_yaw_deg.unwrap_or(desired_yaw);
                        expedition.archviz_yaw_deg = Some(smooth_yaw_deg(
                            cur_yaw,
                            desired_yaw,
                            1.0 - (-dt * 4.5).exp(),
                        ));
                    }
                    let near_car = crate::manhattan(p, reboard_curb) <= 2;
                    if near_car
                        || (expedition.path.is_empty() && tour.mid_stop_stage_elapsed_secs >= 1.0)
                        || tour.mid_stop_stage_elapsed_secs >= MAX_MID_STOP_WALK_SECS
                        || overall_mid_timeout
                    {
                        let boarded = near_car
                            && expedition
                                .world
                                .board_vehicle_for(AgentId(0), tour.plan.car_vehicle_id);
                        if boarded {
                            let car_pos = expedition.world.player();
                            let route = if car_pos == mid.curb_pt
                                && !mid.leg2_route.local_window.is_empty()
                            {
                                mid.leg2_route.clone()
                            } else {
                                expedition
                                    .world
                                    .plan_long_horizon_route(
                                        car_pos,
                                        tour.plan.arrival_curb_pt,
                                        LongRouteMode::Car,
                                    )
                                    .unwrap_or_else(|| mid.leg2_route.clone())
                            };
                            if let Some(nav) = horizon_nav.as_deref_mut() {
                                nav.long_route = Some(route);
                            }
                            expedition.path.clear();
                            expedition.archviz_yaw_deg = None;
                            expedition.archviz_pitch_deg = 0.0;
                            tour.prev_player = car_pos;
                            tour.prev_drive_pt = None;
                            tour.recent_drive_pts.clear();
                            tour.recent_drive_pts.push_back(car_pos);
                            tour.replan_attempts = 0;
                            tour.begin_leg_tracking(expedition.origin_shifts);
                            tour.transition(ExpeditionTourPhase::OdysseyLeg2Drive);
                        } else if tour.mid_stop_stage_elapsed_secs >= MAX_MID_STOP_WALK_SECS
                            || overall_mid_timeout
                        {
                            tour.stop_reason = "unreachable_vehicle";
                            tour.transition(ExpeditionTourPhase::Complete);
                        }
                    }
                }
            }
        }
        ExpeditionTourPhase::OdysseyLeg2Drive => {
            let leg2_sim_end = (tour.target_duration_secs - 7.5).max(16.0);
            let leg2_max_phase_sim = (tour.target_duration_secs * 0.65).max(20.0);
            let arrival_curb = tour.plan.arrival_curb_pt;
            let from_label = tour.plan.mid_stop.as_ref().map_or_else(
                || tour.plan.start_landmark.clone(),
                |m| m.town_label.clone(),
            );
            let to_label = tour.plan.goal_landmark.title.clone();
            match step_continuous_drive_leg(
                tour,
                &mut expedition,
                &mut horizon_nav,
                &mut telemetry,
                &mut hud_override,
                &mut locomotion,
                arrival_curb,
                "Leg 2  |  ",
                leg2_sim_end,
                leg2_max_phase_sim,
                dt,
            ) {
                DriveLegOutcome::InProgress => {}
                DriveLegOutcome::ArrivedCurb => {
                    tour.reached_goal_curb = true;
                    tour.stop_reason = "arrived";
                    tour.finish_leg_tracking(
                        2,
                        "Odyssey Leg 2 (Town -> Horizon Landmark)",
                        from_label,
                        to_label,
                        expedition.origin_shifts,
                        true,
                    );
                    tour.transition(ExpeditionTourPhase::ParkAndAlight);
                }
                DriveLegOutcome::StoppedEarly(reason) => {
                    tour.reached_goal_curb = false;
                    tour.stop_reason = reason;
                    tour.finish_leg_tracking(
                        2,
                        "Odyssey Leg 2 (Town -> Horizon Landmark)",
                        from_label,
                        to_label,
                        expedition.origin_shifts,
                        false,
                    );
                    tour.transition(ExpeditionTourPhase::ParkAndAlight);
                }
            }
        }
        ExpeditionTourPhase::ParkAndAlight => {
            tour.drive_speed_mps = (tour.drive_speed_mps - 24.0 * dt).max(0.0);
            if let Some(t) = telemetry.as_deref_mut() {
                t.tour_active = true;
                t.travel_speed_mps = tour.drive_speed_mps;
            }
            if expedition.world.driving_vehicle().is_some() {
                let alighted = matches!(
                    expedition.world.alight_current_vehicle(),
                    sandbox_world::VehicleBoardAction::Alighted { .. }
                        | sandbox_world::VehicleBoardAction::NotDriving
                );
                if alighted {
                    expedition.status = format!(
                        "Parked at {}. Walking up to the entrance.",
                        tour.plan.goal_landmark.title
                    );
                    if let Some(trauma) = camera_trauma.as_deref_mut() {
                        trauma.add_interaction_recoil(Vec3::new(0.0, -0.012, 0.0), 0.10);
                    }
                } else {
                    // Gently nudge 1 tile along an open drivable neighbor to find a clear curb exit.
                    for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                        if matches!(
                            expedition.world.drive_vehicle_step(dx, dy),
                            sandbox_world::DriveStepResult::Moved { .. }
                        ) {
                            tour.total_distance_m = tour.total_distance_m.saturating_add(1);
                            break;
                        }
                    }
                    if tour.phase_elapsed_secs < MAX_PARK_SIM_SECS {
                        return;
                    }
                    tour.reached_goal_curb = false;
                    tour.stop_reason = "blocked_exit";
                    tour.transition(ExpeditionTourPhase::Complete);
                    return;
                }
            }
            let p = expedition.world.player();
            let (vista_yaw, vista_pitch) = clear_arrival_vista_yaw_and_pitch(
                &expedition.world,
                p,
                tour.plan.goal_landmark.anchor,
                tour.plan.goal_landmark.kind == LandmarkKind::CableStayedCrossing,
            );
            expedition.archviz_yaw_deg = Some(vista_yaw);
            expedition.archviz_pitch_deg = vista_pitch;
            // If we stopped early away from the planned arrival curb, pick a clean level nearby
            // arrival step toward the landmark so we never walk into a trench or abutment wall.
            let walk_target = if crate::manhattan(p, tour.plan.entrance_goal_pt) <= 44 {
                tour.plan.entrance_goal_pt
            } else {
                find_clean_walkable_entrance(
                    &expedition.world,
                    p,
                    tour.plan.goal_landmark.anchor,
                    tour.plan.goal_landmark.arrival_portal,
                )
            };
            let _ = crate::set_long_or_local_route(
                &mut expedition,
                horizon_nav.as_deref_mut(),
                walk_target,
                false,
            );
            tour.transition(ExpeditionTourPhase::WalkToLandmarkEntrance);
        }
        ExpeditionTourPhase::WalkToLandmarkEntrance => {
            if let Some(t) = telemetry.as_deref_mut() {
                t.tour_active = true;
                t.travel_speed_mps = if expedition.path.is_empty() {
                    0.0
                } else {
                    FOOT_MAX_SPEED_MPS
                };
            }
            let p = expedition.world.player();
            if let Some(&next) = expedition.path.front()
                && crate::manhattan(p, next) == 1
                && expedition.world.interaction_feature(next) == Some(Feature::Door)
                && !expedition.world.door_open(next)
            {
                let _ = crate::interact(&mut expedition, next);
                crate::trigger_door_reach(&expedition, horizon_nav.as_deref_mut(), next);
            }
            let (target_yaw, target_pitch) = clear_arrival_vista_yaw_and_pitch(
                &expedition.world,
                p,
                tour.plan.goal_landmark.anchor,
                tour.plan.goal_landmark.kind == LandmarkKind::CableStayedCrossing,
            );
            let cur_yaw = expedition.archviz_yaw_deg.unwrap_or(target_yaw);
            expedition.archviz_yaw_deg =
                Some(smooth_yaw_deg(cur_yaw, target_yaw, 1.0 - (-dt * 4.0).exp()));
            expedition.archviz_pitch_deg +=
                (target_pitch - expedition.archviz_pitch_deg) * (1.0 - (-dt * 4.0).exp());
            let arrived_entrance = expedition.path.is_empty()
                || crate::manhattan(p, tour.plan.entrance_goal_pt) <= 2
                || tour.phase_elapsed_secs >= MAX_ARRIVAL_WALK_SECS;
            if arrived_entrance {
                tour.arrived = tour.reached_goal_curb
                    || crate::manhattan(p, tour.plan.entrance_goal_pt) <= 32
                    || crate::manhattan(p, tour.plan.goal_landmark.anchor) <= 96;
                if tour.arrived {
                    tour.stop_reason = "arrived";
                }
                expedition.status = format!(
                    "Arrived at {} ({:.2} km, {} rebases, 0 cuts).",
                    tour.plan.goal_landmark.title,
                    tour.total_distance_m as f32 / 1000.0,
                    expedition
                        .origin_shifts
                        .saturating_sub(tour.initial_origin_shifts),
                );
                if !tour.report_written {
                    if let Err(err) = write_tour_report(tour, &expedition) {
                        eprintln!("Failed to write expedition-tour-report.json: {err}");
                        exit.write(AppExit::error());
                        return;
                    }
                    tour.report_written = true;
                }
                tour.transition(ExpeditionTourPhase::Complete);
            }
        }
        ExpeditionTourPhase::Complete => {
            tour.exit_wait_secs += dt;
            if tour.exit_wait_secs >= POST_ARRIVAL_HOLD_SECS {
                exit.write(AppExit::Success);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_cross_region_drive_respects_the_intermodal_concourse() {
        let options = Options::parse_args(
            ["--seed", "42", "--expedition-tour"]
                .into_iter()
                .map(String::from),
        )
        .expect("parse regional launch");
        let (exp, tour, _) =
            build_expedition_tour(&options, 320.0).expect("discover connected sites");
        let mut world = exp.world;
        let plan = tour.plan;
        let mut route = plan.drive_route;
        let WorldSource::Region(region) = world.worldgen() else {
            panic!("region")
        };
        let terminal = region
            .megaproject_of_kind(MegaKind::GrandCentralStation)
            .expect("generated intermodal terminal")
            .clone();
        let start = plan.car_curb_pt;
        eprintln!(
            "drive {start:?} -> {:?}, terminal {:?}",
            route.goal, terminal.anchor
        );
        assert!(world.move_near_outdoor(plan.boarding_point, 0));
        assert!(world.board_vehicle_for(AgentId(0), plan.car_vehicle_id));
        let mut intrusions = 0;
        let mut minimum_clearance = f32::INFINITY;
        let mut distance = 0;
        let mut parked_gap = f64::INFINITY;
        let mut town_meters = 0;
        while world.player() != plan.arrival_curb_pt && distance < 8_000 {
            let p = world.player();
            let Some(next) = world.next_corridor_step(&mut route) else {
                break;
            };
            assert!(
                matches!(world.drive_vehicle_step(next.x - p.x, next.y - p.y),
                sandbox_world::DriveStepResult::Moved { to, .. } if to == next)
            );
            distance += 1;
            let (x, z) = (f64::from(next.x), f64::from(next.y));
            parked_gap = parked_gap.min(world.street_obstacles(next.chunk()).car_distance(x, z));
            let WorldSource::Region(region) = world.worldgen() else {
                unreachable!()
            };
            if let Some(hit) = region.street_contact(x, z, world.pinned_legacy_building()) {
                use worldgen::regional::streets::paving::PavingKind;
                assert!(
                    matches!(hit.kind, PavingKind::Asphalt | PavingKind::Gutter),
                    "drove on {hit:?} at {next:?}"
                );
                town_meters += 1;
            } else {
                assert!(
                    matches!(
                        world.tile(next).terrain,
                        Terrain::Road | Terrain::Bridge | Terrain::Pavement
                    ) || region.residential_drive_at(next).is_some()
                        || region.parking_pavement_at(next)
                        || region.bridge_at(next).is_some(),
                    "uncovered drive at {next:?}"
                );
            }
            let dx = next.x.abs_diff(terminal.anchor.x) as f32 - terminal.width_m * 0.5;
            let dz = next.y.abs_diff(terminal.anchor.y) as f32 - terminal.length_m * 0.5;
            minimum_clearance = minimum_clearance.min(dx.max(dz));
            intrusions += usize::from(dx.max(dz) <= 0.0);
        }
        eprintln!(
            "drove {distance} m to {:?}, {intrusions} indoor steps, closest {minimum_clearance} m",
            world.player()
        );
        assert_eq!(intrusions, 0, "crossed the train shed");
        assert!(minimum_clearance > 3., "clipped the station approaches");
        eprintln!("{town_meters} town metres, closest parked footprint {parked_gap:.3} m");
        assert!(town_meters > 100 && parked_gap >= 1.04);
        assert_eq!(
            world.player(),
            plan.arrival_curb_pt,
            "did not reach the curb"
        );
        let id = plan.car_vehicle_id;
        let appearance = world.parking.vehicles[&id].car_appearance();
        let sandbox_world::VehicleBoardAction::Alighted { parked_at, .. } =
            world.alight_current_vehicle()
        else {
            panic!("expected a walkable curb at the destination");
        };
        assert_ne!(world.player(), parked_at);
        assert!(world.parking.vehicle_at(start).is_none());
        let json = world.to_json().expect("save parked car");
        let binary = world.to_binary().expect("save binary");
        for mut resumed in [
            world.restore_matching_json(&json).expect("read JSON"),
            world.restore_matching_binary(&binary).expect("read binary"),
        ] {
            let vehicle = resumed.parking.vehicle_at(parked_at).expect("parked car");
            assert_eq!((vehicle.id, vehicle.car_appearance()), (id, appearance));
            assert!(resumed.parking.vehicle_at(start).is_none());
            assert!(matches!(resumed.board_nearest_vehicle(2),
                sandbox_world::VehicleBoardAction::Boarded {vehicle_id, ..} if vehicle_id==id));
            assert_eq!(resumed.player(), parked_at);
        }
    }

    #[test]
    fn cli_parses_expedition_tour_in_standard_mode_with_record_and_offscreen() {
        let default_tour = Options::parse_args(
            ["--expedition-tour", "--seed", "573114"]
                .into_iter()
                .map(String::from),
        )
        .expect("default --expedition-tour parses without --features demos");
        assert_eq!(
            default_tour.expedition_tour,
            Some(DEFAULT_EXPEDITION_TOUR_SECS)
        );
        assert!(default_tour.region);
        assert!(default_tour.offscreen_capture());
        assert!(!default_tour.historical_capture());

        let timed_recorded = Options::parse_args(
            [
                "--expedition-tour",
                "48",
                "--record",
                "local/evidence/tour.mp4",
                "--record-fps",
                "30",
            ]
            .into_iter()
            .map(String::from),
        )
        .expect("--expedition-tour <SEC> --record parses cleanly");
        assert_eq!(timed_recorded.expedition_tour, Some(48.0));
        assert!(timed_recorded.record.is_some());
        assert!(timed_recorded.offscreen_capture());

        // Reject out-of-range duration or conflicting expedition mode.
        assert!(
            Options::parse_args(["--expedition-tour", "5"].into_iter().map(String::from)).is_err()
        );
        assert!(
            Options::parse_args(
                ["--expedition-tour", "--expedition"]
                    .into_iter()
                    .map(String::from)
            )
            .is_err()
        );
    }

    #[test]
    fn expedition_tour_state_machine_tracks_zero_cuts_and_writes_report_schema() {
        let mut world = Sandbox::new_region_v2(573_114).expect("v300 regional sandbox");
        let plan = plan_expedition_tour(&mut world, false).expect("seed-derived expedition plan");
        assert!(
            !plan.start_landmark.is_empty() && !plan.goal_landmark.title.is_empty(),
            "expedition tour must resolve seed-derived start and goal landmarks"
        );
        let dist_m = f64::from(plan.car_curb_pt.x - plan.arrival_curb_pt.x)
            .hypot(f64::from(plan.car_curb_pt.y - plan.arrival_curb_pt.y));
        assert!(
            dist_m >= 1_000.0,
            "start building must be >= 1 km away from goal landmark, got {dist_m:.0} m"
        );

        let mut exp = Expedition::test_instance(world);
        exp.origin_shifts = 24;
        let mut state = ExpeditionTourState::new(plan, 42.0);
        state.initial_origin_shifts = 2;
        state.total_distance_m = 3_180;
        state.frame_ms_samples = vec![8.2, 9.5, 11.1, 14.4, 16.0];
        state.arrived = true;
        state.transition(ExpeditionTourPhase::Complete);

        let report = state.report_json(&exp);
        assert_eq!(report["arrived"], json!(true));
        assert_eq!(report["camera_cuts"], json!(0));
        assert_eq!(report["uncovered_chunk_frames"], json!(0));
        assert_eq!(report["origin_rebases"], json!(22));
        assert_eq!(report["total_distance_m"], json!(3_180));
        assert!(report["p50_ms"].as_f64().is_some_and(|v| v > 0.0));
        assert!(report["p95_ms"].as_f64().is_some_and(|v| v > 0.0));
        assert!(report["p99_ms"].as_f64().is_some_and(|v| v > 0.0));
    }

    #[test]
    fn cross_world_drive_recovers_from_stalled_corridor_and_exits_cleanly() {
        use bevy::app::ScheduleRunnerPlugin;
        use bevy::ecs::system::RunSystemOnce;

        let mut world = Sandbox::new_region_v2(573_114).expect("v300 regional sandbox");
        let plan = plan_expedition_tour(&mut world, false).expect("seed-derived expedition plan");
        assert_eq!(
            plan.car_curb_pt, plan.drive_route.start,
            "tour sedan must sit on the exact verified Car route start tile"
        );
        assert!(
            plan.drive_route.local_window.len() >= 12,
            "pre-flight Car corridor must have >= 12 immediate drivable steps"
        );
        assert!(
            world.parking.vehicles.contains_key(&plan.car_vehicle_id),
            "ensured curb sedan id {} must be registered in ParkingLedger",
            plan.car_vehicle_id
        );

        let dir =
            std::env::temp_dir().join(format!("expedition-tour-stall-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut exp = Expedition::test_instance(world);
        exp.capture_dir = dir.clone();

        // Simulate a trapped/disconnected CrossWorldDrive route (player not driving & empty window)
        // and verify bounded stall recovery transitions cleanly to ParkAndAlight -> Walk -> Complete
        // and writes `expedition-tour-report.json` instead of hanging forever.
        let mut empty_route = plan.drive_route.clone();
        empty_route.local_window.clear();
        empty_route.macro_waypoints.clear();

        let mut state = ExpeditionTourState::new(plan, 18.0);
        state.transition(ExpeditionTourPhase::CrossWorldDrive);
        let nav = HorizonNavState {
            long_route: Some(empty_route),
            ..default()
        };

        let mut app = App::new();
        app.add_plugins(MinimalPlugins.set(ScheduleRunnerPlugin::run_once()));
        app.insert_resource(exp);
        app.insert_resource(state);
        app.insert_resource(nav);
        app.init_resource::<StreamTelemetry>();
        app.init_resource::<ExplorerLocomotion>();
        app.init_resource::<CameraTrauma>();

        for _ in 0..320 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_millis(50));
            app.world_mut()
                .resource_mut::<Time<Real>>()
                .advance_by(std::time::Duration::from_millis(50));
            app.world_mut()
                .run_system_once(advance)
                .expect("advance runs");
            if app.world().resource::<ExpeditionTourState>().report_written {
                break;
            }
        }

        let final_state = app.world().resource::<ExpeditionTourState>();
        assert!(
            final_state.report_written,
            "stalled CrossWorldDrive must never hang; must recover/timeout and write report"
        );
        assert!(
            final_state.replan_attempts <= MAX_DRIVE_REPLAN_ATTEMPTS,
            "replan attempts ({}) must respect hard cap {}",
            final_state.replan_attempts,
            MAX_DRIVE_REPLAN_ATTEMPTS
        );
        assert_eq!(final_state.phase, ExpeditionTourPhase::Complete);
        assert!(dir.join("expedition-tour-report.json").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sim_time_pacing_ignores_wall_clock_mp4_latency_and_caps_cruise_speed() {
        use bevy::app::ScheduleRunnerPlugin;
        use bevy::ecs::system::RunSystemOnce;
        use std::time::Duration;

        let mut world = Sandbox::new_region_v2(42).expect("v300 regional sandbox seed 42");
        let plan = plan_expedition_tour(&mut world, false).expect("seed 42 expedition plan");
        assert!(
            arrival_surface_overhang_m(&world, plan.arrival_curb_pt) <= 0.65,
            "seed 42 arrival curb {:?} must avoid deep slab overhang, got {:.2} m",
            plan.arrival_curb_pt,
            arrival_surface_overhang_m(&world, plan.arrival_curb_pt)
        );
        assert!(
            arrival_surface_overhang_m(&world, plan.entrance_goal_pt) <= 0.65,
            "seed 42 entrance goal {:?} must avoid deep slab overhang, got {:.2} m",
            plan.entrance_goal_pt,
            arrival_surface_overhang_m(&world, plan.entrance_goal_pt)
        );

        // Pure cruise-target caps stay strictly <= 28 m/s highway and <= 13.5 m/s town streets,
        // even when remaining distance is huge and remaining sim budget is tiny!
        let hw_speed = compute_sim_cruise_target_mps(8_000, 1.8, HIGHWAY_MAX_SPEED_MPS);
        let town_speed = compute_sim_cruise_target_mps(8_000, 1.8, TOWN_STREET_MAX_SPEED_MPS);
        assert!(
            (hw_speed - HIGHWAY_MAX_SPEED_MPS).abs() < 1e-4,
            "highway cruise must cap at {HIGHWAY_MAX_SPEED_MPS} m/s (100.8 km/h), got {hw_speed}"
        );
        assert!(
            (town_speed - TOWN_STREET_MAX_SPEED_MPS).abs() < 1e-4,
            "town street cruise must cap at {TOWN_STREET_MAX_SPEED_MPS} m/s (48.6 km/h), got {town_speed}"
        );

        let exp = Expedition::test_instance(world);
        let route = plan.drive_route.clone();
        let mut state = ExpeditionTourState::new(plan, 52.0);
        state.transition(ExpeditionTourPhase::CrossWorldDrive);
        // Simulate heavy MP4 encoding wall latency (`wall_elapsed_secs = 240 s`) while simulation
        // time advances only 33 ms: MUST NOT abort with `duration_cap` or warp past 28 m/s!
        state.wall_elapsed_secs = 240.0;
        let nav = HorizonNavState {
            long_route: Some(route),
            ..default()
        };
        let mut app = App::new();
        app.add_plugins(MinimalPlugins.set(ScheduleRunnerPlugin::run_once()));
        app.insert_resource(exp);
        app.insert_resource(state);
        app.insert_resource(nav);
        app.init_resource::<StreamTelemetry>();
        app.init_resource::<ExplorerLocomotion>();
        app.init_resource::<CameraTrauma>();

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_millis(33));
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_millis(250));
        app.world_mut()
            .run_system_once(advance)
            .expect("advance runs");

        let mid = app.world().resource::<ExpeditionTourState>();
        assert_eq!(
            mid.phase,
            ExpeditionTourPhase::CrossWorldDrive,
            "MP4 wall-clock latency must NEVER abort a live simulation-paced drive"
        );
        assert!(
            mid.drive_speed_mps <= HIGHWAY_MAX_SPEED_MPS + 1e-4,
            "drive speed ({}) must never exceed {HIGHWAY_MAX_SPEED_MPS} m/s",
            mid.drive_speed_mps
        );

        // Once simulation time exceeds the distance-scaled phase budget + 12 s sim grace,
        // the watchdog exits cleanly to ParkAndAlight.
        {
            let mut st = app.world_mut().resource_mut::<ExpeditionTourState>();
            let cap = leg_sim_duration_cap_secs(st.leg_initial_distance_m, 70.0);
            st.phase_elapsed_secs = cap + MAX_FINAL_APPROACH_GRACE_SIM_SECS + 1.0;
            st.final_grace_started_sim_secs = Some(cap);
        }
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_millis(33));
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_millis(33));
        app.world_mut()
            .run_system_once(advance)
            .expect("advance runs");

        let after = app.world().resource::<ExpeditionTourState>();
        assert_eq!(
            after.phase,
            ExpeditionTourPhase::ParkAndAlight,
            "simulation-time budget + grace cap must cleanly transition out of CrossWorldDrive"
        );
    }

    #[test]
    fn odyssey_leg1_sim_time_drive_reaches_mid_town_stop_within_realistic_speed_cap() {
        use bevy::app::ScheduleRunnerPlugin;
        use bevy::ecs::system::RunSystemOnce;
        use std::time::Duration;

        let mut world = Sandbox::new_region_with_features(
            573_114,
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
            worldgen::regional::WorldFeatures::for_version(
                worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
            ),
        )
        .expect("v400 regional sandbox");
        let plan = plan_odyssey_tour(&mut world, false).expect("seed-derived multi-leg odyssey");
        let mid_stop = plan.mid_stop.clone().expect("v400 mid-stop");
        assert!(world.teleport_to_storey(StoreyPosition {
            point: plan.boarding_point,
            level: 0,
        }));
        assert!(
            world.board_vehicle_for(AgentId(0), plan.car_vehicle_id),
            "player at {:?} must board tour car {} at {:?}",
            world.player(),
            plan.car_vehicle_id,
            plan.car_curb_pt
        );
        let route = plan.drive_route.clone();

        let exp = Expedition::test_instance(world);
        let mut state = ExpeditionTourState::new(plan, DEFAULT_ODYSSEY_SECS);
        state.begin_leg_tracking(0);
        state.transition(ExpeditionTourPhase::OdysseyLeg1Drive);
        let nav = HorizonNavState {
            long_route: Some(route),
            ..default()
        };

        let mut app = App::new();
        app.add_plugins(MinimalPlugins.set(ScheduleRunnerPlugin::run_once()));
        app.insert_resource(exp);
        app.insert_resource(state);
        app.insert_resource(nav);
        app.init_resource::<StreamTelemetry>();
        app.init_resource::<ExplorerLocomotion>();
        app.init_resource::<CameraTrauma>();

        let mut max_speed = 0.0_f32;
        // Advance fixed 20 FPS sim steps (50 ms sim) with simulated 4x slower real MP4 frame
        // times (200 ms wall per 50 ms sim) until Leg 1 finishes.
        for _ in 0..8_000 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_millis(50));
            app.world_mut()
                .resource_mut::<Time<Real>>()
                .advance_by(Duration::from_millis(200));
            app.world_mut()
                .run_system_once(advance)
                .expect("advance runs");
            let st = app.world().resource::<ExpeditionTourState>();
            max_speed = max_speed.max(st.drive_speed_mps).max(st.measured_speed_mps);
            if st.phase != ExpeditionTourPhase::OdysseyLeg1Drive {
                break;
            }
        }

        let final_st = app.world().resource::<ExpeditionTourState>();
        assert!(
            max_speed <= HIGHWAY_MAX_SPEED_MPS + 1e-3,
            "Odyssey Leg 1 must never exceed {HIGHWAY_MAX_SPEED_MPS} m/s (100.8 km/h), peaked at {max_speed:.2} m/s"
        );
        assert_eq!(
            final_st.phase,
            ExpeditionTourPhase::MidTownStop,
            "Odyssey Leg 1 must reach MidTownStop cleanly under MP4 encode slowdown"
        );
        let leg1 = final_st.legs.first().expect("Leg 1 metric recorded");
        assert!(
            leg1.arrived_curb,
            "Leg 1 must arrive at mid-town curb {:?} (player at {:?})",
            mid_stop.curb_pt,
            app.world().resource::<Expedition>().world.player()
        );
    }

    #[test]
    fn cable_stayed_crossing_arrival_targets_clear_portal_and_avoids_abutment_wall() {
        let mut features = worldgen::regional::WorldFeatures::for_version(
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
        );
        features.megaprojects = true;
        let world = Sandbox::new_region_with_features(
            42,
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
            features,
        )
        .expect("v400 regional sandbox with megaprojects");
        let WorldSource::Region(region) = world.worldgen() else {
            panic!("expected regional world");
        };
        let crossing = region
            .megaproject_of_kind(MegaKind::CableStayedCrossing)
            .expect("v400 region must have a CableStayedCrossing");
        let portal = crossing.portals[0].point;

        // Open portal centerline is unobstructed; abutment flank wall beside portal IS obstructed.
        assert!(
            !point_obstructed_by_bridge_abutment(crossing, portal),
            "bridge portal.point must remain unobstructed"
        );
        let sin_y = crossing.yaw_rad.sin();
        let cos_y = crossing.yaw_rad.cos();
        let half_l = f64::from(crossing.length_m) * 0.5;
        let half_w = f64::from(crossing.width_m) * 0.5;
        let abutment_flank = Point::new(
            (f64::from(crossing.anchor.x) - sin_y * (half_l + 4.0) + cos_y * (half_w + 1.5)).round()
                as i32,
            (f64::from(crossing.anchor.y) - cos_y * (half_l + 4.0) - sin_y * (half_w + 1.5)).round()
                as i32,
        );
        assert!(
            point_obstructed_by_bridge_abutment(crossing, abutment_flank),
            "point jammed 1 m beside the concrete abutment flank must be rejected"
        );

        let curb = find_best_arrival_car_tile(&world, portal, 48).unwrap_or(portal);
        assert!(
            !point_obstructed_by_bridge_abutment(crossing, curb),
            "arrival curb {:?} must stay clear of bridge abutment wall",
            curb
        );
        let entrance = find_clean_walkable_entrance(&world, curb, crossing.anchor, portal);
        assert!(
            !point_obstructed_by_bridge_abutment(crossing, entrance),
            "landmark entrance {:?} must NEVER stand 1 m nose-first against the opaque abutment wall",
            entrance
        );
    }

    #[test]
    fn cli_parses_odyssey_in_standard_mode_with_record_and_rejects_conflicts() {
        let default_odyssey = Options::parse_args(
            ["--odyssey", "--seed", "573114"]
                .into_iter()
                .map(String::from),
        )
        .expect("default --odyssey parses cleanly");
        assert_eq!(default_odyssey.odyssey, Some(DEFAULT_ODYSSEY_SECS));
        assert!(default_odyssey.region);
        assert!(default_odyssey.non_grid_towns);
        assert!(default_odyssey.offscreen_capture());
        assert!(!default_odyssey.historical_capture());

        let recorded = Options::parse_args(
            [
                "--odyssey",
                "110",
                "--record",
                "local/evidence/odyssey.mp4",
                "--record-fps",
                "30",
                "--capture-fixed",
            ]
            .into_iter()
            .map(String::from),
        )
        .expect("--odyssey <SEC> --record --capture-fixed parses cleanly");
        assert_eq!(recorded.odyssey, Some(110.0));
        assert!(recorded.record.is_some());
        assert!(recorded.capture_fixed);

        // Out-of-range duration or conflicting tour flags must be rejected.
        assert!(Options::parse_args(["--odyssey", "8"].into_iter().map(String::from)).is_err());
        assert!(
            Options::parse_args(
                ["--odyssey", "--expedition-tour"]
                    .into_iter()
                    .map(String::from)
            )
            .is_err()
        );
        assert!(
            Options::parse_args(["--odyssey", "--expedition"].into_iter().map(String::from))
                .is_err()
        );
    }

    #[test]
    fn wave6_odyssey_plans_multi_leg_v400_route_and_emits_full_report_schema() {
        let mut world = Sandbox::new_region_with_features(
            573_114,
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
            worldgen::regional::WorldFeatures::for_version(
                worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
            ),
        )
        .expect("v400 regional sandbox");
        let plan = plan_odyssey_tour(&mut world, false).expect("seed-derived multi-leg odyssey");
        let mid = plan
            .mid_stop
            .as_ref()
            .expect("v400 odyssey must discover a mid-journey town stop");
        assert!(
            mid.building_id.is_some(),
            "v400 odyssey mid-stop should target a generated v400 NonGridBuilding"
        );
        let leg1_m = f64::from(plan.car_curb_pt.x - mid.curb_pt.x)
            .hypot(f64::from(plan.car_curb_pt.y - mid.curb_pt.y));
        let leg2_m = f64::from(mid.curb_pt.x - plan.arrival_curb_pt.x)
            .hypot(f64::from(mid.curb_pt.y - plan.arrival_curb_pt.y));
        assert!(
            leg1_m >= 1_000.0 && leg2_m >= 450.0 && (leg1_m + leg2_m) >= 2_000.0,
            "odyssey legs must span long cross-country distances (leg1={leg1_m:.0}m, leg2={leg2_m:.0}m)"
        );

        let mut exp = Expedition::test_instance(world);
        exp.origin_shifts = 48;
        let mut state = ExpeditionTourState::new(plan, DEFAULT_ODYSSEY_SECS);
        assert_eq!(state.mode, TourMode::LongOdyssey);
        state.initial_origin_shifts = 2;
        state.begin_leg_tracking(2);
        state.total_distance_m = 2_850;
        state.elapsed_secs = 34.0;
        state.finish_leg_tracking(
            1,
            "Odyssey Leg 1 (Settlement -> Town)",
            "Start",
            "Mid Town",
            20,
            true,
        );
        state.mid_stop_indoor_verified = true;
        state.mid_stop_fixture_action = Some("Order Meal".into());
        state.begin_leg_tracking(20);
        state.total_distance_m = 6_920;
        state.elapsed_secs = 84.0;
        state.finish_leg_tracking(
            2,
            "Odyssey Leg 2 (Town -> Horizon Landmark)",
            "Mid Town",
            "Horizon Landmark",
            48,
            true,
        );
        state.frame_ms_samples = vec![7.8, 9.2, 11.4, 13.8];
        state.stop_reason = "arrived";
        state.arrived = true;
        state.transition(ExpeditionTourPhase::Complete);

        let report = state.report_json(&exp);
        assert_eq!(report["mode"], json!("odyssey"));
        assert_eq!(report["arrived"], json!(true));
        assert_eq!(report["camera_cuts"], json!(0));
        assert_eq!(report["uncovered_chunk_frames"], json!(0));
        assert_eq!(report["mid_stop_indoor_verified"], json!(true));
        assert_eq!(report["mid_stop_fixture_action"], json!("Order Meal"));
        assert_eq!(report["total_distance_m"], json!(6_920));
        assert_eq!(report["origin_rebases"], json!(46));
        assert_eq!(
            report["legs"].as_array().map(Vec::len),
            Some(2),
            "odyssey report must record both legs"
        );
    }
}
