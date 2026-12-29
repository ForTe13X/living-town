//! Continuous per-frame-window telemetry (`showcase-log.json`) for automated capture QA.
#![warn(clippy::unwrap_used)]

use std::{
    fs,
    path::{Path, PathBuf},
};

use bevy::prelude::*;
use sandbox_world::{agents::AgentId, routines::atomic::AtomicKind};
use serde_json::{Value, json};
use worldgen::storeys::FloorCellKind;

use crate::{
    Expedition, ExplorerView,
    assembly_view::{OcclusionCue, crowd::CrowdState},
    site_observation::Observation,
};

const SAMPLE_INTERVAL_SECS: f32 = 0.25;

#[derive(Clone, Copy, Debug, Default, serde::Serialize, PartialEq, Eq)]
pub struct CrowdTelemetry {
    pub total_visible: u32,
    pub lod0_hero_count: u32,
    pub lod1_vat_count: u32,
    pub lod2_impostor_count: u32,
    pub lod1_draw_batches: u32,
}

#[derive(Resource)]
pub(crate) struct ShowcaseTelemetry {
    pub(crate) samples: Vec<Value>,
    pub(crate) events: Vec<Value>,
    pub(crate) timelapse_segments: Vec<Value>,
    /// Latest crowd LOD & batch telemetry snapshot.
    pub(crate) crowd: CrowdTelemetry,
    /// Declared simulation clock rate in game-minutes per recorded real second.
    pub(crate) clock_rate: f32,
    /// Optional continuous monotonic minute counter (day_index * 1440 + minute + frac).
    pub(crate) minute_abs_override: Option<f64>,
    /// True while the player is positioned in a real seated dining/sofa pose.
    pub(crate) custom_seated: bool,
    elapsed: f32,
    next_sample: f32,
    active_timelapse: Option<(f32, f32, String)>,
    trace_path: Option<PathBuf>,
    trace_lines: Vec<String>,
    commonsense_violations: u32,
}

impl Default for ShowcaseTelemetry {
    fn default() -> Self {
        Self {
            samples: Vec::new(),
            events: Vec::new(),
            timelapse_segments: Vec::new(),
            crowd: CrowdTelemetry::default(),
            clock_rate: 1.0 / 0.65,
            minute_abs_override: None,
            custom_seated: false,
            elapsed: 0.0,
            next_sample: 0.0,
            active_timelapse: None,
            trace_path: std::env::var_os("SANDBOX_COMMONSENSE_TRACE").map(PathBuf::from),
            trace_lines: Vec::new(),
            commonsense_violations: 0,
        }
    }
}

