//! HUD panels, visibility toggle (`F2`), and live status readout.
#![warn(clippy::unwrap_used)]

pub(crate) mod guide;
#[path = "hud/interact.rs"]
pub mod interact;
pub(crate) mod print;

use bevy::{prelude::*, window::PrimaryWindow};

use crate::{
    ActiveKit, Expedition, PANEL_BORDER, PANEL_SHADOW, SimSet, airport, airport_coach,
    airport_link, airport_passenger_hall, assembly_view, bank_service, construction, corrugated,
    ferry, gameplay, ground, home_activity, hotel_reception, houseplants, laundry, library_print,
    manhattan, native_movie, oilseed, postal, pottery, preserves_market, rail,
    regional_exploration, subway, subway_transfer, surface_rail, target, television, transit,
};

/// Authoritative `GlobalZIndex` layering hierarchy across all HUD and overlay modules.
///
/// Non-owned sibling layers kept as fixed invariants in this ordering:
/// - `0`: `hud/interact.rs` clock, daily-life card, and toast banner; `loading.rs` overlay
/// - `4`: `gameplay.rs` inventory bag (`Ledger`)
/// - `22`: `shop_encounter.rs` spoken reply subtitle (`ReplyCaption`)
pub mod layers {
    /// Top viewport vignette shade behind HUD headings (`hud.rs`).
    pub const Z_HUD_TOP_SHADE: i32 = -3;
    /// Bottom viewport vignette shade and status/controls strip (`hud.rs`).
    pub const Z_HUD_BOTTOM_SHADE: i32 = -2;
    /// Primary top-left location/objective HUD header (`hud.rs`).
    pub const Z_HUD_BASE: i32 = 0;
    /// Household document terminal editor (`household_desk.rs`).
    pub const Z_HOUSEHOLD_DESK: i32 = 8;
    /// Worldview compass mini-HUD (`region_map_ui.rs`).
    pub const Z_COMPASS_MINI: i32 = 12;
    /// `[F12]` Town journal & inter-town treaty/embargo console (`gameplay_panel.rs`).
    pub const Z_GAMEPLAY_PANEL: i32 = 14;
    /// `[F7]` Editorial life-sim & resident anatomy HUD (`life_sim_hud.rs`).
    pub const Z_LIFE_SIM_HUD: i32 = 16;
    /// `[F6]` Alpine mountaineering ordeal & limnology HUD (`alpine_hud.rs`).
    pub const Z_ALPINE_HUD: i32 = 18;
    /// `[F1]` Trajectory observatory & VS1 telemetry HUD (`trajectory_hud.rs`).
    pub const Z_TRAJECTORY_HUD: i32 = 20;
    /// Diegetic in-world speaker prompt tag (`shop_menu_ui.rs`).
    pub const Z_SHOP_PROMPT: i32 = 24;
    /// Active shop conversation & hands-on interaction card (`shop_menu_ui.rs`).
    pub const Z_SHOP_MENU: i32 = 26;
    /// `[M]` Full-screen modal regional atlas (`region_map_ui.rs`) — strictly above HUDs & shop cards.
    pub const Z_REGION_MAP: i32 = 40;
    /// `[F4]` 2.39:1 CinemaScope theatrical letterbox mattes (`cinema_scope.rs`).
    pub const Z_CINEMA_SCOPE: i32 = 90;
}

/// Minimum WCAG / Apple HIG / Material interactive hit target size in logical pixels.
pub const MIN_TOUCH_TARGET_PX: f32 = 44.0;
/// Subtle UI panel fade/slide duration (seconds, strictly `<= 0.22 s`).
pub const PANEL_TRANSITION_SECS: f32 = 0.20;
/// Maximum line length for wrapped bottom controls bar lines.
pub const MAX_CONTROLS_LINE_CHARS: usize = 80;
/// High-contrast keyboard focus ring color on dark HUD surfaces (`> 10:1` vs `PANEL`).
pub const FOCUS_RING_COLOR: Color = Color::srgb(0.99, 0.86, 0.44);
/// High-contrast keyboard focus ring color on light cartographic cards (`> 9:1` vs white).
pub const FOCUS_RING_LIGHT_SURFACE_COLOR: Color = Color::srgb(0.05, 0.24, 0.62);

/// Sleek translucent dark-glass editorial LINDEN chrome tokens (`< 12–15%` viewport footprint,
/// crisp `1 px` hairline borders, preserving `> 8:1` WCAG AAA contrast against `INK`/`IVORY`/`SUN`).
pub(crate) const EDITORIAL_GLASS_BG: Color = Color::srgba(0.042, 0.052, 0.064, 0.66);
pub(crate) const EDITORIAL_GLASS_ELEVATED: Color = Color::srgba(0.064, 0.078, 0.094, 0.56);
pub(crate) const EDITORIAL_HAIRLINE: Color = Color::srgba(0.92, 0.90, 0.84, 0.18);
pub(crate) const EDITORIAL_HAIRLINE_SUBTLE: Color = Color::srgba(0.92, 0.90, 0.84, 0.11);
pub(crate) const EDITORIAL_SHADOW: Color = Color::srgba(0.0, 0.008, 0.014, 0.30);

/// Active architectural presentation mode reflected in the compact `Plan | 3D | ArchViz` HUD pill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorialViewMode {
    Plan,
    Iso3d,
    ArchViz,
}

impl EditorialViewMode {
    pub const ALL: [Self; 3] = [Self::Plan, Self::Iso3d, Self::ArchViz];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Plan => "Plan",
            Self::Iso3d => "3D",
            Self::ArchViz => "ArchViz",
        }
    }
}

/// Optional editorial HUD hook allowing camera/solar modules (e.g., `camera_lens.rs` top-down
/// `Plan` camera & `compute_direct_sunlight_hours_day`) to drive the compact `Plan | 3D | ArchViz`
/// pill and interior sunlight-hours / unit-area readout cleanly across disjoint modules.
#[derive(Resource, Default, Clone, Debug, PartialEq)]
pub struct EditorialViewHudHook {
    /// Highlights the `Plan` segment of the compact `Plan | 3D | ArchViz` indicator when active.
    pub plan_mode_active: bool,
    /// Optional physical direct-sunlight hours/day computed by `camera_lens`.
    pub direct_sun_hours: Option<f32>,
    /// Optional formatted solar exposure window (e.g., `"7.3 h · morning & afternoon"`).
    pub direct_sun_label: Option<String>,
    /// Optional explicit inspected room/unit floor area in `m²`.
    pub unit_area_m2: Option<f32>,
}

/// Resolved live architectural room/unit area & sunlight-hours readout when inspecting interiors.
#[derive(Clone, Debug, PartialEq)]
pub struct InteriorUnitReadout {
    pub area_m2: f32,
    pub floor_label: String,
    pub sunlight_hours: f32,
    pub sunlight_label: String,
}

/// Resolve the active [`EditorialViewMode`] from [`Expedition`] camera mode and optional hook.
pub fn resolve_editorial_view_mode(
    expedition: &Expedition,
    hook: Option<&EditorialViewHudHook>,
) -> EditorialViewMode {
    if hook.is_some_and(|h| h.plan_mode_active) {
        EditorialViewMode::Plan
    } else if expedition.is_archviz() {
        EditorialViewMode::ArchViz
    } else {
        EditorialViewMode::Iso3d
    }
}

/// Compute honest live interior unit/room floor area (`m²`) and physical solar-exposure hours/day
/// for the active inspected interior (returning `None` outdoors unless explicitly provided via
/// [`EditorialViewHudHook`]).
pub fn resolve_interior_unit_readout(
    world: &sandbox_world::Sandbox,
    hook: Option<&EditorialViewHudHook>,
) -> Option<InteriorUnitReadout> {
    let explicit_sun = hook.and_then(|h| h.direct_sun_hours);
    let explicit_area = hook.and_then(|h| h.unit_area_m2);
    let indoors = world.is_indoors()
        || world.active_building_plan().is_some()
        || world.active_non_grid_building().is_some();
    if !indoors && explicit_sun.is_none() && explicit_area.is_none() {
        return None;
    }

    let level = world.player_level();
    let floor_label = if level < 0 {
        "Cellar".to_owned()
    } else {
        format!("Floor {}", level + 1)
    };

    // Derive real floor area in m² directly from the active interior grid or non-grid OBB.
    let measured_area = if let Some(area) = explicit_area.filter(|a| a.is_finite() && *a > 0.0) {
        area
    } else if let Some(storeys) = world.active_interior()
        && let Some(floor) = storeys.floor(level)
    {
        let room_cells = floor
            .cells
            .iter()
            .filter(|c| {
                matches!(
                    c.kind,
                    worldgen::storeys::FloorCellKind::Room(_)
                        | worldgen::storeys::FloorCellKind::Door
                )
            })
            .count();
        (room_cells.max(12)) as f32
    } else if let Some(ng) = world.active_non_grid_building() {
        let w = (ng.obb.half_extents[0] * 2.0 - 0.36).max(3.0) as f32;
        let d = (ng.obb.half_extents[1] * 2.0 - 0.36).max(3.0) as f32;
        (w * d).clamp(12.0, 2400.0)
    } else {
        36.0
    };

    // Physical seasonal day-length baseline (~46° N mid-latitude) scaled by storey elevation &
    // sky exposure when no explicit horizon-occluded `camera_lens` report is attached yet.
    let sun_hours = if let Some(h) = explicit_sun.filter(|h| h.is_finite() && *h >= 0.0) {
        h.clamp(0.0, 18.0)
    } else if level < 0 {
        0.0
    } else {
        let day = f32::from(world.world_clock().day_of_year % 365);
        let season_rad = std::f32::consts::TAU * (day - 80.0) / 365.0;
        let astro_daylight_h = 12.1 + 3.4 * season_rad.sin();
        let storey_gain = (0.42 + (level.max(0) as f32) * 0.06).min(0.66);
        let weather_atten = match world.weather().kind {
            sandbox_world::WeatherKind::Clear => 1.0,
            sandbox_world::WeatherKind::ColdSnap => 0.88,
            sandbox_world::WeatherKind::Overcast | sandbox_world::WeatherKind::Fog => 0.62,
            sandbox_world::WeatherKind::Rain => 0.45,
            sandbox_world::WeatherKind::Storm => 0.28,
        };
        (astro_daylight_h * storey_gain * weather_atten).clamp(0.0, 14.0)
    };

    let sunlight_label = hook
        .and_then(|h| h.direct_sun_label.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            if sun_hours <= 0.05 {
                "0.0 h · below grade".to_owned()
            } else {
                format!("{sun_hours:.1} h · direct sun")
            }
        });

    Some(InteriorUnitReadout {
        area_m2: measured_area,
        floor_label,
        sunlight_hours: sun_hours,
        sunlight_label,
    })
}

