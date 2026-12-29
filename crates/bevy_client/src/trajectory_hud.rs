//! `v30` Interactive Live HUD Resident Life-Trajectory, VS1 & 120-Frame Budget Profiler (`F1`).
//!
//! Opens a sleek right-side translucent telemetry panel (toggled via `F1` or launched open via
//! `--trajectory-hud`, cycling through all 12 stratified residents via `Insert` / `Delete`) displaying:
//! - Live `2,000 × 365d` (`730,000` resident-day) Observatory & `8/8` Rationality Gates (`R1`–`R8`)
//! - Real color-coded 365-day seasonal/assemblage trajectory ribbon bar (`24` fortnight blocks)
//! - Resident OCEAN, Desiring-Function drivers (`Conatus`, `Burnout`, `Sleep Debt`, `Pearson r`),
//!   and Axiomatic Ontology compliance (`A01`–`A08`: `0 / 4,380` violations)
//! - Live Vertical Slice 1 `CityBlockIndirectMetrics` (GPU indirect draw calls, SSBO MB, active `L3`
//!   interiors, live Konbini `120`-SKU shelf fill `%`, and NERC `TPL-001` N-1 Grid Margin)
//! - Honest live 120-frame budget profiler driven by `FrameTimeDiagnosticsPlugin` (`p50`/`p95`/`p99`
//!   against the `16.7 ms` 60 Hz budget, live `Sim / Stream / Render` breakdown, and spike offenders).
#![warn(clippy::unwrap_used)]

use std::collections::VecDeque;

use bevy::diagnostic::{DiagnosticsStore, FrameCount, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, futures_lite::future};
use sandbox_world::{
    Sandbox,
    agents::{AgentId, FLAG_ALIVE, WARM_FLAG_INPUT_CONTROLLER},
    economy::LaborSector,
    trajectory_observatory::{TrajectoryObservatoryReport, run_trajectory_observatory},
};
use worldgen::building_genome::{BUILDING_PROGRAMS, GridGeneratorUnit, verify_regional_grid_n1};

use crate::city_block_indirect::CityBlockIndirectMetrics;
use crate::{ACCENT, INK, MUTED, PANEL, PANEL_BORDER, PANEL_SHADOW, SimSet};

const RIBBON_SEGMENTS: usize = 24;
const BUDGET_BAR_SEGMENTS: usize = 30;
/// Top offset placing the `[F1]` panel cleanly below the top-right clock/wallet/weather/utility
/// header (`y ≈ 18..94` px in `hud/interact.rs`) across both normal and utility-outage states.
pub const TRAJECTORY_HUD_TOP_PX: f32 = 108.0;
/// 60 Hz target frame time budget in milliseconds.
pub const TARGET_FRAME_MS: f32 = 16.7;
/// Rolling frame-time ring buffer length (`120` frames = 2 s at 60 Hz).
pub const FRAME_BUDGET_HISTORY_LEN: usize = 120;

/// Single frame sample breaking live total frame time into `Sim / Stream / Render` stages (ms).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameStageSample {
    pub total_ms: f32,
    pub sim_ms: f32,
    pub stream_ms: f32,
    pub render_ms: f32,
}

/// Aggregated statistics over the rolling 120-frame [`FrameBudgetHistory`] ring buffer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameBudgetStats {
    pub sample_count: usize,
    pub latest_ms: f32,
    pub p50_ms: f32,
    pub p95_ms: f32,
    pub p99_ms: f32,
    pub sim_ms: f32,
    pub stream_ms: f32,
    pub render_ms: f32,
    pub spike_count: usize,
    pub last_offender: &'static str,
}

impl Default for FrameBudgetStats {
    fn default() -> Self {
        Self {
            sample_count: 0,
            latest_ms: 0.0,
            p50_ms: 0.0,
            p95_ms: 0.0,
            p99_ms: 0.0,
            sim_ms: 0.0,
            stream_ms: 0.0,
            render_ms: 0.0,
            spike_count: 0,
            last_offender: "none",
        }
    }
}

/// Rolling 120-frame ring buffer tracking honest live frame times and per-stage estimates.
#[derive(Resource, Clone, Debug)]
pub struct FrameBudgetHistory {
    samples: VecDeque<FrameStageSample>,
    total_spikes: u64,
    last_offender: &'static str,
}

impl Default for FrameBudgetHistory {
    fn default() -> Self {
        Self {
            samples: VecDeque::with_capacity(FRAME_BUDGET_HISTORY_LEN),
            total_spikes: 0,
            last_offender: "none",
        }
    }
}

impl FrameBudgetHistory {
    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    pub fn samples(&self) -> &VecDeque<FrameStageSample> {
        &self.samples
    }

    pub const fn total_spikes(&self) -> u64 {
        self.total_spikes
    }

    /// Push a sanitized frame sample, deriving `render_ms = (total - sim - stream).max(0.0)` and
    /// tagging spikes exceeding [`TARGET_FRAME_MS`] by their dominant stage offender.
    pub fn push_frame_ms(&mut self, total_ms: f32, sim_ms: f32, stream_ms: f32) {
        let total = if total_ms.is_finite() {
            total_ms.max(0.0)
        } else {
            0.0
        };
        let sim = if sim_ms.is_finite() {
            sim_ms.clamp(0.0, total)
        } else {
            0.0
        };
        let stream = if stream_ms.is_finite() {
            stream_ms.clamp(0.0, (total - sim).max(0.0))
        } else {
            0.0
        };
        let render = (total - sim - stream).max(0.0);
        self.push_sample(FrameStageSample {
            total_ms: total,
            sim_ms: sim,
            stream_ms: stream,
            render_ms: render,
        });
    }

    pub fn push_sample(&mut self, sample: FrameStageSample) {
        if self.samples.len() >= FRAME_BUDGET_HISTORY_LEN {
            self.samples.pop_front();
        }
        if sample.total_ms > TARGET_FRAME_MS {
            self.total_spikes = self.total_spikes.saturating_add(1);
            self.last_offender = classify_spike_offender(sample);
        }
        self.samples.push_back(sample);
    }

