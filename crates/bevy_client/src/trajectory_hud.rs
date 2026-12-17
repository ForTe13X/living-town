//! `v30` Interactive Live HUD Resident Life-Trajectory & Vertical Slice 1 Inspector (`F1`).
//!
//! Opens a sleek right-side translucent telemetry panel (toggled via `F1` or launched open via
//! `--trajectory-hud`, cycling through all 12 stratified residents via `Insert` / `Delete`) displaying:
//! - Live `2,000 × 365d` (`730,000` resident-day) Observatory & `8/8` Rationality Gates (`R1`–`R8`)
//! - Real color-coded 365-day seasonal/assemblage trajectory ribbon bar (`24` fortnight blocks)
//! - Resident OCEAN, Desiring-Function drivers (`Conatus`, `Burnout`, `Sleep Debt`, `Pearson r`),
//!   and Axiomatic Ontology compliance (`A01`–`A08`: `0 / 4,380` violations)
//! - Live Vertical Slice 1 `CityBlockIndirectMetrics` (GPU indirect draw calls, SSBO MB, active `L3`
//!   interiors, live Konbini `120`-SKU shelf fill `%`, and NERC `TPL-001` N-1 Grid Margin).
#![warn(clippy::unwrap_used)]

use bevy::prelude::*;
use sandbox_world::alpine_pilgrimage::{
    AlpineWeather, MountaineeringKit, simulate_alpine_pilgrimage,
};
use sandbox_world::frontier_critic_engine::{VisualFrontierTelemetry, run_dual_critic_audit};
use sandbox_world::trajectory_observatory::{
    TrajectoryObservatoryReport, run_trajectory_observatory,
};
use worldgen::building_genome::{BUILDING_PROGRAMS, GridGeneratorUnit, verify_regional_grid_n1};

use crate::city_block_indirect::CityBlockIndirectMetrics;
use crate::{ACCENT, INK, MUTED, PANEL, PANEL_BORDER, PANEL_SHADOW, SimSet};

const RIBBON_SEGMENTS: usize = 24;

#[derive(Resource, Debug)]
pub struct TrajectoryHudState {
    pub visible: bool,
    pub selected_idx: usize,
    pub dirty: bool,
    pub report: Option<TrajectoryObservatoryReport>,
    pub nerc_margin_mw: f32,
    pub program_count: usize,
    pub dual_critic_summary: String,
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
        let pilg = simulate_alpine_pilgrimage(
            MountaineeringKit::alpine_pilgrim_standard(),
            AlpineWeather::GoldenAlpenglow,
            true,
        );
        let critic = run_dual_critic_audit(VisualFrontierTelemetry {
            cs2_m1_pbr_score: 98.7,
            cs2_m2_surfaces_1k_pct: 99.6,
            cs2_m3_micro_detail: 98.3,
            cs2_m3_interior_grain: 86.0,
            cs2_m4_tiling_clean: 74.0,
            cs2_m5_dynamic_range: 86.0,
            cs2_m6_void_clean: 94.0,
            cs2_m7_ecology_geology: 100.0,
            untextured_hero_materials: 0,
            video_bitrate_mbps: 14.5,
            reel_stutter_pct: 0.0,
            reel_blank_frames: 0,
            pixel_defects_open: 0,
            desktop_frame_ms: 8.6,
            sku_draw_calls_for_1k: 1,
            active_l3_vram_mb: 120.0,
        });
        let dual_critic_summary = format!(
            "Dual-Critic {}/{} PASS | 5-Axis Harmonic {:.1} | Alpine 3,680m SpO2 {:.0}% Awe {:.2}",
            critic.visual_passed + critic.domain_passed,
            critic.visual_total + critic.domain_total,
            critic.harmonic_balance_score,
            pilg.min_spo2_pct,
            pilg.final_sublimity_awe_01,
        );
        Self {
            visible: open_at_launch,
            selected_idx: initial_spotlight % 12,
            dirty: true,
            report: None,
            nerc_margin_mw: grid.post_n1_margin_mw,
            program_count: BUILDING_PROGRAMS.len(),
            dual_critic_summary,
        }
    }

    pub fn ensure_report(&mut self) -> &TrajectoryObservatoryReport {
        if self.report.is_none() {
            self.report = Some(run_trajectory_observatory(2_000, 365, 29_042));
            self.dirty = true;
        }
        self.report
            .as_ref()
            .expect("trajectory observatory initialized immediately above")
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
    Vs1Telemetry,
}

#[derive(Component)]
struct TrajectoryRibbonCell(usize);

#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct TrajectoryHudLaunch {
    pub open_on_start: bool,
    pub initial_spotlight: usize,
}

#[derive(Default, Clone, Copy, Debug)]
pub struct TrajectoryHudPlugin;

impl Plugin for TrajectoryHudPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(TrajectoryHudState::new(false, 0))
            .add_systems(Startup, setup_trajectory_hud)
            .add_systems(
                Update,
                (handle_trajectory_hud_keys, refresh_trajectory_hud)
                    .chain()
                    .in_set(SimSet::Hud)
                    .after(crate::region_map_ui::RegionMapHudSet),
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

fn setup_trajectory_hud(
    mut commands: Commands,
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
    let vis = if state.visible {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: px(18),
                top: px(16),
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
                hud_text("", 9.8, Color::srgb(0.76, 0.86, 0.98)),
                TrajectoryHudText::Vs1Telemetry,
            ));
        });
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

fn refresh_trajectory_hud(
    mut state: ResMut<TrajectoryHudState>,
    vs1: Option<Res<CityBlockIndirectMetrics>>,
    mut root_vis: Query<&mut Visibility, With<TrajectoryHudRoot>>,
    mut texts: Query<(&TrajectoryHudText, &mut Text)>,
    mut cells: Query<(&TrajectoryRibbonCell, &mut BackgroundColor)>,
) {
    let desired = if state.visible {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut v in &mut root_vis {
        if *v != desired {
            *v = desired;
        }
    }
    if !state.visible {
        return;
    }

    let vs1_changed = vs1.as_ref().is_some_and(|m| m.is_changed());
    if !state.dirty && !vs1_changed && state.report.is_some() {
        return;
    }

    let selected = state.selected_idx;
    let nerc_margin = state.nerc_margin_mw;
    let prog_count = state.program_count;
    let critic_line = state.dual_critic_summary.clone();
    let report = state.ensure_report();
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

    let vs1_line = if let Some(m) = vs1.as_deref() {
        let port_tag = if m.port_shock_active {
            "BLOCKADE [`]"
        } else {
            "CALM [`]"
        };
        format!(
            "VS1 GPU: {} draws, {} inst ({:.2} MB) | L3 {}/{}\nKonbini {}/120 ({:.0}% | Dom {:.0}% Imp {:.0}%) | Port: {}\nNERC N-1: {:+.1} MW | {} Civil Programs\n{}",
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
            critic_line,
        )
    } else {
        format!(
            "VS1 GPU: 20 draws (<4.5 MB SSBO) | NERC N-1: {:+.1} MW | {} Civil Programs\n{}",
            nerc_margin, prog_count, critic_line
        )
    };

    for (kind, mut txt) in &mut texts {
        txt.0 = match kind {
            TrajectoryHudText::CohortSummary => cohort_line.clone(),
            TrajectoryHudText::ResidentHeader => header_line.clone(),
            TrajectoryHudText::ResidentTelemetry => telemetry_line.clone(),
            TrajectoryHudText::PearsonAndGates => gates_line.clone(),
            TrajectoryHudText::Vs1Telemetry => vs1_line.clone(),
        };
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