/// Wrapped regional-atlas controls bar (`<= 80` chars per line, preserving every keybind label).
pub const ATLAS_CONTROLS_BAR: &str = "WASD  Move     E  Use     I  Bag     K  Talk     J  Rest\n\
M  Map     F12  Journal     V  View     P  Possess     F5 / F9  Save & load";
/// Wrapped compact controls bar (`<= 80` chars per line, preserving every keybind label).
pub const SIMPLE_CONTROLS_BAR: &str = "WASD  Move     E  Use     I  Bag     M  Overview\n\
Wheel  Zoom     F5 / F9  Save & load";
/// Bottom controls bar while driving a player-operated vehicle (`Car`/`Rv`/`Bicycle`).
pub const DRIVING_CONTROLS_BAR: &str =
    "WASD Drive · E Exit   |   V View   |   M Map   |   F5 / F9 Save & load";
/// Bottom controls bar aboard scheduled transit (`Bus`/`Coach`/`Shuttle`/`SurfaceRail`/`Ferry`).
pub const TRANSIT_CONTROLS_BAR: &str =
    "E Exit at stop   |   V View   |   Wheel Zoom   |   F5 / F9 Save & load";
/// Bottom controls bar inside a hospital or subway service lift.
pub const LIFT_CONTROLS_BAR: &str = "1-9 Select floor   |   E Exit lift   |   F5 / F9 Save & load";
/// Bottom controls bar while riding a hotel transfer escalator.
pub const ESCALATOR_CONTROLS_BAR: &str =
    "Riding escalator   |   Wheel Zoom   |   F5 / F9 Save & load";

/// Global accessibility preferences shared across HUD, panels, and camera feel (`Alt+F2` toggles
/// `reduce_motion`).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct AccessibilitySettings {
    /// When true, camera shake is disabled and UI panel transitions snap instantaneously.
    pub reduce_motion: bool,
    /// Scalar multiplier in `[0.0, 1.0]` applied to camera shake/recoil (`0.0` when `reduce_motion` is true).
    pub screen_shake_scale: f32,
    /// Optional explicit UI scale override (`Some(scale)` clamped to `0.625..=2.25`).
    pub ui_scale_override: Option<f32>,
}

impl Default for AccessibilitySettings {
    fn default() -> Self {
        Self {
            reduce_motion: false,
            screen_shake_scale: 1.0,
            ui_scale_override: None,
        }
    }
}

impl AccessibilitySettings {
    /// Effective camera shake multiplier: strictly `0.0` when `reduce_motion` is enabled.
    pub fn effective_shake_scale(&self) -> f32 {
        if self.reduce_motion || !self.screen_shake_scale.is_finite() {
            0.0
        } else {
            self.screen_shake_scale.clamp(0.0, 1.0)
        }
    }

    /// Toggle `reduce_motion` and return its new state.
    pub fn toggle_reduce_motion(&mut self) -> bool {
        self.reduce_motion = !self.reduce_motion;
        self.reduce_motion
    }

    /// Validated UI scale override clamped to the safe legibility range `[0.625, 2.25]`.
    pub fn clamped_ui_scale_override(&self) -> Option<f32> {
        self.ui_scale_override
            .filter(|s| s.is_finite() && *s > 0.0)
            .map(|s| s.clamp(0.625, 2.25))
    }
}

/// Build a zero-layout-shift keyboard focus ring [`Outline`] with custom contrast color.
pub fn focus_ring_with_color(focused: bool, color: Color) -> Outline {
    if focused {
        Outline::new(px(2), px(2), color)
    } else {
        Outline::new(px(0), px(0), Color::NONE)
    }
}

/// Build a visible keyboard focus ring [`Outline`] for dark HUD surfaces.
pub fn focus_ring(focused: bool) -> Outline {
    focus_ring_with_color(focused, FOCUS_RING_COLOR)
}

/// Advance normalized `[0.0, 1.0]` UI panel transition progress over [`PANEL_TRANSITION_SECS`]
/// (`<= 0.22 s`). Snaps instantaneously when `reduce_motion` is enabled or `dt_secs <= 0.0`.
pub fn panel_transition_alpha(
    current: f32,
    visible: bool,
    dt_secs: f32,
    reduce_motion: bool,
) -> f32 {
    let target = if visible { 1.0 } else { 0.0 };
    if reduce_motion || !dt_secs.is_finite() || dt_secs <= 0.0 {
        return target;
    }
    let cur = if current.is_finite() {
        current.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let step = (dt_secs / PANEL_TRANSITION_SECS).clamp(0.0, 1.0);
    if visible {
        (cur + step).min(1.0)
    } else {
        (cur - step).max(0.0)
    }
}

/// Cubic ease-out on open (`1 - (1 - t)^3`) and cubic ease-in on close (`t^3`).
pub fn panel_eased_factor(progress: f32, opening: bool) -> f32 {
    let t = progress.clamp(0.0, 1.0);
    if opening {
        1.0 - (1.0 - t).powi(3)
    } else {
        t * t * t
    }
}

/// Per-panel fade/slide transition state honoring [`AccessibilitySettings::reduce_motion`].
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct PanelTransition {
    pub progress: f32,
}

impl PanelTransition {
    pub const fn new(visible: bool) -> Self {
        Self {
            progress: if visible { 1.0 } else { 0.0 },
        }
    }

    /// Advance linear transition progress and return the cubic eased visibility factor `[0.0, 1.0]`.
    pub fn advance(&mut self, visible: bool, dt_secs: f32, reduce_motion: bool) -> f32 {
        self.progress = panel_transition_alpha(self.progress, visible, dt_secs, reduce_motion);
        panel_eased_factor(self.progress, visible)
    }
}

/// Wrap a multi-item controls bar (`"     "` separated keybind tokens) so every line stays
/// `<= max_chars` characters while preserving exact keybind labels verbatim.
pub fn wrap_controls_bar(controls: &str, max_chars: usize) -> String {
    let limit = max_chars.max(1);
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    for token in controls
        .split("     ")
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        let token_len = token.chars().count();
        if current.is_empty() {
            current.push_str(token);
        } else if current.chars().count() + 5 + token_len <= limit {
            current.push_str("     ");
            current.push_str(token);
        } else {
            lines.push(std::mem::take(&mut current));
            current.push_str(token);
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines.join("\n")
}

/// Authoritative multi-aspect HiDPI layout shared across all HUD panels and overlays.
///
/// Evaluated once per viewport/DPI change via [`sandbox_world::evaluate_multi_aspect_hidpi_layout`]
/// and kept synchronized with [`UiScale`] so every HUD and overlay agrees on the centered
/// `<= 16:9` safe column, edge margins, and active UI scaling without conflicting `UiScale` writes.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct HudLayout {
    /// Authoritative `v53` HiDPI layout evaluated in unscaled logical pixels.
    pub spec: sandbox_world::HiDpiPanelLayout,
    /// Active `UiScale` multiplier currently governing Bevy UI coordinates.
    pub ui_scale: f32,
    /// Centered `<= 16:9` safe column `[x, y, w, h]` in effective UI px (`logical / ui_scale`).
    pub safe_column_ui: [f32; 4],
    /// Effective viewport dimensions `[w, h]` in UI px (`logical / ui_scale`).
    pub viewport_ui: [f32; 2],
    /// Base edge margin in effective UI px.
    pub edge_margin_ui: f32,
    managed_ui_scale: f32,
    user_override: bool,
}

impl Default for HudLayout {
    fn default() -> Self {
        Self::from_window(1_440, 900, 1.0, 1.0)
    }
}

impl HudLayout {
    pub fn from_window(physical_w: u32, physical_h: u32, scale_factor: f32, ui_scale: f32) -> Self {
        let spec =
            sandbox_world::evaluate_multi_aspect_hidpi_layout(physical_w, physical_h, scale_factor);
        Self::from_spec(spec, ui_scale)
    }

    pub fn from_spec(spec: sandbox_world::HiDpiPanelLayout, ui_scale: f32) -> Self {
        let effective_scale = if ui_scale.is_finite() && ui_scale > 0.0 {
            ui_scale
        } else {
            1.0
        };
        let inv = 1.0 / effective_scale;
        let safe_column_ui = [
            spec.safe_column[0] * inv,
            spec.safe_column[1] * inv,
            spec.safe_column[2] * inv,
            spec.safe_column[3] * inv,
        ];
        let viewport_ui = [spec.logical_px[0] * inv, spec.logical_px[1] * inv];
        let edge_margin_ui = (24.0 * spec.hud_scale * inv).clamp(16.0, 32.0);
        Self {
            spec,
            ui_scale: effective_scale,
            safe_column_ui,
            viewport_ui,
            edge_margin_ui,
            managed_ui_scale: 1.0,
            user_override: false,
        }
    }
}

#[derive(Component)]
pub struct HudPanel;

#[derive(Component)]
pub(crate) struct HudHeaderRoot;

#[derive(Component)]
pub(crate) struct HudFooterRoot;

#[derive(Component)]
pub(crate) struct HudRightAnchorRoot;

#[derive(Component)]
pub(crate) struct EditorialModeSegment(EditorialViewMode);

#[derive(Component)]
pub(crate) struct EditorialModeLabel(EditorialViewMode);

#[derive(Component)]
pub(crate) struct EditorialInteriorReadoutRoot;

#[derive(Component)]
pub(crate) enum EditorialInteriorField {
    AreaFloor,
    SunlightText,
    SunlightBarFill,
}

#[derive(Resource)]
pub struct HudVisibility(pub Visibility);

impl Default for HudVisibility {
    fn default() -> Self {
        Self(Visibility::Inherited)
    }
}

#[derive(Resource, Default, Clone, Debug)]
pub struct TourHudOverride {
    pub active: bool,
    pub objective: Option<String>,
    pub details: Option<String>,
}

#[derive(Component)]
pub enum HudField {
    Objective,
    Details,
    Status,
    Controls(&'static str),
}

#[derive(Default)]
pub struct HudPlugin {
    pub hidden: bool,
}

/// Allocate an optional panel on first open. Keep its root so repeated
/// toggles preserve transitions, focus and the existing text nodes.
pub(crate) fn needs_panel<S: Resource, R: Component>(
    open: fn(&S) -> bool,
) -> impl Fn(Res<S>, Query<(), With<R>>) -> bool + Clone {
    move |state, roots| open(&state) && roots.is_empty()
}

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<print::Print>()
            .init_resource::<AccessibilitySettings>()
            .allow_ambiguous_component::<PanelTransition>()
            .allow_ambiguous_component::<UiTransform>()
            .allow_ambiguous_component::<Outline>()
            .init_resource::<HudLayout>()
            .insert_resource(HudVisibility(if self.hidden {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            }))
            .init_resource::<TourHudOverride>()
            .init_resource::<EditorialViewHudHook>()
            .add_systems(Startup, setup_hud.run_if(resource_exists::<Expedition>))
            .add_systems(
                Update,
                sync_hud_layout.in_set(SimSet::Hud).before(toggle_hud),
            )
            .add_systems(
                Update,
                (toggle_hud, update_hud)
                    .chain()
                    .in_set(SimSet::Hud)
                    .run_if(native_movie::fixed::gameplay_step),
            )
            .add_systems(
                Update,
                (
                    guide::update,
                    crate::shop_encounter::sync_caption,
                    sync_editorial_hud,
                )
                    .chain()
                    .in_set(SimSet::Hud)
                    .after(crate::region_map_ui::RegionMapHudSet)
                    .after(update_hud)
                    .run_if(resource_exists::<Expedition>)
                    .run_if(native_movie::fixed::gameplay_step),
            );
        app.add_systems(
            PostUpdate,
            fit_hud
                .after(bevy::camera::CameraUpdateSystems)
                .before(bevy::ui::UiSystems::Prepare),
        );
        app.add_systems(Startup, crate::shop_encounter::caption);
        interact::install(app);
        crate::shop_menu::install(app);
    }
}