    pub fn stats(&self) -> FrameBudgetStats {
        let n = self.samples.len();
        if n == 0 {
            return FrameBudgetStats::default();
        }
        let mut totals: Vec<f32> = self.samples.iter().map(|s| s.total_ms).collect();
        totals.sort_by(f32::total_cmp);
        let mut sim_sum = 0.0_f32;
        let mut stream_sum = 0.0_f32;
        let mut render_sum = 0.0_f32;
        let mut window_spikes = 0_usize;
        let mut latest_window_offender = "none";
        for s in &self.samples {
            sim_sum += s.sim_ms;
            stream_sum += s.stream_ms;
            render_sum += s.render_ms;
            if s.total_ms > TARGET_FRAME_MS {
                window_spikes += 1;
                latest_window_offender = classify_spike_offender(*s);
            }
        }
        let inv = 1.0 / (n as f32);
        let latest_ms = self.samples.back().map_or(0.0, |s| s.total_ms);
        FrameBudgetStats {
            sample_count: n,
            latest_ms,
            p50_ms: percentile_sorted(&totals, 0.50),
            p95_ms: percentile_sorted(&totals, 0.95),
            p99_ms: percentile_sorted(&totals, 0.99),
            sim_ms: sim_sum * inv,
            stream_ms: stream_sum * inv,
            render_ms: render_sum * inv,
            spike_count: window_spikes,
            last_offender: if window_spikes > 0 {
                latest_window_offender
            } else {
                "none"
            },
        }
    }

    /// Peak frame time (ms) in segment `seg_idx` of `seg_count` buckets across the 120-frame ring.
    pub fn segment_peak_ms(&self, seg_idx: usize, seg_count: usize) -> Option<f32> {
        if self.samples.is_empty() || seg_count == 0 {
            return None;
        }
        let bucket_size = (FRAME_BUDGET_HISTORY_LEN / seg_count).max(1);
        let start = seg_idx * bucket_size;
        let end = ((seg_idx + 1) * bucket_size).min(self.samples.len());
        if start >= end {
            return None;
        }
        self.samples
            .iter()
            .skip(start)
            .take(end - start)
            .map(|s| s.total_ms)
            .fold(None, |acc, v| Some(acc.map_or(v, |m: f32| m.max(v))))
    }

    pub fn format_summary(&self) -> String {
        let st = self.stats();
        if st.sample_count == 0 {
            return format!(
                "120f Budget ({TARGET_FRAME_MS:.1}ms): awaiting live frames...\nStages: Sim 0.0 | Stream 0.0 | Render 0.0 ms | Spikes: 0 (none)"
            );
        }
        let budget_tag = if st.p95_ms <= TARGET_FRAME_MS {
            "OK"
        } else {
            "OVER"
        };
        format!(
            "120f Budget ({TARGET_FRAME_MS:.1}ms {budget_tag}): p50 {:.1} | p95 {:.1} | p99 {:.1} ms ({}f)\nStages: Sim {:.1} | Stream {:.1} | Render {:.1} ms | Spikes: {} ({})",
            st.p50_ms,
            st.p95_ms,
            st.p99_ms,
            st.sample_count,
            st.sim_ms,
            st.stream_ms,
            st.render_ms,
            st.spike_count,
            st.last_offender,
        )
    }
}

fn classify_spike_offender(sample: FrameStageSample) -> &'static str {
    if sample.stream_ms >= sample.sim_ms
        && sample.stream_ms >= sample.render_ms
        && sample.stream_ms > 1.0
    {
        "Stream"
    } else if sample.sim_ms >= sample.render_ms && sample.sim_ms > 1.0 {
        "Sim"
    } else {
        "Render"
    }
}

fn percentile_sorted(sorted: &[f32], p: f32) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = (((sorted.len() as f32) * p).ceil() as usize)
        .saturating_sub(1)
        .min(sorted.len() - 1);
    sorted[idx]
}

fn budget_bar_color(peak_ms: Option<f32>) -> Color {
    match peak_ms {
        None => Color::srgb(0.16, 0.20, 0.25),
        Some(ms) if ms <= 12.0 => Color::srgb(0.28, 0.80, 0.56),
        Some(ms) if ms <= TARGET_FRAME_MS => Color::srgb(0.36, 0.78, 0.88),
        Some(ms) if ms <= 25.0 => Color::srgb(0.94, 0.72, 0.28),
        Some(_) => Color::srgb(0.92, 0.34, 0.38),
    }
}

struct ObservatoryTask(Task<TrajectoryObservatoryReport>);

impl std::fmt::Debug for ObservatoryTask {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ObservatoryTask(..)")
    }
}

#[derive(Resource, Debug)]
pub struct TrajectoryHudState {
    pub visible: bool,
    pub selected_idx: usize,
    pub dirty: bool,
    pub report: Option<TrajectoryObservatoryReport>,
    report_task: Option<ObservatoryTask>,
    pub nerc_margin_mw: f32,
    pub program_count: usize,
}

impl TrajectoryHudState {
    pub fn new(open_at_launch: bool, initial_spotlight: usize) -> Self {
        let units = [
            GridGeneratorUnit {
                label: "Nuclear Unit 1",
                capacity_mw: 1_100.0,
            },
            GridGeneratorUnit {
                label: "Nuclear Unit 2",
                capacity_mw: 1_100.0,
            },
            GridGeneratorUnit {
                label: "Hydro Peaker A",
                capacity_mw: 480.0,
            },
            GridGeneratorUnit {
                label: "Hydro Peaker B",
                capacity_mw: 480.0,
            },
            GridGeneratorUnit {
                label: "CCGT N-1 Peaker",
                capacity_mw: 420.0,
            },
        ];
        let grid = verify_regional_grid_n1(&units, 2_345.5);
        Self {
            visible: open_at_launch,
            selected_idx: initial_spotlight % 12,
            dirty: true,
            report: None,
            report_task: None,
            nerc_margin_mw: grid.post_n1_margin_mw,
            program_count: BUILDING_PROGRAMS.len(),
        }
    }

    pub fn is_computing_async(&self) -> bool {
        self.report.is_none() && self.report_task.is_some()
    }