impl ShowcaseTelemetry {
    pub(crate) fn push_event(&mut self, kind: &str, mut payload: Value) {
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("kind".into(), json!(kind));
            obj.insert("t".into(), json!(round3(f64::from(self.elapsed))));
            self.events.push(payload);
        } else {
            self.events.push(json!({
                "kind": kind,
                "t": round3(f64::from(self.elapsed)),
                "value": payload,
            }));
        }
    }

    pub(crate) fn set_timelapse(&mut self, factor: f32, label: &str) {
        let clamped = factor.max(1.0);
        if let Some((_, cur_factor, ref cur_label)) = self.active_timelapse
            && (cur_factor - clamped).abs() < 0.05
            && cur_label == label
        {
            return;
        }
        self.close_timelapse();
        if clamped > 1.05 {
            self.active_timelapse = Some((self.elapsed, clamped, label.to_owned()));
        }
    }

    fn close_timelapse(&mut self) {
        if let Some((start_t, factor, label)) = self.active_timelapse.take()
            && self.elapsed - start_t >= 0.25
        {
            self.timelapse_segments.push(json!({
                "start_t": round3(f64::from(start_t)),
                "end_t": round3(f64::from(self.elapsed)),
                "factor": round2(f64::from(factor)),
                "label": label,
            }));
        }
    }

    pub(crate) fn write_report(&self, folder: &Path) -> Result<(), String> {
        let mut segs = self.timelapse_segments.clone();
        if let Some((start_t, factor, ref label)) = self.active_timelapse
            && self.elapsed - start_t >= 0.25
        {
            segs.push(json!({
                "start_t": round3(f64::from(start_t)),
                "end_t": round3(f64::from(self.elapsed)),
                "factor": round2(f64::from(factor)),
                "label": label,
            }));
        }
        let doc = json!({
            "duration_s": round3(f64::from(self.elapsed)),
            "sample_interval_s": SAMPLE_INTERVAL_SECS,
            "crowd": self.crowd,
            "commonsense_pack_hash": format!("{:016x}", sandbox_world::commonsense::default_diagram().hash_prefix),
            "commonsense_trace_rows": self.trace_lines.len(),
            "commonsense_violations": self.commonsense_violations,
            "samples": self.samples,
            "events": self.events,
            "timelapse_segments": segs,
        });
        let bytes = serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?;
        fs::write(folder.join("showcase-log.json"), bytes).map_err(|e| e.to_string())?;
        if let Some(ref trace_path) = self.trace_path {
            if let Some(parent) = trace_path.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut body = self.trace_lines.join("\n");
            if !body.is_empty() {
                body.push('\n');
            }
            fs::write(trace_path, body).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn atomic_name(kind: AtomicKind) -> &'static str {
    match kind {
        AtomicKind::WakeUp => "WakeUp",
        AtomicKind::UseToilet => "UseToilet",
        AtomicKind::TakeShower => "TakeShower",
        AtomicKind::MakeCoffeeElectric => "MakeCoffeeElectric",
        AtomicKind::MakeCoffeeMokaPot => "MakeCoffeeMokaPot",
        AtomicKind::DrinkTea => "DrinkTea",
        AtomicKind::DrinkWater => "DrinkWater",
        AtomicKind::PrepareBreakfast => "PrepareBreakfast",
        AtomicKind::Kitchen(_) => "Kitchen",
        AtomicKind::PrepareBreakfastVariant(_) => "PrepareBreakfastVariant",
        AtomicKind::EatMeal => "EatMeal",
        AtomicKind::ChangeClothes => "ChangeClothes",
        AtomicKind::CommuteTravel => "CommuteTravel",
        AtomicKind::ClockIn => "ClockIn",
        AtomicKind::WorkShift => "WorkShift",
        AtomicKind::RecreationBreak => "RecreationBreak",
        AtomicKind::LunchBreak => "LunchBreak",
        AtomicKind::ClockOut => "ClockOut",
        AtomicKind::LeisureActivity(_) => "LeisureActivity",
        AtomicKind::WatchShow => "WatchShow",
        AtomicKind::SitQuietly => "SitQuietly",
        AtomicKind::WashHands => "WashHands",
        AtomicKind::WashGarment => "WashGarment",
        AtomicKind::BrushTeeth => "BrushTeeth",
        AtomicKind::SetAlarm => "SetAlarm",
        AtomicKind::Sleep => "Sleep",
        AtomicKind::WarmUp => "WarmUp",
        AtomicKind::TreatInjury => "TreatInjury",
    }
}

fn is_stationary_atomic(kind: AtomicKind) -> bool {
    matches!(
        kind,
        AtomicKind::WakeUp
            | AtomicKind::UseToilet
            | AtomicKind::TakeShower
            | AtomicKind::MakeCoffeeElectric
            | AtomicKind::MakeCoffeeMokaPot
            | AtomicKind::DrinkTea
            | AtomicKind::DrinkWater
            | AtomicKind::PrepareBreakfast
            | AtomicKind::Kitchen(_)
            | AtomicKind::PrepareBreakfastVariant(_)
            | AtomicKind::EatMeal
            | AtomicKind::ChangeClothes
            | AtomicKind::LunchBreak
            | AtomicKind::WashHands
            | AtomicKind::WashGarment
            | AtomicKind::BrushTeeth
            | AtomicKind::SetAlarm
            | AtomicKind::Sleep
    )
}

pub(crate) fn sample_system(
    obs: Res<Observation>,
    time: Res<Time>,
    exp: Res<Expedition>,
    crowd_state: Option<Res<CrowdState>>,
    trace_cfg: Option<Res<crate::CommonsenseTracePath>>,
    mut telemetry: ResMut<ShowcaseTelemetry>,
    camera: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    explorer: Query<&Transform, With<ExplorerView>>,
    occlusion: Query<&Visibility, With<OcclusionCue>>,
) {
    if let Some(cs) = crowd_state.as_deref() {
        telemetry.crowd = CrowdTelemetry {
            total_visible: cs.telemetry.total_visible as u32,
            lod0_hero_count: cs.telemetry.lod0_hero_count as u32,
            lod1_vat_count: cs.telemetry.lod1_vat_count as u32,
            lod2_impostor_count: cs.telemetry.lod2_impostor_count as u32,
            lod1_draw_batches: cs.telemetry.lod1_draw_batches as u32,
        };
    }
    if !obs.render_ready() || obs.finished() {
        return;
    }
    telemetry.elapsed += time.delta_secs();
    if telemetry.elapsed + 1e-4 < telemetry.next_sample {
        return;
    }
    telemetry.next_sample = telemetry.elapsed + SAMPLE_INTERVAL_SECS;

    let world = &exp.world;
    let clock = world.world_clock();
    let minute_abs = telemetry.minute_abs_override.unwrap_or_else(|| {
        f64::from(clock.day_of_year) * 1440.0
            + f64::from(clock.minute_of_day)
            + f64::from(world.tick_fraction().clamp(0.0, 0.999))
    });
    let default_rate = f32::from(clock.time_scale.multiplier()) / 0.65;
    let clock_rate = telemetry.clock_rate.max(default_rate);

    let tile = world.player();
    let level = world.player_level();
    let room = world
        .active_interior()
        .and_then(|s| s.floor(level))
        .and_then(|f| f.cell(tile))
        .and_then(|c| match c {
            FloorCellKind::Room(r) => Some(format!("{r:?}")),
            _ => None,
        });

    let active_atomic = world
        .agent_routine(AgentId(0))
        .and_then(|r| r.active_atomic.as_ref().map(|a| a.kind));
    let bed_rest = world.player_bed_rest().is_some();
    let home_seated = world
        .player_home_activity()
        .is_some_and(|a| a.kind != worldgen::furnishing::activity::ActivityKind::Music);
    let seated = bed_rest || home_seated || telemetry.custom_seated;
    let vehicle_ride = crate::vehicle_rider_position(world, exp.render_origin);
    let riding = world.vehicle_cutaway_target().is_some() || vehicle_ride.is_some();
    let moving = !exp.path.is_empty() || exp.stair_motion.is_some() || exp.door_transfer.is_some();

    let world_origin = crate::ground(exp.render_origin);
    let render_local = if let Some(pos) = vehicle_ride {
        pos
    } else {
        explorer
            .single()
            .ok()
            .map(|t| t.translation)
            .unwrap_or_else(|| crate::explorer_position(world) - world_origin)
    };
    let render_world = render_local + world_origin;

    let occluded = occlusion
        .single()
        .is_ok_and(|vis| *vis == Visibility::Visible);
    let on_screen = if let Ok((cam, cam_gt)) = camera.single()
        && let Some(size) = cam.logical_viewport_size()
    {
        let focus_pt = render_local + Vec3::Y * if riding { 1.1 } else { 0.9 };
        cam.world_to_viewport(cam_gt, focus_pt)
            .is_ok_and(|vp| vp.x >= 0.0 && vp.x <= size.x && vp.y >= 0.0 && vp.y <= size.y)
    } else {
        true
    };

    let hud_label_mismatch = active_atomic.is_some_and(|k| {
        (moving && is_stationary_atomic(k)) || (riding && !matches!(k, AtomicKind::CommuteTravel))
    });

    if telemetry.trace_path.is_none()
        && let Some(path) = trace_cfg.and_then(|c| c.0.clone())
    {
        telemetry.trace_path = Some(path);
    }
    if telemetry.trace_path.is_some() {
        let (pt, ptr) = world.sample_player_commonsense(telemetry.custom_seated, moving, riding);
        if !ptr.is_valid() {
            telemetry.commonsense_violations = telemetry.commonsense_violations.saturating_add(1);
        }
        if let Ok(line) = serde_json::to_string(&pt) {
            telemetry.trace_lines.push(line);
        }
        for (nt, ntr) in world.sample_inhabitants_commonsense() {
            if !ntr.is_valid() {
                telemetry.commonsense_violations =
                    telemetry.commonsense_violations.saturating_add(1);
            }
            if let Ok(line) = serde_json::to_string(&nt) {
                telemetry.trace_lines.push(line);
            }
        }
    }

    let t_now = round3(f64::from(telemetry.elapsed));
    let needs = world.player_needs();
    let crowd_snap = telemetry.crowd;
    telemetry.samples.push(json!({
        "t": t_now,
        "minute_abs": round3(minute_abs),
        "clock_rate": round2(f64::from(clock_rate)),
        "clock_hhmm": clock.format_hh_mm(),
        "tile": [tile.x, tile.y],
        "level": level,
        "render_pos": [
            round3(f64::from(render_world.x)),
            round3(f64::from(render_world.y)),
            round3(f64::from(render_world.z)),
        ],
        "room": room,
        "indoors": world.active_building_plan().is_some(),
        "atomic": active_atomic.map(atomic_name),
        "bed_rest": bed_rest,
        "seated": seated,
        "riding": riding,
        "moving": moving,
        "occluded": occluded,
        "on_screen": on_screen,
        "hud_label_mismatch": hud_label_mismatch,
        "player_cents": world.player_cents(),
        "hunger": needs.hunger,
        "fatigue": needs.fatigue,
        "hygiene": needs.hygiene,
        "loaded_chunks": exp.views.len(),
        "resident_chunks": world.resident().len(),
        "crowd": crowd_snap,
    }));
}