pub fn label(value: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(value),
        TextFont::from_font_size(size),
        TextColor(color),
    )
}

pub fn card_border(accent: Color) -> BorderColor {
    BorderColor {
        left: accent,
        top: Color::srgba(0.84, 0.92, 0.98, 0.28),
        right: PANEL_BORDER,
        bottom: PANEL_BORDER,
    }
}

pub fn card_shadow() -> BoxShadow {
    BoxShadow::new(PANEL_SHADOW, px(0), px(10), px(0), px(22))
}

pub(crate) fn editorial_card_shadow() -> BoxShadow {
    BoxShadow::new(EDITORIAL_SHADOW, px(0), px(4), px(0), px(12))
}

/// Soft translucent obsidian edge vignette derived from `print::shade` (`<= 42%` peak alpha)
/// so architectural views stay bright and open while edge typography stays crisp.
fn editorial_edge_fade(top: bool) -> BackgroundGradient {
    let mut grad = print::shade(top);
    for g in &mut grad.0 {
        if let Gradient::Linear(lg) = g {
            for stop in &mut lg.stops {
                stop.color = Color::srgba(0.028, 0.036, 0.046, stop.color.alpha() * 0.46);
            }
        }
    }
    grad
}

/// Sleek translucent LINDEN dark-glass gradient panel derived from `print::panel` (`66%` alpha)
/// replacing heavy `97%`-opaque cards so architectural surfaces breathe behind HUD chrome.
pub(crate) fn editorial_glass_panel() -> BackgroundGradient {
    let mut grad = print::panel();
    for g in &mut grad.0 {
        if let Gradient::Linear(lg) = g {
            for (idx, stop) in lg.stops.iter_mut().enumerate() {
                stop.color = if idx == 0 {
                    EDITORIAL_GLASS_BG
                } else {
                    Color::srgba(0.032, 0.040, 0.052, 0.70)
                };
            }
        }
    }
    grad
}

pub(crate) fn setup_hud(
    mut commands: Commands,
    expedition: Res<Expedition>,
    visibility: Res<HudVisibility>,
    tour_hud: Option<Res<TourHudOverride>>,
    editorial_hook: Option<Res<EditorialViewHudHook>>,
    ink: Res<print::Print>,
    // The bag is a HudPanel too and already exists after asynchronous loading.
    existing: Query<(), With<gameplay::LocationHeading>>,
) {
    if !existing.is_empty() {
        return;
    }
    let is_tour = tour_hud.as_ref().is_some_and(|t| t.active);
    let active_mode = resolve_editorial_view_mode(&expedition, editorial_hook.as_deref());
    // Whisper-light top edge fade (`64 px`) keeps architectural sky & facades unobstructed.
    commands.spawn((
        HudPanel,
        visibility.0,
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            right: px(0),
            top: px(0),
            height: px(64),
            ..default()
        },
        editorial_edge_fade(true),
        GlobalZIndex(layers::Z_HUD_TOP_SHADE),
    ));
    commands
        .spawn((
            HudPanel,
            HudHeaderRoot,
            visibility.0,
            GlobalZIndex(layers::Z_HUD_BASE),
            Node {
                position_type: PositionType::Absolute,
                left: px(18),
                top: px(11),
                max_width: percent(40),
                column_gap: px(9),
                align_items: AlignItems::FlexStart,
                ..default()
            },
        ))
        .with_children(|bar| {
            bar.spawn(ink.mark(print::Mark::Place, 28., print::SUN));
            bar.spawn(Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(1),
                ..default()
            })
            .with_children(|panel| {
                panel.spawn((
                    ink.title(
                        if is_tour {
                            "Regional road survey"
                        } else {
                            "Living world"
                        },
                        16.,
                        print::IVORY,
                    ),
                    print::shadow(),
                    gameplay::LocationHeading,
                ));
                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: px(7),
                        flex_wrap: FlexWrap::Wrap,
                        ..default()
                    })
                    .with_children(|meta| {
                        meta.spawn((
                            ink.label("", 11.5, print::SUN),
                            print::shadow(),
                            gameplay::RoomHeading,
                        ));
                        meta.spawn((
                            ink.label("", 11.5, print::HAZE),
                            print::shadow(),
                            HudField::Objective,
                        ));
                    });
                panel.spawn((
                    ink.label("", 10.2, print::HAZE),
                    print::shadow(),
                    HudField::Details,
                ));
            });
        });

    // Compact LINDEN-style `Plan | 3D | ArchViz` segmented mode indicator pill (top-right, below
    // clock strip, strictly clear of top-center compass & telemetry badges).
    if !is_tour {
        commands
            .spawn((
                HudPanel,
                HudRightAnchorRoot,
                visibility.0,
                GlobalZIndex(layers::Z_HUD_BASE),
                Node {
                    position_type: PositionType::Absolute,
                    right: px(18),
                    top: px(54),
                    padding: UiRect::all(px(2)),
                    border: UiRect::all(px(1)),
                    border_radius: BorderRadius::all(px(999)),
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: px(2),
                    ..default()
                },
                BackgroundColor(EDITORIAL_GLASS_BG),
                BorderColor::all(EDITORIAL_HAIRLINE),
                editorial_card_shadow(),
            ))
            .with_children(|pill| {
                for mode in EditorialViewMode::ALL {
                    let selected = mode == active_mode;
                    pill.spawn((
                        Node {
                            padding: UiRect {
                                left: px(9),
                                right: px(9),
                                top: px(2),
                                bottom: px(2),
                            },
                            border_radius: BorderRadius::all(px(999)),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            ..default()
                        },
                        BackgroundColor(if selected { print::SUN } else { Color::NONE }),
                        EditorialModeSegment(mode),
                    ))
                    .with_children(|seg| {
                        seg.spawn((
                            ink.label(
                                mode.label(),
                                10.0,
                                if selected { print::DARK } else { print::HAZE },
                            ),
                            EditorialModeLabel(mode),
                        ));
                    });
                }
            });

        // Sleek bottom-right LINDEN architectural interior sunlight-hours & unit-area glass card
        // (hidden outdoors so exterior views stay clean; visible when inspecting interiors).
        let init_interior =
            resolve_interior_unit_readout(&expedition.world, editorial_hook.as_deref());
        commands
            .spawn((
                HudPanel,
                HudRightAnchorRoot,
                EditorialInteriorReadoutRoot,
                visibility.0,
                GlobalZIndex(layers::Z_HUD_BASE),
                Node {
                    display: if init_interior.is_some() {
                        Display::Flex
                    } else {
                        Display::None
                    },
                    position_type: PositionType::Absolute,
                    right: px(18),
                    bottom: px(54),
                    width: px(214),
                    padding: UiRect::axes(px(10), px(7)),
                    border: UiRect::all(px(1)),
                    border_radius: BorderRadius::all(px(6)),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(3),
                    ..default()
                },
                BackgroundColor(EDITORIAL_GLASS_BG),
                BorderColor::all(EDITORIAL_HAIRLINE),
                editorial_card_shadow(),
            ))
            .with_children(|card| {
                card.spawn((
                    ink.label(
                        &init_interior.as_ref().map_or_else(
                            || "AREA  -- m²".to_owned(),
                            |r| format!("{:.1} m²  ·  {}", r.area_m2, r.floor_label),
                        ),
                        10.5,
                        print::IVORY,
                    ),
                    EditorialInteriorField::AreaFloor,
                ));
                card.spawn((
                    ink.label(
                        &init_interior
                            .as_ref()
                            .map_or_else(String::new, |r| r.sunlight_label.clone()),
                        9.8,
                        print::SUN,
                    ),
                    EditorialInteriorField::SunlightText,
                ));
                card.spawn((
                    Node {
                        width: percent(100),
                        height: px(3),
                        border_radius: BorderRadius::all(px(999)),
                        overflow: Overflow::clip(),
                        ..default()
                    },
                    BackgroundColor(EDITORIAL_HAIRLINE_SUBTLE),
                ))
                .with_children(|track| {
                    let pct = init_interior
                        .as_ref()
                        .map_or(0.0, |r| (r.sunlight_hours / 12.0 * 100.0).clamp(0.0, 100.0));
                    track.spawn((
                        Node {
                            width: percent(pct),
                            height: percent(100),
                            border_radius: BorderRadius::all(px(999)),
                            ..default()
                        },
                        BackgroundColor(print::SUN),
                        EditorialInteriorField::SunlightBarFill,
                    ));
                });
            });
    }

    let studio_walk = expedition.studio_camera_offset.is_some();
    commands
        .spawn((
            HudPanel,
            HudFooterRoot,
            visibility.0,
            GlobalZIndex(layers::Z_HUD_BOTTOM_SHADE),
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                right: px(0),
                bottom: px(0),
                min_height: px(52),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::FlexEnd,
                align_items: if studio_walk {
                    AlignItems::FlexEnd
                } else {
                    AlignItems::Center
                },
                padding: UiRect {
                    left: px(20),
                    right: px(20),
                    bottom: px(9),
                    top: px(12),
                },
                row_gap: px(4),
                ..default()
            },
            editorial_edge_fade(false),
        ))
        .with_children(|panel| {
            panel.spawn((
                ink.label("", 12.5, print::IVORY),
                print::shadow(),
                TextLayout::justify(Justify::Center),
                HudField::Status,
            ));
            if !is_tour && !studio_walk {
                let controls = if expedition.world.atlas().is_some() {
                    ATLAS_CONTROLS_BAR
                } else {
                    SIMPLE_CONTROLS_BAR
                };
                panel.spawn((
                    ink.label(controls, 11.0, print::HAZE),
                    print::shadow(),
                    TextLayout::justify(Justify::Center),
                    HudField::Controls(controls),
                ));
                guide::legend(panel, &ink, guide::Legend::Walk);
            }
        });
}