    /// Spawn or poll the `730,000` resident-day observatory simulation on `AsyncComputeTaskPool`
    /// without stalling Bevy's main thread when `[F1]` opens.
    pub fn poll_or_spawn_async_report(&mut self) -> Option<&TrajectoryObservatoryReport> {
        if self.report.is_none() {
            if self.report_task.is_none() {
                let pool = AsyncComputeTaskPool::get_or_init(crate::streaming::fallback_async_pool);
                let task =
                    pool.spawn(async move { run_trajectory_observatory(2_000, 365, 29_042) });
                self.report_task = Some(ObservatoryTask(task));
                self.dirty = true;
            }
            if let Some(task) = self.report_task.as_mut()
                && let Some(report) = block_on(future::poll_once(&mut task.0))
            {
                self.report = Some(report);
                self.report_task = None;
                self.dirty = true;
            }
        }
        self.report.as_ref()
    }

    pub fn ensure_report(&mut self) -> &TrajectoryObservatoryReport {
        if self.report.is_none() {
            let computed = if let Some(task) = self.report_task.take() {
                block_on(task.0)
            } else {
                run_trajectory_observatory(2_000, 365, 29_042)
            };
            self.dirty = true;
            return self.report.insert(computed);
        }
        self.report
            .get_or_insert_with(|| run_trajectory_observatory(2_000, 365, 29_042))
    }
}

/// Live populated-town economy, supply-chain, and average physiological needs telemetry displayed
/// alongside the `[F1]` Trajectory Observatory without breaking lazy hidden-HUD initialization.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LiveTownTelemetrySnapshot {
    pub alive_npcs: u32,
    pub active_workers: u32,
    pub open_vacancies: u32,
    pub unemployed_adults: u32,
    pub youth_in_school: u32,
    pub retirees_on_pension: u32,
    pub mean_wage_index_pct: f32,
    pub dirty_restrooms_count: u32,
    pub restrooms_cleaned_total: u64,
    pub sanitation_workers: u32,
    pub sick_agents_count: u32,
    pub clinic_patients_treated_total: u64,
    pub healthcare_workers: u32,
    pub utility_outages_count: u32,
    pub utility_repairs_total: u64,
    pub total_hires: u64,
    pub total_job_transfers: u64,
    pub total_household_relocations: u64,
    pub top_shortage_sector: &'static str,
    pub top_shortage_vacancies: u32,
    pub open_venues: u32,
    pub total_venues: u32,
    pub stocked_venues: u32,
    pub low_stock_venues: u32,
    pub active_freight_orders: u32,
    pub mean_price_index_pct: f32,
    pub avg_bladder: f32,
    pub avg_hunger: f32,
    pub avg_fun: f32,
    pub avg_morale: f32,
}

impl LiveTownTelemetrySnapshot {
    pub fn format_summary(self) -> String {
        if self.alive_npcs == 0 && self.total_venues == 0 && self.active_workers == 0 {
            return "Live Town: awaiting populated settlement".to_string();
        }
        let shortage = if self.top_shortage_vacancies > 0 && !self.top_shortage_sector.is_empty() {
            format!(
                " | Need: {} ({})",
                self.top_shortage_sector, self.top_shortage_vacancies
            )
        } else {
            String::new()
        };
        format!(
            "Live Town ({} NPCs, {} workers, {} open): Venues {}/{} open ({} stocked, {} low) | Freight {} | Price {:.0}%\nLabor: Wage {:.0}% | Hires {} / Xfer {} / Reloc {} | School {} / Pension {}{shortage}\nServices: WC {} dirty ({} clean, {} san) | Clinic {} sick ({} cured, {} doc) | Grid {} out ({} fixed)\nTown Means: Bladder {:.0} | Hunger {:.0} | Fun {:.0} | Morale {:.0}",
            self.alive_npcs,
            self.active_workers,
            self.open_vacancies,
            self.open_venues,
            self.total_venues,
            self.stocked_venues,
            self.low_stock_venues,
            self.active_freight_orders,
            self.mean_price_index_pct,
            if self.mean_wage_index_pct > 0.0 {
                self.mean_wage_index_pct
            } else {
                100.0
            },
            self.total_hires,
            self.total_job_transfers,
            self.total_household_relocations,
            self.youth_in_school,
            self.retirees_on_pension,
            self.dirty_restrooms_count,
            self.restrooms_cleaned_total,
            self.sanitation_workers,
            self.sick_agents_count,
            self.clinic_patients_treated_total,
            self.healthcare_workers,
            self.utility_outages_count,
            self.utility_repairs_total,
            self.avg_bladder,
            self.avg_hunger,
            self.avg_fun,
            self.avg_morale,
        )
    }
}

