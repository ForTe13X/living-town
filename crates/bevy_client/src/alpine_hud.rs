//! `v32` Interactive Live Alpine Mountaineering Ordeal & Glacial Limnology HUD (`F6`).
//!
//! Opens a sleek top-left translucent mountain-physiology telemetry panel (toggled via `F6` or
//! launched open via `--pilgrimage-hud [0..4]`, stepping across all 5 altitude stages via
//! `-`/`=`, and cycling weather fronts via `Z`) displaying live data directly
//! from `sandbox_world::alpine_pilgrimage`:
//! - **5-Stage Elevation Bar** (`1,850 m` Sacred Tarn -> `3,680 m` High-Altitude Stone Compound)
//! - **ISA Barometric Pressure (`hPa`) & Arterial `SpO2 (%)` Hypoxia Curve**
//! - **NOAA Wind-Chill (`°C`), Core Body Temp (`°C`) & Caloric Expenditure (`kcal`)**
//! - **Lake Louise Acute Mountain Sickness (AMS `0..12`) Color-Coded Gauge**
//! - **Action-Grounded Climbing Gear Badges** (`SHELL`, `POLES`, `CRAMPONS/AXE`, `ROPE`, `BROTH`)
//! - **SIA 261 Refuge Snow-Load (`6.2 kN/m², 42°`) & Glacial Limnology (`Forel-Ule 3`)**
//! - **Nature Reverence (`Sublimity Awe`) & Spinoza `Conatus` Vitality**
#![warn(clippy::unwrap_used)]

use bevy::prelude::*;
use sandbox_world::alpine_pilgrimage::{
    AlpinePilgrimageReport, AlpineRefugeCompoundSpec, AlpineWeather, GlacialLakeLimnologySpec,
    MountaineeringKit, PilgrimageStage, simulate_alpine_pilgrimage,
};

use crate::{ACCENT, INK, MUTED, PANEL, PANEL_BORDER, PANEL_SHADOW, SimSet};

const STAGE_SEGMENTS: usize = 5;
const AMS_BAR_SEGMENTS: usize = 12;

#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct AlpineHudLaunch {
    pub open_on_start: bool,
    pub initial_stage: usize,
}

#[derive(Resource, Debug)]
pub struct AlpineHudState {
    pub visible: bool,
    pub initialized: bool,
    pub stage_idx: usize,
    pub weather_idx: usize,
    pub dirty: bool,
    pub report: AlpinePilgrimageReport,
}

impl AlpineHudState {
    const fn uninitialized_report() -> AlpinePilgrimageReport {
        AlpinePilgrimageReport {
            completed: false,
            rejected_reason: None,
            playable_session_minutes: 0.0,
            total_vertical_gain_m: 0.0,
            total_kcal_burned: 0.0,
            peak_ams_score: 0.0,
            min_spo2_pct: 99.0,
            min_core_temp_c: 37.0,
            final_sublimity_awe_01: 0.0,
            final_conatus_01: 0.0,
            refuge_sia261_ok: true,
            lake_limnology_ok: true,
            stages: Vec::new(),
        }
    }

    pub fn new(open_on_start: bool, initial_stage: usize) -> Self {
        let weather_idx = 0;
        let report = if open_on_start {
            simulate_alpine_pilgrimage(
                MountaineeringKit::alpine_pilgrim_standard(),
                Self::weather_for_idx(weather_idx),
                true,
            )
        } else {
            Self::uninitialized_report()
        };
        Self {
            visible: open_on_start,
            initialized: open_on_start,
            stage_idx: initial_stage.min(STAGE_SEGMENTS - 1),
            weather_idx,
            dirty: true,
            report,
        }
    }

    pub fn ensure_initialized(&mut self) {
        if !self.initialized {
            self.recompute();
        }
    }

    pub const fn weather_for_idx(idx: usize) -> AlpineWeather {
        match idx % 3 {
            0 => AlpineWeather::GoldenAlpenglow,
            1 => AlpineWeather::SpindriftGale,
            _ => AlpineWeather::WhiteoutSquall,
        }
    }