/// Derive a cohesive global `UiScale` directly from the authoritative `v53` HiDPI layout spec.
///
/// - Quantizes to `1/8` steps so small window resizes do not churn font atlas glyphs.
/// - Preserves `1.0` across standard desktop logical viewports (`720p`..`1080p`, including
///   `1440x900@1x` and `3840x2160@2x`) so `12px` HUD copy stays legible without double-scaling.
/// - Scales down smoothly below `1200x675` logical px so compact capture windows never clip.
/// - Scales up smoothly with `spec.hud_scale` (bounded by safe-column width for `4:3`) above
///   `1080` logical px height (e.g. `1440p@1x`, `21:9`/`32:9@1x`, `4K@1x`).
pub fn hidpi_ui_scale(spec: &sandbox_world::HiDpiPanelLayout) -> f32 {
    let safe_w = spec.safe_column[2];
    let safe_h = spec.safe_column[3];
    if !safe_w.is_finite() || !safe_h.is_finite() || safe_w <= 0.0 || safe_h <= 0.0 {
        return 1.0;
    }
    let raw = if safe_w < 1_200.0 || safe_h < 675.0 {
        (safe_w / 1_280.0).min(safe_h / 720.0).clamp(0.625, 1.0)
    } else if spec.hud_scale > 1.0 {
        spec.hud_scale.min(safe_w / 1_280.0).clamp(1.0, 1.6)
    } else {
        1.0
    };
    ((raw * 8.0).round() / 8.0).clamp(0.625, 1.625)
}

#[allow(clippy::type_complexity)]
fn resolve_viewport_metrics(
    windows: &Query<&Window, With<PrimaryWindow>>,
    cameras: &Query<&Camera, (With<IsDefaultUiCamera>, With<Camera3d>)>,
) -> Option<(u32, u32, f32)> {
    if let Ok(win) = windows.single()
        && win.physical_width() > 0
        && win.physical_height() > 0
    {
        return Some((
            win.physical_width(),
            win.physical_height(),
            win.scale_factor(),
        ));
    }
    cameras
        .single()
        .ok()
        .and_then(Camera::logical_target_size)
        .filter(|s| s.is_finite() && s.min_element() > 0.0)
        .map(|s| {
            (
                s.x.round().max(1.0) as u32,
                s.y.round().max(1.0) as u32,
                1.0,
            )
        })
}

#[allow(clippy::type_complexity)]
fn apply_hud_layout(
    viewport: Option<(u32, u32, f32)>,
    map_open: bool,
    accessibility: Option<&AccessibilitySettings>,
    hud_layout: &mut HudLayout,
    scale: Option<&mut UiScale>,
    headers: &mut Query<
        &mut Node,
        (
            With<HudHeaderRoot>,
            Without<HudFooterRoot>,
            Without<HudRightAnchorRoot>,
        ),
    >,
    footers: &mut Query<
        &mut Node,
        (
            With<HudFooterRoot>,
            Without<HudHeaderRoot>,
            Without<HudRightAnchorRoot>,
        ),
    >,
    right_anchors: &mut Query<
        &mut Node,
        (
            With<HudRightAnchorRoot>,
            Without<HudHeaderRoot>,
            Without<HudFooterRoot>,
        ),
    >,
) {
    let (pw, ph, dpi) = viewport.unwrap_or((
        hud_layout.spec.physical_px[0],
        hud_layout.spec.physical_px[1],
        hud_layout.spec.scale_factor,
    ));
    let spec = sandbox_world::evaluate_multi_aspect_hidpi_layout(pw, ph, dpi);
    let a11y_override = accessibility.and_then(AccessibilitySettings::clamped_ui_scale_override);
    // AccessibilitySettings::ui_scale_override takes precedence over automatic HiDPI scaling
    // (while still keeping [M] map raster tiles at 1.0 for exact pointer-to-world mapping).
    // External direct UiScale edits remain respected when no accessibility override is set.
    let (active_ui_scale, next_managed, next_override) = if let Some(scale) = scale {
        if let Some(ov) = a11y_override {
            let target = if map_open { 1.0 } else { ov };
            if (scale.0 - target).abs() > 1e-4 {
                scale.0 = target;
            }
            (target, target, false)
        } else if hud_layout.user_override || (scale.0 - hud_layout.managed_ui_scale).abs() > 1e-4 {
            (scale.0, hud_layout.managed_ui_scale, true)
        } else {
            let target = if map_open { 1.0 } else { hidpi_ui_scale(&spec) };
            if (scale.0 - target).abs() > 1e-4 {
                scale.0 = target;
            }
            (target, target, false)
        }
    } else {
        let fallback = if map_open {
            1.0
        } else {
            a11y_override.unwrap_or(1.0)
        };
        (
            fallback,
            hud_layout.managed_ui_scale,
            hud_layout.user_override,
        )
    };

    let mut next = HudLayout::from_spec(spec, active_ui_scale);
    next.managed_ui_scale = next_managed;
    next.user_override = next_override;
    if *hud_layout != next {
        *hud_layout = next;
    }

    let safe_x = hud_layout.safe_column_ui[0];
    let safe_right = (hud_layout.viewport_ui[0]
        - (hud_layout.safe_column_ui[0] + hud_layout.safe_column_ui[2]))
        .max(0.0);
    let desired_left = px(safe_x + 18.0);
    for mut node in headers.iter_mut() {
        if node.left != desired_left {
            node.left = desired_left;
        }
    }
    let desired_pad = px(safe_x + 20.0);
    for mut node in footers.iter_mut() {
        if node.padding.left != desired_pad {
            node.padding.left = desired_pad;
        }
        if node.padding.right != desired_pad {
            node.padding.right = desired_pad;
        }
    }
    let desired_right = px(safe_right + 18.0);
    for mut node in right_anchors.iter_mut() {
        if node.right != desired_right {
            node.right = desired_right;
        }
    }
}

#[allow(clippy::type_complexity)]
pub(crate) fn sync_hud_layout(
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<&Camera, (With<IsDefaultUiCamera>, With<Camera3d>)>,
    map: Option<Res<crate::region_map_ui::RegionMapState>>,
    accessibility: Option<Res<AccessibilitySettings>>,
    mut hud_layout: ResMut<HudLayout>,
    mut scale: Option<ResMut<UiScale>>,
    mut headers: Query<
        &mut Node,
        (
            With<HudHeaderRoot>,
            Without<HudFooterRoot>,
            Without<HudRightAnchorRoot>,
        ),
    >,
    mut footers: Query<
        &mut Node,
        (
            With<HudFooterRoot>,
            Without<HudHeaderRoot>,
            Without<HudRightAnchorRoot>,
        ),
    >,
    mut right_anchors: Query<
        &mut Node,
        (
            With<HudRightAnchorRoot>,
            Without<HudHeaderRoot>,
            Without<HudFooterRoot>,
        ),
    >,
) {
    let viewport = resolve_viewport_metrics(&windows, &cameras);
    let map_open = crate::region_map_ui::is_open(map.as_deref());
    apply_hud_layout(
        viewport,
        map_open,
        accessibility.as_deref(),
        &mut hud_layout,
        scale.as_deref_mut(),
        &mut headers,
        &mut footers,
        &mut right_anchors,
    );
}

#[allow(clippy::type_complexity)]
pub(crate) fn fit_hud(
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<&Camera, (With<IsDefaultUiCamera>, With<Camera3d>)>,
    map: Option<Res<crate::region_map_ui::RegionMapState>>,
    accessibility: Option<Res<AccessibilitySettings>>,
    mut hud_layout: ResMut<HudLayout>,
    mut scale: Option<ResMut<UiScale>>,
    mut headers: Query<
        &mut Node,
        (
            With<HudHeaderRoot>,
            Without<HudFooterRoot>,
            Without<HudRightAnchorRoot>,
        ),
    >,
    mut footers: Query<
        &mut Node,
        (
            With<HudFooterRoot>,
            Without<HudHeaderRoot>,
            Without<HudRightAnchorRoot>,
        ),
    >,
    mut right_anchors: Query<
        &mut Node,
        (
            With<HudRightAnchorRoot>,
            Without<HudHeaderRoot>,
            Without<HudFooterRoot>,
        ),
    >,
) {
    let viewport = resolve_viewport_metrics(&windows, &cameras);
    let map_open = crate::region_map_ui::is_open(map.as_deref());
    apply_hud_layout(
        viewport,
        map_open,
        accessibility.as_deref(),
        &mut hud_layout,
        scale.as_deref_mut(),
        &mut headers,
        &mut footers,
        &mut right_anchors,
    );
}