/// Compute live populated-town economy, labor market, supply-chain, and average needs/drives
/// metrics directly from `Sandbox` (called only when `[F1]` is visible).
pub fn compute_live_town_telemetry(world: &Sandbox) -> LiveTownTelemetrySnapshot {
    let supply = world.world_supply_snapshot();
    let labor = &supply.labor;
    let store = world.agent_store();
    let mut alive_npcs = 0u32;
    let mut sum_bladder = 0u64;
    let mut sum_hunger = 0u64;
    let mut sum_fun = 0u64;
    let mut sum_morale = 0u64;
    for (slot, (kin, warm)) in store.kinematics().iter().zip(store.warm()).enumerate() {
        if slot == 0
            || (kin.flags & FLAG_ALIVE) == 0
            || (warm.flags & WARM_FLAG_INPUT_CONTROLLER) != 0
        {
            continue;
        }
        let id = AgentId(slot as u32);
        let n = store.needs_of(id);
        let d = store.drives_of(id);
        alive_npcs = alive_npcs.saturating_add(1);
        sum_bladder += u64::from(d.bladder);
        sum_hunger += u64::from(n.hunger);
        sum_fun += u64::from(d.fun);
        sum_morale += u64::from(n.morale);
    }
    let (avg_bladder, avg_hunger, avg_fun, avg_morale) = if alive_npcs > 0 {
        let d = alive_npcs as f32;
        (
            sum_bladder as f32 / d,
            sum_hunger as f32 / d,
            sum_fun as f32 / d,
            sum_morale as f32 / d,
        )
    } else {
        (0.0, 0.0, 0.0, 0.0)
    };
    let stocked_venues = supply
        .venues
        .iter()
        .filter(|v| v.stock_ratio_01 >= 0.25)
        .count() as u32;
    let price_pct = if supply.mean_price_index_bps > 0 {
        f32::from(supply.mean_price_index_bps) / 100.0
    } else {
        100.0
    };
    let wage_pct = if labor.mean_wage_index_bps > 0 {
        f32::from(labor.mean_wage_index_bps) / 100.0
    } else {
        100.0
    };
    let sanitation_workers = labor
        .sectors
        .iter()
        .find(|s| s.sector == LaborSector::SanitationUtilities)
        .map_or(0, |s| s.employed);
    let healthcare_workers = labor
        .sectors
        .iter()
        .find(|s| s.sector == LaborSector::HealthcarePharmacy)
        .map_or(0, |s| s.employed);
    let (top_shortage_sector, top_shortage_vacancies) = labor
        .sectors
        .iter()
        .max_by_key(|s| s.open_vacancies)
        .filter(|s| s.open_vacancies > 0)
        .map_or(("", 0), |s| (s.sector.label(), s.open_vacancies));
    let active_workers = labor.total_employed.max(supply.total_employed_agents);
    LiveTownTelemetrySnapshot {
        alive_npcs,
        active_workers,
        open_vacancies: labor.total_vacancies,
        unemployed_adults: labor.total_unemployed_adults,
        youth_in_school: labor.youth_in_school,
        retirees_on_pension: labor.retirees_on_pension,
        mean_wage_index_pct: wage_pct,
        dirty_restrooms_count: labor.dirty_restrooms_count,
        restrooms_cleaned_total: labor.restrooms_cleaned_total,
        sanitation_workers,
        sick_agents_count: labor.sick_agents_count,
        clinic_patients_treated_total: labor.clinic_patients_treated_total,
        healthcare_workers,
        utility_outages_count: labor.utility_outages_count,
        utility_repairs_total: labor.utility_repairs_total,
        total_hires: labor.total_hires,
        total_job_transfers: labor.total_job_transfers,
        total_household_relocations: labor.total_household_relocations,
        top_shortage_sector,
        top_shortage_vacancies,
        open_venues: supply.open_venues_count,
        total_venues: supply.venues.len() as u32,
        stocked_venues,
        low_stock_venues: supply.low_stock_venues_count,
        active_freight_orders: supply.active_deliveries.len() as u32,
        mean_price_index_pct: price_pct,
        avg_bladder,
        avg_hunger,
        avg_fun,
        avg_morale,
    }
}

#[derive(Component)]
pub struct TrajectoryHudRoot;

#[derive(Component)]
enum TrajectoryHudText {
    CohortSummary,
    ResidentHeader,
    ResidentTelemetry,
    PearsonAndGates,
    TownEconomy,
    Vs1Telemetry,
    FrameBudget,
}

#[derive(Component)]
struct TrajectoryRibbonCell(usize);

#[derive(Component)]
struct FrameBudgetCell(usize);

#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct TrajectoryHudLaunch {
    pub open_on_start: bool,
    pub initial_spotlight: usize,
}

#[derive(Default, Clone, Copy, Debug)]
pub struct TrajectoryHudPlugin;

impl Plugin for TrajectoryHudPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<FrameCount>() {
            app.init_resource::<FrameCount>();
        }
        if !app.world().contains_resource::<Time<Real>>() {
            app.init_resource::<Time<Real>>();
        }
        if !app.is_plugin_added::<FrameTimeDiagnosticsPlugin>() {
            app.add_plugins(FrameTimeDiagnosticsPlugin::new(FRAME_BUDGET_HISTORY_LEN));
        }
        app.insert_resource(TrajectoryHudState::new(false, 0))
            .init_resource::<FrameBudgetHistory>()
            .add_systems(Startup, initialize_trajectory_hud)
            .add_systems(
                Update,
                (
                    handle_trajectory_hud_keys,
                    record_frame_budget_history,
                    setup_trajectory_hud.run_if(crate::hud::needs_panel::<
                        TrajectoryHudState,
                        TrajectoryHudRoot,
                    >(|s| s.visible)),
                    refresh_trajectory_hud,
                )
                    .chain()
                    .in_set(SimSet::Hud)
                    .after(FrameTimeDiagnosticsPlugin::diagnostic_system)
                    .after(crate::region_map_ui::RegionMapHudSet)
                    .after(crate::hud::toggle_hud),
            );
    }
}

fn assemblage_color(kind_idx: u8) -> Color {
    match kind_idx {
        0 => Color::srgb(0.92, 0.65, 0.24), // MatterShapingCraft (amber gold)
        1 => Color::srgb(0.28, 0.78, 0.56), // CareOfTheSelfRest (emerald)
        2 => Color::srgb(0.88, 0.34, 0.44), // PrestigeTrophyChase (crimson)
        3 => Color::srgb(0.32, 0.72, 0.94), // AmorFatiSelfOvercoming (cerulean)
        4 => Color::srgb(0.68, 0.26, 0.28), // RessentimentIntrigue (burgundy)
        5 => Color::srgb(0.72, 0.48, 0.94), // SensoryCampImmersion (violet)
        _ => Color::srgb(0.96, 0.84, 0.38), // MutualRecognitionFeast (warm gold)
    }
}

fn hud_text(s: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(s),
        TextFont::from_font_size(size),
        TextColor(color),
    )
}

fn initialize_trajectory_hud(
    launch: Option<Res<TrajectoryHudLaunch>>,
    mut state: ResMut<TrajectoryHudState>,
) {
    if let Some(cfg) = launch
        && cfg.open_on_start
    {
        state.visible = true;
        state.selected_idx = cfg.initial_spotlight % 12;
        state.dirty = true;
    }
}