    pub const fn weather_label(idx: usize) -> &'static str {
        match idx % 3 {
            0 => "Golden Alpenglow",
            1 => "Spindrift Gale (1.45x Wind)",
            _ => "Whiteout Squall (1.85x Wind)",
        }
    }

    pub const fn stage_title(stage: PilgrimageStage) -> &'static str {
        match stage {
            PilgrimageStage::GlacialTarnSanctuary => "Stage 1/5: Sacred Glacial Tarn Sanctuary",
            PilgrimageStage::SubalpineLarchTrail => "Stage 2/5: Subalpine Larch Timberline Trail",
            PilgrimageStage::MoraineScreeSwitchbacks => "Stage 3/5: Moraine Scree Switchbacks",
            PilgrimageStage::FixedRopeIceCouloir => "Stage 4/5: 39deg Fixed-Rope Ice Couloir",
            PilgrimageStage::AlpinePilgrimCompound => "Stage 5/5: High-Altitude Stone Compound",
        }
    }

    pub fn recompute(&mut self) {
        self.report = simulate_alpine_pilgrimage(
            MountaineeringKit::alpine_pilgrim_standard(),
            Self::weather_for_idx(self.weather_idx),
            true,
        );
        self.initialized = true;
        self.dirty = true;
    }
}

#[derive(Component)]
pub struct AlpineHudRoot;

#[derive(Component)]
enum AlpineHudText {
    StageHeader,
    AtmospherePhysio,
    AmsAndGear,
    EngineeringCert,
    ReverenceSummary,
}

#[derive(Component)]
struct AlpineStageCell(usize);

#[derive(Component)]
struct AlpineAmsCell(usize);

#[derive(Default, Clone, Copy, Debug)]
pub struct AlpineHudPlugin;

impl Plugin for AlpineHudPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(AlpineHudState::new(false, 4))
            .add_systems(Startup, initialize_alpine_hud)
            .add_systems(
                Update,
                (
                    handle_alpine_hud_keys,
                    setup_alpine_hud.run_if(
                        crate::hud::needs_panel::<AlpineHudState, AlpineHudRoot>(|s| s.visible),
                    ),
                    refresh_alpine_hud,
                )
                    .chain()
                    .in_set(SimSet::Hud)
                    .after(crate::region_map_ui::RegionMapHudSet)
                    .after(crate::hud::toggle_hud),
            );
    }
}

fn hud_text(s: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(s),
        TextFont::from_font_size(size),
        TextColor(color),
    )
}

fn initialize_alpine_hud(launch: Option<Res<AlpineHudLaunch>>, mut state: ResMut<AlpineHudState>) {
    if let Some(cfg) = launch
        && cfg.open_on_start
    {
        state.visible = true;
        state.stage_idx = cfg.initial_stage.min(STAGE_SEGMENTS - 1);
        state.ensure_initialized();
        state.dirty = true;
    }
}