pub fn toggle_hud(
    keys: Res<ButtonInput<KeyCode>>,
    mut setting: ResMut<HudVisibility>,
    mut accessibility: Option<ResMut<AccessibilitySettings>>,
    expedition: Option<Res<Expedition>>,
    mut panels: Query<(&mut Visibility, Has<interact::InteractHudPanel>), With<HudPanel>>,
) {
    let alt_held = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
    if alt_held && keys.just_pressed(KeyCode::F2) {
        if let Some(a11y) = accessibility.as_deref_mut() {
            a11y.toggle_reduce_motion();
        }
    } else if crate::shortcut(&keys) == Some(crate::Shortcut::Hud) {
        setting.0 = if setting.0 == Visibility::Hidden {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    let quiet = expedition
        .as_deref()
        .is_some_and(crate::shop_encounter::quiet_hud);
    let compact = expedition
        .as_deref()
        .is_some_and(|e| crate::shop_encounter::in_shop(e) && !e.visit.details);
    for (mut panel, detailed) in &mut panels {
        panel.set_if_neq(if quiet || (compact && detailed) {
            Visibility::Hidden
        } else {
            setting.0
        });
    }
}

type CachedSchool = ((u64, u32, worldgen::Point), &'static str);

#[derive(Default)]
pub struct StatusDecay {
    last: String,
    age_secs: f32,
}

fn is_transient_status(text: &str) -> bool {
    matches!(
        text,
        "Door opened."
            | "Door closed."
            | "Saved expedition restored."
            | "Expedition saved."
            | "Curtain opened."
            | "Curtain drawn."
    )
}

/// Sanitize the fallback bottom status banner so stale indoor hints, expired transient receipts,
/// and legacy `"Follow the road to the marked outpost."` prompts never bleed into interiors or
/// regional open-world roaming.
pub(crate) fn sanitize_live_status(
    status: &str,
    age_secs: f32,
    indoors: bool,
    regional_roam: bool,
) -> &str {
    let stale_indoor_banner = !indoors && status.starts_with("Explore the building");
    let stale_outpost_prompt =
        (indoors || regional_roam) && status.starts_with("Follow the road to the marked outpost");
    if stale_indoor_banner
        || stale_outpost_prompt
        || (is_transient_status(status) && age_secs > 4.5)
    {
        if indoors {
            "Explore the building, inspect fixtures with I, or talk to nearby residents."
        } else {
            "Right-click to walk a route, scroll to zoom, or press X to cycle time speed."
        }
    } else {
        status
    }
}

/// Authoritative objective subtitle for active driving or transit conveyances, keeping Airport
/// Link shuttles and Prairie Transfer regional coaches distinct from the local Prairie Loop bus.
pub(crate) fn vehicle_objective_title(world: &sandbox_world::Sandbox) -> Option<String> {
    if let Some(driven) = world.driven_vehicle() {
        return Some(format!("Driving {}", driven.kind.label()));
    }
    if world.riding_airport_coach().is_some() {
        return Some("Prairie Transfer regional coach".into());
    }
    if world.riding_airport_link().is_some() {
        return Some("Airport Link shuttle".into());
    }
    if world.active_surface_rail().is_some() {
        return Some("Surface railcar".into());
    }
    if world.active_ferry().is_some() {
        return Some("Harbor ferry".into());
    }
    let kind = world.vehicle_cutaway_target()?;
    Some(
        match kind {
            sandbox_world::VehicleCutawayKind::Bus => "Prairie Loop shuttle",
            sandbox_world::VehicleCutawayKind::SurfaceRail => "Surface railcar",
            sandbox_world::VehicleCutawayKind::Subway => "Subway shuttle",
            sandbox_world::VehicleCutawayKind::Airplane => "Commercial airliner",
            sandbox_world::VehicleCutawayKind::Car => "Passenger sedan",
            sandbox_world::VehicleCutawayKind::Rv => "Camper motorhome",
            sandbox_world::VehicleCutawayKind::Ferry => "Harbor ferry",
        }
        .into(),
    )
}

/// Resolve vehicle, driving, and live transit status hints in strict priority order:
/// lifts -> active player driving -> live transit/terminal hints (`airport_link`, `airport`,
/// `ferry`, `surface_rail`, `rail`, `subway`, `transit`) -> static cutaway fallback -> nearby
/// drivable curb vehicle -> escalators.
pub(crate) fn resolve_vehicle_and_transit_status(world: &sandbox_world::Sandbox) -> Option<String> {
    if let Some(lift) = world
        .hospital_lift_rider()
        .and_then(|hospital| world.hospital_lift_status(hospital))
    {
        return Some(match lift.destination {
            Some(floor) => format!("Service lift travelling to level {floor}."),
            None => format!(
                "Lift at level {}   /   Number keys select a floor   /   E exits",
                lift.floor
            ),
        });
    }
    if let Some(driven) = world.driven_vehicle() {
        return Some(format!(
            "Driving {}   /   WASD steers along roads   /   E parks & exits",
            driven.kind.label()
        ));
    }
    if let Some(hint) = airport_link::hint(world) {
        return Some(hint);
    }
    if let Some(hint) = airport_passenger_hall::hint(world) {
        return Some(hint);
    }
    if let Some(hint) = airport::hint(world) {
        return Some(hint);
    }
    if let Some(hint) = airport_coach::hint(world) {
        return Some(hint);
    }
    if let Some(hint) = ferry::hint(world) {
        return Some(hint);
    }
    if let Some(hint) = surface_rail::hint(world) {
        return Some(hint);
    }
    if let Some(hint) = rail::hint(world) {
        return Some(hint);
    }
    if let Some(hint) = subway_transfer::hint(world) {
        return Some(hint);
    }
    if let Some(hint) = subway::hint(world) {
        return Some(hint);
    }
    if let Some(hint) = transit::hint(world) {
        return Some(hint);
    }
    if let Some(kind) = world.vehicle_cutaway_target() {
        let caption = if world.riding_airport_coach().is_some() {
            "Aboard Prairie Transfer regional coach  /  Cutaway interior view"
        } else if world.riding_airport_link().is_some() {
            "Aboard Airport Link shuttle  /  Cutaway interior view"
        } else {
            match kind {
                sandbox_world::VehicleCutawayKind::Bus => {
                    "Aboard Prairie Loop shuttle  /  Cutaway interior view"
                }
                sandbox_world::VehicleCutawayKind::SurfaceRail => {
                    "Aboard surface railcar  /  Cutaway interior view"
                }
                sandbox_world::VehicleCutawayKind::Subway => {
                    "Aboard Prairie Loop subway  /  Station & cabin cutaway"
                }
                sandbox_world::VehicleCutawayKind::Airplane => {
                    "Aboard commercial airliner  /  Cutaway interior view"
                }
                sandbox_world::VehicleCutawayKind::Car => {
                    "Inside passenger sedan  /  Cabin cutaway view"
                }
                sandbox_world::VehicleCutawayKind::Rv => {
                    "Inside camper motorhome  /  Living & cab cutaway view"
                }
                sandbox_world::VehicleCutawayKind::Ferry => {
                    "Aboard harbor ferry  /  Deck & cabin cutaway view"
                }
            }
        };
        return Some(caption.into());
    }
    if let Some(parked) = world.nearby_drivable_vehicle(2) {
        return Some(format!(
            "{} parked nearby   /   E boards to drive",
            parked.kind.label()
        ));
    }
    if world.riding_hotel_escalator() {
        return Some("Escalator to transfer concourse".into());
    }
    if world.nearby_hotel_escalator().is_some() {
        return Some("E boards escalator to transfer concourse".into());
    }
    None
}

/// Differentiate the bottom `HudField::Controls` bar for active driving (`Car`/`Rv`/`Bicycle`),
/// scheduled transit (`Bus`/`Coach`/`Shuttle`/`SurfaceRail`/`Ferry`), lifts, escalators, trains,
/// flights, and airport terminals.
pub(crate) fn resolve_controls_bar(
    world: &sandbox_world::Sandbox,
    default: &'static str,
) -> &'static str {
    if world.driven_vehicle().is_some() {
        return DRIVING_CONTROLS_BAR;
    }
    if world.hospital_lift_rider().is_some() || world.subway_lift_rider().is_some() {
        return LIFT_CONTROLS_BAR;
    }
    if world.riding_hotel_escalator() {
        return ESCALATOR_CONTROLS_BAR;
    }
    if world.riding_train().is_some() {
        return "E alight at the platform   Wheel zoom   F5 save   F2 HUD   F9 load";
    }
    if world.flying() {
        return "E disembark on arrival   F5 save   F2 HUD   F9 load";
    }
    if world.riding_bus().is_some()
        || world.riding_airport_link().is_some()
        || world.riding_airport_coach().is_some()
        || world.active_surface_rail().is_some()
        || world.active_ferry().is_some()
        || matches!(
            world.vehicle_cutaway_target(),
            Some(
                sandbox_world::VehicleCutawayKind::Bus
                    | sandbox_world::VehicleCutawayKind::SurfaceRail
                    | sandbox_world::VehicleCutawayKind::Ferry
            )
        )
    {
        return TRANSIT_CONTROLS_BAR;
    }
    if matches!(
        world.vehicle_cutaway_target(),
        Some(sandbox_world::VehicleCutawayKind::Car | sandbox_world::VehicleCutawayKind::Rv)
    ) {
        return DRIVING_CONTROLS_BAR;
    }
    if airport::active(world).is_some() {
        return "WASD move   E interact   Right click route   Wheel zoom   F5 save   F9 load";
    }
    default
}

pub fn update_hud(
    expedition: Res<Expedition>,
    time: Res<Time>,
    kit: Res<ActiveKit>,
    tour_hud: Option<Res<TourHudOverride>>,
    mut last_design: Local<Option<CachedSchool>>,
    mut status_decay: Local<StatusDecay>,
    mut fields: Query<(&HudField, &mut Text, &mut Node)>,
) {
    if status_decay.last != expedition.status {
        status_decay.last.clone_from(&expedition.status);
        status_decay.age_secs = 0.0;
    } else {
        status_decay.age_secs += time.delta_secs();
    }
    let player = expedition.world.player();
    let objective = target(&expedition.world);
    let distance = manhattan(player, objective);
    let browsing = regional_exploration(&expedition, distance);
    let indoors = expedition.world.is_indoors();
    let regional_roam = browsing || expedition.world.atlas().is_some();
    let live_status = sanitize_live_status(
        expedition.status.as_str(),
        status_decay.age_secs,
        indoors,
        regional_roam,
    );
    let farm = match expedition.world.worldgen() {
        sandbox_world::WorldSource::Region(region) => region
            .livestock_farm_at(player)
            .and_then(|(site, _)| expedition.world.livestock_farm_stock(site.id)),
        _ => None,
    };
    let mill = match expedition.world.worldgen() {
        sandbox_world::WorldSource::Region(region) => region
            .feed_mill_at(player)
            .and_then(|(site, _)| expedition.world.feed_mill_stock(site.id)),
        _ => None,
    };
    let materials = construction::yard(&expedition.world).and_then(|yard| {
        expedition
            .world
            .construction_status(yard.id)
            .map(|stock| (yard.kind, stock))
    });
    let cartons = preserves_market::display(&expedition.world)
        .or_else(|| corrugated::display(&expedition.world));
    let seedworks = match expedition.world.worldgen() {
        sandbox_world::WorldSource::Region(region) => {
            region.oilseed_at(player).and_then(|(site, _)| {
                expedition
                    .world
                    .oilseed_status(site.id)
                    .map(|stock| (site.tier, stock))
            })
        }
        _ => None,
    };
    let design = if !expedition.ordinary_play {
        None
    } else if let Some(building) = expedition.world.active_building_plan() {
        let address = (
            expedition.world.seed(),
            expedition.world.generation_version(),
            building.id,
        );
        if let Some((previous, label)) = *last_design
            && address == previous
        {
            Some(label)
        } else {
            let label = assembly_view::design_school(&expedition.world, building.id).label();
            *last_design = Some((address, label));
            Some(label)
        }
    } else {
        expedition
            .world
            .active_non_grid_building()
            .map(|b| b.identity.genre.label())
    };
    let direction = match (objective.x.cmp(&player.x), objective.y.cmp(&player.y)) {
        (std::cmp::Ordering::Equal, std::cmp::Ordering::Equal) => "HERE".into(),
        (dx, dy) => format!(
            "{}{}",
            if dy.is_lt() {
                "N"
            } else if dy.is_gt() {
                "S"
            } else {
                ""
            },
            if dx.is_lt() {
                "W"
            } else if dx.is_gt() {
                "E"
            } else {
                ""
            }
        ),
    };
    let tour_objective = tour_hud.as_ref().and_then(|t| t.objective.as_deref());
    let tour_details = tour_hud.as_ref().and_then(|t| t.details.as_deref());
    let _ = ground(player);
    let shop = crate::shop_encounter::in_shop(&expedition);
    for (field, mut text, mut node) in &mut fields {
        let hide = match field {
            HudField::Controls(_) => shop,
            HudField::Details => shop && !expedition.visit.details,
            HudField::Status if shop => {
                let v = &expedition.visit;
                // Don't echo a name already attached to the speaker. Events
                // are receipts, not permanent titles on the floor view.
                v.has_feedback()
                    || (v.target().is_some() && live_status.starts_with("Selected "))
                    || status_decay.age_secs > 4.5
                    || live_status.is_empty()
            }
            _ => false,
        };
        let display = if hide { Display::None } else { Display::Flex };
        if node.display != display {
            node.display = display
        }
        if hide {
            continue;
        }
        let value = match field {
            HudField::Objective if shop && !expedition.visit.details => {
                design.unwrap_or_default().to_owned()
            }
            HudField::Objective if let Some(title) = tour_objective => title.to_owned(),
            HudField::Objective if let Some(title) = vehicle_objective_title(&expedition.world) => {
                title
            }
            HudField::Objective if let Some(title) = airport::title(&expedition.world) => {
                title.into()
            }
            HudField::Objective if let Some(branch) = postal::active_branch(&expedition.world) => {
                match branch.tier {
                    worldgen::regional::PostalTier::Local => "Prairie Post / Local branch",
                    worldgen::regional::PostalTier::District => "Prairie Post / District branch",
                }
                .into()
            }
            HudField::Objective if laundry::active_plan(&expedition.world).is_some() => {
                format!(
                    "Hotel laundry / Floor {}",
                    expedition.world.player_level() + 1
                )
            }
            HudField::Objective if expedition.world.riding_train().is_some() => {
                "Subway shuttle".into()
            }
            HudField::Objective if expedition.world.active_subway_station().is_some() => {
                subway::level_name(expedition.world.player_level()).into()
            }
            HudField::Objective if expedition.world.player_level() == -1 => "Explore cellar".into(),
            HudField::Objective if expedition.world.player_level() > 0 => {
                format!("Explore floor {}", expedition.world.player_level() + 1)
            }
            HudField::Objective if let Some(label) = expedition.survey_label => label.into(),
            HudField::Objective if let Some((title, _)) = &cartons => title.clone(),
            HudField::Objective if farm.is_some() => "Livestock barn".into(),
            HudField::Objective if mill.is_some() => "Feed mill".into(),
            HudField::Objective if let Some((kind, _)) = materials => match kind {
                worldgen::regional::ConstructionKind::Reclamation => {
                    "Prairie Reclamation / Aggregate yard".into()
                }
                worldgen::regional::ConstructionKind::Precast => {
                    "Prairie Precast / Casting works".into()
                }
            },
            HudField::Objective if let Some((tier, _)) = seedworks => match tier {
                worldgen::regional::OilseedTier::Compact => {
                    "Prairie Oilseed Works / Compact press".into()
                }
                worldgen::regional::OilseedTier::Expanded => {
                    "Prairie Oilseed Works / Expanded press".into()
                }
            },
            HudField::Objective
                if browsing || (expedition.ordinary_play && expedition.world.atlas().is_some()) =>
            {
                if let Some(school) = design {
                    format!("{school} Architecture")
                } else if expedition.world.is_indoors() {
                    "Neighborhood Interior".into()
                } else {
                    format!("{} District", kit.0.name())
                }
            }
            HudField::Objective if expedition.world.relay_active() => "Relay online".into(),
            HudField::Objective if expedition.world.supplies() > 0 => {
                format!("Restore relay  /  {distance} {direction}")
            }
            HudField::Objective if expedition.world.door_open(expedition.world.first_outpost()) => {
                format!("Search cache  /  {distance} {direction}")
            }
            HudField::Objective => format!("Reach the outpost  /  {distance} {direction}"),
            HudField::Details if let Some(details) = tour_details => details.to_owned(),
            HudField::Details if let Some(details) = airport::details(&expedition.world) => details,
            HudField::Details if let Some((_, details)) = &cartons => details.clone(),
            HudField::Details if let Some(y) = subway::elevation(&expedition.world) => {
                format!(
                    "{:+.1} m relative to street   /   Seed {}",
                    y - assembly_view::FLOOR,
                    expedition.world.seed()
                )
            }
            HudField::Details if let Some(stock) = farm => format!(
                "Feed storage {}   Pen portions served {}\n{}",
                stock.storage,
                stock.consumed,
                if stock.returning {
                    "Feed truck leaving"
                } else if stock.delivery.is_some() {
                    "Feed delivery due"
                } else {
                    "No delivery in transit"
                }
            ),
            HudField::Details if let Some((kind, stock)) = materials => match kind {
                worldgen::regional::ConstructionKind::Reclamation => format!(
                    "Rubble {}   Graded {}   Fines {}\n{}",
                    stock.rubble,
                    stock.graded_aggregate,
                    stock.fines,
                    if stock.shipment.is_some() {
                        "Aggregate in transit"
                    } else {
                        "Aggregate yard"
                    },
                ),
                worldgen::regional::ConstructionKind::Precast => format!(
                    "Aggregate {}   Binder/water {}   Kerbs {}\n{} received",
                    stock.aggregate, stock.allotments, stock.kerbs, stock.aggregate_received,
                ),
            },
            HudField::Details if let Some((_, stock)) = seedworks => format!(
                "Soybeans {}   Meal {}   Crude oil {}\nMeal dispatched {}",
                stock.raw, stock.meal, stock.oil, stock.meal_dispatched
            ),
            HudField::Details if let Some(stock) = mill => format!(
                "Corn {}   Soybean meal {}   Finished feed {}\n{}",
                stock.corn,
                stock.meal,
                stock.finished,
                if stock.batch.is_some() {
                    "Batch processing"
                } else if stock.delivery.is_some() {
                    "Truck delivering ingredients"
                } else {
                    "Mill idle"
                },
            ),
            HudField::Details if design.is_some() => {
                format!("{}  /  Seed {}", kit.0.name(), expedition.world.seed())
            }
            HudField::Details
                if browsing
                    || expedition.survey_label.is_some()
                    || (expedition.ordinary_play && expedition.world.atlas().is_some()) =>
            {
                format!("{}  /  Seed {}", kit.0.name(), expedition.world.seed())
            }
            HudField::Details => format!(
                "{}  /  Seed {}  /  Supplies {}",
                kit.0.name(),
                expedition.world.seed(),
                expedition.world.supplies(),
            ),
            HudField::Status
                if let Some(hint) = resolve_vehicle_and_transit_status(&expedition.world) =>
            {
                hint
            }
            HudField::Status if expedition.plant_motion.is_some() => expedition.status.clone(),
            HudField::Status if let Some(p) = expedition.world.carried_plant() => format!(
                "Carrying {}   /   P place nearby   /   Shift + right click select square",
                houseplants::name(p.plant.species)
            ),
            HudField::Status if let Some(hint) = home_activity::hint(&expedition.world) => {
                format!("{}   /   {hint}", expedition.status)
            }
            HudField::Status if let Some(hint) = pottery::hint(&expedition.world) => hint.into(),
            HudField::Status if let Some(hint) = postal::hint(&expedition.world) => hint,
            HudField::Status if let Some(hint) = oilseed::hint(&expedition.world) => hint,
            HudField::Status if let Some(hint) = construction::hint(&expedition.world) => hint,
            HudField::Status if let Some(hint) = preserves_market::hint(&expedition.world) => hint,
            HudField::Status if let Some(hint) = corrugated::hint(&expedition.world) => hint,
            HudField::Status if let Some(hint) = laundry::hint(&expedition.world) => hint,
            HudField::Status if let Some(hint) = library_print::hint(&expedition.world) => hint,
            HudField::Status if let Some(hint) = bank_service::hint(&expedition.world) => {
                hint.into()
            }
            HudField::Status if let Some(hint) = hotel_reception::hint(&expedition.world) => {
                format!("{}   /   {hint}", expedition.status)
            }
            HudField::Status if let Some(at) = expedition.world.television_in_reach() => {
                television::hint(expedition.world.television_state(at))
            }
            HudField::Status if let Some(bay) = expedition.world.curtain_in_reach() => {
                let action = if expedition.world.curtain_closed(bay.wall) {
                    "open"
                } else {
                    "draw"
                };
                if expedition.world.player_level() > 0 {
                    let view = if expedition.world.can_see_through_upper_window(bay) {
                        "View outside"
                    } else {
                        "View obscured"
                    };
                    format!(
                        "{view}   /   B to {action} nearest curtain   Alt + right click a window square"
                    )
                } else {
                    format!("{}   /   B to {action} curtains", expedition.status)
                }
            }
            HudField::Status
                if expedition.in_furnished_dwelling() || expedition.in_hospital_reception() =>
            {
                format!("{live_status}   |   [Q] Turn room view")
            }
            HudField::Status => live_status.to_owned(),
            HudField::Controls(default) => resolve_controls_bar(&expedition.world, default).into(),
        };
        if **text != value {
            **text = value;
        }
    }
}

/// Synchronize the compact LINDEN `Plan | 3D | ArchViz` mode indicator pill and bottom-right
/// interior sunlight-hours / unit-area readout cleanly each frame.
#[allow(clippy::type_complexity)]
pub(crate) fn sync_editorial_hud(
    expedition: Option<Res<Expedition>>,
    editorial_hook: Option<Res<EditorialViewHudHook>>,
    mut mode_segs: Query<(&EditorialModeSegment, &mut BackgroundColor)>,
    mut mode_labels: Query<(&EditorialModeLabel, &mut TextColor), Without<EditorialInteriorField>>,
    mut interior_root: Query<
        &mut Node,
        (
            With<EditorialInteriorReadoutRoot>,
            Without<EditorialInteriorField>,
        ),
    >,
    mut interior_fields: Query<
        (&EditorialInteriorField, Option<&mut Text>, &mut Node),
        Without<EditorialInteriorReadoutRoot>,
    >,
) {
    let Some(expedition) = expedition.as_deref() else {
        return;
    };
    let active_mode = resolve_editorial_view_mode(expedition, editorial_hook.as_deref());
    for (seg, mut bg) in &mut mode_segs {
        let want = if seg.0 == active_mode {
            print::SUN
        } else {
            Color::NONE
        };
        if bg.0 != want {
            bg.0 = want;
        }
    }
    for (lbl, mut color) in &mut mode_labels {
        let want = if lbl.0 == active_mode {
            print::DARK
        } else {
            print::HAZE
        };
        if color.0 != want {
            color.0 = want;
        }
    }

    let readout = resolve_interior_unit_readout(&expedition.world, editorial_hook.as_deref());
    let shop_quiet = crate::shop_encounter::in_shop(expedition) && !expedition.visit.details;
    let show = readout.is_some() && !shop_quiet;
    for mut node in &mut interior_root {
        let want = if show { Display::Flex } else { Display::None };
        if node.display != want {
            node.display = want;
        }
    }
    let Some(r) = readout else {
        return;
    };
    let area_str = format!("{:.1} m²  ·  {}", r.area_m2, r.floor_label);
    let bar_pct = (r.sunlight_hours / 12.0 * 100.0).clamp(0.0, 100.0);
    for (field, text_opt, mut node) in &mut interior_fields {
        match field {
            EditorialInteriorField::AreaFloor => {
                if let Some(mut t) = text_opt
                    && t.0 != area_str
                {
                    t.0.clone_from(&area_str);
                }
            }
            EditorialInteriorField::SunlightText => {
                if let Some(mut t) = text_opt
                    && t.0 != r.sunlight_label
                {
                    t.0.clone_from(&r.sunlight_label);
                }
            }
            EditorialInteriorField::SunlightBarFill => {
                let want = percent(bar_pct);
                if node.width != want {
                    node.width = want;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f2_async_setup_creates_a_single_heading_even_if_the_bag_loaded_first() {
        let mut app = App::new();
        app.init_resource::<HudVisibility>()
            .init_resource::<print::Print>()
            .insert_resource(Expedition::test_instance(sandbox_world::Sandbox::new(42)))
            .add_systems(Update, setup_hud);
        app.world_mut().spawn((HudPanel, Visibility::Hidden));
        app.update();
        app.update();
        let world = app.world_mut();
        assert_eq!(
            world
                .query::<&gameplay::LocationHeading>()
                .iter(world)
                .count(),
            1
        );
        assert_eq!(
            world.query::<&gameplay::RoomHeading>().iter(world).count(),
            1
        );
    }
    #[test]
    fn f2_changes_both_hud_panels_from_the_clean_recording_state() {
        let mut app = App::new();
        app.insert_resource(ButtonInput::<KeyCode>::default())
            .insert_resource(HudVisibility(Visibility::Inherited))
            .add_systems(Update, toggle_hud);
        let top = app
            .world_mut()
            .spawn((HudPanel, Visibility::Inherited))
            .id();
        let bottom = app
            .world_mut()
            .spawn((HudPanel, Visibility::Inherited))
            .id();

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::F2);
        app.update();
        assert_eq!(
            *app.world()
                .get::<Visibility>(top)
                .expect("top hud panel visibility"),
            Visibility::Hidden
        );
        assert_eq!(
            *app.world()
                .get::<Visibility>(bottom)
                .expect("bottom hud panel visibility"),
            Visibility::Hidden
        );

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::F2);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::F2);
        app.update();
        assert_eq!(
            *app.world()
                .get::<Visibility>(top)
                .expect("top hud panel visibility"),
            Visibility::Inherited
        );
        assert_eq!(
            *app.world()
                .get::<Visibility>(bottom)
                .expect("bottom hud panel visibility"),
            Visibility::Inherited
        );
    }

    #[test]
    fn hud_z_index_hierarchy_is_strictly_ordered_and_collision_free() {
        use layers::*;
        // Includes non-owned fixed layers (4 = gameplay bag, 22 = shop_encounter caption).
        let ordered = [
            Z_HUD_TOP_SHADE,
            Z_HUD_BOTTOM_SHADE,
            Z_HUD_BASE,
            4,
            Z_HOUSEHOLD_DESK,
            Z_COMPASS_MINI,
            Z_GAMEPLAY_PANEL,
            Z_LIFE_SIM_HUD,
            Z_ALPINE_HUD,
            Z_TRAJECTORY_HUD,
            22,
            Z_SHOP_PROMPT,
            Z_SHOP_MENU,
            Z_REGION_MAP,
            Z_CINEMA_SCOPE,
        ];
        for pair in ordered.windows(2) {
            assert!(
                pair[0] < pair[1],
                "HUD GlobalZIndex hierarchy must be strictly monotonic: {} < {}",
                pair[0],
                pair[1]
            );
        }
        const {
            assert!(Z_REGION_MAP != Z_SHOP_PROMPT);
            assert!(Z_REGION_MAP > Z_SHOP_MENU);
        }
    }

    #[test]
    fn unified_hidpi_layout_scales_cohesively_across_all_aspects_and_preserves_overrides() {
        let matrix = sandbox_world::multi_aspect_hidpi_layout_matrix();
        assert_eq!(matrix.len(), 40);
        for spec in &matrix {
            let s = hidpi_ui_scale(spec);
            assert!(
                (0.625..=1.625).contains(&s),
                "unexpected UiScale {s} for {spec:?}"
            );
            let layout = HudLayout::from_spec(*spec, s);
            assert!(layout.safe_column_ui[0] >= 0.0);
            assert!(layout.safe_column_ui[2] <= layout.viewport_ui[0] + 0.01);
            assert!(layout.safe_column_ui[2] <= layout.viewport_ui[1] * 16.0 / 9.0 + 0.05);
        }
        // 1440x900@1x and 3840x2160@2x stay at 1.0 (no double-scaling or reference drift).
        let ref_1440 = sandbox_world::evaluate_multi_aspect_hidpi_layout(1_440, 900, 1.0);
        assert_eq!(hidpi_ui_scale(&ref_1440), 1.0);
        let uhd_2x = sandbox_world::evaluate_multi_aspect_hidpi_layout(3_840, 2_160, 2.0);
        assert_eq!(hidpi_ui_scale(&uhd_2x), 1.0);
        // 21:9 ultrawide pillarboxes cleanly inside a centered 16:9 safe column.
        let uw = sandbox_world::evaluate_multi_aspect_hidpi_layout(3_440, 1_440, 1.0);
        let uw_layout = HudLayout::from_spec(uw, hidpi_ui_scale(&uw));
        assert!(uw_layout.safe_column_ui[0] > 0.0);
        // Compact 800x450 capture window scales down to avoid panel clipping.
        let small = sandbox_world::evaluate_multi_aspect_hidpi_layout(800, 450, 1.0);
        assert_eq!(hidpi_ui_scale(&small), 0.625);

        // Verify fit_hud + sync_hud_layout cooperate without fighting user overrides or [M] map.
        let mut app = App::new();
        app.init_resource::<HudLayout>()
            .insert_resource(UiScale(1.0))
            .init_resource::<crate::region_map_ui::RegionMapState>()
            .add_systems(Update, sync_hud_layout)
            .add_systems(PostUpdate, fit_hud);
        app.world_mut().spawn((
            Window {
                resolution: bevy::window::WindowResolution::new(3_440, 1_440),
                ..default()
            },
            PrimaryWindow,
        ));
        app.update();
        let expected_uw_scale = hidpi_ui_scale(&uw);
        assert!((app.world().resource::<UiScale>().0 - expected_uw_scale).abs() < 1e-4);
        assert!(app.world().resource::<HudLayout>().safe_column_ui[0] > 0.0);

        // Opening [M] map resets UiScale to 1.0 for exact pointer-to-world mapping.
        app.world_mut()
            .resource_mut::<crate::region_map_ui::RegionMapState>()
            .open = true;
        app.update();
        assert!((app.world().resource::<UiScale>().0 - 1.0).abs() < 1e-4);

        // Closing [M] restores unified HiDPI UiScale.
        app.world_mut()
            .resource_mut::<crate::region_map_ui::RegionMapState>()
            .open = false;
        app.update();
        assert!((app.world().resource::<UiScale>().0 - expected_uw_scale).abs() < 1e-4);

        // An explicit custom user UiScale is respected and never overwritten.
        app.world_mut().resource_mut::<UiScale>().0 = 2.25;
        app.update();
        assert!((app.world().resource::<UiScale>().0 - 2.25).abs() < 1e-4);
        assert!((app.world().resource::<HudLayout>().ui_scale - 2.25).abs() < 1e-4);
    }

    #[test]
    fn accessibility_settings_defaults_shortcut_ui_scale_override_and_transitions() {
        let mut settings = AccessibilitySettings::default();
        assert!(!settings.reduce_motion);
        assert_eq!(settings.screen_shake_scale, 1.0);
        assert_eq!(settings.ui_scale_override, None);
        assert_eq!(settings.effective_shake_scale(), 1.0);

        settings.screen_shake_scale = 0.5;
        assert_eq!(settings.effective_shake_scale(), 0.5);
        assert!(settings.toggle_reduce_motion());
        assert_eq!(settings.effective_shake_scale(), 0.0);

        // Panel transition completes within <= 0.22s normally and snaps instantly under reduce_motion.
        const { assert!(PANEL_TRANSITION_SECS <= 0.22) };
        let mid = panel_transition_alpha(0.0, true, 0.05, false);
        assert!(
            mid > 0.0 && mid < 1.0,
            "expected gradual ease progress, got {mid}"
        );
        assert_eq!(panel_transition_alpha(0.0, true, 0.22, false), 1.0);
        assert_eq!(panel_transition_alpha(0.0, true, 0.016, true), 1.0);
        assert_eq!(panel_transition_alpha(1.0, false, 0.016, true), 0.0);

        let focused = focus_ring(true);
        let unfocused = focus_ring(false);
        assert_eq!(focused.width, px(2));
        assert_eq!(focused.color, FOCUS_RING_COLOR);
        assert_eq!(unfocused.color, Color::NONE);

        // Verify Alt+F2 toggles reduce_motion without hiding HUD and ui_scale_override updates UiScale.
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<HudVisibility>()
            .init_resource::<AccessibilitySettings>()
            .init_resource::<HudLayout>()
            .insert_resource(UiScale(1.0))
            .add_systems(Update, (sync_hud_layout, toggle_hud).chain())
            .add_systems(PostUpdate, fit_hud);
        app.world_mut().spawn((
            Window {
                resolution: bevy::window::WindowResolution::new(1_440, 900),
                ..default()
            },
            PrimaryWindow,
        ));
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::AltLeft);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::F2);
        app.update();
        assert!(
            app.world()
                .resource::<AccessibilitySettings>()
                .reduce_motion
        );
        assert_eq!(
            app.world().resource::<HudVisibility>().0,
            Visibility::Inherited
        );

        app.world_mut()
            .resource_mut::<AccessibilitySettings>()
            .ui_scale_override = Some(1.375);
        app.update();
        assert!((app.world().resource::<UiScale>().0 - 1.375).abs() < 1e-4);
        assert!((app.world().resource::<HudLayout>().ui_scale - 1.375).abs() < 1e-4);

        app.world_mut()
            .resource_mut::<AccessibilitySettings>()
            .ui_scale_override = None;
        app.update();
        assert!((app.world().resource::<UiScale>().0 - 1.0).abs() < 1e-4);
    }

    #[test]
    fn controls_bars_wrap_to_80_chars_per_line_preserving_all_keybind_labels() {
        for bar in [ATLAS_CONTROLS_BAR, SIMPLE_CONTROLS_BAR] {
            for line in bar.lines() {
                assert!(
                    line.chars().count() <= MAX_CONTROLS_LINE_CHARS,
                    "controls bar line exceeded 80 chars ({}): {line}",
                    line.chars().count()
                );
            }
        }
        for label in [
            "WASD  Move",
            "E  Use",
            "I  Bag",
            "K  Talk",
            "J  Rest",
            "M  Map",
            "F12  Journal",
            "V  View",
            "F5 / F9  Save & load",
        ] {
            assert!(
                ATLAS_CONTROLS_BAR.contains(label),
                "ATLAS_CONTROLS_BAR missing keybind label {label}"
            );
        }
        let wrapped = wrap_controls_bar(
            "WASD  Move     E  Use     I  Bag     K  Talk     J  Rest     M  Map     F12  Journal     V  View     F5 / F9  Save & load",
            MAX_CONTROLS_LINE_CHARS,
        );
        assert!(wrapped.lines().count() >= 2);
        assert!(
            wrapped
                .lines()
                .all(|l| l.chars().count() <= MAX_CONTROLS_LINE_CHARS)
        );
    }

    #[test]
    fn transit_hints_and_driving_prompts_take_precedence_over_static_cutaway_captions() {
        let mut world = sandbox_world::Sandbox::new_region(42).expect("regional world");
        // Live bus cutaway boarding must surface real transit::hint ETA/stop text, NOT the static
        // cutaway caption.
        assert!(world.board_showcase_vehicle(sandbox_world::VehicleCutawayKind::Bus));
        let status = resolve_vehicle_and_transit_status(&world)
            .expect("live transit status while aboard bus");
        assert!(
            !status.contains("Cutaway interior view"),
            "live transit::hint must take precedence over static cutaway text (got: {status})"
        );
        assert_eq!(
            resolve_controls_bar(&world, ATLAS_CONTROLS_BAR),
            TRANSIT_CONTROLS_BAR
        );

        // Player driving a Car/Rv/Bicycle surfaces driving status & driving bottom controls.
        let mut drive_world = sandbox_world::Sandbox::new(42);
        let p = drive_world.player();
        let _vid = drive_world.parking.spawn_vehicle_with_facing(
            sandbox_world::nav::VehicleKind::Car,
            None,
            None,
            p,
            1,
        );
        let board = drive_world.board_nearest_vehicle(2);
        assert!(
            matches!(board, sandbox_world::VehicleBoardAction::Boarded { .. }),
            "expected player to board spawned sedan: {board:?}"
        );
        let drive_status = resolve_vehicle_and_transit_status(&drive_world)
            .expect("driving status while operating sedan");
        assert!(
            drive_status.contains("Driving Sedan") && drive_status.contains("WASD"),
            "unexpected driving status: {drive_status}"
        );
        assert_eq!(
            resolve_controls_bar(&drive_world, ATLAS_CONTROLS_BAR),
            DRIVING_CONTROLS_BAR
        );
        assert!(DRIVING_CONTROLS_BAR.contains("WASD Drive · E Exit"));
        assert!(TRANSIT_CONTROLS_BAR.contains("E Exit at stop"));
        for bar in [
            DRIVING_CONTROLS_BAR,
            TRANSIT_CONTROLS_BAR,
            LIFT_CONTROLS_BAR,
            ESCALATOR_CONTROLS_BAR,
        ] {
            for line in bar.lines() {
                assert!(
                    line.chars().count() <= MAX_CONTROLS_LINE_CHARS,
                    "controls bar exceeded 80 chars: {line}"
                );
            }
        }
    }

    #[test]
    fn sanitize_live_status_replaces_outpost_prompt_indoors_and_in_regional_roam() {
        let outpost = "Follow the road to the marked outpost.";
        // Legacy outdoor expedition keeps its mission prompt.
        assert_eq!(sanitize_live_status(outpost, 0.0, false, false), outpost);
        // Indoors and regional roam never show the legacy outpost prompt.
        let indoor = sanitize_live_status(outpost, 0.0, true, false);
        assert!(!indoor.contains("outpost"), "got: {indoor}");
        let regional = sanitize_live_status(outpost, 0.0, false, true);
        assert!(!regional.contains("outpost"), "got: {regional}");
    }

    #[test]
    fn v400_non_grid_building_surfaces_genre_architecture_in_hud_objective() {
        let mut world = sandbox_world::Sandbox::new_region_with_features(
            42,
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
            worldgen::regional::WorldFeatures::for_version(
                worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
            ),
        )
        .expect("v400 regional sandbox");
        let target = match world.worldgen() {
            sandbox_world::WorldSource::Region(region) => region
                .non_grid_towns()
                .iter()
                .flat_map(|t| t.buildings.iter().copied())
                .find_map(|b| {
                    let fix = region.non_grid_interior_fixtures(b.id)?;
                    Some((b, fix.entry))
                }),
            _ => None,
        };
        let (bldg, entry_pt) = target.expect("v400 non-grid building");
        assert!(world.teleport_to_storey(worldgen::storeys::StoreyPosition {
            point: entry_pt,
            level: 0,
        }));
        let expected_genre = bldg.identity.genre.label();

        let mut app = App::new();
        app.init_resource::<Time>()
            .insert_resource(ActiveKit(
                crate::Kit::builtin("coastal").expect("coastal kit"),
            ))
            .insert_resource(Expedition::test_instance(world))
            .add_systems(Update, update_hud);
        app.world_mut()
            .spawn((HudField::Objective, Text::new(""), Node::default()));
        app.update();

        let obj = app
            .world_mut()
            .query::<(&HudField, &Text)>()
            .iter(app.world())
            .find_map(|(f, t)| matches!(f, HudField::Objective).then(|| t.0.clone()))
            .expect("Objective text");
        assert!(
            obj.contains(expected_genre),
            "expected v400 genre '{expected_genre}' in HUD objective, got '{obj}'"
        );
        assert!(
            !obj.contains("District"),
            "HUD objective indoors in v400 building must not fall back to District: {obj}"
        );
    }

    #[test]
    fn wave12_g_w12_6_editorial_linden_mode_pill_and_interior_sunlight_readout_hook() {
        // 1. Editorial dark-glass palette maintains >= 8:1 WCAG AAA contrast for IVORY/SUN/INK/HAZE
        //    while staying sleek translucent glass (alpha <= 0.72).
        assert!(EDITORIAL_GLASS_BG.alpha() <= 0.72);
        let glass_srgb = EDITORIAL_GLASS_BG.to_srgba();
        let glass_rgb = [glass_srgb.red, glass_srgb.green, glass_srgb.blue];
        for (name, fg) in [
            ("IVORY", print::IVORY),
            ("SUN", print::SUN),
            ("HAZE", print::HAZE),
            ("INK", crate::INK),
        ] {
            let fg_s = fg.to_srgba();
            let ratio = sandbox_world::frontier_critic_engine::wcag_contrast_ratio_srgb(
                [fg_s.red, fg_s.green, fg_s.blue],
                glass_rgb,
            );
            assert!(
                ratio >= 8.0,
                "Editorial glass contrast for {name} must exceed 8.0:1 AAA, got {ratio:.2}:1"
            );
        }

        // 2. Plan | 3D | ArchViz mode indicator switches cleanly across camera modes & hook.
        let mut world =
            sandbox_world::Sandbox::new_site_visit(42, worldgen::regional::SiteKind::Home)
                .expect("home visit");
        world.set_clock_minute_of_day(14 * 60);
        let mut exp = Expedition::test_instance(world);
        exp.camera_mode = crate::CameraMode::Orthographic;
        assert_eq!(
            resolve_editorial_view_mode(&exp, None),
            EditorialViewMode::Iso3d
        );
        exp.camera_mode = crate::CameraMode::ArchVizPerspective;
        assert_eq!(
            resolve_editorial_view_mode(&exp, None),
            EditorialViewMode::ArchViz
        );
        let plan_hook = EditorialViewHudHook {
            plan_mode_active: true,
            direct_sun_hours: Some(7.3),
            direct_sun_label: Some("7.3 h · morning & afternoon".into()),
            unit_area_m2: Some(126.0),
        };
        assert_eq!(
            resolve_editorial_view_mode(&exp, Some(&plan_hook)),
            EditorialViewMode::Plan
        );

        // 3. Live ECS test: setup_hud + sync_editorial_hud spawns all 3 mode segments and updates
        //    the bottom-right interior sunlight-hours & unit-area readout cleanly.
        let mut app = App::new();
        app.init_resource::<HudVisibility>()
            .init_resource::<print::Print>()
            .insert_resource(exp)
            .insert_resource(plan_hook)
            .add_systems(Startup, setup_hud)
            .add_systems(Update, sync_editorial_hud);
        app.update();

        let w = app.world_mut();
        let seg_count = w.query::<&EditorialModeSegment>().iter(w).count();
        assert_eq!(
            seg_count, 3,
            "Plan | 3D | ArchViz pill must have 3 segments"
        );

        let plan_active = w
            .query::<(&EditorialModeSegment, &BackgroundColor)>()
            .iter(w)
            .any(|(s, bg)| s.0 == EditorialViewMode::Plan && bg.0 == print::SUN);
        assert!(plan_active, "Plan segment must highlight with print::SUN");

        let readout_visible = w
            .query::<(&EditorialInteriorReadoutRoot, &Node)>()
            .iter(w)
            .any(|(_, n)| n.display == Display::Flex);
        assert!(
            readout_visible,
            "Interior sunlight & area readout must display when inspecting an interior"
        );

        let area_text = w
            .query::<(&EditorialInteriorField, &Text)>()
            .iter(w)
            .find_map(|(f, t)| matches!(f, EditorialInteriorField::AreaFloor).then(|| t.0.clone()))
            .expect("AreaFloor text");
        assert!(
            area_text.contains("126.0 m²"),
            "expected unit area hook in readout, got '{area_text}'"
        );
        let sun_text = w
            .query::<(&EditorialInteriorField, &Text)>()
            .iter(w)
            .find_map(|(f, t)| {
                matches!(f, EditorialInteriorField::SunlightText).then(|| t.0.clone())
            })
            .expect("SunlightText");
        assert!(
            sun_text.contains("7.3 h"),
            "expected direct sun hours hook in readout, got '{sun_text}'"
        );
    }
}