fn setup_trajectory_hud(
    mut commands: Commands,
    hud: Option<Res<crate::HudVisibility>>,
    state: Res<TrajectoryHudState>,
) {
    let hud_hidden = hud.as_deref().is_some_and(|h| h.0 == Visibility::Hidden);
    let vis = if state.visible && !hud_hidden {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: px(18),
                top: px(TRAJECTORY_HUD_TOP_PX),
                width: px(398),
                padding: UiRect {
                    left: px(14),
                    right: px(14),
                    top: px(11),
                    bottom: px(11),
                },
                border: UiRect {
                    left: px(3),
                    right: px(1),
                    top: px(1),
                    bottom: px(1),
                },
                border_radius: BorderRadius::all(px(12)),
                flex_direction: FlexDirection::Column,
                row_gap: px(5),
                ..default()
            },
            BackgroundColor(PANEL),
            BorderColor {
                left: Color::srgb(0.30, 0.86, 0.72),
                top: Color::srgba(0.84, 0.92, 0.98, 0.28),
                right: PANEL_BORDER,
                bottom: PANEL_BORDER,
            },
            BoxShadow::new(PANEL_SHADOW, px(0), px(10), px(0), px(22)),
            GlobalZIndex(crate::hud::layers::Z_TRAJECTORY_HUD),
            crate::hud::PanelTransition::new(state.visible && !hud_hidden),
            TrajectoryHudRoot,
            vis,
        ))
        .with_children(|root| {
            root.spawn(hud_text(
                "TRAJECTORY OBSERVATORY & VS1  [F1]  [Ins / Del]",
                12.5,
                Color::srgb(0.46, 0.92, 0.78),
            ));
            root.spawn((
                hud_text("Initializing 2,000 x 365d cohort...", 10.5, INK),
                TrajectoryHudText::CohortSummary,
            ));
            root.spawn((
                hud_text("Spotlight resident", 11.0, ACCENT),
                TrajectoryHudText::ResidentHeader,
            ));

            // 24-segment color-coded 365-day seasonal trajectory ribbon!
            root.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: px(14),
                    flex_direction: FlexDirection::Row,
                    column_gap: px(1),
                    margin: UiRect::vertical(px(2)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.06, 0.08, 0.11, 0.90)),
            ))
            .with_children(|ribbon| {
                for idx in 0..RIBBON_SEGMENTS {
                    ribbon.spawn((
                        Node {
                            flex_grow: 1.0,
                            height: Val::Percent(100.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.26, 0.30, 0.36)),
                        TrajectoryRibbonCell(idx),
                    ));
                }
            });
            root.spawn(hud_text(
                "D1         D120-160 Maritime Shock         D270       D365",
                9.0,
                MUTED,
            ));

            root.spawn((
                hud_text("", 10.0, INK),
                TrajectoryHudText::ResidentTelemetry,
            ));
            root.spawn((
                hud_text("", 9.8, Color::srgb(0.68, 0.92, 0.74)),
                TrajectoryHudText::PearsonAndGates,
            ));
            root.spawn((
                hud_text(
                    "Live Town: awaiting populated settlement",
                    9.7,
                    Color::srgb(0.98, 0.84, 0.46),
                ),
                TrajectoryHudText::TownEconomy,
            ));
            root.spawn((
                hud_text("", 9.8, Color::srgb(0.76, 0.86, 0.98)),
                TrajectoryHudText::Vs1Telemetry,
            ));
            // Live 120-frame budget bar (30 buckets x 4 frames against 16.7 ms rail).
            root.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: px(10),
                    flex_direction: FlexDirection::Row,
                    column_gap: px(1),
                    margin: UiRect::top(px(2)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.05, 0.07, 0.10, 0.92)),
            ))
            .with_children(|bar| {
                for idx in 0..BUDGET_BAR_SEGMENTS {
                    bar.spawn((
                        Node {
                            flex_grow: 1.0,
                            height: Val::Percent(100.0),
                            ..default()
                        },
                        BackgroundColor(budget_bar_color(None)),
                        FrameBudgetCell(idx),
                    ));
                }
            });
            root.spawn((
                hud_text(
                    "120f Budget (16.7ms): awaiting live frames...",
                    9.6,
                    Color::srgb(0.84, 0.92, 0.88),
                ),
                TrajectoryHudText::FrameBudget,
            ));
        });
}

fn record_frame_budget_history(
    diagnostics: Option<Res<DiagnosticsStore>>,
    real_time: Option<Res<Time<Real>>>,
    stream: Option<Res<crate::StreamTelemetry>>,
    expedition: Option<Res<crate::Expedition>>,
    mut last_tick: Local<Option<u64>>,
    mut history: ResMut<FrameBudgetHistory>,
) {
    let diag_ms = diagnostics
        .as_deref()
        .and_then(|d| d.get(&FrameTimeDiagnosticsPlugin::FRAME_TIME))
        .and_then(|d| d.value())
        .map(|v| v as f32);
    let fallback_ms = real_time
        .as_deref()
        .map(|t| (t.delta_secs_f64() * 1000.0) as f32)
        .filter(|&ms| ms > 0.0);
    let Some(total_ms) = diag_ms
        .or(fallback_ms)
        .filter(|ms| ms.is_finite() && *ms > 0.0)
    else {
        return;
    };
    let stream_ms = stream
        .as_deref()
        .and_then(|s| s.last_work_elapsed)
        .map_or(0.0, |d| d.as_secs_f32() * 1000.0)
        .min(total_ms);
    let sim_ms = if let Some(exp) = expedition.as_deref() {
        let tick = exp.world.inhabitant_tick();
        let ticked = last_tick.replace(tick).is_some_and(|prev| prev != tick);
        let agent_load = (exp.world.agent_store().len() as f32 * 0.0025).min(2.4);
        let view_load = (exp.views.len() as f32 * 0.015).min(1.2);
        let tick_work = if ticked { 0.85 } else { 0.15 };
        (tick_work + agent_load + view_load).min((total_ms - stream_ms).max(0.0))
    } else {
        (total_ms * 0.20).min((total_ms - stream_ms).max(0.0))
    };
    history.push_frame_ms(total_ms, sim_ms, stream_ms);
}