fn setup_alpine_hud(
    mut commands: Commands,
    hud: Option<Res<crate::HudVisibility>>,
    state: Res<AlpineHudState>,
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
                left: px(18),
                top: px(16),
                width: px(406),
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
                left: Color::srgb(0.36, 0.78, 0.96),
                top: Color::srgba(0.84, 0.92, 0.98, 0.28),
                right: PANEL_BORDER,
                bottom: PANEL_BORDER,
            },
            BoxShadow::new(PANEL_SHADOW, px(0), px(10), px(0), px(22)),
            GlobalZIndex(crate::hud::layers::Z_ALPINE_HUD),
            AlpineHudRoot,
            vis,
        ))
        .with_children(|root| {
            root.spawn(hud_text(
                "ALPINE ORDEAL & LIMNOLOGY  [F6]  [-/= Stage]  [Z Weather]",
                12.0,
                Color::srgb(0.56, 0.88, 1.0),
            ));
            root.spawn((
                hud_text("Stage 5/5: High-Altitude Stone Compound", 11.5, ACCENT),
                AlpineHudText::StageHeader,
            ));

            // 5-stage elevation ribbon bar (1,850m tarn -> 3,680m sanctuary)
            root.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: px(12),
                    flex_direction: FlexDirection::Row,
                    column_gap: px(3),
                    margin: UiRect::vertical(px(2)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.06, 0.08, 0.12, 0.88)),
            ))
            .with_children(|row| {
                for i in 0..STAGE_SEGMENTS {
                    row.spawn((
                        Node {
                            flex_grow: 1.0,
                            height: Val::Percent(100.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.24, 0.34, 0.44)),
                        AlpineStageCell(i),
                    ));
                }
            });

            root.spawn((
                hud_text("ISA Barometric / SpO2 / Wind-Chill / Core", 10.5, INK),
                AlpineHudText::AtmospherePhysio,
            ));

            // 12-cell Lake Louise Acute Mountain Sickness (AMS) severity gauge
            root.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: px(8),
                    flex_direction: FlexDirection::Row,
                    column_gap: px(2),
                    margin: UiRect::vertical(px(1)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.06, 0.08, 0.12, 0.88)),
            ))
            .with_children(|row| {
                for i in 0..AMS_BAR_SEGMENTS {
                    row.spawn((
                        Node {
                            flex_grow: 1.0,
                            height: Val::Percent(100.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.18, 0.22, 0.26)),
                        AlpineAmsCell(i),
                    ));
                }
            });

            root.spawn((
                hud_text("AMS & Grounded Gear", 10.2, INK),
                AlpineHudText::AmsAndGear,
            ));
            root.spawn((
                hud_text("SIA 261 Refuge & Glacial Limnology", 9.8, MUTED),
                AlpineHudText::EngineeringCert,
            ));
            root.spawn((
                hud_text(
                    "Nature Reverence & Conatus",
                    10.2,
                    Color::srgb(0.96, 0.84, 0.46),
                ),
                AlpineHudText::ReverenceSummary,
            ));
        });
}