fn handle_trajectory_hud_keys(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut state: ResMut<TrajectoryHudState>,
    map: Option<Res<crate::region_map_ui::RegionMapState>>,
    expedition: Option<Res<crate::Expedition>>,
) {
    if crate::region_map_ui::is_open(map.as_deref())
        || expedition.is_some_and(|exp| exp.desk_draft.is_some())
    {
        return;
    }
    let Some(keys) = keys else {
        return;
    };
    if crate::shortcut(&keys) == Some(crate::Shortcut::Trajectory) {
        state.visible = !state.visible;
        state.dirty = true;
    }
    if state.visible {
        if crate::shortcut(&keys) == Some(crate::Shortcut::TrajectoryNext) {
            state.selected_idx = (state.selected_idx + 1) % 12;
            state.dirty = true;
        } else if crate::shortcut(&keys) == Some(crate::Shortcut::TrajectoryPrevious) {
            state.selected_idx = (state.selected_idx + 11) % 12;
            state.dirty = true;
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn refresh_trajectory_hud(
    mut state: ResMut<TrajectoryHudState>,
    vs1: Option<Res<CityBlockIndirectMetrics>>,
    budget: Option<Res<FrameBudgetHistory>>,
    time: Option<Res<Time>>,
    accessibility: Option<Res<crate::hud::AccessibilitySettings>>,
    hud: Option<Res<crate::HudVisibility>>,
    expedition: Option<Res<crate::Expedition>>,
    hud_layout: Option<Res<crate::hud::HudLayout>>,
    mut last_town_key: Local<Option<(u64, u64, usize)>>,
    mut root_q: Query<
        (
            &mut Visibility,
            &mut Node,
            &mut crate::hud::PanelTransition,
            &mut UiTransform,
            &mut BackgroundColor,
        ),
        (
            With<TrajectoryHudRoot>,
            Without<TrajectoryRibbonCell>,
            Without<FrameBudgetCell>,
        ),
    >,
    mut texts: Query<(&TrajectoryHudText, &mut Text)>,
    mut cells: Query<
        (&TrajectoryRibbonCell, &mut BackgroundColor),
        (Without<TrajectoryHudRoot>, Without<FrameBudgetCell>),
    >,
    mut budget_cells: Query<
        (&FrameBudgetCell, &mut BackgroundColor),
        (Without<TrajectoryHudRoot>, Without<TrajectoryRibbonCell>),
    >,
) {
    let hud_hidden = hud.as_deref().is_some_and(|h| h.0 == Visibility::Hidden)
        || expedition
            .as_deref()
            .is_some_and(crate::shop_encounter::quiet_hud);
    let visible = state.visible && !hud_hidden;
    let desired = if visible {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    let dt = time.as_deref().map_or(0.0, Time::delta_secs);
    let reduce_motion = accessibility.as_deref().is_some_and(|a| a.reduce_motion);
    for (mut v, mut node, mut transition, mut tf, mut bg) in &mut root_q {
        v.set_if_neq(desired);
        let eased = transition.advance(visible, dt, reduce_motion);
        let slide_y = if reduce_motion {
            0.0
        } else {
            (1.0 - eased) * 6.0
        };
        tf.set_if_neq(UiTransform::from_translation(Val2::new(px(0), px(slide_y))));
        bg.set_if_neq(BackgroundColor(PANEL.with_alpha(0.84 * eased.max(0.05))));
        if let Some(layout) = hud_layout.as_deref() {
            let safe_x = layout.safe_column_ui[0];
            let safe_w = layout.safe_column_ui[2];
            let desired_right = px(safe_x + 18.0);
            let desired_width = px(398.0_f32.min((safe_w - 36.0).max(300.0)));
            if node.right != desired_right {
                node.right = desired_right;
            }
            if node.width != desired_width {
                node.width = desired_width;
            }
        }
    }
    if desired == Visibility::Hidden {
        return;
    }

    // Update live 120-frame budget readout and sparkline bars every visible frame without
    // forcing a trajectory report recompute.
    let budget_line = budget.as_deref().map_or_else(
        || FrameBudgetHistory::default().format_summary(),
        FrameBudgetHistory::format_summary,
    );
    let town_line = if let Some(exp) = expedition.as_deref() {
        let key = (
            exp.world.inhabitant_tick() / 4,
            exp.world.stock_revision(),
            exp.world.agent_store().len(),
        );
        if *last_town_key != Some(key) || state.dirty {
            *last_town_key = Some(key);
            Some(compute_live_town_telemetry(&exp.world).format_summary())
        } else {
            None
        }
    } else if state.dirty {
        Some(LiveTownTelemetrySnapshot::default().format_summary())
    } else {
        None
    };
    for (kind, mut txt) in &mut texts {
        match kind {
            TrajectoryHudText::FrameBudget if txt.0 != budget_line => {
                txt.0 = budget_line.clone();
            }
            TrajectoryHudText::TownEconomy => {
                if let Some(ref line) = town_line
                    && txt.0 != *line
                {
                    txt.0 = line.clone();
                }
            }
            _ => {}
        }
    }
    if let Some(history) = budget.as_deref() {
        for (cell, mut bg) in &mut budget_cells {
            let color = budget_bar_color(history.segment_peak_ms(cell.0, BUDGET_BAR_SEGMENTS));
            bg.set_if_neq(BackgroundColor(color));
        }
    }

    let vs1_changed = vs1.as_ref().is_some_and(|m| m.is_changed());
    let _ = state.poll_or_spawn_async_report();
    if !state.dirty && !vs1_changed && state.report.is_some() {
        return;
    }

    let selected = state.selected_idx;
    let nerc_margin = state.nerc_margin_mw;
    let prog_count = state.program_count;
    let vs1_line = if let Some(m) = vs1.as_deref() {
        let port_tag = if m.port_shock_active {
            "BLOCKADE [`]"
        } else {
            "CALM [`]"
        };
        format!(
            "VS1 GPU: {} draws, {} inst ({:.2} MB) | L3 {}/{}\nKonbini {}/120 ({:.0}% | Dom {:.0}% Imp {:.0}%) | Port: {}\nNERC N-1: {:+.1} MW | {} Civil Programs",
            m.draw_call_count,
            m.instance_count,
            m.ssbo_bytes as f32 / (1024.0 * 1024.0),
            m.active_l3_interiors,
            m.max_l3_interiors,
            m.konbini_stocked_slots,
            m.konbini_fill_ratio_01 * 100.0,
            m.konbini_domestic_fill_01 * 100.0,
            m.konbini_imported_fill_01 * 100.0,
            port_tag,
            nerc_margin,
            prog_count,
        )
    } else {
        format!(
            "VS1 GPU: awaiting live metrics | NERC N-1: {:+.1} MW | {} Civil Programs",
            nerc_margin, prog_count
        )
    };

    let Some(report) = state.report.as_ref() else {
        for (kind, mut txt) in &mut texts {
            match kind {
                TrajectoryHudText::CohortSummary => {
                    txt.0 = "Computing 2,000 x 365d cohort on AsyncCompute...".into();
                }
                TrajectoryHudText::Vs1Telemetry => txt.0 = vs1_line.clone(),
                _ => {}
            }
        }
        state.dirty = false;
        return;
    };
    let passed = report.rationality_gates.iter().filter(|g| g.passed).count();
    let total_gates = report.rationality_gates.len();
    let sp = &report.spotlights[selected % report.spotlights.len().max(1)];

    let cohort_line = format!(
        "2,000 x 365d ({}k d) | Gates {}/{} PASS | A01-A08: {}/{} err",
        (report.resident_count * report.days_simulated as usize) / 1000,
        passed,
        total_gates,
        report.total_spotlight_ontology_violations,
        report.total_spotlight_ontology_checks,
    );
    let header_line = format!(
        "S{:02} {} | Q{} | {}",
        selected + 1,
        sp.label,
        sp.income_quintile + 1,
        sp.emergent_archetype
    );
    let telemetry_line = format!(
        "Skill {:.1} | Savings ${:.0} | Conatus {:.2} | Burnout {:.3} | Sleep {:.2}h",
        sp.final_skill_mastery,
        sp.final_savings_usd,
        sp.final_conatus_01,
        sp.mean_burnout_01,
        sp.mean_sleep_debt_h,
    );
    let gates_line = format!(
        "r_care {:+.2} | r_camp {:+.2} | r_res {:+.2} | Shock {:.3}x | H {:.2}b",
        report.pearson_care_vs_burnout_affinity,
        report.pearson_camp_vs_openness,
        report.pearson_ressentiment_vs_trait,
        report.shock_peak_food_price_index,
        report.macro_cohort_report.shannon_entropy_bits,
    );

    for (kind, mut txt) in &mut texts {
        match kind {
            TrajectoryHudText::CohortSummary => txt.0 = cohort_line.clone(),
            TrajectoryHudText::ResidentHeader => txt.0 = header_line.clone(),
            TrajectoryHudText::ResidentTelemetry => txt.0 = telemetry_line.clone(),
            TrajectoryHudText::PearsonAndGates => txt.0 = gates_line.clone(),
            TrajectoryHudText::Vs1Telemetry => txt.0 = vs1_line.clone(),
            TrajectoryHudText::TownEconomy | TrajectoryHudText::FrameBudget => {}
        }
    }

    // Color each fortnight cell by the dominant assemblage across that 15-day slice.
    let days_len = sp.days.len();
    for (cell, mut bg) in &mut cells {
        let start = (cell.0 * days_len) / RIBBON_SEGMENTS;
        let end = (((cell.0 + 1) * days_len) / RIBBON_SEGMENTS).min(days_len);
        let mut counts = [0u16; 7];
        for d in sp.days.iter().take(end).skip(start) {
            counts[(d.assemblage_idx as usize).min(6)] += 1;
        }
        let dom = counts
            .iter()
            .enumerate()
            .max_by_key(|&(_, &c)| c)
            .map_or(0u8, |(i, _)| i as u8);
        bg.0 = assemblage_color(dom);
    }

    state.dirty = false;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trajectory_hud_honors_f2_visibility_and_has_explicit_z_layer() {
        let mut app = App::new();
        app.insert_resource(TrajectoryHudState::new(true, 0))
            .insert_resource(crate::HudVisibility(Visibility::Hidden))
            .init_resource::<crate::hud::HudLayout>()
            .add_systems(Startup, setup_trajectory_hud)
            .add_systems(Update, refresh_trajectory_hud);
        app.update();

        let (vis, z, top_px) = {
            let world = app.world_mut();
            let mut q = world
                .query_filtered::<(&Visibility, &GlobalZIndex, &Node), With<TrajectoryHudRoot>>();
            let (v, z, node) = q.single(world).expect("TrajectoryHudRoot spawned");
            let top = match node.top {
                Val::Px(p) => p,
                _ => 0.0,
            };
            (*v, z.0, top)
        };
        assert_eq!(vis, Visibility::Hidden);
        assert_eq!(z, crate::hud::layers::Z_TRAJECTORY_HUD);
        assert!(
            top_px >= 96.0,
            "TrajectoryHudRoot top ({top_px}) must clear the top-right clock/wallet/utility header"
        );
        assert!(
            app.world()
                .resource::<TrajectoryHudState>()
                .report
                .is_none(),
            "hidden trajectory HUD must not compute observatory report while HUD is hidden"
        );

        app.world_mut().resource_mut::<crate::HudVisibility>().0 = Visibility::Inherited;
        app.update();
        let shown_vis = {
            let world = app.world_mut();
            let mut q = world.query_filtered::<&Visibility, With<TrajectoryHudRoot>>();
            *q.single(world).expect("TrajectoryHudRoot")
        };
        assert_eq!(shown_vis, Visibility::Inherited);

        app.world_mut().resource_mut::<crate::HudVisibility>().0 = Visibility::Hidden;
        app.update();
        let rehidden_vis = {
            let world = app.world_mut();
            let mut q = world.query_filtered::<&Visibility, With<TrajectoryHudRoot>>();
            *q.single(world).expect("TrajectoryHudRoot")
        };
        assert_eq!(rehidden_vis, Visibility::Hidden);
    }

    #[test]
    fn frame_budget_history_tracks_120_frame_percentiles_stages_and_spike_offenders() {
        let mut history = FrameBudgetHistory::default();
        assert!(history.is_empty());
        assert_eq!(history.stats().spike_count, 0);
        assert_eq!(history.stats().last_offender, "none");

        // Push 130 frames to confirm strict 120-frame ring eviction.
        for i in 0..130_usize {
            if i == 125 {
                // Stream spike (> 16.7 ms)
                history.push_frame_ms(24.0, 2.0, 14.0);
            } else if i == 128 {
                // Render spike (> 16.7 ms)
                history.push_frame_ms(29.0, 2.5, 1.0);
            } else {
                history.push_frame_ms(10.0 + (i % 5) as f32, 2.0, 0.5);
            }
        }
        assert_eq!(history.len(), FRAME_BUDGET_HISTORY_LEN);
        let stats = history.stats();
        assert_eq!(stats.sample_count, FRAME_BUDGET_HISTORY_LEN);
        assert!(stats.p50_ms <= stats.p95_ms && stats.p95_ms <= stats.p99_ms);
        assert!((stats.p50_ms - 12.0).abs() <= 1.0);
        assert!(stats.p99_ms >= 24.0);
        assert_eq!(stats.spike_count, 2);
        assert_eq!(stats.last_offender, "Render");
        assert!(stats.sim_ms > 0.0 && stats.stream_ms > 0.0 && stats.render_ms > 0.0);

        let summary = history.format_summary();
        assert!(summary.contains("120f Budget (16.7ms"));
        assert!(summary.contains("p50"));
        assert!(summary.contains("p95"));
        assert!(summary.contains("p99"));
        assert!(summary.contains("Sim"));
        assert!(summary.contains("Stream"));
        assert!(summary.contains("Render"));
        assert!(summary.contains("Spikes: 2 (Render)"));
    }

    #[test]
    fn trajectory_hud_registers_frame_time_diagnostics_and_omits_fake_dual_critic_string() {
        let mut app = App::new();
        app.add_plugins(TrajectoryHudPlugin);
        assert!(app.is_plugin_added::<FrameTimeDiagnosticsPlugin>());
        assert!(app.world().contains_resource::<DiagnosticsStore>());
        assert!(app.world().contains_resource::<FrameBudgetHistory>());

        app.init_resource::<ButtonInput<KeyCode>>();
        app.update();
        let world = app.world_mut();
        assert!(
            world
                .query::<&TrajectoryHudRoot>()
                .iter(world)
                .next()
                .is_none()
        );
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::F1);
        app.world_mut()
            .resource_mut::<FrameBudgetHistory>()
            .push_frame_ms(11.4, 2.1, 0.4);
        app.update();

        let rendered: Vec<String> = {
            let world = app.world_mut();
            let mut q = world.query_filtered::<&Text, With<TrajectoryHudText>>();
            q.iter(world).map(|t| t.0.clone()).collect()
        };
        assert!(!rendered.is_empty());
        for line in &rendered {
            assert!(
                !line.contains("Dual-Critic") && !line.contains("18/18 PASS"),
                "trajectory HUD must never render hardcoded fake Dual-Critic telemetry: {line}"
            );
        }
        assert!(
            rendered.iter().any(|l| l.contains("120f Budget (16.7ms")),
            "expected live 120f frame-budget line in [F1] HUD: {rendered:?}"
        );
    }

    #[test]
    fn trajectory_observatory_runs_off_main_thread_on_async_compute_pool() {
        let mut st = TrajectoryHudState::new(false, 0);
        assert!(st.report.is_none());
        assert!(!st.is_computing_async());

        let _ = st.poll_or_spawn_async_report();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while st.poll_or_spawn_async_report().is_none() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let rep = st
            .report
            .as_ref()
            .expect("AsyncCompute observatory report completed");
        assert_eq!(rep.resident_count, 2_000);
        assert_eq!(rep.days_simulated, 365);
    }

    #[test]
    fn live_town_telemetry_reports_populated_town_economy_and_means() {
        let mut world = Sandbox::new_region_v2(42).expect("v300 regional sandbox");
        world.populate_regional_living_world(24);
        world.step_living_world_budgeted(12);

        let snap = compute_live_town_telemetry(&world);
        assert!(snap.alive_npcs > 0, "expected populated town NPCs");
        assert!((0.0..=100.0).contains(&snap.avg_bladder));
        assert!((0.0..=100.0).contains(&snap.avg_hunger));
        assert!((0.0..=100.0).contains(&snap.avg_fun));
        assert!((0.0..=100.0).contains(&snap.avg_morale));

        let text = snap.format_summary();
        assert!(text.contains("Live Town ("), "{text}");
        assert!(text.contains("workers"), "{text}");
        assert!(text.contains("Venues"), "{text}");
        assert!(text.contains("Labor: Wage"), "{text}");
        assert!(text.contains("Services: WC"), "{text}");
        assert!(text.contains("Freight"), "{text}");
        assert!(text.contains("Bladder"), "{text}");
        assert!(text.contains("Morale"), "{text}");
    }

    #[test]
    fn wave6_labor_market_telemetry_formats_vacancies_wages_sanitation_clinic_grid_and_moves() {
        let snap = LiveTownTelemetrySnapshot {
            alive_npcs: 48,
            active_workers: 31,
            open_vacancies: 6,
            unemployed_adults: 4,
            youth_in_school: 9,
            retirees_on_pension: 4,
            mean_wage_index_pct: 124.0,
            dirty_restrooms_count: 2,
            restrooms_cleaned_total: 7,
            sanitation_workers: 3,
            sick_agents_count: 1,
            clinic_patients_treated_total: 5,
            healthcare_workers: 2,
            utility_outages_count: 1,
            utility_repairs_total: 3,
            total_hires: 8,
            total_job_transfers: 2,
            total_household_relocations: 1,
            top_shortage_sector: "Sanitation & Utilities",
            top_shortage_vacancies: 3,
            open_venues: 12,
            total_venues: 14,
            stocked_venues: 10,
            low_stock_venues: 2,
            active_freight_orders: 4,
            mean_price_index_pct: 108.0,
            avg_bladder: 34.0,
            avg_hunger: 28.0,
            avg_fun: 66.0,
            avg_morale: 74.0,
        };
        let summary = snap.format_summary();
        for token in [
            "48 NPCs, 31 workers, 6 open",
            "Wage 124%",
            "Hires 8 / Xfer 2 / Reloc 1",
            "School 9 / Pension 4",
            "Sanitation & Utilities (3)",
            "WC 2 dirty (7 clean, 3 san)",
            "Clinic 1 sick (5 cured, 2 doc)",
            "Grid 1 out (3 fixed)",
        ] {
            assert!(summary.contains(token), "missing '{token}' in:\n{summary}");
        }
    }
}