fn handle_alpine_hud_keys(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut state: ResMut<AlpineHudState>,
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
    if crate::shortcut(&keys) == Some(crate::Shortcut::Alpine) {
        state.visible = !state.visible;
        if state.visible {
            state.ensure_initialized();
        }
        state.dirty = true;
    }
    if !state.visible {
        return;
    }
    if crate::shortcut(&keys) == Some(crate::Shortcut::StageNext) {
        state.stage_idx = (state.stage_idx + 1) % STAGE_SEGMENTS;
        state.dirty = true;
    } else if crate::shortcut(&keys) == Some(crate::Shortcut::StagePrevious) {
        state.stage_idx = (state.stage_idx + STAGE_SEGMENTS - 1) % STAGE_SEGMENTS;
        state.dirty = true;
    } else if crate::shortcut(&keys) == Some(crate::Shortcut::Weather) {
        state.weather_idx = (state.weather_idx + 1) % 3;
        state.recompute();
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn refresh_alpine_hud(
    mut state: ResMut<AlpineHudState>,
    hud: Option<Res<crate::HudVisibility>>,
    expedition: Option<Res<crate::Expedition>>,
    hud_layout: Option<Res<crate::hud::HudLayout>>,
    mut root_q: Query<(&mut Visibility, &mut Node), With<AlpineHudRoot>>,
    mut texts: Query<(&AlpineHudText, &mut Text)>,
    mut stage_cells: Query<(&AlpineStageCell, &mut BackgroundColor), Without<AlpineAmsCell>>,
    mut ams_cells: Query<(&AlpineAmsCell, &mut BackgroundColor), Without<AlpineStageCell>>,
) {
    let hud_hidden = hud.as_deref().is_some_and(|h| h.0 == Visibility::Hidden)
        || expedition
            .as_deref()
            .is_some_and(crate::shop_encounter::quiet_hud);
    let desired_vis = if state.visible && !hud_hidden {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for (mut vis, mut node) in &mut root_q {
        vis.set_if_neq(desired_vis);
        if let Some(layout) = hud_layout.as_deref() {
            let safe_x = layout.safe_column_ui[0];
            let safe_w = layout.safe_column_ui[2];
            let desired_left = px(safe_x + 18.0);
            let desired_width = px(406.0_f32.min((safe_w - 36.0).max(300.0)));
            if node.left != desired_left {
                node.left = desired_left;
            }
            if node.width != desired_width {
                node.width = desired_width;
            }
        }
    }
    if desired_vis == Visibility::Hidden {
        return;
    }
    state.ensure_initialized();
    if !state.dirty {
        return;
    }
    state.dirty = false;

    let Some(log) = state.report.stages.get(state.stage_idx) else {
        return;
    };
    let weather_str = AlpineHudState::weather_label(state.weather_idx);
    let refuge = AlpineRefugeCompoundSpec::canonical_high_sanctuary();
    let lake = GlacialLakeLimnologySpec::canonical_sacred_tarn();

    for (cell, mut bg) in &mut stage_cells {
        *bg = if cell.0 < state.stage_idx {
            BackgroundColor(Color::srgb(0.28, 0.72, 0.62))
        } else if cell.0 == state.stage_idx {
            BackgroundColor(Color::srgb(0.96, 0.76, 0.30))
        } else {
            BackgroundColor(Color::srgb(0.20, 0.24, 0.30))
        };
    }

    let ams_lit = (log.lake_louise_ams_score.ceil() as usize).min(AMS_BAR_SEGMENTS);
    for (cell, mut bg) in &mut ams_cells {
        *bg = if cell.0 < ams_lit {
            if cell.0 < 3 {
                BackgroundColor(Color::srgb(0.30, 0.80, 0.56))
            } else if cell.0 < 6 {
                BackgroundColor(Color::srgb(0.95, 0.72, 0.24))
            } else {
                BackgroundColor(Color::srgb(0.92, 0.30, 0.32))
            }
        } else {
            BackgroundColor(Color::srgb(0.16, 0.20, 0.26))
        };
    }

    let gear_status = if log.stage.requires_technical_gear() {
        if log.gear_grounded {
            "GEAR GROUNDED [SHELL+POLES+CRAMPONS+ICE-AXE+FIXED-ROPE]"
        } else {
            "BLOCKED: MISSING TECHNICAL ICE GEAR"
        }
    } else if log.stage.has_shelter_hearth() {
        "SHELTER HEARTH ACTIVE [CORE RESTORED | 4,500L SNOWMELT CISTERN]"
    } else {
        "GEAR GROUNDED [INSULATED SHELL + TREKKING POLES + HOT BROTH]"
    };

    for (slot, mut text) in &mut texts {
        match slot {
            AlpineHudText::StageHeader => {
                text.0 = format!(
                    "{}  |  {:.0} m  ({:.0}deg)  |  {}",
                    AlpineHudState::stage_title(log.stage),
                    log.elevation_m,
                    log.stage.slope_deg(),
                    weather_str,
                );
            }
            AlpineHudText::AtmospherePhysio => {
                text.0 = format!(
                    "ISA {:.0} hPa  |  SpO2 {:.1}%  |  Wind-Chill {:+.1}C  |  Core {:.1}C  |  {:.0} kcal",
                    log.pressure_hpa,
                    log.spo2_pct,
                    log.wind_chill_c,
                    log.core_temp_c,
                    log.kcal_burned_stage,
                );
            }
            AlpineHudText::AmsAndGear => {
                text.0 = format!(
                    "Lake Louise AMS {:.2}/12 (Fatigue {:.0}%)  |  {}",
                    log.lake_louise_ams_score,
                    log.fatigue_01 * 100.0,
                    gear_status,
                );
            }
            AlpineHudText::EngineeringCert => {
                text.0 = format!(
                    "SIA 261: {:.0}deg Slate / {:.1} kN/m2 / Wedge OK  |  Tarn: Forel-Ule {} / {:.1}C Hypo / {:.0}m Timberline",
                    refuge.roof_pitch_deg,
                    refuge.design_snow_load_kn_m2,
                    lake.forel_ule_index,
                    lake.hypolimnion_temp_c,
                    lake.shoreline_timberline_m,
                );
            }
            AlpineHudText::ReverenceSummary => {
                text.0 = format!(
                    "Sublimity Awe {:.0}%  |  Spinoza Conatus {:.2}  |  Full Ascent {:.0}m ({:.1} min playable)",
                    log.sublimity_awe_01 * 100.0,
                    log.conatus_01,
                    state.report.total_vertical_gain_m,
                    state.report.playable_session_minutes,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alpine_hud_state_computes_all_five_pilgrimage_stages_and_weather_fronts() {
        let mut st = AlpineHudState::new(true, 4);
        assert!(st.report.completed);
        assert_eq!(st.report.stages.len(), 5);
        assert!((st.report.stages[0].elevation_m - 1_850.0).abs() < 1.0);
        assert!((st.report.stages[4].elevation_m - 3_680.0).abs() < 1.0);

        let calm_wc = st.report.stages[3].wind_chill_c;
        st.weather_idx = 2; // WhiteoutSquall
        st.recompute();
        let squall_wc = st.report.stages[3].wind_chill_c;
        assert!(
            squall_wc < calm_wc - 8.0,
            "Whiteout squall must sharply lower couloir wind-chill ({squall_wc:.1} vs {calm_wc:.1})"
        );
    }

    #[test]
    fn alpine_hud_honors_f2_visibility_and_has_explicit_z_layer() {
        let mut app = App::new();
        app.insert_resource(AlpineHudState::new(true, 4))
            .insert_resource(crate::HudVisibility(Visibility::Inherited))
            .init_resource::<crate::hud::HudLayout>()
            .add_systems(Startup, setup_alpine_hud)
            .add_systems(Update, refresh_alpine_hud);
        app.update();

        let (vis, z) = {
            let world = app.world_mut();
            let mut q = world.query_filtered::<(&Visibility, &GlobalZIndex), With<AlpineHudRoot>>();
            let (v, z) = q.single(world).expect("AlpineHudRoot spawned");
            (*v, z.0)
        };
        assert_eq!(vis, Visibility::Inherited);
        assert_eq!(z, crate::hud::layers::Z_ALPINE_HUD);
        assert!(!app.world().resource::<AlpineHudState>().dirty);

        // Hiding HUD via F2 must hide AlpineHudRoot immediately even when state.dirty is false.
        app.world_mut().resource_mut::<crate::HudVisibility>().0 = Visibility::Hidden;
        app.update();
        let hidden_vis = {
            let world = app.world_mut();
            let mut q = world.query_filtered::<&Visibility, With<AlpineHudRoot>>();
            *q.single(world).expect("AlpineHudRoot")
        };
        assert_eq!(hidden_vis, Visibility::Hidden);

        // Restoring HUD via F2 must restore AlpineHudRoot immediately.
        app.world_mut().resource_mut::<crate::HudVisibility>().0 = Visibility::Inherited;
        app.update();
        let restored_vis = {
            let world = app.world_mut();
            let mut q = world.query_filtered::<&Visibility, With<AlpineHudRoot>>();
            *q.single(world).expect("AlpineHudRoot")
        };
        assert_eq!(restored_vis, Visibility::Inherited);
    }

    #[test]
    fn alpine_hud_lazy_inits_only_when_toggled_visible() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .add_plugins(AlpineHudPlugin);
        app.update();
        let world = app.world_mut();
        assert!(world.query::<&AlpineHudRoot>().iter(world).next().is_none());
        let st = world.resource::<AlpineHudState>();
        assert!(!st.visible);
        assert!(!st.initialized);
        assert!(
            st.report.stages.is_empty(),
            "hidden boot state must skip mountaineering simulation"
        );

        let toggle = |app: &mut App| {
            let mut input = ButtonInput::default();
            input.press(KeyCode::F6);
            app.insert_resource(input);
            app.update();
            let world = app.world_mut();
            world
                .query_filtered::<(Entity, &Visibility), With<AlpineHudRoot>>()
                .single(world)
                .map(|(id, vis)| (id, *vis))
                .expect("one panel")
        };
        let (id, vis) = toggle(&mut app);
        assert_eq!(vis, Visibility::Inherited);
        assert_eq!(toggle(&mut app), (id, Visibility::Hidden));
        assert_eq!(toggle(&mut app), (id, Visibility::Inherited));
        let st = app.world().resource::<AlpineHudState>();
        assert!(st.initialized);
        assert_eq!(st.report.stages.len(), 5);
    }
}
